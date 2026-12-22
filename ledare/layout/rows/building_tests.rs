// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The building's tests: each transistor row drawn in its own coordinates
//! ([`build_mos`], [`upright`]), centred, its symmetric halves mirror
//! images where they share diffusion alike, its heads, straps, nitride
//! poly cuts and stepped regions; the axis' clearance; rows turned over and
//! moved with all they hold; the order in which the dummies are gathered,
//! Python's str of their keys, and the words of a strict zip.

use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::fixtures::{
    PAIR, PDKS, along, closer, min_length, mirrored, mosfet, pair, pair_image, planned, r, row,
    tech, varied, with_layer,
};
use crate::planning::{TapRow, group};

fn key(d: &str, cell: &str, polarity: i64, width: i64) -> DummyKey {
    (
        d.to_string(),
        "g".to_string(),
        "s".to_string(),
        "vss".to_string(),
        cell.to_string(),
        "core".to_string(),
        polarity,
        width,
        150,
    )
}

#[test]
fn dummies_are_gathered_by_the_text_of_their_keys() {
    // By their keys' text, as Python's sorted(found, key=str) took them,
    // a name quoted in Ledare's words: a net with a quote in single quotes
    // as any other, after "a" (Python's repr put it in double quotes,
    // before every other), and 1000 before 500 as their digits order.
    let dummies = [
        (key("a", "nfet", 1, 1000), 2),
        (key("it's", "nfet", 1, 1000), 1),
        (key("a", "nfet", 1, 500), 4),
        (key("a", "nfet", 1, 1000), 3),
        (key("b", "µ", 2, 1000), 5),
    ];
    assert_eq!(gathered(&dummies), [(0, 5), (2, 4), (4, 5), (1, 1)]);
    assert_eq!(
        key_str(&dummies[1].0),
        "('it\\'s', 'g', 's', 'vss', 'nfet', 'core', 1, 1000, 150)"
    );
    assert_eq!(gathered(&[]), []);
}

#[test]
fn facing_refuses_rows_of_other_lengths_as_a_strict_zip() {
    let tap = Row::Tap(TapRow {
        source: None,
        net: "vss".to_string(),
        kind: "ptap".to_string(),
        ring: String::new(),
        around: String::new(),
    });
    assert_eq!(
        facing(&[tap.clone(), tap.clone()], 1),
        Err(Error::value("zip() argument 2 is shorter than argument 1"))
    );
    assert_eq!(
        facing(std::slice::from_ref(&tap), 2),
        Err(Error::value("zip() argument 2 is longer than argument 1"))
    );
    assert_eq!(facing(&[tap], 1), Ok(vec![false]));
}

#[test]
fn a_row_moved_and_turned_keeps_its_other_fields() {
    let mut drawn = row(
        "ptap",
        r(0, 0, 1000, 300),
        vec![Shape::new("tap", r(0, 0, 1000, 300), "vss")],
    );
    drawn.rail = Some(r(0, 50, 1000, 250));
    drawn.contact_rows = 2;
    drawn.end = 7;
    let moved = shifted(&drawn, 5, -10);
    assert_eq!(moved.active, r(5, -10, 1005, 290));
    assert_eq!(moved.rail, Some(r(5, 40, 1005, 240)));
    assert_eq!((moved.end, moved.contact_rows), (12, 2));
    let over = turned(&drawn).unwrap();
    assert_eq!((over.bottom, over.top), (-300, 0));
    assert_eq!(over.shapes[0].rect, r(0, -300, 1000, 0));
    assert_eq!(over.rail, Some(r(0, -250, 1000, -50)));
    assert_eq!((over.end, over.contact_rows), (7, 2));
}

// The building of transistor rows.

/// Along the middle of the fingers, 1 um wide.
const MIDDLE: i64 = 500;

fn least() -> LeastRows {
    LeastRows::default()
}

/// `fingers` fingers 1 um wide of an NMOS transistor, its source on `s`,
/// drain on `d` and gate on `g`, of the PDK's least core length unless
/// `length` is given.
fn nfet(
    tech: &Tech,
    device: &str,
    (s, d, g): (&str, &str, &str),
    fingers: i64,
    length: i64,
) -> Group {
    let mut m = mosfet(s, d, 1000, g, "vss", 1);
    m.length_nm = if length == 0 {
        min_length(tech.pdk())
    } else {
        length
    };
    group(device, &m, fingers, false, false)
}

/// A row of `groups` as planning makes it: one that isn't mirrored, or,
/// where `images` are given, a symmetric one of `groups` and their images
/// (in the same order, before mirroring), with `marks` between them.
fn mos_row(groups: Vec<Group>, images: Option<Vec<Group>>, marks: &[&str]) -> MosRow {
    MosRow {
        source: Some("line 1".to_string()),
        groups,
        symmetric: images.is_some(),
        images: images.unwrap_or_default(),
        up: true,
        dummies: 0,
        butted: false,
        marks: marks.iter().map(|m| m.to_string()).collect(),
        uncontacted: Vec::new(),
    }
}

/// The sorted unique widths of `row`'s groups and of its images, as the
/// placement gives them ([`Widths::of`]).
fn widths(row: &MosRow) -> Widths {
    Widths::of(row)
}

/// `row` built as the placement builds it, no head
/// on a net of single cuts.
fn build(tech: &Tech, row: &MosRow) -> Result<mos::Row> {
    build_mos(tech, least(), row, &[], &widths(row), &[])
}

fn built(tech: &Tech, row: &MosRow) -> mos::Row {
    build(tech, row).expect("the row builds")
}

/// Rows of each kind that `build_mos` draws: one that isn't mirrored, and
/// symmetric ones whose halves meet at the axis in each way.
fn cases(tech: &Tech) -> Vec<(&'static str, MosRow)> {
    // Each group's source, drain, gate and fingers, unflipped.
    let half = |prefix: &str, groups: &[(&str, &str, &str, i64)]| -> Vec<Group> {
        groups
            .iter()
            .enumerate()
            .map(|(i, &(s, d, g, f))| nfet(tech, &format!("{prefix}{i}"), (s, d, g), f, 0))
            .collect()
    };
    let pair = |left: &[(&str, &str, &str, i64)], right: &[(&str, &str, &str, i64)]| {
        mos_row(half("L", left), Some(half("R", right)), &[])
    };
    vec![
        (
            "plain",
            mos_row(vec![nfet(tech, "M1", ("a", "b", "g"), 2, 0)], None, &[]),
        ),
        // Both halves end on t, with one gate net: one head across the axis.
        (
            "joined",
            pair(&[("o1", "t", "g", 1)], &[("o2", "t", "g", 1)]),
        ),
        // Both end on t, with a gate net each.
        (
            "shared",
            pair(&[("o1", "t", "i1", 1)], &[("o2", "t", "i2", 1)]),
        ),
        // One ends on o1, the other on o2.
        (
            "apart",
            pair(&[("t", "o1", "g", 1)], &[("t", "o2", "g", 1)]),
        ),
        // Halves that share diffusion alike, but with one head on the left
        // for two groups and on the right for one, as where gate nets have
        // no image (a current mirror's).
        (
            "heads",
            pair(
                &[("x", "n", "g", 1), ("n", "t", "g", 3)],
                &[("x2", "n2", "h", 1), ("n2", "t", "g", 3)],
            ),
        ),
        // Halves that don't share diffusion alike: the left's groups share
        // n, the right's don't.
        (
            "unlike",
            pair(
                &[("x", "n", "g", 1), ("n", "t", "g", 3)],
                &[("x2", "n2", "g", 1), ("k2", "t", "g", 3)],
            ),
        ),
    ]
}

fn case(tech: &Tech, name: &str) -> MosRow {
    cases(tech)
        .into_iter()
        .find(|(n, _)| *n == name)
        .map(|(_, row)| row)
        .expect("a case")
}

/// The spans of x that `shapes` on `layer` cover along y, whatever their
/// nets, from the left.
fn islands(shapes: &[Shape], layer: &str, y: i64) -> Vec<(i64, i64)> {
    let anonymous: Vec<Shape> = shapes
        .iter()
        .filter(|s| s.layer == layer)
        .map(|s| Shape::new(layer, s.rect, ""))
        .collect();
    along(&anonymous, y).remove("").unwrap_or_default()
}

/// The row's nitride poly cuts.
fn cuts(row: &mos::Row) -> Vec<Rect> {
    row.shapes
        .iter()
        .filter(|s| s.layer == "npc")
        .map(|s| s.rect)
        .collect()
}

/// The shapes on `layer` that reach across the axis.
fn across<'a>(shapes: &'a [Shape], layer: &str) -> Vec<&'a Shape> {
    shapes
        .iter()
        .filter(|s| s.layer == layer && s.rect.x0 < 0 && 0 < s.rect.x1)
        .collect()
}

/// Whether `a` and `b` stand at least `space` apart.
fn apart_by(a: &Rect, b: &Rect, space: i64) -> bool {
    let space = u128::from(space.unsigned_abs());
    a.squared_distance(b).is_some_and(|d| d >= space * space)
}

fn shape_key(s: &Shape) -> (String, Rect, String) {
    (s.layer.clone(), s.rect, s.net.clone())
}

fn sorted_fingers(fingers: &[(String, i64)]) -> Vec<(String, i64)> {
    let mut found = fingers.to_vec();
    found.sort();
    found
}

fn fingers(given: &[(&str, i64)]) -> Vec<(String, i64)> {
    let named: Vec<(String, i64)> = given.iter().map(|(d, n)| (d.to_string(), *n)).collect();
    sorted_fingers(&named)
}

/// The channels among `row`'s shapes, diffusion of no net, sorted.
fn drawn_channels(row: &mos::Row) -> Vec<Rect> {
    let mut found: Vec<Rect> = (row.shapes.iter())
        .filter(|s| s.layer == "diff" && s.net.is_empty())
        .map(|s| s.rect)
        .collect();
    found.sort();
    found
}

/// The channels that `row` records, sorted.
fn recorded_channels(row: &mos::Row) -> Vec<Rect> {
    let mut found: Vec<Rect> = row.channels.iter().map(|u| u.rect).collect();
    found.sort();
    found
}

