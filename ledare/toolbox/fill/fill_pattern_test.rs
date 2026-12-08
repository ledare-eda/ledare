// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests that a block's fill, as the fill's program (fill.rs) draws it with
//! each PDK's own generator, run as the layout's fill action runs it
//! (fill_testing.rs), keeps the pattern of the PDK's fill rules that the
//! rules index answers as held by the generator's construction: on fixtures
//! of Ledare's own, a block's fill alone, mirrored across its axis, mirrored
//! across its middle row too, mirrored in a box off its centre, beyond whose
//! band about the axis the fill runs the generator apart, and a parent's
//! around the blocks that it places (`pattern`).
//!
//! On gf180mcuD, GF180MCU's dummy fill rules (51_Dummy_COMP_136.csv,
//! 52_Dummy_Poly2_141.csv and 53_Dummy_Metal_145.csv), each square whole, of
//! its rule's size, and on one staggered lattice of its rule's space and
//! stagger, or the image of that lattice across the axis and the middle row
//! where the fill is mirrored, which no square leaves; squares that face each
//! other at least the rule's space apart, whichever lattice each is on; dummy
//! poly2 on dummy COMP's lattice grown by 0.3 µm a side; and each metal's
//! lattice offset from the one below, no square of a layer where the layer
//! below has one:
//!
//! - Dummy COMP uses whole 5 µm squares, a 3 µm gap and a 1.6 µm stagger
//!   on each axis (DCF.1c, DCF.2a, DCF.3 and DCF.10).
//! - Dummy poly2 extends each dummy COMP square by 0.3 µm on each edge,
//!   giving whole 5.6 µm squares with a 2.4 µm gap and a 1.6 µm stagger
//!   (DPF.1, DPF.2a, DPF.3 and DPF.10).
//! - Dummy metal uses 2 µm squares with at least a 1.2 µm gap. The
//!   patterns on successive metal layers differ by a 0.5 µm offset, and
//!   the same-layer offset is 0.5 µm (DM.1, DM.2a, DM.9 and DM.10).
//!
//! The lattice's row step is the rule's size and space across and its
//! stagger along, and its column step the same turned; of the dummy metal,
//! whose space DM.2a states as a least, the step is the squares': the least
//! offset along x between squares that face each other so, and the commonest
//! offset along y at it. A square of the generator's part, left of the axis
//! and below the middle row where they are mirrored, sets its origin.
//!
//! And on gf180mcuD, the spaces of GF180MCU's dummy fill rules from what a
//! block draws, on a fixture of their own that draws a shape of each layer
//! that they name (`spaces::probes`): each square at least the rule's space from each
//! such shape, measured as DRC measures a space, edge or corner to edge or
//! corner, and none inside one; from a well, from its boundary, on either
//! side of it. In a block's fill alone the fill reaches up to each shape, so
//! that each space has squares that would break it, were it not kept
//! (`spaces`):
//!
//! - DCF.4, 3.5 µm to the circuit's COMP; DCF.5, 1.5 µm to poly2;
//!   DCF.6a to DCF.6d, to the Nwell, DNWELL, LVPWELL and
//!   Dualgate boundaries, 1.3, 4, 1.3 and 1.3 µm, DCF.8a, to RES_MK, 3.5 µm,
//!   DCF.11a, to NDMY, 3.5 µm, and DCF.12, to IND_MK, 3 µm;
//! - DPF.4, to COMP, 3.2 µm, DPF.5, to poly2, 5 µm, DPF.6a to DPF.6d, to the
//!   wells' boundaries, 1, 2, 1 and 1 µm, DPF.8, to RES_MK, 19.7 µm,
//!   DPF.11, to NDMY, 29.7 µm, DPF.12 and DPF.13,
//!   to circuit metal1 and metal2, 2 µm, DPF.14 and DPF.15, 3 µm from IND_MK
//!   and none under it, DPF.16 and DPF.17, the same of MTPMARK, and DPF.18
//!   and DPF.19, none under PMNDMY and 8 µm from it;
//! - DM.3, 2 µm to a circuit shape on the same metal layer; DM.4 and DM.6,
//!   1 µm from the circuit metal of the layer above and none
//!   over it, DM.5 and DM.7, the same of the layer below, Metal1's poly2, as
//!   the PDK's own deck pairs them (dummy_metal.rb, DUMMY_SUB_PREV), and DM.8,
//!   6 µm from FuseTop, POLYFUSE, FuseWindow_D, PMNDMY, MTPMARK and OTP_MK.
//!
//! Each figure is the rule's (51_Dummy_COMP_136.csv, 52_Dummy_Poly2_141.csv
//! and 53_Dummy_Metal_145.csv), and each layer the design manual's
//! (06_Drawn_layer10.csv), not the generator's. NDMY and PMNDMY are drawn as
//! `Layout.finish` draws the areas that a block states.
//!
//! On sky130A, SkyWater publishes no rule of its fill's pattern, and its
//! rules index answers none as held by the fill's construction: each square
//! is of a size of one of its layer's passes of the Magic style that the
//! descriptor names, or narrower by less than the style's own filter keeps
//! (`STYLE_TOLERANCE`), those that face each other keep at least the least
//! space of those passes, and a mirrored fill is its own image. The passes'
//! figures are read from the PDK's tech file by this test's own reading
//! (`magic_passes`), not the fill's, which copies the style for Magic.
//! SkyWater states no space of its fill's from other layers, so the spaces
//! aren't tested there: `spaces`'s tests are ignored on sky130A, built
//! without the cfg `fill_spaces`.
//!
//! On both PDKs, a placed block's fill under the wires that its parent draws
//! over it (pruned.rs) keeps the generator's distance from each wire, on the
//! wire's metal and on the metals directly above and below (`pruned`).
//!
//! And of a layout of several frames that lists its strips (`Cell.strips`),
//! on both PDKs, squares that face each other keep the space across the
//! seams and between the runs of each strip's parts, each square is of its
//! rule's size or its pass's, and each mirrored part is its own image about
//! its strip's lines; on gf180mcuD each square is on the lattice of the
//! generator's own fill beyond the strips' mirrored parts, or the image of a
//! square on it about its part's lines (`pattern::strips`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::OnceLock;

use config_rust_proto::ledare::toolbox::fill::fill_config::Generator;
use fill_testing::{
    Box4, Drawn, Plan, Rect, Strips, cell, descriptor, fill_config, filled, filled_with_strips,
    gds_layer, holder, nm, nm_box, runfile, strip,
};
use gds::{ElementKind, Library, Reference};
use pdk_rust_proto::ledare::Pdk;

/// A box in µm, x0, y0, x1, y1.
type Um4 = (f64, f64, f64, f64);
/// A point or a step, in nm.
type Vector = (i64, i64);
/// A cell's fill squares, by the descriptor's fill layer that each fills.
type Squares = BTreeMap<String, Vec<Box4>>;

/// The block's box, in µm: room for each fill layer inside its ring on both
/// sides of the axis and of the middle row, gf180mcuD's dummy poly2 inside
/// its 29.7 µm, 160 µm wide and 120 tall there, 44 by 33 on sky130A.
fn whole_box(pdk: &Pdk) -> Um4 {
    let most = (pdk.verification.fill.layers.iter())
        .map(|f| f.edge_nm)
        .max()
        .expect("a fill layer");
    // The edge in whole µm, rounded up.
    let edge = -(-most).div_euclid(1000) as f64;
    (
        -20.0 - 2.0 * edge,
        0.0,
        20.0 + 2.0 * edge,
        30.0 + 3.0 * edge,
    )
}

/// Twice the middle row's height, in nm.
fn middle(pdk: &Pdk) -> i64 {
    let (_, y0, _, y1) = whole_box(pdk);
    nm(y0 + y1)
}

/// The pattern of a fill layer's squares by the PDK's rules, in nm: the
/// squares' side, the space between facing squares, at least or exactly,
/// and the stagger, each with the IDs that state them.
#[derive(Debug, Clone, Copy)]
struct Rule {
    size: i64,
    space: i64,
    stagger: i64,
    exact_space: bool,
    rules: &'static [&'static str],
}

const METAL: Rule = Rule {
    size: 2000,
    space: 1200,
    stagger: 500,
    exact_space: false,
    rules: &["DM.1", "DM.2a", "DM.10"],
};

/// GF180MCU's dummy fill rules, by the descriptor's fill layer.
const GF180MCU: [(&str, Rule); 7] = [
    (
        "diff",
        Rule {
            size: 5000,
            space: 3000,
            stagger: 1600,
            exact_space: true,
            rules: &["DCF.1c", "DCF.2a", "DCF.3", "DCF.10"],
        },
    ),
    (
        "poly",
        Rule {
            size: 5600,
            space: 2400,
            stagger: 1600,
            exact_space: true,
            rules: &["DPF.1", "DPF.2a", "DPF.3", "DPF.10"],
        },
    ),
    ("m1", METAL),
    ("m2", METAL),
    ("m3", METAL),
    ("m4", METAL),
    ("m5", METAL),
];

/// The rule of the fill layer `layer`.
fn rule(layer: &str) -> Rule {
    (GF180MCU.iter())
        .find(|(name, _)| *name == layer)
        .unwrap_or_else(|| panic!("no rule of {layer}"))
        .1
}

/// How much narrower than its pass's size a square of the Magic style may
/// be: the style drops a slot that a keep-out cuts with a shrink one grid
/// step short of half its size and a grow back (sky130A-GDS.tech's
/// wafflefill), which keeps a slot cut by up to two steps, 10 nm.
const STYLE_TOLERANCE: i64 = 10;
/// DPF.1: dummy poly2 is dummy COMP's square sized up by 0.3 µm a side.
const POLY_GROWN: i64 = 300;
/// DM.9: each metal's pattern offset from the one below.
const METALS: [&str; 5] = ["m1", "m2", "m3", "m4", "m5"];

/// `v` rounded to two decimals, to the nearest of the exact value, as
/// Python's `round(v, 2)` rounds it.
fn round2(v: f64) -> f64 {
    format!("{v:.2}").parse().expect("a number")
}

fn rect(on: (u16, u16), corners: Box4) -> Rect {
    Rect {
        layer: on.0,
        datatype: on.1,
        corners,
    }
}

/// The block: m1 at the corners of its box, `box_um`, a diffusion, a poly
/// line and an n-well left of the axis and below the middle row, an m1 wire
/// left of the axis and an m2 wire below the middle row right of it, which
/// the fill keeps out of, so that its squares stop short of them.
fn block(pdk: &Pdk, name: &str, box_um: Um4) -> Drawn {
    let add = |layer: &str, (a, b, c, d): Um4| {
        rect(
            gds_layer(pdk, layer),
            nm_box((round2(a), round2(b), round2(c), round2(d))),
        )
    };
    let (x0, y0, x1, y1) = box_um;
    let mut rects: Vec<Rect> = [
        (x0, y0),
        (x0, y1 - 1.0),
        (x1 - 1.0, y0),
        (x1 - 1.0, y1 - 1.0),
    ]
    .into_iter()
    .map(|(x, y)| add("m1", (x, y, x + 1.0, y + 1.0)))
    .collect();
    // Where each stands in a box 160 by 120 µm, scaled to the whole box.
    let whole = whole_box(pdk);
    let (sx, sy) = (whole.2 / 80.0, whole.3 / 120.0);
    for (layer, (a, b, c, d)) in [
        ("diff", (-47.0, 31.0, -40.0, 37.0)),
        ("poly", (-44.5, 29.0, -43.5, 39.0)),
        ("m1", (-30.0, 52.0, -20.0, 54.0)),
        ("m2", (12.0, 40.0, 33.0, 42.0)),
        ("nwell", (-38.0, 8.0, -14.0, 26.0)),
    ] {
        rects.push(add(layer, (a * sx, b * sy, c * sx, d * sy)));
    }
    Drawn {
        name: name.to_string(),
        rects,
        placed: Vec::new(),
        polygons: Vec::new(),
    }
}

/// `points`, a polygon's, as the rectangle that they are: four corners, two
/// xs and two ys, whichever repeats.
fn rectangle(points: impl IntoIterator<Item = Vector>) -> Box4 {
    let corners: BTreeSet<Vector> = points.into_iter().collect();
    let xs: BTreeSet<i64> = corners.iter().map(|p| p.0).collect();
    let ys: BTreeSet<i64> = corners.iter().map(|p| p.1).collect();
    assert!(
        corners.len() == 4 && xs.len() == 2 && ys.len() == 2,
        "a polygon that is no rectangle: {corners:?}"
    );
    let (x, y) = (Vec::from_iter(xs), Vec::from_iter(ys));
    (x[0], y[0], x[1], y[1])
}

/// An element's shape, a boundary's or a box's, as gdstk reads either as
/// a polygon: its layer and datatype (a box's box type), and its points;
/// none of another element.
fn drawn(kind: &ElementKind) -> Option<((u16, u16), &[gds::Point])> {
    match kind {
        ElementKind::Boundary(b) => Some(((b.layer, b.datatype), &b.points)),
        ElementKind::Box(b) => Some(((b.layer, b.box_type), &b.points)),
        _ => None,
    }
}

fn plans(planned: &[(&str, Plan)]) -> BTreeMap<String, Plan> {
    (planned.iter())
        .map(|(name, plan)| ((*name).to_string(), plan.clone()))
        .collect()
}

/// `drawn`, its top `top`, filled as `planned` says.
fn fill(drawn: &[Drawn], top: &str, planned: &[(&str, Plan)]) -> Library {
    filled(drawn, top, &plans(planned)).unwrap_or_else(|words| panic!("not filled: {words}"))
}

/// The fill squares of block `name`'s fill cell, by the descriptor's layer
/// that each fills, as their corners in nm.
fn squares(pdk: &Pdk, library: &Library, name: &str) -> Squares {
    let layers: HashMap<(u16, u16), &str> = (pdk.verification.fill.layers.iter())
        .map(|f| {
            (
                (f.gds.layer as u16, f.gds.datatype as u16),
                f.layer.as_str(),
            )
        })
        .collect();
    let mut found = Squares::new();
    for element in &holder(library, name).elements {
        let Some((on, points)) = drawn(&element.kind) else {
            continue;
        };
        let Some(&layer) = layers.get(&on) else {
            continue;
        };
        let points = (points.iter()).map(|p| (i64::from(p.x), i64::from(p.y)));
        found
            .entry(layer.to_string())
            .or_default()
            .push(rectangle(points));
    }
    found
}

/// `square` and, as the plan mirrors the fill, its images across the axis
/// and the middle row, `middle` twice its height.
fn images(square: Box4, plan: &Plan, middle: i64) -> Vec<Box4> {
    let (x0, y0, x1, y1) = square;
    let mut out = vec![square];
    if plan.mirrored {
        out.push((-x1, y0, -x0, y1));
    }
    if plan.across_middle {
        let below: Vec<Box4> = (out.iter())
            .map(|&(x, a, z, b)| (x, middle - b, z, middle - a))
            .collect();
        out.extend(below);
    }
    out
}

/// Whether `point` is on the lattice at `origin` of steps `row` and
/// `column`, in whole nm.
fn on(point: Vector, origin: Vector, row: Vector, column: Vector) -> bool {
    let (dx, dy) = (point.0 - origin.0, point.1 - origin.1);
    let det = row.0 * column.1 - row.1 * column.0;
    (dx * column.1 - dy * column.0) % det == 0 && (row.0 * dy - row.1 * dx) % det == 0
}

/// The side of the buckets that facing squares are found in, in nm: the
/// Python's `_facing`'s 10 µm.
const BUCKET: i64 = 10000;

/// Each pair of `squares`, the lesser first, whose lower left corners stand
/// in the same or neighbouring buckets of side `bucket`: every pair within
/// a bucket of each other along both x and y, and some further.
fn near_pairs(squares: &[Box4], bucket: i64) -> Vec<(Box4, Box4)> {
    let mut cells: HashMap<Vector, Vec<Box4>> = HashMap::new();
    for &s in squares {
        (cells.entry((s.0.div_euclid(bucket), s.1.div_euclid(bucket))))
            .or_default()
            .push(s);
    }
    let mut out = Vec::new();
    for (&(bx, by), here) in &cells {
        for i in -1..=1 {
            for j in -1..=1 {
                let Some(near) = cells.get(&(bx + i, by + j)) else {
                    continue;
                };
                for &a in here {
                    out.extend(near.iter().filter(|&&b| b > a).map(|&b| (a, b)));
                }
            }
        }
    }
    out
}