/// A row records each channel that it draws, once, with its group's
/// device, a dummy's of none, each its finger's width by its gate's length:
/// a mirrored row's left half's on the left of the axis and its right
/// half's on the right, and moved and turned over with its shapes.
#[test]
fn a_row_records_each_channel_with_its_device() {
    for name in PDKS {
        let tech = tech(name);
        for (case, mut row) in cases(&tech) {
            for dummies in [0, 1] {
                row.dummies = dummies;
                let built = built(&tech, &row);
                let at = format!("{name} {case} with {dummies} dummies");
                assert_eq!(drawn_channels(&built), recorded_channels(&built), "{at}");
                let mut counts: BTreeMap<&str, i64> = BTreeMap::new();
                for unit in &built.channels {
                    *counts.entry(&unit.device).or_default() += 1;
                    let group = (row.groups.iter().chain(&row.images))
                        .find(|g| g.device == unit.device)
                        .or(row.groups.first().filter(|_| unit.device.is_empty()))
                        .expect("a group");
                    assert_eq!(
                        (unit.rect.width(), unit.rect.height()),
                        (group.length, group.width),
                        "{at}: {unit:?}"
                    );
                    if row.symmetric && !unit.device.is_empty() {
                        let left = unit.device.starts_with('L');
                        assert_eq!(unit.rect.x1 <= 0, left, "{at}: {unit:?}");
                        assert_eq!(unit.rect.x0 >= 0, !left, "{at}: {unit:?}");
                    }
                }
                for g in row.groups.iter().chain(&row.images) {
                    assert_eq!(counts.get(g.device.as_str()), Some(&g.fingers), "{at}");
                }
                // Each outer end's dummies: a row's two, a mirrored row's
                // halves' one each.
                assert_eq!(counts.get("").copied().unwrap_or(0), 2 * dummies, "{at}");
                for moved in [shifted(&built, 35, -70), turned(&built).expect("turned")] {
                    assert_eq!(drawn_channels(&moved), recorded_channels(&moved), "{at}");
                }
            }
        }
    }
}

/// A row that isn't mirrored is `mos`'s, moved along x by whole grid steps
/// to put the middle of its diffusion on x = 0, rounded down to the grid.
/// A finger a grid step longer makes the diffusion an odd number of grid
/// steps long, its middle half a step off the grid.
#[test]
fn a_row_is_centred_on_the_middle_of_its_diffusion() {
    for name in PDKS {
        let tech = tech(name);
        let shortest = min_length(tech.pdk());
        for length in [shortest, shortest + tech.grid()] {
            let at = format!("{name}, length {length}");
            let groups = vec![nfet(&tech, "M1", ("s", "d", "g"), 1, length)];
            let options = mos::RowOptions {
                widths: vec![1000],
                ..mos::RowOptions::default()
            };
            let drawn = mos::mos_row(&tech, least(), &groups, &options).unwrap();
            let built = built(&tech, &mos_row(groups, None, &[]));
            let dx = built.active.x0 - drawn.active.x0;
            assert_eq!(dx % tech.grid(), 0, "{at}");
            let moved: Vec<Shape> = drawn
                .shapes
                .iter()
                .map(|s| Shape::new(&s.layer, s.rect.moved(dx, 0), &s.net))
                .collect();
            assert_eq!(built.shapes, moved, "{at}");
            let terminals: Vec<mos::Terminal> = drawn
                .terminals
                .iter()
                .map(|t| mos::Terminal {
                    net: t.net.clone(),
                    side: t.side,
                    strap: t.strap.moved(dx, 0),
                    matched: false,
                })
                .collect();
            assert_eq!(built.terminals, terminals, "{at}");
            assert_eq!(
                (built.bottom, built.top, built.kind.as_str(), &built.fingers),
                (
                    drawn.bottom,
                    drawn.top,
                    "nmos",
                    &vec![("M1".to_string(), 1)]
                ),
                "{at}"
            );
            // Its middle at x = 0, or half a grid step right of it.
            assert!(
                [0, tech.grid()].contains(&(built.active.x0 + built.active.x1)),
                "{at}"
            );
        }
    }
}

/// The pair's row is drawn half by half, the right half mirrored: its
/// shapes and terminals are mirror images, each on its net's image.
#[test]
fn the_halves_of_a_symmetric_row_are_mirror_images() {
    let image = pair_image();
    for name in PDKS {
        let tech = tech(name);
        let (rows, _) = planned(PAIR, &pair(tech.pdk(), 2000));
        // Bottom up: the tap, the tail, then the pair.
        let Row::Mos(row) = &rows[2] else {
            panic!("{name}: the pair's row is a transistor row");
        };
        let built = built(&tech, row);
        let shapes: BTreeSet<_> = built.shapes.iter().map(shape_key).collect();
        let images: BTreeSet<_> = built
            .shapes
            .iter()
            .map(|s| shape_key(&mirrored(s, &image)))
            .collect();
        assert_eq!(images, shapes, "{name}");
        let terminals: BTreeSet<(String, &str, Rect)> = built
            .terminals
            .iter()
            .map(|t| (t.net.clone(), t.side, t.strap))
            .collect();
        let images: BTreeSet<(String, &str, Rect)> = terminals
            .iter()
            .map(|(net, side, strap)| {
                (
                    image.get(net).unwrap_or(net).clone(),
                    *side,
                    r(-strap.x1, strap.y0, -strap.x0, strap.y1),
                )
            })
            .collect();
        assert_eq!(images, terminals, "{name}");
    }
}

/// Where the halves don't share diffusion alike, they aren't mirror
/// images: the left half's groups share n, in one diffusion with the
/// right's last group across the axis, and the right half's first group is
/// apart. Each half has its own nets.
#[test]
fn each_half_is_drawn_from_its_own_groups() {
    for name in PDKS {
        let tech = tech(name);
        let built = built(&tech, &case(&tech, "unlike"));
        let found = islands(&built.shapes, "diff", MIDDLE);
        let [shared, apart] = found[..] else {
            panic!("{name}: two islands of diffusion, {found:?}");
        };
        assert!(shared.0 < 0 && 0 < shared.1, "{name}");
        assert!(
            apart.0 - shared.1 >= tech.space("diff", None).unwrap(),
            "{name}"
        );
        let diff: Vec<&Shape> = built
            .shapes
            .iter()
            .filter(|s| s.layer == "diff" && !s.net.is_empty())
            .collect();
        let nets = |left: bool| -> BTreeSet<&str> {
            diff.iter()
                .filter(|s| if left { s.rect.x1 <= 0 } else { s.rect.x0 >= 0 })
                .map(|s| s.net.as_str())
                .collect()
        };
        assert_eq!(nets(true), BTreeSet::from(["x", "n", "t"]), "{name}");
        assert_eq!(
            nets(false),
            BTreeSet::from(["x2", "n2", "k2", "t"]),
            "{name}"
        );
        assert_eq!(
            sorted_fingers(&built.fingers),
            fingers(&[("L0", 1), ("L1", 3), ("R0", 1), ("R1", 3)]),
            "{name}"
        );
    }
}

/// Both halves end on t: its region is one, centred on the axis, with one
/// strap there, and the diffusion is one from end to end.
#[test]
fn diffusion_is_shared_across_the_axis_where_both_halves_end_on_one_net() {
    for name in PDKS {
        for which in ["joined", "shared"] {
            let tech = tech(name);
            let built = built(&tech, &case(&tech, which));
            let regions = across(&built.shapes, "diff");
            let [region] = regions[..] else {
                panic!("{name}, {which}: one region across the axis, {regions:?}");
            };
            assert_eq!(
                (region.net.as_str(), region.rect.x0),
                ("t", -region.rect.x1),
                "{name}, {which}"
            );
            let straps: Vec<&mos::Terminal> = built
                .terminals
                .iter()
                .filter(|t| t.side == "sd" && t.strap.x0 < 0 && 0 < t.strap.x1)
                .collect();
            let [strap] = straps[..] else {
                panic!("{name}, {which}: one strap across the axis, {straps:?}");
            };
            assert_eq!(
                (strap.net.as_str(), strap.strap.x0),
                ("t", -strap.strap.x1),
                "{name}, {which}"
            );
            assert_eq!(
                islands(&built.shapes, "diff", MIDDLE),
                [(built.active.x0, built.active.x1)],
                "{name}, {which}"
            );
        }
    }
}

/// The halves end on o1 and o2: their diffusion keeps the space of
/// diffusion apart, and their straps nearest the axis keep
/// `axis_clearance` from it, for their tracks to share a height.
#[test]
fn halves_that_end_on_different_nets_keep_apart_from_the_axis() {
    for name in PDKS {
        let tech = tech(name);
        let built = built(&tech, &case(&tech, "apart"));
        assert!(across(&built.shapes, "diff").is_empty(), "{name}");
        let found = islands(&built.shapes, "diff", MIDDLE);
        let [left, right] = found[..] else {
            panic!("{name}: two islands of diffusion, {found:?}");
        };
        assert!(
            right.0 - left.1 >= tech.space("diff", None).unwrap(),
            "{name}"
        );
        let nearest = built
            .terminals
            .iter()
            .map(|t| t.strap.cx().abs())
            .min()
            .unwrap();
        assert!(
            nearest >= axis_clearance(&tech, least(), false).unwrap(),
            "{name}"
        );
        let nets: BTreeSet<&str> = built
            .terminals
            .iter()
            .filter(|t| t.strap.cx().abs() == nearest)
            .map(|t| t.net.as_str())
            .collect();
        assert_eq!(nets, BTreeSet::from(["o1", "o2"]), "{name}");
    }
}

/// Both halves' last gates are on g: one head reaches across the axis,
/// symmetric about it, with one strap on the axis.
#[test]
fn heads_are_joined_where_both_halves_end_on_one_gate_net() {
    for name in PDKS {
        let tech = tech(name);
        let built = built(&tech, &case(&tech, "joined"));
        let heads = across(&built.shapes, "poly");
        let [head] = heads[..] else {
            panic!("{name}: one head across the axis, {heads:?}");
        };
        assert_eq!(
            (head.net.as_str(), head.rect.x0),
            ("g", -head.rect.x1),
            "{name}"
        );
        let gates: Vec<&mos::Terminal> = built
            .terminals
            .iter()
            .filter(|t| t.side == "gate")
            .collect();
        let [strap] = gates[..] else {
            panic!("{name}: one gate strap, {gates:?}");
        };
        assert_eq!(
            (strap.net.as_str(), strap.strap.x0),
            ("g", -strap.strap.x1),
            "{name}"
        );
    }
}

/// The halves' last gates are on i1 and i2: their heads don't reach the
/// axis, and keep the space of poly from each other across it.
#[test]
fn heads_on_different_gate_nets_keep_the_space_of_poly() {
    for name in PDKS {
        let tech = tech(name);
        let built = built(&tech, &case(&tech, "shared"));
        assert!(across(&built.shapes, "poly").is_empty(), "{name}");
        let space = tech.space("poly", None).unwrap();
        let poly: Vec<&Shape> = built.shapes.iter().filter(|s| s.layer == "poly").collect();
        for a in &poly {
            for b in &poly {
                if (a.net.as_str(), b.net.as_str()) == ("i1", "i2") {
                    assert!(apart_by(&a.rect, &b.rect, space), "{name}: {a:?}, {b:?}");
                }
            }
        }
    }
}