/// Each pair of `squares` whose sides face each other across a gap, or that
/// overlap, with the gap, negative where they overlap: of those within a
/// bucket of each other.
fn facing(squares: &[Box4]) -> Vec<(Box4, Box4, i64)> {
    (near_pairs(squares, BUCKET).into_iter())
        .filter_map(|(a, b)| {
            if a.0 < b.2 && b.0 < a.2 {
                Some((a, b, (b.1 - a.3).max(a.1 - b.3)))
            } else if a.1 < b.3 && b.1 < a.3 {
                Some((a, b, (b.0 - a.2).max(a.0 - b.2)))
            } else {
                None
            }
        })
        .collect()
}

/// The step from a square to the next of its row: of the pairs of
/// `squares`, each of the rule's `size`, that face each other along x, the
/// least offset along x, and the most common offset along y of the pairs at
/// it, the first found of those as common, in the order of the pairs.
fn row_step(squares: &[Box4], size: i64) -> Vector {
    // How far apart the squares' lower left corners reach, along x or y: a
    // bucket of that side holds every pair as near.
    let reach = |pick: fn(&Box4) -> i64| {
        let (lo, hi) = (
            squares.iter().map(pick).min(),
            squares.iter().map(pick).max(),
        );
        hi.zip(lo).map_or(0, |(hi, lo)| hi - lo)
    };
    let extent = reach(|s| s.0).max(reach(|s| s.1));
    // Buckets of a side no less than the squares', doubled until the least
    // step is found within one: every pair a bucket or less apart along x is
    // near, as squares that face along x are less than their size apart
    // along y, so none at a lesser step is missed, nor one at it.
    let mut bucket = BUCKET.max(size);
    let (least, steps) = loop {
        // Each step's count and its first pair.
        let mut steps: HashMap<Vector, (usize, (Box4, Box4))> = HashMap::new();
        for (a, b) in near_pairs(squares, bucket) {
            if b.0 > a.0 && b.1 < a.3 && a.1 < b.3 {
                let step = steps.entry((b.0 - a.0, b.1 - a.1)).or_insert((0, (a, b)));
                step.0 += 1;
                step.1 = step.1.min((a, b));
            }
        }
        match steps.keys().map(|s| s.0).min() {
            Some(least) if least <= bucket || bucket >= extent => break (least, steps),
            None if bucket >= extent => panic!("no square faces another along x"),
            _ => bucket *= 2,
        }
    };
    let (&step, _) = (steps.iter())
        .filter(|(s, _)| s.0 == least)
        .max_by(|(_, (n, first)), (_, (m, other))| n.cmp(m).then(other.cmp(first)))
        .expect("a step");
    assert!(step.0 > size, "{step:?}");
    step
}

/// A metal lattice whose row's step reaches past the facing pairs' 10 µm
/// buckets, 11 µm along x and 0.5 µm along y, which DM.2a's least allows:
/// its step found, as the Python found it, which looked at every pair.
#[test]
fn row_step_past_a_bucket() {
    let (row, column) = ((11000, 500), (500, 11000));
    let squares: Vec<Box4> = (0..4)
        .flat_map(|i| (0..4).map(move |j| (i, j)))
        .map(|(i, j)| {
            let (x, y) = (i * row.0 + j * column.0, i * row.1 + j * column.1);
            (x, y, x + METAL.size, y + METAL.size)
        })
        .collect();
    assert_eq!(row_step(&squares, METAL.size), row);
}

/// The squares of the generator's part: left of the axis, and below the
/// middle row, where the plan mirrors the fill across them.
fn generated(squares: &[Box4], plan: &Plan, middle: i64) -> Vec<Box4> {
    (squares.iter())
        .copied()
        .filter(|s| (!plan.mirrored || s.2 <= 0) && (!plan.across_middle || 2 * s.3 <= middle))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Lattice {
    origin: Vector,
    row: Vector,
    column: Vector,
}

impl Lattice {
    /// Whether `square` is on it, or its image as the plan mirrors.
    fn holds(&self, square: Box4, plan: &Plan, middle: i64) -> bool {
        (images(square, plan, middle).into_iter())
            .any(|s| on((s.0, s.1), self.origin, self.row, self.column))
    }
}

/// The lattice of a layer's squares (see the module's docs): of the rule's
/// steps where it states its space exactly, else of those that the squares
/// show.
fn lattice(squares: &[Box4], plan: &Plan, rule: &Rule, middle: i64) -> Lattice {
    let generated = generated(squares, plan, middle);
    let first = *generated
        .iter()
        .min()
        .expect("a square of the generator's part");
    let (dx, dy) = if rule.exact_space {
        (rule.size + rule.space, rule.stagger)
    } else {
        row_step(&generated, rule.size)
    };
    Lattice {
        origin: (first.0, first.1),
        row: (dx, dy),
        column: (dy, dx),
    }
}

/// A pass's slots, in nm: their size and space, the same along both sides
/// (`magic_passes`).
#[derive(Debug, Clone, Copy)]
struct Pass {
    size: i64,
    space: i64,
}

/// The `slots` of the first of `lines` that isn't blank or a comment, a
/// `slots` line's eight figures; none where it is another.
fn slots(lines: &[&str]) -> Option<[i64; 8]> {
    let line = lines.iter().find(|line| {
        let line = line.trim();
        !(line.is_empty() || line.starts_with('#'))
    })?;
    let words: Vec<&str> = line.split_whitespace().collect();
    if words.first() != Some(&"slots") {
        return None;
    }
    let figures: Option<Vec<i64>> = (words[1..].iter())
        .map(|w| {
            w.bytes()
                .all(|c| c.is_ascii_digit())
                .then(|| w.parse().ok())
                .flatten()
        })
        .collect();
    figures?.try_into().ok()
}

/// The slots of each pass of the descriptor's Magic fill style, by the
/// descriptor's fill layer that its pass fills, read from the PDK's tech
/// file: each pass's first `templayer <pass> topbox` whose next line, past
/// comments, states its `slots`: a border, a size and a separation of the
/// short side, the same of the long side, and an offset. Magic lays the
/// short side's figures along the shorter side of each region that it
/// fills, along y in a region wider than tall, along x otherwise (Magic's
/// maint2.tex, the slots operator; cif/CIFgen.c's `cifSlotsFillArea`, of
/// 8.3.703), so that which axis takes which figures depends on each region.
/// This reading doesn't follow the regions: it reads a pass whose sides
/// have the same size and separation, as every pass that sky130A keeps,
/// and refuses another, which Magic would draw turned with its region.
fn magic_passes(pdk: &Pdk) -> &'static BTreeMap<String, Vec<Pass>> {
    static PASSES: OnceLock<BTreeMap<String, Vec<Pass>>> = OnceLock::new();
    PASSES.get_or_init(|| {
        let config = fill_config();
        let Some(Generator::Magic(magic)) = &config.generator else {
            panic!("{} fills by no Magic style", pdk.name);
        };
        let root = runfile("PDK_ROOT");
        let tech = root.parent().expect("the PDK's root").join(&magic.tech);
        let text = std::fs::read_to_string(&tech)
            .unwrap_or_else(|error| panic!("{}: {error}", tech.display()));
        let lines: Vec<&str> = text.lines().collect();
        let mut found: BTreeMap<String, Vec<Pass>> = BTreeMap::new();
        for name in &magic.passes {
            let figures = (0..lines.len())
                .filter(|&k| {
                    (lines[k].split_whitespace()).eq(["templayer", name.as_str(), "topbox"])
                })
                .find_map(|k| slots(&lines[k + 1..]))
                .unwrap_or_else(|| panic!("{}: no slots of {name}", tech.display()));
            let [_, short_size, short_space, _, long_size, long_space, _, _] = figures;
            assert!(
                short_size == long_size && short_space == long_space,
                "{}: {name}'s slots are {short_size} by {long_size} nm, {short_space} and \
                 {long_space} apart, which Magic lays along each region's short and long \
                 sides, and this test doesn't follow the regions' sides",
                tech.display()
            );
            let prefix = name.split_once("fill_").map_or(name.as_str(), |(p, _)| p);
            let layer = match prefix {
                "fom" => "diff".to_string(),
                "poly" | "li" => prefix.to_string(),
                _ => match prefix.strip_prefix("met") {
                    Some(n @ ("1" | "2" | "3" | "4" | "5")) => format!("m{n}"),
                    _ => panic!("{name}: a pass of no fill layer"),
                },
            };
            found.entry(layer).or_default().push(Pass {
                size: short_size,
                space: short_space,
            });
        }
        found
    })
}