/// Both halves' last gates are on g, but the left's head is for two groups
/// and the right's for one: a joined head, symmetric about the axis, would
/// reach over the right's first gate, on h. The heads stay apart, and no
/// shapes of different nets touch.
#[test]
fn heads_are_joined_only_with_as_many_groups_on_either_side() {
    for name in PDKS {
        let tech = tech(name);
        let built = built(&tech, &case(&tech, "heads"));
        assert!(across(&built.shapes, "poly").is_empty(), "{name}");
        assert!(closer(&built.shapes, 0).is_empty(), "{name}");
        let space = tech.space("poly", None).unwrap();
        let poly: Vec<&Shape> = built.shapes.iter().filter(|s| s.layer == "poly").collect();
        for a in poly.iter().filter(|s| s.net == "h") {
            for b in poly.iter().filter(|s| s.net != "h") {
                assert!(apart_by(&a.rect, &b.rect, space), "{name}: {a:?}, {b:?}");
            }
        }
    }
}

#[test]
fn no_shapes_of_different_nets_touch() {
    for name in PDKS {
        let tech = tech(name);
        for (which, row) in cases(&tech) {
            let built = built(&tech, &row);
            assert!(closer(&built.shapes, 0).is_empty(), "{name}, {which}");
        }
    }
}

/// On sky130A (GF180MCU has no "npc"), each half's cut over its heads'
/// contacts keeps clear of its own mirror image, but not of another half's.
/// The unlike halves' cuts are closer than the space of "npc": they are
/// one, over every head's contacts. The apart halves' cuts are far enough
/// apart to stay two.
#[test]
fn nitride_poly_cuts_are_merged_where_the_halves_would_be_too_close() {
    let tech = tech("sky130A");
    let space = tech.space("npc", None).unwrap();
    for (which, count) in [("unlike", 1), ("apart", 2), ("shared", 2)] {
        let built = built(&tech, &case(&tech, which));
        let cuts = cuts(&built);
        assert_eq!(cuts.len(), count, "{which}");
        for (i, a) in cuts.iter().enumerate() {
            for b in &cuts[i + 1..] {
                if !a.touches(b) {
                    assert!(apart_by(a, b, space), "{which}: {a:?}, {b:?}");
                }
            }
        }
        // The contacts on poly, below the diffusion.
        for contact in &built.shapes {
            if contact.layer == "contact" && contact.rect.y1 < 0 {
                assert!(
                    cuts.iter().any(|c| c.contains(&contact.rect)),
                    "{which}: {contact:?}"
                );
            }
        }
    }
}

/// The apart halves' cuts on sky130A, with the space of "npc" just as far
/// as they are apart: they keep it, so they stay two.
#[test]
fn nitride_poly_cuts_the_space_of_npc_apart_stay_two() {
    let real = tech("sky130A");
    let found = cuts(&built(&real, &case(&real, "apart")));
    // Python's int() of the float distance, which rounds towards 0.
    let space = found[0].distance(&found[1]).unwrap() as i64;
    let tech = with_layer("sky130A", "npc", |layer| layer.min_space_nm = space);
    assert_eq!(cuts(&built(&tech, &case(&tech, "apart"))), found);
}

/// The straps of sources and drains end at the row's top, those of gates
/// at its bottom, below the diffusion, which is from y = 0.
#[test]
fn sources_and_drains_are_up_and_gates_down() {
    for name in PDKS {
        let tech = tech(name);
        for (which, row) in cases(&tech) {
            let built = built(&tech, &row);
            assert_eq!(built.active.y0, 0, "{name}, {which}");
            for t in &built.terminals {
                if t.side == "sd" {
                    assert_eq!(t.strap.y1, built.top, "{name}, {which}");
                } else {
                    assert_eq!(t.side, "gate", "{name}, {which}");
                    assert_eq!(t.strap.y0, built.bottom, "{name}, {which}");
                    assert!(t.strap.y1 < 0, "{name}, {which}");
                }
            }
        }
    }
}

/// For implants and wells: in a symmetric row, the right half's diffusion
/// too.
#[test]
fn active_is_the_extent_of_the_diffusion_of_both_halves() {
    for name in PDKS {
        let tech = tech(name);
        for (which, row) in cases(&tech) {
            let built = built(&tech, &row);
            let diff = built
                .shapes
                .iter()
                .filter(|s| s.layer == "diff")
                .map(|s| s.rect);
            assert_eq!(Some(built.active), Rect::bounding(diff), "{name}, {which}");
        }
    }
}

/// The region and the head on the axis are in both halves, but drawn once,
/// as are their straps.
#[test]
fn shapes_and_straps_on_the_axis_are_drawn_once() {
    for name in PDKS {
        let tech = tech(name);
        let built = built(&tech, &case(&tech, "joined"));
        let shapes: BTreeSet<_> = built.shapes.iter().map(shape_key).collect();
        assert_eq!(shapes.len(), built.shapes.len(), "{name}");
        let terminals: BTreeSet<_> = built
            .terminals
            .iter()
            .map(|t| (t.net.clone(), t.side, t.strap, t.matched))
            .collect();
        assert_eq!(terminals.len(), built.terminals.len(), "{name}");
        let mut named: Vec<(&str, &str)> = built
            .terminals
            .iter()
            .map(|t| (t.net.as_str(), t.side))
            .collect();
        named.sort();
        assert_eq!(
            named,
            [("g", "gate"), ("o1", "sd"), ("o2", "sd"), ("t", "sd")],
            "{name}"
        );
    }
}

/// M0 is in both halves of the tail's row, a finger in each.
#[test]
fn fingers_are_counted_in_both_halves() {
    for name in PDKS {
        let tech = tech(name);
        let (rows, _) = planned(PAIR, &pair(tech.pdk(), 2000));
        let found: Vec<Widths> = rows
            .iter()
            .filter_map(|row| match row {
                Row::Mos(row) => Some(widths(row)),
                Row::Tap(_) => None,
            })
            .collect();
        let built = upright(&tech, least(), &rows, &[], &found, &[]).unwrap();
        assert_eq!(
            sorted_fingers(&built[1].fingers),
            fingers(&[("M0", 2)]),
            "{name}"
        );
        assert_eq!(
            sorted_fingers(&built[2].fingers),
            fingers(&[("M1", 2), ("M2", 2)]),
            "{name}"
        );
    }
}

// Neighbours of two widths that a sharing mark joins share a region stepped
// between them: the wider group's end region, as long as at a diffusion's
// end lengthened to the drawn figure (`Tech::relaxed_step_end`, GF180MCU's
// DFM.11), its contacts as tall as its fingers, and the narrower width
// across the whole region, at least poly's drawn space to diffusion from
// the narrower gate; without the mark they keep apart, as do neighbours of
// one width that a break mark keeps apart.

/// A group of `fingers` fingers of `width`, its source on `s`, drain on
/// `d` and gate on `g`.
fn wide(tech: &Tech, device: &str, nets: (&str, &str, &str), width: i64, fingers: i64) -> Group {
    let mut found = nfet(tech, device, nets, fingers, 0);
    found.width = width;
    found
}

/// The channels of `drawn`, diffusion of no net, from the left.
fn channels(drawn: &mos::Row) -> Vec<Rect> {
    let mut found: Vec<Rect> = drawn
        .shapes
        .iter()
        .filter(|s| s.layer == "diff" && s.net.is_empty())
        .map(|s| s.rect)
        .collect();
    found.sort_by_key(|r| r.x0);
    found
}

/// Whether a region of `drawn`'s diffusion on a net touches both `a` and
/// `b`.
fn joins(drawn: &mos::Row, a: &Rect, b: &Rect) -> bool {
    drawn
        .shapes
        .iter()
        .filter(|s| s.layer == "diff" && !s.net.is_empty())
        .any(|s| s.rect.touches(a) && s.rect.touches(b))
}