/// The least space between facing squares of `layer`: its rule's on
/// gf180mcuD, the least of its passes' on sky130A.
fn least_space(pdk: &Pdk, layer: &str) -> i64 {
    if pdk.name == "gf180mcuD" {
        return rule(layer).space;
    }
    let passes = magic_passes(pdk)
        .get(layer)
        .unwrap_or_else(|| panic!("no pass fills {layer}"));
    (passes.iter()).map(|p| p.space).min().expect("a pass")
}

/// At most the first few of `found`, for a message.
fn first<T>(found: &[T]) -> &[T] {
    &found[..found.len().min(5)]
}

mod pattern {
    use super::*;

    /// `squares`, a block's fill by layer, as the plan fills it in
    /// `box_um`, against the PDK's pattern (see the module's docs), on
    /// every fill layer where the fill is `whole`, else on those that it
    /// fills.
    fn check(pdk: &Pdk, squares: &Squares, plan: &Plan, whole: bool, box_um: Um4) {
        assert!(!squares.is_empty(), "no fill");
        if whole {
            let all: BTreeSet<&str> = (pdk.verification.fill.layers.iter())
                .map(|f| f.layer.as_str())
                .collect();
            assert_eq!(
                squares.keys().map(String::as_str).collect::<BTreeSet<_>>(),
                all
            );
        }
        if pdk.name == "gf180mcuD" {
            check_gf180mcud(pdk, squares, plan);
        } else {
            check_passes(pdk, squares, plan, box_um);
        }
    }

    fn check_gf180mcud(pdk: &Pdk, squares: &Squares, plan: &Plan) {
        let middle = middle(pdk);
        let mut lattices: BTreeMap<&str, Lattice> = BTreeMap::new();
        for (layer, rule) in &GF180MCU {
            let Some(found) = squares.get(*layer) else {
                continue;
            };
            let what = format!("{layer}, {:?}", rule.rules);
            for &(x0, y0, x1, y1) in found {
                assert_eq!((x1 - x0, y1 - y0), (rule.size, rule.size), "{what}");
            }
            let lattice = lattice(found, plan, rule, middle);
            lattices.insert(layer, lattice);
            let space = lattice.row.0 - rule.size;
            if rule.exact_space {
                assert_eq!(space, rule.space, "{what}");
            } else {
                assert!(space >= rule.space, "{what}: a space of {space}");
            }
            assert_eq!(lattice.row.1, rule.stagger, "{what}");
            let off: Vec<Box4> = (found.iter())
                .copied()
                .filter(|&s| !lattice.holds(s, plan, middle))
                .collect();
            assert!(
                off.is_empty(),
                "{what}: squares off the lattice {:?}",
                first(&off)
            );
            let close: Vec<_> = (facing(found).into_iter())
                .filter(|f| f.2 < rule.space)
                .collect();
            assert!(
                close.is_empty(),
                "{what}: facing squares nearer than the space {:?}",
                first(&close)
            );
        }
        if let (Some(comp), Some(poly)) = (lattices.get("diff"), lattices.get("poly")) {
            assert_eq!((poly.row, poly.column), (comp.row, comp.column), "DPF.1");
            let grown = (poly.origin.0 + POLY_GROWN, poly.origin.1 + POLY_GROWN);
            assert!(on(grown, comp.origin, comp.row, comp.column), "DPF.1");
            let diff: BTreeSet<Box4> = squares["diff"].iter().copied().collect();
            let bare: Vec<Box4> = (squares["poly"].iter())
                .copied()
                .filter(|s| {
                    !diff.contains(&(
                        s.0 + POLY_GROWN,
                        s.1 + POLY_GROWN,
                        s.2 - POLY_GROWN,
                        s.3 - POLY_GROWN,
                    ))
                })
                .collect();
            assert!(
                bare.is_empty(),
                "DPF.1: dummy poly2 on no dummy COMP {:?}",
                first(&bare)
            );
        }
        for pair in METALS.windows(2) {
            let (below, above) = (pair[0], pair[1]);
            let (Some(lower), Some(upper)) = (lattices.get(below), lattices.get(above)) else {
                continue;
            };
            // A lattice of another step is no replicate; one of the same
            // step is offset by DM.9's 0.5 µm.
            if lower.row == upper.row {
                let what = format!("DM.9, {below} and {above}");
                assert!(
                    !on(upper.origin, lower.origin, lower.row, lower.column),
                    "{what}"
                );
                let shifted = (lower.origin.0 + 500, lower.origin.1 + 500);
                assert!(on(upper.origin, shifted, lower.row, lower.column), "{what}");
                let lows: BTreeSet<&Box4> = squares[below].iter().collect();
                assert!(
                    !squares[above].iter().any(|s| lows.contains(s)),
                    "{what}: replicated squares"
                );
            }
        }
    }

    fn check_passes(pdk: &Pdk, squares: &Squares, plan: &Plan, box_um: Um4) {
        let middle = middle(pdk);
        let passes = magic_passes(pdk);
        for (layer, found) in squares {
            let of = passes
                .get(layer)
                .unwrap_or_else(|| panic!("no pass fills {layer}"));
            let sizes: BTreeSet<i64> = of.iter().map(|p| p.size).collect();
            for &(x0, y0, x1, y1) in found {
                assert!(
                    sizes.iter().any(|&size| {
                        (0..STYLE_TOLERANCE).contains(&(size - (x1 - x0)))
                            && (0..STYLE_TOLERANCE).contains(&(size - (y1 - y0)))
                    }),
                    "{layer}: a truncated square {:?}",
                    (x0, y0, x1, y1)
                );
            }
            let least = least_space(pdk, layer);
            let close: Vec<_> = (facing(found).into_iter())
                .filter(|f| f.2 < least)
                .collect();
            assert!(
                close.is_empty(),
                "{layer}: facing squares nearer than the space {:?}",
                first(&close)
            );
            if plan.mirrored {
                // The band that the box spans on both sides of the axis,
                // whose fill is its own image; beyond it, the generator's
                // own.
                let half = nm((-box_um.0).min(box_um.2));
                let band: BTreeSet<Box4> = (found.iter())
                    .copied()
                    .filter(|s| -half <= s.0 && s.2 <= half)
                    .collect();
                let imaged: BTreeSet<Box4> = (band.iter())
                    .flat_map(|&s| images(s, plan, middle))
                    .collect();
                assert_eq!(imaged, band, "{layer}: a square without its image");
            }
        }
    }

    #[test]
    fn a_block_s_fill() {
        let pdk = descriptor();
        let whole = whole_box(&pdk);
        let library = fill(
            &[block(&pdk, "blk", whole)],
            "blk",
            &[("blk", Plan::default())],
        );
        check(
            &pdk,
            &squares(&pdk, &library, "blk"),
            &Plan::default(),
            true,
            whole,
        );
    }

    #[test]
    fn mirrored() {
        let pdk = descriptor();
        let whole = whole_box(&pdk);
        for across_middle in [false, true] {
            let plan = Plan {
                mirrored: true,
                across_middle,
            };
            let library = fill(
                &[block(&pdk, "blk", whole)],
                "blk",
                &[("blk", plan.clone())],
            );
            check(&pdk, &squares(&pdk, &library, "blk"), &plan, true, whole);
        }
    }

    /// A box that reaches further right of the axis than left, as the
    /// Miller OTA's does: the band about the axis mirrored, and beyond it
    /// the generator's own, which the fill generates apart, on the same
    /// lattice, its squares the band's space from the band's.
    #[test]
    fn mirrored_off_centre() {
        let pdk = descriptor();
        let whole = whole_box(&pdk);
        let box_um = (whole.0, whole.1, 2.0 * whole.2, whole.3);
        let plan = Plan {
            mirrored: true,
            ..Plan::default()
        };
        let library = fill(
            &[block(&pdk, "blk", box_um)],
            "blk",
            &[("blk", plan.clone())],
        );
        let found = squares(&pdk, &library, "blk");
        check(&pdk, &found, &plan, true, box_um);
        let band = nm(-box_um.0);
        assert!(
            found.values().flatten().any(|s| s.0 >= band),
            "no square beyond the band"
        );
    }

    /// The parent's own fill, around two mirrored blocks that it places,
    /// on the lattice of its own frame, as each block's is on its own's;
    /// and squares of either that face each other apart by the space.
    #[test]
    fn a_parent_s_fill() {
        let pdk = descriptor();
        let whole = whole_box(&pdk);
        let apart = whole.2 + 10.0;
        let reach = 2.0 * apart;
        let top = Drawn {
            name: "top".to_string(),
            rects: vec![rect(
                gds_layer(&pdk, "m3"),
                nm_box((-reach, -40.0, reach, -39.0)),
            )],
            placed: vec![
                ("blk".to_string(), -nm(apart), 0),
                ("blk".to_string(), nm(apart), 0),
            ],
            polygons: Vec::new(),
        };
        let child = Plan {
            mirrored: true,
            ..Plan::default()
        };
        let library = fill(
            &[top, block(&pdk, "blk", whole)],
            "top",
            &[("blk", child.clone()), ("top", Plan::default())],
        );
        let own = squares(&pdk, &library, "top");
        check(&pdk, &own, &Plan::default(), false, whole);
        let placed = squares(&pdk, &library, "blk");
        check(&pdk, &placed, &child, true, whole);
        for (layer, found) in &own {
            let mut all = found.clone();
            for dx in [-nm(apart), nm(apart)] {
                all.extend(
                    (placed.get(layer).into_iter().flatten())
                        .map(|&(x0, y0, x1, y1)| (x0 + dx, y0, x1 + dx, y1)),
                );
            }
            let least = least_space(&pdk, layer);
            let close: Vec<_> = facing(&all).into_iter().filter(|f| f.2 < least).collect();
            assert!(
                close.is_empty(),
                "{layer}: the parent's squares near a block's {:?}",
                first(&close)
            );
        }
    }

    /// `square` and its images about the lines `x` and `y`, each twice its
    /// coordinate, where given: of both, the image about both too.
    fn group_images(square: Box4, x: Option<i64>, y: Option<i64>) -> Vec<Box4> {
        let (x0, y0, x1, y1) = square;
        let mut out = vec![square];
        if let Some(x) = x {
            out.push((x - x1, y0, x - x0, y1));
        }
        if let Some(y) = y {
            let flipped: Vec<Box4> = (out.iter())
                .map(|&(a, b, c, d)| (a, y - d, c, y - b))
                .collect();
            out.extend(flipped);
        }
        out
    }

    /// A layout of several frames, in the whole box: a's strip, from the
    /// box's left edge to x = 0, mirrored left to right about its middle; b's,
    /// both ways about lines off its middle, so that its bands are unequal and
    /// beyond each it is mirrored the other way alone; and c's, mirrored
    /// neither way, which holds the generator's own fill. Squares that face
    /// each other keep the space across the seams and between the parts' runs;
    /// each square is of its rule's size, or of its pass's within the style's
    /// tolerance; each mirrored part is its own image about its lines; and on
    /// gf180mcuD each square is on the lattice of c's squares, or the image of
    /// a square on it about its part's lines.
    #[test]
    fn strips() {
        let pdk = descriptor();
        let whole = whole_box(&pdk);
        let (x0, _, x1, y1) = nm_box(whole);
        let round = |v: i64| v.div_euclid(10) * 10;
        let seam = round(x1 * 3 / 5);
        let axis_b = round(x1 / 4);
        let twice_b = 2 * round(y1 * 2 / 5);
        let strips: Strips = BTreeMap::from([(
            "blk".to_string(),
            vec![
                strip("a", x0, 0, Some(x0 / 2), None),
                strip("b", 0, seam, Some(axis_b), Some(twice_b)),
                strip("c", seam, x1, None, None),
            ],
        )]);
        let plan = Plan {
            mirrored: true,
            ..Plan::default()
        };
        let (library, _) = filled_with_strips(
            &[block(&pdk, "blk", whole)],
            "blk",
            &plans(&[("blk", plan)]),
            &strips,
        )
        .unwrap_or_else(|words| panic!("not filled: {words}"));
        let found = squares(&pdk, &library, "blk");
        assert!(!found.is_empty(), "no fill");
        // Each mirrored part: its rectangle, and its lines, each twice its
        // coordinate.
        let parts: [(Box4, Option<i64>, Option<i64>); 4] = [
            ((x0, 0, 0, y1), Some(x0), None),
            ((0, 0, 2 * axis_b, twice_b), Some(2 * axis_b), Some(twice_b)),
            ((0, twice_b, 2 * axis_b, y1), Some(2 * axis_b), None),
            ((2 * axis_b, 0, seam, twice_b), None, Some(twice_b)),
        ];
        let within = |s: Box4, r: Box4| r.0 <= s.0 && s.2 <= r.2 && r.1 <= s.1 && s.3 <= r.3;
        let mut lattices = 0;
        for (layer, found) in &found {
            let least = least_space(&pdk, layer);
            let close: Vec<_> = (facing(found).into_iter())
                .filter(|f| f.2 < least)
                .collect();
            assert!(
                close.is_empty(),
                "{layer}: facing squares nearer than the space {:?}",
                first(&close)
            );
            for &(rect, x, y) in &parts {
                let held: BTreeSet<Box4> =
                    found.iter().copied().filter(|&s| within(s, rect)).collect();
                let imaged: BTreeSet<Box4> =
                    (held.iter()).flat_map(|&s| group_images(s, x, y)).collect();
                assert_eq!(
                    imaged, held,
                    "{layer}: a square of {rect:?} without its image"
                );
            }
            if pdk.name != "gf180mcuD" {
                let sizes: BTreeSet<i64> =
                    magic_passes(&pdk)[layer].iter().map(|p| p.size).collect();
                for &(a, b, c, d) in found {
                    assert!(
                        sizes.iter().any(|&size| {
                            (0..STYLE_TOLERANCE).contains(&(size - (c - a)))
                                && (0..STYLE_TOLERANCE).contains(&(size - (d - b)))
                        }),
                        "{layer}: a truncated square {:?}",
                        (a, b, c, d)
                    );
                }
                continue;
            }
            let rule = rule(layer);
            for &(a, b, c, d) in found {
                assert_eq!((c - a, d - b), (rule.size, rule.size), "{layer}");
            }
            // The lattice of the generator's own fill, in c's strip, where it
            // holds enough squares to show it.
            let own: Vec<Box4> = found.iter().copied().filter(|s| s.0 >= seam).collect();
            if own.len() < 4 {
                continue;
            }
            lattices += 1;
            let lattice = lattice(&own, &Plan::default(), &rule, middle(&pdk));
            let off: Vec<Box4> = (found.iter())
                .copied()
                .filter(|&s| {
                    let images = (parts.iter())
                        .filter(|(rect, _, _)| within(s, *rect))
                        .flat_map(|&(_, x, y)| group_images(s, x, y))
                        .chain([s]);
                    !images
                        .into_iter()
                        .any(|i| on((i.0, i.1), lattice.origin, lattice.row, lattice.column))
                })
                .collect();
            assert!(
                off.is_empty(),
                "{layer}: squares off the lattice and its images {:?}",
                first(&off)
            );
        }
        if pdk.name == "gf180mcuD" {
            assert!(lattices >= 6, "the lattice of {lattices} layers");
        }
    }
}

mod spaces {
    use super::*;

    /// The layers that GF180MCU's dummy fill rules keep the fill from, by
    /// the design manual's names, and their GDS layers
    /// (06_Drawn_layer10.csv).
    const GF180MCU_LAYERS: [(&str, (u16, u16)); 20] = [
        ("COMP", (22, 0)),
        ("DNWELL", (12, 0)),
        ("Nwell", (21, 0)),
        ("LVPWELL", (204, 0)),
        ("Dualgate", (55, 0)),
        ("Poly2", (30, 0)),
        ("Metal1", (34, 0)),
        ("Metal2", (36, 0)),
        ("Metal3", (42, 0)),
        ("Metal4", (46, 0)),
        ("Metal5", (81, 0)),
        ("FuseTop", (75, 0)),
        ("FuseWindow_D", (96, 1)),
        ("POLYFUSE", (220, 0)),
        ("RES_MK", (110, 5)),
        ("NDMY", (111, 5)),
        ("PMNDMY", (152, 5)),
        ("IND_MK", (151, 5)),
        ("OTP_MK", (173, 5)),
        ("MTPMARK", (122, 5)),
    ];