#[test]
fn a_stepped_region_on_each_pdk() {
    for name in PDKS {
        let tech = tech(name);
        let d = mos::dimensions(&tech, least(), min_length(tech.pdk())).unwrap();
        let space = tech.drawn_space("poly", Some("diff"), least()).unwrap();
        let end = tech.relaxed_step_end(d.end, least()).unwrap();
        for widths in [(1000, 500), (500, 1000)] {
            for gates in [("g", "h"), ("g", "g")] {
                for fingers in [1, 2] {
                    let at =
                        format!("{name}, widths {widths:?}, gates {gates:?}, {fingers} fingers");
                    // A's last region and B's first are on m.
                    let ends = if fingers == 1 { ("a", "m") } else { ("m", "a") };
                    let left = wide(&tech, "A", (ends.0, ends.1, gates.0), widths.0, fingers);
                    let right = wide(&tech, "B", ("m", "b", gates.1), widths.1, fingers);
                    assert_eq!(left.region(-1).unwrap(), "m", "{at}");
                    assert_eq!(right.region(0).unwrap(), "m", "{at}");
                    let drawn = built(&tech, &mos_row(vec![left, right], None, &["~"]));
                    let channels = channels(&drawn);
                    let f = usize::try_from(fingers).unwrap();
                    let (a, b) = (channels[f - 1], channels[f]);
                    let regions: Vec<Rect> = drawn
                        .shapes
                        .iter()
                        .filter(|s| s.layer == "diff" && s.net == "m")
                        .map(|s| s.rect)
                        .collect();
                    let (wide, narrow) = (widths.0.max(widths.1), widths.0.min(widths.1));
                    // The narrower width across the whole region.
                    assert!(
                        regions
                            .iter()
                            .any(|r| r.x0 <= a.x1 && r.x1 >= b.x0 && r.height() >= narrow),
                        "{at}: {regions:?}"
                    );
                    // The wider group's end region, from its gate.
                    let talls: Vec<&Rect> = regions
                        .iter()
                        .filter(|r| r.height() == wide && r.x0 >= a.x1 && r.x1 <= b.x0)
                        .collect();
                    let [tall] = talls[..] else {
                        panic!("{at}: one tall region, {talls:?}");
                    };
                    if widths.0 > widths.1 {
                        assert_eq!((tall.x0, tall.x1 - tall.x0), (a.x1, end), "{at}");
                        assert!(b.x0 - tall.x1 >= space, "{at}");
                    } else {
                        assert_eq!((tall.x1, tall.x1 - tall.x0), (b.x0, end), "{at}");
                        assert!(tall.x0 - a.x1 >= space, "{at}");
                    }
                    // Its contacts as tall as the wider fingers.
                    let contacts: Vec<Rect> = drawn
                        .shapes
                        .iter()
                        .filter(|c| {
                            c.layer == "contact"
                                && c.net == "m"
                                && c.rect.x0 >= a.x1
                                && c.rect.x1 <= b.x0
                        })
                        .map(|c| c.rect)
                        .collect();
                    let top = contacts.iter().map(|c| c.y1).max().unwrap();
                    let bottom = contacts.iter().map(|c| c.y0).min().unwrap();
                    assert!(top - bottom > narrow - 2 * d.diff_ends, "{at}");
                    for c in &contacts {
                        assert!(
                            c.x0 - tall.x0 >= d.diff_sides && tall.x1 - c.x1 >= d.diff_sides,
                            "{at}: {c:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn without_a_mark_two_widths_keep_apart() {
    let tech = tech("sky130A");
    let left = wide(&tech, "A", ("a", "m", "g"), 1000, 1);
    let right = wide(&tech, "B", ("m", "b", "h"), 500, 1);
    let drawn = built(&tech, &mos_row(vec![left, right], None, &[]));
    let found = channels(&drawn);
    let [a, b] = found[..] else {
        panic!("two channels, {found:?}");
    };
    assert!(!joins(&drawn, &a, &b));
}

#[test]
fn a_break_mark_keeps_one_width_apart() {
    let tech = tech("gf180mcuD");
    let left = wide(&tech, "A", ("a", "m", "g"), 1000, 1);
    let right = wide(&tech, "B", ("m", "b", "h"), 1000, 1);
    for (marks, shared) in [(&[][..], true), (&["/"][..], false)] {
        let drawn = built(
            &tech,
            &mos_row(vec![left.clone(), right.clone()], None, marks),
        );
        let found = channels(&drawn);
        let [a, b] = found[..] else {
            panic!("{marks:?}: two channels, {found:?}");
        };
        assert_eq!(joins(&drawn, &a, &b), shared, "{marks:?}");
    }
}

/// Planning turns the groups to meet a "~", or refuses the row; a row whose
/// groups face each other on two nets there is refused where it is drawn
/// too.
#[test]
fn a_sharing_mark_between_ends_on_two_nets() {
    let tech = tech("sky130A");
    let left = wide(&tech, "A", ("a", "m", "g"), 1000, 1);
    let right = wide(&tech, "B", ("n", "b", "h"), 500, 1);
    let refused = build(&tech, &mos_row(vec![left, right], None, &["~"])).unwrap_err();
    assert_eq!(
        refused,
        Error::Devices(devices::Error::Mos(
            "A and B are marked to share diffusion, but their facing ends are on m and n"
                .to_string()
        ))
    );
}

/// Mirror images' straps `axis_clearance` from the axis, x and -x: "m2"
/// tracks that reach half the widest via pad on "m2" past them towards it
/// keep the drawn space of "m2" across it (`Tech::drawn_space`); a grid
/// step nearer, they wouldn't. On the PDKs, and on rules whose space of
/// "m2" is an odd number of grid steps, on its grid and on 1 nm.
#[test]
fn mirror_images_tracks_keep_apart_at_the_axis() {
    let odd = |pdk: &mut pdk_rust_proto::ledare::Pdk| {
        for layer in &mut pdk.layout.get_or_insert_default().layers {
            if layer.name == "m2" {
                layer.min_space_nm = 205;
            }
        }
    };
    let mut techs: Vec<(String, Tech)> = PDKS.iter().map(|n| (n.to_string(), tech(n))).collect();
    techs.push(("sky130A, odd".to_string(), varied("sky130A", odd)));
    techs.push((
        "sky130A, odd, 1 nm grid".to_string(),
        varied("sky130A", |pdk| {
            odd(pdk);
            pdk.grid_nm = 1;
        }),
    ));
    for (name, tech) in techs {
        let widest = ["via1", "via2"]
            .iter()
            .map(|cut| {
                devices::primitives::via_pad(&tech, "m2", cut, true)
                    .unwrap()
                    .width()
            })
            .max()
            .unwrap();
        let clearance = axis_clearance(&tech, least(), false).unwrap();
        assert_eq!(clearance % tech.grid(), 0, "{name}");
        let end = clearance - widest.div_euclid(2);
        let space = tech.drawn_space("m2", None, least()).unwrap();
        assert!(2 * end >= space, "{name}");
        assert!(2 * (end - tech.grid()) < space, "{name}");
    }
}

/// On gf180mcuD a matched group's top strap, m1, keeps its neighbours as
/// far as a first via1's pad at the figure, 0.50 um (mos.rs's
/// `matched_dimensions`, which devices_tests.rs holds), and a mirrored
/// row's halves keep that pad's drawn m2 space across the axis
/// (`Tech::drawn_space`).
#[test]
fn a_matched_top_strap_keeps_room_for_its_first_via_s_pad() {
    let gf180 = tech("gf180mcuD");
    let plain = axis_clearance(&gf180, least(), false).unwrap();
    let held = axis_clearance(&gf180, least(), true).unwrap();
    let space = gf180.drawn_space("m2", None, least()).unwrap();
    // Python's -(-space // 2), half the space rounded up.
    let half = -((-space).div_euclid(2));
    assert_eq!(held, gf180.snap_up(250 + half).unwrap());
    assert!(held > plain);
    let sky = tech("sky130A");
    assert_eq!(
        axis_clearance(&sky, least(), true).unwrap(),
        axis_clearance(&sky, least(), false).unwrap()
    );
}

// Rows turned over and moved, with all they hold.

/// An unlike symmetric row, and tap rows with a rail, of one row of
/// contacts and of three.
fn movable(tech: &Tech) -> Vec<(&'static str, mos::Row)> {
    let tap = |contact_rows: i64| {
        mos::tap_row(
            tech,
            least(),
            "ptap",
            "vss",
            -1000,
            1000,
            mos::TapOptions {
                rail_width: 0,
                contact_rows,
                array_across: false,
                height: 0,
            },
        )
        .unwrap()
    };
    vec![
        ("nmos", built(tech, &case(tech, "unlike"))),
        ("ptap", tap(1)),
        ("ptap of three rows", tap(3)),
    ]
}

/// Every field of a row but its coordinates: its kind, net, fingers,
/// dummies, rows of contacts, and its end.
type Others = (
    String,
    String,
    Vec<(String, i64)>,
    Vec<mos::Dummy>,
    i64,
    i64,
);

fn others(row: &mos::Row) -> Others {
    (
        row.kind.clone(),
        row.net.clone(),
        row.fingers.clone(),
        row.dummies.clone(),
        row.contact_rows,
        row.end,
    )
}

/// y to -y: its shapes, terminals, diffusion and rail, so that its sources
/// and drains are down and its gates up.
#[test]
fn turned_turns_a_row_over() {
    let flip = |q: &Rect| r(q.x0, -q.y1, q.x1, -q.y0);
    for name in PDKS {
        let tech = tech(name);
        for (kind, row) in movable(&tech) {
            let at = format!("{name}, {kind}");
            let over = turned(&row).unwrap();
            let shapes: Vec<Shape> = row
                .shapes
                .iter()
                .map(|s| Shape::new(&s.layer, flip(&s.rect), &s.net))
                .collect();
            assert_eq!(over.shapes, shapes, "{at}");
            let terminals: Vec<mos::Terminal> = row
                .terminals
                .iter()
                .map(|t| mos::Terminal {
                    strap: flip(&t.strap),
                    ..t.clone()
                })
                .collect();
            assert_eq!(over.terminals, terminals, "{at}");
            assert_eq!(
                (over.bottom, over.top, over.active),
                (-row.top, -row.bottom, flip(&row.active)),
                "{at}"
            );
            assert_eq!(over.rail, row.rail.as_ref().map(flip), "{at}");
            // Every other field as it was: a tap's rows of contacts, which
            // stacking reads (rows/stacking.rs's `tap_array_gap`), among
            // them.
            assert_eq!(others(&over), others(&row), "{at}");
            for t in &over.terminals {
                if t.side == "sd" {
                    assert_eq!(t.strap.y0, over.bottom, "{at}");
                } else {
                    assert_eq!(t.strap.y1, over.top, "{at}");
                }
            }
            assert_eq!(turned(&over).unwrap(), row, "{at}");
        }
    }
}

#[test]
fn shifted_moves_a_row() {
    for name in PDKS {
        let tech = tech(name);
        for (kind, row) in movable(&tech) {
            let at = format!("{name}, {kind}");
            let moved = shifted(&row, 30, -500);
            let shapes: Vec<Shape> = row
                .shapes
                .iter()
                .map(|s| Shape::new(&s.layer, s.rect.moved(30, -500), &s.net))
                .collect();
            assert_eq!(moved.shapes, shapes, "{at}");
            let terminals: Vec<mos::Terminal> = row
                .terminals
                .iter()
                .map(|t| mos::Terminal {
                    strap: t.strap.moved(30, -500),
                    ..t.clone()
                })
                .collect();
            assert_eq!(moved.terminals, terminals, "{at}");
            assert_eq!(
                (moved.bottom, moved.top, moved.active),
                (row.bottom - 500, row.top - 500, row.active.moved(30, -500)),
                "{at}"
            );
            assert_eq!(moved.rail, row.rail.map(|q| q.moved(30, -500)), "{at}");
            let mut expected = others(&row);
            expected.5 += 30;
            assert_eq!(others(&moved), expected, "{at}");
            // Along x only.
            let along = shifted(&row, 30, 0);
            assert_eq!((along.bottom, along.top), (row.bottom, row.top), "{at}");
        }
    }
}

/// A row that a cell records is drawn again as the rows draw it, turned
/// over where its sources and drains face down, and moved so that its
/// diffusion's lower left corner stands where the cell records it: the
/// pair's mirrored row and the tail's, each way up, and a row that isn't
/// mirrored, of two widths, whose widths' order is Python's set's.
#[test]
fn a_recorded_row_is_redrawn_turned_and_moved_where_it_stands() {
    for name in PDKS {
        let tech = tech(name);
        let pdk = tech.pdk().clone();
        let (rows, _) = planned(PAIR, &pair(&pdk, 2000));
        let mut plans: Vec<MosRow> = rows
            .into_iter()
            .filter_map(|row| match row {
                Row::Mos(row) => Some(row),
                Row::Tap(_) => None,
            })
            .collect();
        let mut wide = nfet(&tech, "A", ("a", "m", "g"), 1, 0);
        wide.width = 2000;
        plans.push(mos_row(
            vec![wide, nfet(&tech, "B", ("m", "b", "h"), 2, 0)],
            None,
            &["~"],
        ));
        let single = vec!["g".to_string()];
        for plan in plans {
            for up in [true, false] {
                let plan = MosRow { up, ..plan.clone() };
                let drawn = build_mos(&tech, least(), &plan, &single, &widths(&plan), &[]).unwrap();
                let drawn = if up { drawn } else { turned(&drawn).unwrap() };
                let expected = shifted(&drawn, 1005 - drawn.active.x0, -2010 - drawn.active.y0);
                let found = redrawn(&tech, least(), &plan, &single, (1005, -2010)).unwrap();
                assert_eq!((found.active.x0, found.active.y0), (1005, -2010), "{name}");
                assert_eq!(found, expected, "{name}, up {up}");
            }
        }
    }
}

/// Each edge of `row` along x (`across`) or y: its shapes', its
/// terminals' straps', its diffusion's, its rail's and its butted taps',
/// and its extent's along y.
fn edges(row: &mos::Row, across: bool) -> Vec<i64> {
    let mut rects: Vec<Rect> = row.shapes.iter().map(|s| s.rect).collect();
    rects.extend(row.terminals.iter().map(|t| t.strap));
    rects.push(row.active);
    rects.extend(row.rail);
    rects.extend(row.butts.iter().copied());
    let mut found: Vec<i64> = rects
        .iter()
        .flat_map(|r| if across { [r.x0, r.x1] } else { [r.y0, r.y1] })
        .collect();
    if across {
        found.push(row.end);
    } else {
        found.extend([row.bottom, row.top]);
    }
    found
}

/// A row that a cell records drawn again where any of its edges would pass
/// 64 bits is refused, as every other move past them is; one whose edges
/// reach them exactly is drawn there.
#[test]
fn a_row_redrawn_past_64_bits_is_refused() {
    for name in PDKS {
        let tech = tech(name);
        let plan = mos_row(vec![nfet(&tech, "A", ("a", "m", "g"), 2, 0)], None, &[]);
        for up in [true, false] {
            let plan = MosRow { up, ..plan.clone() };
            let origin = redrawn(&tech, least(), &plan, &[], (0, 0)).unwrap();
            let past = Err(Error::past_64_bits());
            let at = |corner| redrawn(&tech, least(), &plan, &[], corner);
            for across in [true, false] {
                let found = edges(&origin, across);
                let (lo, hi) = (*found.iter().min().unwrap(), *found.iter().max().unwrap());
                let corner = |v: i64| if across { (v, 0) } else { (0, v) };
                let top = at(corner(i64::MAX - hi)).unwrap();
                assert_eq!(edges(&top, across).iter().max(), Some(&i64::MAX), "{name}");
                assert_eq!(at(corner(i64::MAX - hi + 1)), past, "{name}, up {up}");
                let bottom = at(corner(i64::MIN - lo)).unwrap();
                assert_eq!(
                    edges(&bottom, across).iter().min(),
                    Some(&i64::MIN),
                    "{name}"
                );
                // The diffusion's corner at the bottom edge, where a shape
                // reaches below it, as each does along y.
                if lo < 0 {
                    assert_eq!(at(corner(i64::MIN - lo - 1)), past, "{name}, up {up}");
                    assert_eq!(at(corner(i64::MIN)), past, "{name}, up {up}");
                }
                assert!(across || lo < 0, "{name}");
                // The corner itself at the edge, its diffusion drawn
                // elsewhere first: the move to it past 64 bits.
                assert_eq!(at(corner(i64::MAX)), past, "{name}, up {up}");
            }
        }
    }
}

/// A row moved where any one of its edges would pass 64 bits is refused
/// ([`checked_shifted`]), each edge alone at it: a shape's, a terminal's
/// strap's, its diffusion's, its rail's, a butted tap's, its extent's and
/// its end; moved by nothing, it stands.
#[test]
fn a_row_shifted_past_64_bits_is_refused_by_each_edge() {
    let tech = tech("gf180mcuD");
    let plan = mos_row(vec![nfet(&tech, "A", ("a", "m", "g"), 2, 0)], None, &[]);
    let origin = redrawn(&tech, least(), &plan, &[], (0, 0)).unwrap();
    let edge = Rect::new(0, 0, i64::MAX, i64::MAX);
    type Put = fn(&mut mos::Row, Rect);
    let cases: [(&str, Put); 8] = [
        ("shape", |row, edge| row.shapes[0].rect = edge),
        ("strap", |row, edge| row.terminals[0].strap = edge),
        ("diffusion", |row, edge| row.active = edge),
        ("rail", |row, edge| row.rail = Some(edge)),
        ("butt", |row, edge| row.butts.push(edge)),
        ("top", |row, _| row.top = i64::MAX),
        ("bottom", |row, _| row.bottom = i64::MAX),
        ("end", |row, _| row.end = i64::MAX),
    ];
    for (what, put) in cases {
        let mut row = origin.clone();
        put(&mut row, edge);
        assert_eq!(checked_shifted(&row, 0, 0), Ok(row.clone()), "{what}");
        assert_eq!(
            checked_shifted(&row, 1, 1),
            Err(Error::past_64_bits()),
            "{what}"
        );
    }
}

#[test]
fn widths_of_orders_unique_widths_ascending() {
    let tech = tech("gf180mcuD");
    let sized = |device: &str, width: i64| {
        let mut g = nfet(&tech, device, ("s", "d", "g"), 1, 0);
        g.width = width;
        g
    };
    let row = mos_row(
        vec![
            sized("A", 1500),
            sized("B", 500),
            sized("C", 1500),
            sized("D", 1000),
        ],
        Some(vec![sized("E", 2000), sized("F", 500), sized("G", 2000)]),
        &[],
    );
    assert_eq!(
        Widths::of(&row),
        Widths {
            groups: vec![500, 1000, 1500],
            images: vec![500, 2000],
        }
    );
    // Low-level guard: when `build_mos` is called directly with two widths
    // both below the PDK's minimum diffusion width (220 nm on gf180mcuD),
    // regardless of group order, building checks sorted unique widths and
    // refuses the narrowest first.
    // (Placement checks every row's finger widths up front and lists all
    // offending devices; see `native_tests`.)
    let ab = mos_row(vec![sized("A", 200), sized("B", 100)], None, &[]);
    let ba = mos_row(vec![sized("B", 100), sized("A", 200)], None, &[]);
    let err_ab = build(&tech, &ab).unwrap_err();
    let err_ba = build(&tech, &ba).unwrap_err();
    assert_eq!(err_ab, err_ba);
    assert_eq!(
        err_ab,
        Error::Devices(devices::Error::Mos(
            "fingers 100 nm wide are narrower than minimum diffusion width on gf180mcuD (at least 220 nm)"
                .into()
        ))
    );
    // Boundary: 220 nm is accepted and flares cleanly to 360 nm pads.
    let flared = mos_row(vec![sized("A", 220)], None, &[]);
    let built = build(&tech, &flared).expect("220 nm flares cleanly on gf180mcuD");
    assert_eq!(built.active.y1, 360);
}

/// A mirrored row's untaken pads are mirror images, where the drawn space
/// forces each off its centre: MNA's gate long and MNB's short, x's pad
/// between them stands nearer y's than vss's, and at a drawn space that the
/// centred pad can't keep from y's it grows towards vss's; its image, x',
/// grows alike in the right half, which the row draws as the left and
/// mirrors.
#[test]
fn a_mirrored_rows_pads_grown_off_their_centres_are_mirror_images() {
    let narrow = |mut g: Group| {
        g.width = 360;
        g
    };
    let half = |x: &str, y: &str| {
        vec![
            narrow(nfet(&tech("gf180mcuD"), "MNA", ("vss", x, "a"), 1, 600)),
            narrow(nfet(&tech("gf180mcuD"), "MNB", (x, y, "b"), 1, 280)),
        ]
    };
    let row = mos_row(half("x", "y"), Some(half("xi", "yi")), &[]);
    let untaken = ["x".to_string(), "xi".to_string()];
    let pad_of = |built: &mos::Row, net: &str| -> Rect {
        let pads: Vec<Rect> = built
            .shapes
            .iter()
            .filter(|s| s.layer == "m1" && s.net == net)
            .map(|s| s.rect)
            .collect();
        assert_eq!(pads.len(), 1, "{net}: {pads:?}");
        pads[0]
    };
    let mut off_centre = 0;
    for percent in (10..=120).step_by(5) {
        let t = varied("gf180mcuD", |pdk| {
            pdk.layout.get_or_insert_default().relaxed_space_percent = Some(percent)
        });
        let (Ok(plain), Ok(drawn)) = (
            build_mos(&t, least(), &row, &[], &widths(&row), &[]),
            build_mos(&t, least(), &row, &[], &widths(&row), &untaken),
        ) else {
            continue;
        };
        let (before, after, image) = (
            pad_of(&plain, "x"),
            pad_of(&drawn, "x"),
            pad_of(&drawn, "xi"),
        );
        assert_eq!(
            (image.x0, image.y0, image.x1, image.y1),
            (-after.x1, after.y0, -after.x0, after.y1),
            "at {percent} %: x {after:?}, xi {image:?}"
        );
        if after != before && before.x0 + before.x1 != after.x0 + after.x1 {
            off_centre += 1;
        }
    }
    assert!(off_centre > 0, "no drawn space forced a pad off its centre");
}

/// The x span of the diffusion of `net` in `row`, of one region.
fn region_of(row: &mos::Row, net: &str) -> Rect {
    let found: Vec<&Shape> = row
        .shapes
        .iter()
        .filter(|s| s.layer == "diff" && s.net == net)
        .collect();
    let [one] = found[..] else {
        panic!("one region of {net}: {found:?}");
    };
    one.rect
}

/// Whether a contact stands on `region`.
fn contacted(row: &mos::Row, region: &Rect) -> bool {
    row.shapes
        .iter()
        .any(|s| s.layer == "contact" && region.contains(&s.rect))
}

/// The one region of `net` in `row` that no contact stands on.
fn bare_region(row: &mos::Row, net: &str) -> Rect {
    let found: Vec<Rect> = row
        .shapes
        .iter()
        .filter(|s| s.layer == "diff" && s.net == net && !contacted(row, &s.rect))
        .map(|s| s.rect)
        .collect();
    let [one] = found[..] else {
        panic!("one region of {net} without a contact: {found:?}");
    };
    one
}

/// The pairs of `row`'s poly of different nets nearer than poly's space.
fn poly_closer(tech: &Tech, row: &mos::Row) -> Vec<(Shape, Shape)> {
    let poly: Vec<Shape> = row
        .shapes
        .iter()
        .filter(|s| s.layer == "poly")
        .cloned()
        .collect();
    closer(&poly, tech.space("poly", None).unwrap())
}

/// The middle of the gate terminal's strap on `net`.
fn terminal(row: &mos::Row, net: &str) -> i64 {
    let strap = row
        .terminals
        .iter()
        .find(|t| t.side == "gate" && t.net == net)
        .unwrap_or_else(|| panic!("a terminal on {net}"))
        .strap;
    (strap.x0 + strap.x1).div_euclid(2)
}

/// The halves of `heads`, whose heads run unlike, one on the left across
/// two groups and two on the right, its region n and n2's image drawn
/// without a contact: one problem over both halves. Within the left
/// half's head, n has no heads to keep apart; between the right half's
/// two, n2 does, h's head moving away from it; and n takes n2's length,
/// the figure, so that the diffusion stays alike.
#[test]
fn a_mirrored_rows_unlike_halves_place_their_heads_as_one_problem() {
    for name in PDKS {
        let tech = tech(name);
        let mut row = case(&tech, "heads");
        let today = built(&tech, &row);
        row.uncontacted = vec![0];
        let drawn = built(&tech, &row);
        let (n, n2) = (bare_region(&drawn, "n"), bare_region(&drawn, "n2"));
        let figure = tech.pdk().source_drain.uncontacted_nm;
        assert_eq!((n.width(), n2.width()), (figure, figure), "{name}");
        assert_eq!((n.x0, n.x1), (-n2.x1, -n2.x0), "{name}: mirror images");
        assert!(
            today
                .shapes
                .iter()
                .all(|s| s.layer != "diff" || s.net.is_empty() || contacted(&today, &s.rect)),
            "{name}"
        );
        // h's head, of the right half, mirrored: off its centre away from
        // n2, to the right; g's heads stay centred on their gates.
        let gate = |row: &mos::Row, net: &str| {
            let gates: Vec<Rect> = row
                .shapes
                .iter()
                .filter(|s| s.layer == "poly" && s.net == net && s.rect.y1 > 0)
                .map(|s| s.rect)
                .collect();
            let x0 = gates.iter().map(|r| r.x0).min().unwrap();
            let x1 = gates.iter().map(|r| r.x1).max().unwrap();
            (x0 + x1).div_euclid(2)
        };
        assert!(terminal(&drawn, "h") > gate(&drawn, "h"), "{name}");
        assert!(closer(&drawn.shapes, 0).is_empty(), "{name}");
        assert!(poly_closer(&tech, &drawn).is_empty(), "{name}");
    }
}

/// Both halves end on t, gated by g, one group each on their last head:
/// one head across the axis, which doesn't move, drawn whole and
/// symmetric; the outer heads move away from x and its image.
#[test]
fn a_head_across_the_axis_doesnt_move() {
    for name in PDKS {
        let tech = tech(name);
        let half = |o: &str, x: &str, a: &str, prefix: &str| {
            vec![
                nfet(&tech, &format!("{prefix}0"), (o, x, a), 1, 0),
                nfet(&tech, &format!("{prefix}1"), (x, "t", "g"), 1, 0),
            ]
        };
        let mut row = mos_row(
            half("o1", "x", "a", "L"),
            Some(half("o2", "x2", "a2", "R")),
            &[],
        );
        row.uncontacted = vec![0];
        let drawn = built(&tech, &row);
        let heads = across(&drawn.shapes, "poly");
        let [head] = heads[..] else {
            panic!("{name}: one head across the axis, {heads:?}");
        };
        assert_eq!(
            (head.net.as_str(), head.rect.x0),
            ("g", -head.rect.x1),
            "{name}"
        );
        let figure = tech.pdk().source_drain.uncontacted_nm;
        assert_eq!(region_of(&drawn, "x").width(), figure, "{name}");
        assert_eq!(region_of(&drawn, "x2").width(), figure, "{name}");
        assert!(
            terminal(&drawn, "a") < 0 && terminal(&drawn, "a2") > 0,
            "{name}"
        );
        assert!(closer(&drawn.shapes, 0).is_empty(), "{name}");
        assert!(poly_closer(&tech, &drawn).is_empty(), "{name}");
    }
}

/// Both halves end on t, their last gates on i1 and i2: the contacted
/// region at the axis keeps its length, and the two last heads, as placed,
/// the right one reflected, keep poly's space across it; x and its image
/// take one length.
#[test]
fn the_halves_last_heads_keep_their_space_across_the_axis() {
    for name in PDKS {
        let tech = tech(name);
        let half = |o: &str, x: &str, i: &str, prefix: &str| {
            vec![
                nfet(&tech, &format!("{prefix}0"), (o, x, "c"), 1, 0),
                nfet(&tech, &format!("{prefix}1"), (x, "t", i), 1, 0),
            ]
        };
        let mut row = mos_row(
            half("o1", "x", "i1", "L"),
            Some(half("o2", "x2", "i2", "R")),
            &[],
        );
        let today = built(&tech, &row);
        row.uncontacted = vec![0];
        let drawn = built(&tech, &row);
        assert_eq!(
            region_of(&drawn, "t").width(),
            region_of(&today, "t").width(),
            "{name}"
        );
        assert!(contacted(&drawn, &region_of(&drawn, "t")), "{name}");
        let (x, x2) = (region_of(&drawn, "x"), region_of(&drawn, "x2"));
        assert_eq!((x.x0, x.x1), (-x2.x1, -x2.x0), "{name}: mirror images");
        assert!(poly_closer(&tech, &drawn).is_empty(), "{name}");
        assert!(closer(&drawn.shapes, 0).is_empty(), "{name}");
    }
}

/// A row recorded with regions drawn without a contact is drawn again as
/// the rows drew it, its heads placed by the same rule; a plan of none
/// draws every region contacted, as it was drawn.
#[test]
fn a_recorded_row_without_contacts_is_redrawn_as_drawn() {
    for name in PDKS {
        let tech = tech(name);
        let mut plans = vec![
            mos_row(
                vec![
                    nfet(&tech, "A", ("vss", "x", "a"), 1, 0),
                    nfet(&tech, "B", ("x", "z", "b"), 1, 0),
                    nfet(&tech, "C", ("z", "y", "c"), 1, 0),
                ],
                None,
                &[],
            ),
            case(&tech, "heads"),
        ];
        plans[0].uncontacted = vec![0, 1];
        plans[1].uncontacted = vec![0];
        for plan in plans {
            for up in [true, false] {
                let plan = MosRow { up, ..plan.clone() };
                let drawn = build_mos(&tech, least(), &plan, &[], &widths(&plan), &[]).unwrap();
                let drawn = if up { drawn } else { turned(&drawn).unwrap() };
                let expected = shifted(&drawn, 1005 - drawn.active.x0, -2010 - drawn.active.y0);
                let found = redrawn(&tech, least(), &plan, &[], (1005, -2010)).unwrap();
                assert_eq!(found, expected, "{name}, up {up}");
                let contacted = MosRow {
                    uncontacted: Vec::new(),
                    ..plan.clone()
                };
                let again = redrawn(&tech, least(), &contacted, &[], (1005, -2010)).unwrap();
                assert_ne!(again.shapes, found.shapes, "{name}, up {up}");
            }
        }
    }
}

/// Helper creating an NMOS group on `tech` with explicit width, fingers, and
/// `matched` flag.
fn nfet_sized(
    tech: &Tech,
    device: &str,
    (s, d, g): (&str, &str, &str),
    width: i64,
    fingers: i64,
    matched: bool,
) -> Group {
    let mut grp = nfet(tech, device, (s, d, g), fingers, 0);
    grp.width = width;
    grp.matched = matched;
    grp
}

/// Flared narrow rows build cleanly across `axis="gap"` (including asymmetric
/// half heights taking `left.active.y1.max(right.active.y1)`) and `sd="down"`
/// (`up = false`, turned and redrawn).
#[test]
fn flared_rows_with_axis_gap_and_sd_down_draw_and_turn_cleanly() {
    let gf = tech("gf180mcuD");

    // 1. Symmetric `axis="gap"` (halves end on different nets d1/d2 at 220 nm).
    let gap_sym = mos_row(
        vec![nfet_sized(&gf, "L0", ("s1", "d1", "g1"), 220, 2, false)],
        Some(vec![nfet_sized(
            &gf,
            "R0",
            ("s2", "d2", "g2"),
            220,
            2,
            false,
        )]),
        &[],
    );
    let drawn_gap = built(&gf, &gap_sym);
    assert_eq!((drawn_gap.active.y0, drawn_gap.active.y1), (0, 360));
    assert_eq!(drawn_gap.active.x0, -drawn_gap.active.x1);
    assert!(closer(&drawn_gap.shapes, 0).is_empty());
    assert!(poly_closer(&gf, &drawn_gap).is_empty());

    // 2. Asymmetric heights across `axis="gap"`: left 220 nm (flared 360 nm) vs
    // right 500 nm (straight 500 nm) -> `row.active.y1 == 500`.
    let gap_asym = mos_row(
        vec![nfet_sized(&gf, "L0", ("s1", "d1", "g1"), 220, 1, false)],
        Some(vec![nfet_sized(
            &gf,
            "R0",
            ("s2", "d2", "g2"),
            500,
            1,
            false,
        )]),
        &[],
    );
    let drawn_asym = built(&gf, &gap_asym);
    assert_eq!((drawn_asym.active.y0, drawn_asym.active.y1), (0, 500));
    assert!(closer(&drawn_asym.shapes, 0).is_empty());

    // 3. Flipped `sd="down"` (`up = false`) single and mirrored `axis="shared"`
    // flared rows redraw identically to `shifted(&turned(&drawn))`.
    let shared_220 = mos_row(
        vec![nfet_sized(&gf, "L0", ("s1", "tail", "g"), 220, 1, false)],
        Some(vec![nfet_sized(
            &gf,
            "R0",
            ("s2", "tail", "g"),
            220,
            1,
            false,
        )]),
        &[],
    );
    for base in [gap_sym, shared_220] {
        let down = MosRow { up: false, ..base };
        let drawn = build(&gf, &down).unwrap();
        let turned_row = turned(&drawn).unwrap();
        assert_eq!((turned_row.active.y0, turned_row.active.y1), (-360, 0));
        let expected = shifted(
            &turned_row,
            500 - turned_row.active.x0,
            -1000 - turned_row.active.y0,
        );
        let found = redrawn(&gf, least(), &down, &[], (500, -1000)).unwrap();
        assert_eq!(found, expected);
        assert!(closer(&turned_row.shapes, 0).is_empty());
        assert!(poly_closer(&gf, &turned_row).is_empty());
    }
}

/// Equal-height mixed-run 3-group `385 nm` `axis="shared"` `butted=true` row
/// with joined gate head: left has an unmarked asymmetric net boundary leaving
/// an isolated ordinary `385 nm` middle group (`L1`) and an ordinary `L2`,
/// while right shares all three groups into one butted run; both halves have
/// bulk-facing outer ends. `axis_butted` propagates across the axis-touching
/// run so the central `"tail"` diffusion/contact and joined `"g2"` gate head
/// deduplicate cleanly.
#[test]
fn equal_height_mixed_run_385nm_axis_shared_butted_row_joins_gate_head() {
    let gf = tech("gf180mcuD");
    let mut row = mos_row(
        vec![
            nfet_sized(&gf, "L0", ("vss", "la", "gl0"), 385, 1, false),
            nfet_sized(&gf, "L1", ("lb", "lc", "gl1"), 385, 1, false),
            nfet_sized(&gf, "L2", ("ld", "tail", "g2"), 385, 1, false),
        ],
        Some(vec![
            nfet_sized(&gf, "R0", ("vss", "r1", "gr0"), 385, 1, false),
            nfet_sized(&gf, "R1", ("r1", "r2", "gr1"), 385, 1, false),
            nfet_sized(&gf, "R2", ("r2", "tail", "g2"), 385, 1, false),
        ]),
        &["", ""],
    );
    row.butted = true;
    assert!(newly_admitted(&gf, &row).unwrap());

    let drawn = built(&gf, &row);
    // Single deduplicated central "tail" contact centered at x = 0, y = 100..320.
    let tail_cuts: Vec<Rect> = drawn
        .shapes
        .iter()
        .filter(|s| s.layer == "contact" && s.net == "tail")
        .map(|s| s.rect)
        .collect();
    assert_eq!(
        tail_cuts.len(),
        1,
        "expected 1 central tail cut: {tail_cuts:?}"
    );
    assert_eq!(tail_cuts[0].x0, -tail_cuts[0].x1);
    assert_eq!((tail_cuts[0].y0, tail_cuts[0].y1), (100, 320));
    // Central "tail" diffusion has [base (385), pad (420)], symmetric about x = 0.
    let tail_diffs: Vec<Rect> = drawn
        .shapes
        .iter()
        .filter(|s| s.layer == "diff" && s.net == "tail")
        .map(|s| s.rect)
        .collect();
    assert_eq!(tail_diffs.len(), 2, "central base + pad: {tail_diffs:?}");
    assert!(tail_diffs.iter().all(|r| r.x0 == -r.x1));
    assert!(tail_diffs.iter().any(|r| r.height() == 385));
    assert!(tail_diffs.iter().any(|r| r.height() == 420));
    // Isolated ordinary middle group L1 ("lb"/"lc") stays straight at 385 nm.
    for net in ["lb", "lc"] {
        let r = region_of(&drawn, net);
        assert_eq!(r.height(), 385, "{net} must stay straight at 385 nm");
    }
    // Single deduplicated joined "g2" gate head across x = 0.
    let joined_heads = across(&drawn.shapes, "poly");
    let [head] = joined_heads.as_slice() else {
        panic!("expected 1 joined poly head across axis, got {joined_heads:?}");
    };
    assert_eq!(head.net, "g2");
    assert_eq!(head.rect.x0, -head.rect.x1);
    assert!(closer(&drawn.shapes, 0).is_empty());
    assert!(poly_closer(&gf, &drawn).is_empty());
}

/// Unequal-height `head_contact_top` unification and joined-head mismatch
/// fallback:
/// - `left = [385 (matched), 385, 385]` vs `right = [385 (unmatched), 385, 385]`
///   with `butted = true`, bulk-facing outer ends, and joined unmatched `385 nm`
///   axis head: `newly_admitted == true`, `left_head_contact_top < right_head_contact_top`
///   before unification, and the built row has a single deduplicated joined head
///   whose cuts sit at `left_head_contact_top`.
/// - When a multi-group axis head run disagrees on `head.matched` or horizontal
///   span between halves, `build_halves` falls back to `join = false` and draws
///   two clean separate heads.
#[test]
fn unequal_height_head_contact_top_unification_and_mismatch_fallback() {
    let gf = tech("gf180mcuD");

    // 1. Unequal-height `head_contact_top` unification (`butted = true` with
    // bulk-facing outer ends on both halves so `newly_admitted == true`).
    let mut row = mos_row(
        vec![
            nfet_sized(&gf, "L0", ("vss", "l1", "gl0"), 385, 1, true),
            nfet_sized(&gf, "L1", ("l1", "l2", "gl1"), 385, 1, false),
            nfet_sized(&gf, "L2", ("l2", "tail", "g_axis"), 385, 1, false),
        ],
        Some(vec![
            nfet_sized(&gf, "R0", ("vss", "r1", "gr0"), 385, 1, false),
            nfet_sized(&gf, "R1", ("r1", "r2", "gr1"), 385, 1, false),
            nfet_sized(&gf, "R2", ("r2", "tail", "g_axis"), 385, 1, false),
        ]),
        &["", ""],
    );
    row.butted = true;
    assert!(newly_admitted(&gf, &row).unwrap());

    let probe_opts = |widths: Vec<i64>| mos::RowOptions {
        axis: Some("shared".into()),
        join: true,
        butted: true,
        axis_butted: true,
        marks: row.marks.clone(),
        widths,
        ..mos::RowOptions::default()
    };
    let left_top =
        mos::row_head_contact_top(&gf, least(), &row.groups, &probe_opts(vec![385])).unwrap();
    let right_top =
        mos::row_head_contact_top(&gf, least(), &row.images, &probe_opts(vec![385])).unwrap();
    assert!(
        left_top < right_top,
        "expected matched left_top ({left_top}) < unmatched right_top ({right_top})"
    );

    let drawn = built(&gf, &row);
    let joined_heads = across(&drawn.shapes, "poly");
    let [head] = joined_heads.as_slice() else {
        panic!("expected single deduplicated joined head, got {joined_heads:?}");
    };
    assert_eq!(head.net, "g_axis");
    assert_eq!(head.rect.x0, -head.rect.x1);
    let axis_gate_cuts: Vec<Rect> = drawn
        .shapes
        .iter()
        .filter(|s| s.layer == "contact" && s.net == "g_axis")
        .map(|s| s.rect)
        .collect();
    assert_eq!(
        axis_gate_cuts.len(),
        2,
        "one deduplicated 2-cut joined head: {axis_gate_cuts:?}"
    );
    assert!(
        axis_gate_cuts.iter().all(|c| c.y1 == left_top),
        "joined head cuts must sit at unified min(left_top={left_top}, right_top={right_top}): {axis_gate_cuts:?}"
    );
    assert!(closer(&drawn.shapes, 0).is_empty());
    assert!(poly_closer(&gf, &drawn).is_empty());

    // 2. Mismatch fallback: multi-group axis head run where L1 is matched and
    // R1 is unmatched -> `joined_head_spec` disagrees on `head.matched`, so
    // `join` falls back to `false` and draws two separate heads cleanly.
    let mut mismatched = mos_row(
        vec![
            nfet_sized(&gf, "L0", ("vss", "l1", "gl0"), 385, 1, false),
            nfet_sized(&gf, "L1", ("l1", "l2", "g_axis"), 385, 1, true),
            nfet_sized(&gf, "L2", ("l2", "tail", "g_axis"), 385, 1, false),
        ],
        Some(vec![
            nfet_sized(&gf, "R0", ("vss", "r1", "gr0"), 385, 1, false),
            nfet_sized(&gf, "R1", ("r1", "r2", "g_axis"), 385, 1, false),
            nfet_sized(&gf, "R2", ("r2", "tail", "g_axis"), 385, 1, false),
        ]),
        &["", ""],
    );
    mismatched.butted = true;
    assert!(newly_admitted(&gf, &mismatched).unwrap());
    let split = built(&gf, &mismatched);
    assert!(
        across(&split.shapes, "poly").is_empty(),
        "mismatched joined head must split (`join = false`)"
    );
    assert!(closer(&split.shapes, 0).is_empty());
    assert!(poly_closer(&gf, &split).is_empty());

    // 3. Mismatch fallback on horizontal `span_to_axis`: both halves have
    // unmatched 2-group `g_axis` runs ending on 385 nm `tail`, but left has a
    // 500 nm partner (Case A `500 ~ 385`, 630 nm) while right has a 385 nm
    // partner (flared `385 ~ 385`, 640 nm). `joined_head_spec` catches the
    // span mismatch and falls back to `join = false`.
    let mut span_mismatched = mos_row(
        vec![
            nfet_sized(&gf, "L0", ("vss", "la", "gl0"), 385, 1, false),
            nfet_sized(&gf, "L1", ("la", "lb", "g_axis"), 500, 1, false),
            nfet_sized(&gf, "L2", ("lb", "tail", "g_axis"), 385, 1, false),
        ],
        Some(vec![
            nfet_sized(&gf, "R0", ("vss", "ra", "gr0"), 385, 1, false),
            nfet_sized(&gf, "R1", ("ra", "rb", "g_axis"), 385, 1, false),
            nfet_sized(&gf, "R2", ("rb", "tail", "g_axis"), 385, 1, false),
        ]),
        &["~", "~"],
    );
    span_mismatched.butted = true;
    assert!(newly_admitted(&gf, &span_mismatched).unwrap());
    let split_span = built(&gf, &span_mismatched);
    assert!(
        across(&split_span.shapes, "poly").is_empty(),
        "span-mismatched joined head must split (`join = false`)"
    );
    // Left half has top 720 nm (500 + 220) while right half has top 605 nm
    // (385 + 220): S/D terminals normalize to unified `row.top` so the shared
    // central `tail` terminal deduplicates to exactly one terminal reaching
    // `split_span.top`.
    assert_eq!(split_span.top, 720);
    let tail_terms: Vec<&mos::Terminal> = split_span
        .terminals
        .iter()
        .filter(|t| t.side == "sd" && t.net == "tail")
        .collect();
    assert_eq!(
        tail_terms.len(),
        1,
        "expected exactly one deduplicated central tail terminal: {tail_terms:?}"
    );
    assert_eq!(tail_terms[0].strap.x0, -tail_terms[0].strap.x1);
    assert_eq!(tail_terms[0].strap.y1, split_span.top);
    assert!(
        split_span
            .terminals
            .iter()
            .filter(|t| t.side == "sd")
            .all(|t| t.strap.y1 == split_span.top),
        "every S/D terminal on a newly admitted row reaches row.top"
    );
    assert!(closer(&split_span.shapes, 0).is_empty());
    assert!(poly_closer(&gf, &split_span).is_empty());
}

/// Mixed-run newly admitted rows with a straight `830 nm` shared axis:
/// both `385 385 ~ 830 nm` (flared off-axis) and Case A-only
/// `500 500 ~ 385 ~ 830 nm` (zero flared pads emitted anywhere in the row)
/// with bulk-facing outer ends and an unmarked first boundary sharing on only
/// one half deduplicate the central `830 nm` shared-axis cut cleanly to a
/// single centered cut at `y = 305..525 nm`.
#[test]
fn mixed_run_newly_admitted_straight_shared_axis_deduplicates_830nm_cut() {
    let gf = tech("gf180mcuD");

    // Case 1: `385 385 ~ 830 nm`.
    let mut flared_off_axis = mos_row(
        vec![
            nfet_sized(&gf, "L0", ("vss", "s1", "gl0"), 385, 1, false),
            nfet_sized(&gf, "L1", ("s1", "s2", "gl1"), 385, 1, false),
            nfet_sized(&gf, "L2", ("s2", "tail", "g2"), 830, 1, false),
        ],
        Some(vec![
            nfet_sized(&gf, "R0", ("vss", "ra", "gr0"), 385, 1, false),
            nfet_sized(&gf, "R1", ("rb", "rc", "gr1"), 385, 1, false),
            nfet_sized(&gf, "R2", ("rc", "tail", "g2"), 830, 1, false),
        ]),
        &["", "~"],
    );
    flared_off_axis.butted = true;

    // Case 2: Case A-only `500 500 ~ 385 ~ 830 nm` (zero flared pads emitted).
    let mut case_a_only = mos_row(
        vec![
            nfet_sized(&gf, "L0", ("vss", "a", "gl0"), 500, 1, false),
            nfet_sized(&gf, "L1", ("a", "b", "gl1"), 500, 1, false),
            nfet_sized(&gf, "L2", ("b", "c", "gl2"), 385, 1, false),
            nfet_sized(&gf, "L3", ("c", "tail", "g3"), 830, 1, false),
        ],
        Some(vec![
            nfet_sized(&gf, "R0", ("vss", "ra", "gr0"), 500, 1, false),
            nfet_sized(&gf, "R1", ("rb", "rc", "gr1"), 500, 1, false),
            nfet_sized(&gf, "R2", ("rc", "rd", "gr2"), 385, 1, false),
            nfet_sized(&gf, "R3", ("rd", "tail", "g3"), 830, 1, false),
        ]),
        &["", "~", "~"],
    );
    case_a_only.butted = true;

    for (label, row, expect_zero_flared) in [
        ("385 385 ~ 830", &flared_off_axis, false),
        ("500 500 ~ 385 ~ 830", &case_a_only, true),
    ] {
        assert!(newly_admitted(&gf, row).unwrap(), "{label}");
        let drawn = built(&gf, row);
        let tail_cuts: Vec<Rect> = drawn
            .shapes
            .iter()
            .filter(|s| s.layer == "contact" && s.net == "tail")
            .map(|s| s.rect)
            .collect();
        assert_eq!(
            tail_cuts.len(),
            1,
            "{label}: expected 1 deduplicated central cut, got {tail_cuts:?}"
        );
        assert_eq!(tail_cuts[0].x0, -tail_cuts[0].x1, "{label}");
        assert_eq!((tail_cuts[0].y0, tail_cuts[0].y1), (305, 525), "{label}");
        if expect_zero_flared {
            assert!(
                drawn
                    .shapes
                    .iter()
                    .filter(|s| s.layer == "diff")
                    .all(|s| matches!(s.rect.height(), 385 | 500 | 830)),
                "{label}: expected zero flared pads"
            );
            // Prove `axis_butted` propagated across the entire axis-touching
            // run on the ordinary right half (not just the central `tail`
            // region): its off-axis `rd` column (385 ~ 830 nm) must also use
            // the single centered butted cut at y = 305..525 nm instead of the
            // ordinary 2-cut column at 70..290 and 540..760 nm.
            let rd_cuts: Vec<(i64, i64)> = drawn
                .shapes
                .iter()
                .filter(|s| s.layer == "contact" && s.net == "rd")
                .map(|s| (s.rect.y0, s.rect.y1))
                .collect();
            assert_eq!(
                rd_cuts,
                vec![(305, 525)],
                "{label}: off-axis rd column must receive propagated axis_butted enclosure"
            );
        }
        assert!(closer(&drawn.shapes, 0).is_empty(), "{label}");
        assert!(poly_closer(&gf, &drawn).is_empty(), "{label}");
    }
}

/// Asymmetric `axis_matched` (`last.matched != image_last.matched`) on a newly
/// admitted mirrored row: both halves agree on `axis_matched = true` so the
/// shared central S/D contact, matched `120 nm`-enclosed M1 pad, and terminal
/// deduplicate cleanly.
#[test]
fn asymmetric_axis_matched_deduplicates_central_sd_stack_with_matched_enclosure() {
    let gf = tech("gf180mcuD");
    for (label, width, butted, expected_cut_y) in [
        ("220 ordinary", 220, false, (70, 290)),
        ("385 butted", 385, true, (100, 320)),
    ] {
        let (s_l, s_r) = if butted { ("vss", "vss") } else { ("s1", "s2") };
        let mut row = mos_row(
            vec![nfet_sized(&gf, "L0", (s_l, "tail", "gl"), width, 1, true)],
            Some(vec![nfet_sized(
                &gf,
                "R0",
                (s_r, "tail", "gr"),
                width,
                1,
                false,
            )]),
            &[],
        );
        row.butted = butted;
        assert!(newly_admitted(&gf, &row).unwrap(), "{label}");
        let drawn = built(&gf, &row);

        let tail_cuts: Vec<Rect> = drawn
            .shapes
            .iter()
            .filter(|s| s.layer == "contact" && s.net == "tail")
            .map(|s| s.rect)
            .collect();
        assert_eq!(tail_cuts.len(), 1, "{label}: {tail_cuts:?}");
        let cut = tail_cuts[0];
        assert_eq!(cut.x0, -cut.x1, "{label}");
        assert_eq!((cut.y0, cut.y1), expected_cut_y, "{label}");

        let tail_m1: Vec<Rect> = drawn
            .shapes
            .iter()
            .filter(|s| s.layer == "m1" && s.net == "tail")
            .map(|s| s.rect)
            .collect();
        assert_eq!(
            tail_m1.len(),
            1,
            "{label}: expected 1 deduplicated matched m1 pad, got {tail_m1:?}"
        );
        let pad = tail_m1[0];
        assert_eq!(
            (
                cut.x0 - pad.x0,
                pad.x1 - cut.x1,
                cut.y0 - pad.y0,
                pad.y1 - cut.y1
            ),
            (120, 120, 120, 120),
            "{label}: central tail M1 pad must have 120 nm matched enclosure"
        );

        let tail_terms: Vec<&mos::Terminal> = drawn
            .terminals
            .iter()
            .filter(|t| t.side == "sd" && t.net == "tail")
            .collect();
        assert_eq!(tail_terms.len(), 1, "{label}: {tail_terms:?}");
        assert!(tail_terms[0].matched, "{label}");
        assert_eq!(tail_terms[0].strap.y1, drawn.top, "{label}");
        assert!(closer(&drawn.shapes, 0).is_empty(), "{label}");
        assert!(poly_closer(&gf, &drawn).is_empty(), "{label}");
    }
}

/// Straight mirrored `830 830 ~ 500 nm` mixed-run regression: bulk-facing
/// outer ends with an unmarked first boundary sharing diffusion on only one
/// half keeps `newly_admitted == false` and preserves the ordinary half's
/// middle `830 nm` group's 2-contact column unchanged.
#[test]
fn straight_mirrored_830_830_500_mixed_run_preserves_ordinary_half_two_contact_column() {
    let gf = tech("gf180mcuD");
    let mut row = mos_row(
        vec![
            nfet_sized(&gf, "L0", ("vss", "a", "gl0"), 830, 1, false),
            nfet_sized(&gf, "L1", ("a", "b", "gl1"), 830, 1, false),
            nfet_sized(&gf, "L2", ("b", "tail", "g2"), 500, 1, false),
        ],
        Some(vec![
            nfet_sized(&gf, "R0", ("vss", "ra", "gr0"), 830, 1, false),
            nfet_sized(&gf, "R1", ("rb", "rc", "gr1"), 830, 1, false),
            nfet_sized(&gf, "R2", ("rc", "tail", "g2"), 500, 1, false),
        ]),
        &["", "~"],
    );
    row.butted = true;
    assert!(!newly_admitted(&gf, &row).unwrap());

    let drawn = built(&gf, &row);
    // The ordinary right half's middle 830 nm group R1 keeps its 2-contact
    // column on `rb` (y = 70..290 and 540..760).
    let mut rb_cuts: Vec<(i64, i64)> = drawn
        .shapes
        .iter()
        .filter(|s| s.layer == "contact" && s.net == "rb")
        .map(|s| (s.rect.y0, s.rect.y1))
        .collect();
    rb_cuts.sort();
    assert_eq!(rb_cuts, vec![(70, 290), (540, 760)]);
}

/// Direct `sky130A` mirrored butted regressions where `limits.tap_contacts`
/// (`410 nm`) exceeds `limits.run` (`290 nm`):
/// - `500 ~ 350 nm`: `newly_admitted == false`, zero flaring.
/// - Single-group `350 nm` with bulk-facing outer ends: `newly_admitted == true`,
///   tap-butting outer ends and taps flare to `410 nm`, while internal and
///   shared-axis regions stay straight at `350 nm`.
#[test]
fn sky130a_mirrored_butted_regressions_where_tap_contacts_exceeds_run() {
    let sky = tech("sky130A");

    // 1. `500 ~ 350 nm` mirrored butted.
    let mut straight = mos_row(
        vec![
            nfet_sized(&sky, "L0", ("vss", "lx", "gl0"), 500, 1, false),
            nfet_sized(&sky, "L1", ("lx", "tail", "g1"), 350, 1, false),
        ],
        Some(vec![
            nfet_sized(&sky, "R0", ("vss", "rx", "gr0"), 500, 1, false),
            nfet_sized(&sky, "R1", ("rx", "tail", "g1"), 350, 1, false),
        ]),
        &["~"],
    );
    straight.butted = true;
    assert!(!newly_admitted(&sky, &straight).unwrap());
    let drawn_straight = built(&sky, &straight);
    assert_eq!(drawn_straight.butts.len(), 2);
    assert!(
        drawn_straight
            .butts
            .iter()
            .all(|b| b.y0 == 0 && b.y1 == 500)
    );
    assert!(
        drawn_straight
            .shapes
            .iter()
            .filter(|s| s.layer == "diff")
            .all(|s| s.rect.height() == 350 || s.rect.height() == 500)
    );

    // 2. Single-group `350 nm` mirrored butted (3 fingers each: outer `vss`
    // butts tap, internal `d`/`vss` and shared-axis `tail` stay straight 350).
    let mut single = mos_row(
        vec![nfet_sized(&sky, "L0", ("vss", "tail", "g"), 350, 3, false)],
        Some(vec![nfet_sized(
            &sky,
            "R0",
            ("vss", "tail", "g"),
            350,
            3,
            false,
        )]),
        &[],
    );
    single.butted = true;
    assert!(newly_admitted(&sky, &single).unwrap());
    let drawn_single = built(&sky, &single);
    assert_eq!(drawn_single.butts.len(), 2);
    assert!(drawn_single.butts.iter().all(|b| b.y0 == 0 && b.y1 == 410));
    assert!(
        drawn_single
            .shapes
            .iter()
            .filter(|s| s.layer == "diff" && s.net == "tail")
            .all(|s| s.rect.height() == 350),
        "internal and shared-axis tail regions must stay straight at 350 nm"
    );
    assert!(
        drawn_single
            .shapes
            .iter()
            .any(|s| s.layer == "diff" && s.net == "vss" && s.rect.height() == 410),
        "tap-butting outer vss ends must flare to 410 nm"
    );
    assert!(closer(&drawn_single.shapes, 0).is_empty());
    assert!(poly_closer(&sky, &drawn_single).is_empty());
}