    fn manual(layer: &str) -> (u16, u16) {
        (GF180MCU_LAYERS.iter())
            .find(|(name, _)| *name == layer)
            .unwrap_or_else(|| panic!("no layer {layer} in the manual"))
            .1
    }

    /// A space of GF180MCU's dummy fill rules, in nm: of a fill layer's
    /// squares from the shapes of a layer, which no square stands inside,
    /// or, of a well, from its boundary, which squares may stand either side
    /// of; with the IDs that state it.
    #[derive(Debug, Clone)]
    struct Space {
        rules: Vec<&'static str>,
        fill: &'static str,
        layer: &'static str,
        space: i64,
        boundary: bool,
    }

    fn space(rules: &[&'static str], fill: &'static str, layer: &'static str, nm: i64) -> Space {
        Space {
            rules: rules.to_vec(),
            fill,
            layer,
            space: nm,
            boundary: false,
        }
    }

    fn boundary(rules: &[&'static str], fill: &'static str, layer: &'static str, nm: i64) -> Space {
        Space {
            boundary: true,
            ..space(rules, fill, layer, nm)
        }
    }

    const CIRCUIT_METALS: [&str; 5] = ["Metal1", "Metal2", "Metal3", "Metal4", "Metal5"];
    /// DM.8's areas, which dummy metal keeps 6 µm from.
    const DM8: [&str; 6] = [
        "FuseTop",
        "POLYFUSE",
        "FuseWindow_D",
        "PMNDMY",
        "MTPMARK",
        "OTP_MK",
    ];

    /// The spaces of METALS[k]'s dummy metal: DM.3's from its own layer's
    /// circuit metal, DM.4 and DM.6's from the layer above, DM.5 and DM.7's
    /// from the layer below, Metal1's poly2, and DM.8's.
    fn metal_spaces(k: usize) -> Vec<Space> {
        let metal = METALS[k];
        let mut found = vec![space(&["DM.3"], metal, CIRCUIT_METALS[k], 2000)];
        if k + 1 < METALS.len() {
            found.push(space(&["DM.4", "DM.6"], metal, CIRCUIT_METALS[k + 1], 1000));
        }
        let below = if k > 0 {
            CIRCUIT_METALS[k - 1]
        } else {
            "Poly2"
        };
        found.push(space(&["DM.5", "DM.7"], metal, below, 1000));
        found.extend(DM8.iter().map(|area| space(&["DM.8"], metal, area, 6000)));
        found
    }

    fn gf180mcu_spaces() -> Vec<Space> {
        let mut found = vec![
            space(&["DCF.4"], "diff", "COMP", 3500),
            space(&["DCF.5"], "diff", "Poly2", 1500),
            boundary(&["DCF.6a"], "diff", "Nwell", 1300),
            boundary(&["DCF.6b"], "diff", "DNWELL", 4000),
            boundary(&["DCF.6c"], "diff", "LVPWELL", 1300),
            boundary(&["DCF.6d"], "diff", "Dualgate", 1300),
            space(&["DCF.8a"], "diff", "RES_MK", 3500),
            space(&["DCF.11a"], "diff", "NDMY", 3500),
            space(&["DCF.12"], "diff", "IND_MK", 3000),
            space(&["DPF.4"], "poly", "COMP", 3200),
            space(&["DPF.5"], "poly", "Poly2", 5000),
            boundary(&["DPF.6a"], "poly", "Nwell", 1000),
            boundary(&["DPF.6b"], "poly", "DNWELL", 2000),
            boundary(&["DPF.6c"], "poly", "LVPWELL", 1000),
            boundary(&["DPF.6d"], "poly", "Dualgate", 1000),
            space(&["DPF.8"], "poly", "RES_MK", 19700),
            space(&["DPF.11"], "poly", "NDMY", 29700),
            space(&["DPF.12"], "poly", "Metal1", 2000),
            space(&["DPF.13"], "poly", "Metal2", 2000),
            space(&["DPF.14", "DPF.15"], "poly", "IND_MK", 3000),
            space(&["DPF.16", "DPF.17"], "poly", "MTPMARK", 3000),
            space(&["DPF.18", "DPF.19"], "poly", "PMNDMY", 8000),
        ];
        found.extend((0..METALS.len()).flat_map(metal_spaces));
        found
    }

    /// The spaces' fixture, in µm: its box, and where it draws a shape of
    /// each layer that a space is of, each so far from the others and from
    /// the box's edges, past the fill's rings (`FillLayer.edge_nm`), that
    /// the fill reaches up to it from some side. The wells cross the box's
    /// middle row, and none is its own image across it; AXIS_WELL, an Nwell
    /// of its own, crosses the axis, and isn't its own image there.
    const SPACES_BOX: Um4 = (-250.0, 0.0, 250.0, 400.0);
    const SMALL: [&str; 13] = [
        "COMP",
        "Poly2",
        "IND_MK",
        "MTPMARK",
        "Metal1",
        "Metal2",
        "Metal3",
        "Metal4",
        "Metal5",
        "FuseTop",
        "POLYFUSE",
        "FuseWindow_D",
        "OTP_MK",
    ];
    const AXIS_WELL: Um4 = (-20.0, 255.0, 30.0, 285.0);

    /// A shape of each layer that a space is of, where the fixture draws
    /// it: the small ones 6 µm square on two rows of sites 45 µm apart.
    fn probes() -> Vec<(&'static str, Um4)> {
        let sites = [70.0, 130.0]
            .into_iter()
            .flat_map(|y| (-4..=4).map(move |k| (f64::from(45 * k), y)));
        let mut found: Vec<(&str, Um4)> = (SMALL.into_iter().zip(sites))
            .map(|(name, (x, y))| (name, (x - 3.0, y - 3.0, x + 3.0, y + 3.0)))
            .collect();
        found.extend([
            ("Nwell", (-185.0, 190.0, -145.0, 230.0)),
            ("DNWELL", (-75.0, 190.0, -35.0, 230.0)),
            ("LVPWELL", (35.0, 190.0, 75.0, 230.0)),
            ("Dualgate", (145.0, 190.0, 185.0, 230.0)),
            ("NDMY", (-160.0, 310.0, -140.0, 330.0)),
            ("PMNDMY", (-10.0, 310.0, 10.0, 330.0)),
            ("RES_MK", (145.0, 305.0, 155.0, 335.0)),
        ]);
        found
    }

    /// A rectangle of the manual's `layer` over `box_um`.
    fn draw(layer: &str, box_um: Um4) -> Rect {
        rect(manual(layer), nm_box(box_um))
    }

    /// The spaces' fixture: Metal1 at the corners of its box, SPACES_BOX, a
    /// shape of each layer at its place in `probes`, and AXIS_WELL.
    fn spaces_block(name: &str) -> Drawn {
        let (x0, y0, x1, y1) = SPACES_BOX;
        let mut rects: Vec<Rect> = [
            (x0, y0),
            (x0, y1 - 1.0),
            (x1 - 1.0, y0),
            (x1 - 1.0, y1 - 1.0),
        ]
        .into_iter()
        .map(|(x, y)| draw("Metal1", (x, y, x + 1.0, y + 1.0)))
        .collect();
        rects.extend(probes().into_iter().map(|(layer, b)| draw(layer, b)));
        rects.push(draw("Nwell", AXIS_WELL));
        Drawn {
            name: name.to_string(),
            rects,
            placed: Vec::new(),
            polygons: Vec::new(),
        }
    }

    /// A placement, as the map of a point in the placed cell to where it
    /// stands in the placing one: `[a, b, c, d, e, f]` takes (x, y) to
    /// (a x + b y + e, c x + d y + f).
    type Affine = [i64; 6];

    const IDENTITY: Affine = [1, 0, 0, 1, 0, 0];

    fn apply(m: &Affine, (x, y): Vector) -> Vector {
        (m[0] * x + m[1] * y + m[4], m[2] * x + m[3] * y + m[5])
    }

    /// `inner`, then `outer`.
    fn compose(outer: &Affine, inner: &Affine) -> Affine {
        let [a, b, c, d, e, f] = *outer;
        let [p, q, r, s, t, u] = *inner;
        [
            a * p + b * r,
            a * q + b * s,
            c * p + d * r,
            c * q + d * s,
            a * t + b * u + e,
            c * t + d * u + f,
        ]
    }

    /// Each placement of `reference`, its array's one by one: reflected
    /// about the x axis where it says, then turned by a multiple of 90
    /// degrees, then moved; refused otherwise.
    fn placements(reference: &Reference) -> Vec<Affine> {
        let (reflected, angle) = match &reference.transform {
            None => (false, 0.0),
            Some(t) => {
                assert!(
                    !t.absolute_magnification() && !t.absolute_angle(),
                    "an absolute placement of {}",
                    reference.structure
                );
                if let Some(m) = t.magnification {
                    assert_eq!(
                        gdstk_held::real(m),
                        1.0,
                        "a magnified {}",
                        reference.structure
                    );
                }
                (t.reflected(), t.angle.map_or(0.0, gdstk_held::real))
            }
        };
        let quarters = angle / 90.0;
        assert_eq!(
            quarters.fract(),
            0.0,
            "{} turned by {angle}",
            reference.structure
        );
        let (cos, sin) = match (quarters as i64).rem_euclid(4) {
            0 => (1, 0),
            1 => (0, 1),
            2 => (-1, 0),
            _ => (0, -1),
        };
        let flip = if reflected { -1 } else { 1 };
        let (x, y) = (i64::from(reference.origin.x), i64::from(reference.origin.y));
        let base: Affine = [cos, -sin * flip, sin, cos * flip, x, y];
        let (Some(array), Some(((cx, cy), (rx, ry)))) = (reference.array, reference.pitches())
        else {
            return vec![base];
        };
        let whole = |v: f64| {
            assert_eq!(
                v.fract(),
                0.0,
                "an array of {} of a fractional pitch",
                reference.structure
            );
            v as i64
        };
        let (cx, cy, rx, ry) = (whole(cx), whole(cy), whole(rx), whole(ry));
        let mut out = Vec::new();
        for c in 0..i64::from(array.columns) {
            for r in 0..i64::from(array.rows) {
                let mut at = base;
                at[4] += c * cx + r * rx;
                at[5] += c * cy + r * ry;
                out.push(at);
            }
        }
        out
    }

    /// Every rectangle of cell `name` and of the cells that it places, its
    /// fill's among them, where it stands in `name`, in nm, by its GDS layer
    /// and datatype.
    fn rects(library: &Library, name: &str) -> HashMap<(u16, u16), Vec<Box4>> {
        let top = cell(library, name);
        let by_name: HashMap<&str, &gds::Structure> = (library.structures.iter())
            .map(|s| (s.name.as_str(), s))
            .collect();
        let mut found: HashMap<(u16, u16), Vec<Box4>> = HashMap::new();
        let mut stack = vec![(top, IDENTITY, 0)];
        while let Some((at, m, depth)) = stack.pop() {
            assert!(
                depth <= library.structures.len(),
                "cells that place themselves"
            );
            for element in &at.elements {
                match &element.kind {
                    ElementKind::Boundary(_) | ElementKind::Box(_) => {
                        let (on, points) = drawn(&element.kind).expect("a shape");
                        let points =
                            (points.iter()).map(|p| apply(&m, (i64::from(p.x), i64::from(p.y))));
                        found.entry(on).or_default().push(rectangle(points));
                    }
                    ElementKind::Reference(r) => {
                        let placed = by_name
                            .get(r.structure.as_str())
                            .unwrap_or_else(|| panic!("no cell {}", r.structure));
                        for p in placements(r) {
                            stack.push((placed, compose(&m, &p), depth + 1));
                        }
                    }
                    _ => {}
                }
            }
        }
        found
    }

    /// How far apart `a` and `b` are, edge or corner to edge or corner, as
    /// DRC measures a space: 0 where they touch or overlap.
    fn gap(a: Box4, b: Box4) -> f64 {
        let dx = (b.0 - a.2).max(a.0 - b.2).max(0);
        let dy = (b.1 - a.3).max(a.1 - b.3).max(0);
        (dx as f64).hypot(dy as f64)
    }

    /// How far `square` is from the boundary of `well`: from inside it, to
    /// its nearest side; from outside, the gap between them; 0 where it
    /// crosses the boundary or touches it.
    fn to_boundary(square: Box4, well: Box4) -> f64 {
        let (x0, y0, x1, y1) = square;
        let (a, b, c, d) = well;
        if a <= x0 && x1 <= c && b <= y0 && y1 <= d {
            return (x0 - a).min(c - x1).min(y0 - b).min(d - y1) as f64;
        }
        if x0 < c && a < x1 && y0 < d && b < y1 {
            return 0.0;
        }
        gap(square, well)
    }

    /// Each square of `rects`, a cell's shapes and fill, against each space
    /// of the rules from the shapes of its layer; and, given `reached`, a
    /// shape of each layer by its name, that the fill reaches up to it,
    /// within three of the fill's steps beyond the space, from outside it
    /// and, of a well, from inside it too.
    fn check(
        pdk: &Pdk,
        rects: &HashMap<(u16, u16), Vec<Box4>>,
        reached: Option<&HashMap<&str, Box4>>,
    ) {
        let fills: HashMap<&str, Vec<Box4>> = (pdk.verification.fill.layers.iter())
            .map(|f| {
                let on = (f.gds.layer as u16, f.gds.datatype as u16);
                (
                    f.layer.as_str(),
                    rects.get(&on).cloned().unwrap_or_default(),
                )
            })
            .collect();
        for space in gf180mcu_spaces() {
            let what = format!("{:?}, {} from {}", space.rules, space.fill, space.layer);
            let shapes = rects
                .get(&manual(space.layer))
                .map_or(&[][..], Vec::as_slice);
            assert!(!shapes.is_empty(), "{what}: no shape of the layer");
            let squares = &fills[space.fill];
            assert!(!squares.is_empty(), "{what}: no fill");
            let measure = if space.boundary { to_boundary } else { gap };
            let limit = space.space as f64;
            let near: Vec<(Box4, Box4, f64)> = (shapes.iter())
                .flat_map(|&shape| squares.iter().map(move |&square| (square, shape)))
                .map(|(square, shape)| (square, shape, measure(square, shape)))
                .filter(|f| f.2 < limit)
                .collect();
            assert!(
                near.is_empty(),
                "{what}: squares nearer than the rule's space {:?}",
                first(&near)
            );
            let Some(reached) = reached else {
                continue;
            };
            let rule = rule(space.fill);
            let reach = (space.space + 3 * (rule.size + rule.space)) as f64;
            let shape = reached[space.layer];
            assert!(
                (squares.iter())
                    .filter(|&&s| !(space.boundary && gap(s, shape) == 0.0))
                    .any(|&s| measure(s, shape) < reach),
                "{what}: no square reaches up to the shape from outside it"
            );
            if space.boundary {
                assert!(
                    (squares.iter())
                        .filter(|&&s| to_boundary(s, shape) > 0.0 && gap(s, shape) == 0.0)
                        .any(|&s| to_boundary(s, shape) < reach),
                    "{what}: no square reaches up to the well's boundary from inside it"
                );
            }
        }
    }

    /// The PDK, which the cfg `fill_spaces` says is gf180mcuD.
    fn gf180mcud() -> Pdk {
        let pdk = descriptor();
        assert_eq!(pdk.name, "gf180mcuD", "the cfg fill_spaces on another PDK");
        pdk
    }

    #[test]
    #[cfg_attr(
        not(fill_spaces),
        ignore = "SkyWater states no space of its fill's from other layers, and sky130A's \
                  rules index answers none as held by the fill's construction"
    )]
    fn a_block_s_fill() {
        let pdk = gf180mcud();
        let library = fill(&[spaces_block("blk")], "blk", &[("blk", Plan::default())]);
        let reached: HashMap<&str, Box4> = (probes().into_iter())
            .map(|(layer, b)| (layer, nm_box(b)))
            .collect();
        check(&pdk, &rects(&library, "blk"), Some(&reached));
    }

    /// The fill mirrored across the axis, and across the middle row too:
    /// AXIS_WELL, and the wells across the middle row, none its own image
    /// there, keep their boundaries' spaces, which their images' union with
    /// them takes inside it (mirrored.rs's `hidden_rings`).
    #[test]
    #[cfg_attr(
        not(fill_spaces),
        ignore = "SkyWater states no space of its fill's from other layers, and sky130A's \
                  rules index answers none as held by the fill's construction"
    )]
    fn mirrored() {
        let pdk = gf180mcud();
        for across_middle in [false, true] {
            let plan = Plan {
                mirrored: true,
                across_middle,
            };
            let library = fill(&[spaces_block("blk")], "blk", &[("blk", plan)]);
            check(&pdk, &rects(&library, "blk"), None);
        }
    }

    /// Two mirrored blocks that a parent places, and the parent's shapes
    /// beside them, each a micrometre from a block's box: the blocks' fill
    /// keeps its spaces from the parent's shapes, and the parent's own fill
    /// from the blocks' and its own.
    #[test]
    #[cfg_attr(
        not(fill_spaces),
        ignore = "SkyWater states no space of its fill's from other layers, and sky130A's \
                  rules index answers none as held by the fill's construction"
    )]
    fn a_parent_s_fill() {
        let pdk = gf180mcud();
        let apart = SPACES_BOX.2 + 60.0;
        let edge = apart - SPACES_BOX.2 - 1.0;
        let top = Drawn {
            name: "top".to_string(),
            rects: vec![
                draw("NDMY", (-edge, 150.0, -edge + 10.0, 160.0)),
                draw("RES_MK", (edge - 10.0, 150.0, edge, 170.0)),
                draw("Metal1", (-edge, 300.0, edge, 302.0)),
                draw("PMNDMY", (-5.0, 220.0, 5.0, 240.0)),
                draw("Poly2", (-5.0, 100.0, 5.0, 106.0)),
                draw("COMP", (-5.0, 50.0, 5.0, 56.0)),
            ],
            placed: vec![
                ("blk".to_string(), -nm(apart), 0),
                ("blk".to_string(), nm(apart), 0),
            ],
            polygons: Vec::new(),
        };
        let mirrored = Plan {
            mirrored: true,
            ..Plan::default()
        };
        let library = fill(
            &[top, spaces_block("blk")],
            "top",
            &[("blk", mirrored), ("top", Plan::default())],
        );
        check(&pdk, &rects(&library, "top"), None);
    }
}

/// A placed block's fill under the shapes that its parent draws over it
/// (pruned.rs), on both PDKs, on a fixture of its own: the block of the
/// pattern's tests, in its whole box, and a parent that draws a wire across
/// it on each metal that blocks route on, m1 and m2 near its edge, inside
/// the ring that gf180mcuD keeps its dummy poly2 in, so that the generator
/// keeps its dummy poly2 as the block's own. Every square that the
/// placement keeps stands the generator's distance from each wire on its
/// own metal and on the metals directly above and below, which no deck
/// checks on either PDK; each wire takes some of the block's own squares;
/// and the placement holds no square that the block's own fill doesn't.
mod pruned {
    use super::*;

    /// The generator's distances of its metal fill from a shape, in nm: on
    /// the same metal, and on the metal directly above or below; and
    /// whether measured as DRC measures a space, edge or corner to edge or
    /// corner, else along each axis, as Magic grows a shape. On gf180mcuD,
    /// 2 µm (DM.3) and 1 µm (DM.4 to DM.7), as DRC measures; on sky130A, 3
    /// µm from both, as the coarser passes that Ledare keeps keep from the
    /// layers beside (`FillConfig`'s `MagicFill`), along each axis.
    fn distances(_pdk: &Pdk) -> (i64, i64, bool) {
        match fill_config().generator {
            Some(Generator::Klayout(_)) => (2000, 1000, true),
            _ => (3000, 3000, false),
        }
    }

    /// Whether `a` and `b` stand at least `least` apart, as `euclidean` says
    /// (`distances`).
    fn apart(a: Box4, b: Box4, least: i64, euclidean: bool) -> bool {
        let dx = (b.0 - a.2).max(a.0 - b.2).max(0);
        let dy = (b.1 - a.3).max(a.1 - b.3).max(0);
        if euclidean {
            dx * dx + dy * dy >= least * least
        } else {
            dx.max(dy) >= least
        }
    }

    /// The fill squares of the cell `name` of `library`, by the
    /// descriptor's fill layer that each fills.
    fn squares_of(pdk: &Pdk, library: &Library, name: &str) -> Squares {
        let layers: HashMap<(u16, u16), &str> = (pdk.verification.fill.layers.iter())
            .map(|f| {
                (
                    (f.gds.layer as u16, f.gds.datatype as u16),
                    f.layer.as_str(),
                )
            })
            .collect();
        let mut found = Squares::new();
        for element in &cell(library, name).elements {
            let Some((on, points)) = drawn(&element.kind) else {
                continue;
            };
            let Some(&layer) = layers.get(&on) else {
                continue;
            };
            let points = (points.iter()).map(|p| (i64::from(p.x), i64::from(p.y)));
            found
                .entry(layer.to_string())
                .or_default()
                .push(rectangle(points));
        }
        found
    }

    #[test]
    fn kept_squares_keep_the_generators_distance_from_the_parents_shapes() {
        let pdk = descriptor();
        let (same, beside, euclidean) = distances(&pdk);
        let whole = whole_box(&pdk);
        let (x0, y0, x1, y1) = whole;
        let (w, h) = (x1 - x0, y1 - y0);
        // Each metal's wire, in µm: m1 and m2 12 µm in from an edge, the
        // others across the middle.
        let wires: Vec<(&str, Um4)> = vec![
            ("m1", (x0 - 5.0, y0 + 12.0, x1 + 5.0, y0 + 13.0)),
            ("m2", (x0 + 12.0, y0 - 5.0, x0 + 13.0, y1 + 5.0)),
            ("m3", (x0 - 5.0, y0 + 0.5 * h, x1 + 5.0, y0 + 0.5 * h + 1.0)),
            ("m4", (x0 + 0.6 * w, y0 - 5.0, x0 + 0.6 * w + 1.0, y1 + 5.0)),
            (
                "m5",
                (x0 - 5.0, y0 + 0.75 * h, x1 + 5.0, y0 + 0.75 * h + 1.0),
            ),
        ];
        let top = Drawn {
            name: "top".to_string(),
            rects: (wires.iter())
                .map(|&(layer, (a, b, c, d))| {
                    rect(
                        gds_layer(&pdk, layer),
                        nm_box((round2(a), round2(b), round2(c), round2(d))),
                    )
                })
                .collect(),
            placed: vec![("blk".to_string(), 0, 0)],
            polygons: Vec::new(),
        };
        let blk = block(&pdk, "blk", whole);
        let own = squares(
            &pdk,
            &fill(
                std::slice::from_ref(&blk),
                "blk",
                &[("blk", Plan::default())],
            ),
            "blk",
        );
        let (library, removed) = fill_testing::filled_with(
            &[top, blk],
            "top",
            &plans(&[("blk", Plan::default()), ("top", Plan::default())]),
        )
        .unwrap_or_else(|words| panic!("not filled: {words}"));
        let placed = squares_of(&pdk, &library, &removed.placements[0].fill_cell);
        // The metals bottom up, sky130A's li beside its m1.
        let stack: Vec<&str> = (pdk.verification.fill.layers.iter())
            .filter(|f| !f.extracted_as.is_empty() && f.layer != "poly")
            .map(|f| f.layer.as_str())
            .collect();
        let mut near = Vec::new();
        for (k, layer) in stack.iter().enumerate() {
            let kept = placed.get(*layer).cloned().unwrap_or_default();
            let mine = own.get(*layer).cloned().unwrap_or_default();
            assert!(
                kept.iter().all(|s| mine.contains(s)),
                "{layer}: a square not its own"
            );
            for &(wired, corners) in &wires {
                let Some(at) = stack.iter().position(|l| *l == wired) else {
                    continue;
                };
                let least = match at.abs_diff(k) {
                    0 => same,
                    1 => beside,
                    _ => continue,
                };
                let wire = nm_box((
                    round2(corners.0),
                    round2(corners.1),
                    round2(corners.2),
                    round2(corners.3),
                ));
                near.extend(
                    (kept.iter())
                        .filter(|&&s| !apart(s, wire, least, euclidean))
                        .map(|&s| (*layer, wired, s)),
                );
            }
        }
        assert_eq!(
            near,
            [],
            "kept squares nearer the wires than the generator keeps"
        );
        let lost: BTreeMap<&str, u64> = (removed.placements[0].removed.iter())
            .map(|count| (count.layer.as_str(), count.polygons))
            .collect();
        for (wired, _) in &wires {
            assert!(lost.get(wired).is_some_and(|&n| n > 0), "{wired}: {lost:?}");
        }
    }
}
