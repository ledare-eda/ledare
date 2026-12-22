// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The width pass's answers on gf180mcuD's rules, each the old
//! relaxed_rules.py's on the same lines before its port; the old relaxed_rules_test.py
//! tests the pass through `_core`. The partners' cases are the old relaxed_rules_test.py's
//! PartnerTest, whose helpers are the crate's alone now.

use std::collections::BTreeMap;

use buffa::Message;
use pdk_rust_proto::ledare::Pdk;

use relaxed_room::{Bases, DeckPlates, PlateMetal};

use super::*;

fn gf() -> Tech {
    gf_with(|_| {})
}

/// gf180mcuD's rules as `edit` leaves them.
fn gf_with(edit: impl FnOnce(&mut Pdk)) -> Tech {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let mut pdk = Pdk::decode_from_slice(&std::fs::read(file).expect("the descriptor's bytes"))
        .expect("the descriptor decodes");
    edit(&mut pdk);
    Tech::new(pdk).expect("it has layout rules")
}

fn drawn(layer: &str, x0: i64, y0: i64, x1: i64, y1: i64, net: &str) -> Drawn {
    Drawn {
        shape: Shape {
            layer: layer.into(),
            rect: Rect::new(x0, y0, x1, y1),
            net: net.into(),
            relaxed_strip: false,
        },
        source: 0,
        scope: String::new(),
    }
}

/// A line of m3 at the least width, 280 nm, from `x0`, 4 um long
/// (the old relaxed_rules_test.py's `_line`).
fn line(net: &str, x0: i64) -> Drawn {
    drawn("m3", x0, -2000, x0 + 280, 2000, net)
}

fn nets(names: &[&str]) -> HashSet<String> {
    names.iter().map(|n| n.to_string()).collect()
}

/// Every order of `0..n`.
fn permutations(n: usize) -> Vec<Vec<usize>> {
    if n == 0 {
        return vec![vec![]];
    }
    let mut found = Vec::new();
    for rest in permutations(n - 1) {
        for at in 0..=rest.len() {
            let mut order = rest.clone();
            order.insert(at, n - 1);
            found.push(order);
        }
    }
    found
}

/// The partner of `lines[0]` among the rest, as the shape and the axis
/// and its centre.
fn partner(tech: &Tech, lines: &[Drawn], matched: &[&str]) -> Option<(Shape, Axis, i64)> {
    let matched = nets(matched);
    let pool = Pool::new(lines, &(1..lines.len()).collect::<Vec<_>>(), &matched);
    parallel_partner(tech, lines, 0, &pool, &matched)
        .expect("an answer")
        .map(|(other, along, center)| (lines[other].shape.clone(), along, center))
}

#[test]
fn the_nearest_matched_line_beside_is_the_partner() {
    let gf = gf();
    let lines = [line("a", 0), line("c", -800), line("b", 600)];
    assert_eq!(
        partner(&gf, &lines, &["b", "c"]),
        Some((line("b", 600).shape, Axis::X, 440))
    );
}

#[test]
fn none_is_where_two_are_as_near_or_none_is_matched() {
    let gf = gf();
    let lines = [line("a", 0), line("b", -600), line("c", 600)];
    assert_eq!(partner(&gf, &lines, &["b", "c"]), None);
    assert_eq!(partner(&gf, &[line("a", 0), line("c", 600)], &["b"]), None);
}

#[test]
fn lines_too_far_apart_or_unalike_are_no_partners() {
    let gf = gf();
    for other in [
        line("b", 280 + 3 * 280 + 5),
        drawn("m3", 600, -2000, 880, 0, "b"),
        drawn("m2", 600, -2000, 880, 2000, "b"),
    ] {
        assert_eq!(
            partner(&gf, &[line("a", 0), other.clone()], &["b"]),
            None,
            "{other:?}"
        );
    }
}

#[test]
fn a_group_reaches_beside_and_through_mirror_images_in_any_order() {
    let gf = gf();
    let (a, b, c, far) = (
        line("a", -1080),
        line("b", -140),
        line("c", 800),
        line("d", 2500),
    );
    let images: HashMap<String, String> = [("a", "c"), ("c", "a")]
        .into_iter()
        .map(|(n, i)| (n.to_string(), i.to_string()))
        .collect();
    let bbox = Rect::new(-3000, -3000, 3000, 3000);
    let given = [a.clone(), b.clone(), c.clone(), far];
    // Each order of the four, as the Python's test took each permutation.
    let orders = permutations(given.len());
    assert_eq!(orders.len(), 24);
    for order in orders {
        let lines: Vec<Drawn> = order.iter().map(|&i| given[i].clone()).collect();
        let matched = nets(&["a", "b", "c", "d"]);
        let pool = Pool::new(&lines, &(0..lines.len()).collect::<Vec<_>>(), &matched);
        let at = lines.iter().position(|l| *l == b).expect("b is among them");
        let group =
            matched_group(&gf, &lines, at, &pool, &matched, &images, &bbox).expect("an answer");
        let shapes: Vec<&Shape> = group.iter().map(|&i| &lines[i].shape).collect();
        assert_eq!(shapes, [&a.shape, &b.shape, &c.shape], "{order:?}");
    }
}

fn r(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

/// The room of a cell that the scenes draw: its box, and the MIM plates'
/// fields as the old relaxed_rules.py's `capacitor_spacing` and `grown_plates` read
/// them, none where the scene has no capacitor.
fn room(bbox: Rect) -> Room {
    Room {
        bbox,
        least: tech::LeastRows::default(),
        pins: vec![],
        abutting: vec![],
        allowed: vec![],
        checked_abutment: None,
        separations: vec![],
        keep_off: vec![],
        capacitor_bases: Bases::default(),
        allow_min_space: vec![],
        deck_plates: DeckPlates::default(),
        plate_metal: PlateMetal::default(),
        wide_metal: Default::default(),
        checked_sites: Vec::new(),
    }
}

fn kept(layer: &str, rect: Rect, net: &str) -> Kept {
    Kept {
        layer: layer.into(),
        rect,
        net: net.into(),
        relaxed_strip: false,
    }
}

fn images(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(n, i)| (n.to_string(), i.to_string()))
        .collect()
}

fn no_widening(nets: &[&str], why: &str) -> Relaxation {
    Relaxation {
        kind: statements::Relaxed::NoWidening,
        nets: nets.iter().map(|n| n.to_string()).collect(),
        layers: vec![],
        why: why.into(),
        at: vec![],
    }
}

/// A scene: the cell's own shapes in `_in_order`'s order, its nets'
/// mirror images, its matched nets, its `no_widening`, and its room.
struct Scene {
    originals: Vec<Drawn>,
    images: HashMap<String, String>,
    matched: HashSet<String>,
    no_widening: Vec<Relaxation>,
    room: Room,
}

impl Scene {
    fn of(originals: Vec<Drawn>, bbox: Rect) -> Scene {
        Scene {
            originals,
            images: HashMap::new(),
            matched: HashSet::new(),
            no_widening: vec![],
            room: room(bbox),
        }
    }

    fn widths(&self, tech: &Tech) -> Widths {
        self.widen(tech).expect("an answer")
    }

    fn widen(&self, tech: &Tech) -> Result<Widths, Failure> {
        let obstacles: Vec<Kept> = self
            .originals
            .iter()
            .map(|d| kept(&d.shape.layer, d.shape.rect, &d.shape.net))
            .collect();
        widen_lines(
            tech,
            &self.room,
            &self.originals,
            &obstacles,
            &self.images,
            &self.matched,
            &self.no_widening,
        )
    }
}

const BOX: Rect = Rect {
    x0: -3000,
    y0: -3000,
    x1: 3000,
    y1: 3000,
};

/// Each scene's widenings, the line by its place, its strips, its increase
/// and its partiality, and its outcomes, as the old Python gave them.
#[test]
fn the_pass_widens_each_scene_as_the_old_python_did() {
    let gf = gf();
    let ndmy = || drawn("ndmy", -3000, -3000, 3000, 3000, "");
    let w = |line: usize, strips: Vec<Rect>| Widened {
        line,
        strips,
        nm: 30,
        partial: false,
    };
    let o = |line: usize, why: &str| (line, why.to_string());
    // A mirrored pair splits the free width, each its own mirror image
    // (the old relaxed_rules_test.py's WideningTest.test_mirrored_lines_split_the_free_width).
    let mut pair = Scene::of(vec![line("a", -1000), line("b", 720), ndmy()], BOX);
    pair.images = images(&[("a", "b"), ("b", "a")]);
    // A mirrored net without its image stays, which the check explains.
    let mut alone = Scene::of(vec![line("a", -1000), ndmy()], BOX);
    alone.images = images(&[("a", "b"), ("b", "a")]);
    // A matched group of three widens alike, through a mirror image.
    let mut group = Scene::of(
        vec![line("a", -1080), line("b", -140), line("c", 800), ndmy()],
        BOX,
    );
    group.images = images(&[("a", "c"), ("c", "a")]);
    group.matched = nets(&["a", "b", "c"]);
    // A stated line stays, and so does its mirror image, by the statement.
    let mut stated = Scene::of(vec![line("a", -1000), line("b", 720), ndmy()], BOX);
    stated.images = images(&[("a", "b"), ("b", "a")]);
    stated.no_widening = vec![no_widening(&["a"], "matched")];
    // gf180mcuD's MIM unit and a leg of its plate within the reach, another
    // net's m4 up and right of it: the leg widens down, away from it.
    let mut plate = Scene::of(
        vec![
            drawn("capm", 0, 0, 5000, 5000, "top"),
            drawn("m4", -600, -600, 5600, 5600, "bot"),
            drawn("m4", 5600, 2400, 6060, 2680, "bot"),
            drawn("m4", 7255, 2800, 7655, 4800, "o"),
            drawn("ndmy", -5000, -5000, 12000, 10000, ""),
        ],
        r(-5000, -5000, 12000, 10000),
    );
    plate.room.capacitor_bases = Bases::new(vec![(("m4".into(), r(-600, -600, 5600, 5600)), 1200)]);
    plate.room.deck_plates = vec![relaxed_room::Plate {
        layer: "m4".into(),
        space: 1200,
        parts: vec![
            (r(-600, -600, 5600, 5600), r(-1060, -1060, 6060, 6060)),
            (r(5600, 2400, 6060, 2680), r(-1060, -1060, 6060, 6060)),
        ],
    }]
    .into();
    plate.room.plate_metal = vec![
        kept("m4", r(-600, -600, 5600, 5600), "bot"),
        kept("m4", r(5600, 2400, 6060, 2680), "bot"),
        kept("m4", r(7255, 2800, 7655, 4800), "o"),
    ]
    .into();
    let cases: Vec<(&str, Scene, Widths)> = vec![
        (
            "a mirrored pair",
            pair,
            Widths {
                widened: vec![
                    w(
                        0,
                        vec![r(-1015, -2000, -1000, 2000), r(-720, -2000, -705, 2000)],
                    ),
                    w(
                        1,
                        vec![r(1000, -2000, 1015, 2000), r(705, -2000, 720, 2000)],
                    ),
                ],
                outcomes: vec![],
            },
        ),
        (
            "a lone line",
            Scene::of(vec![line("a", -140), ndmy()], BOX),
            Widths {
                widened: vec![w(
                    0,
                    vec![r(-155, -2000, -140, 2000), r(140, -2000, 155, 2000)],
                )],
                outcomes: vec![],
            },
        ),
        (
            "a mirrored net without its image",
            alone,
            Widths {
                widened: vec![],
                outcomes: vec![o(0, NO_IMAGE)],
            },
        ),
        (
            "two facing lines",
            Scene::of(vec![line("a", -400), line("b", 120), ndmy()], BOX),
            Widths {
                widened: vec![],
                outcomes: vec![o(0, "no room: b's m3"), o(1, "no room: a's m3")],
            },
        ),
        (
            "a matched group",
            group,
            Widths {
                widened: vec![
                    w(
                        0,
                        vec![r(-1095, -2000, -1080, 2000), r(-800, -2000, -785, 2000)],
                    ),
                    w(
                        1,
                        vec![r(-155, -2000, -140, 2000), r(140, -2000, 155, 2000)],
                    ),
                    w(
                        2,
                        vec![r(785, -2000, 800, 2000), r(1080, -2000, 1095, 2000)],
                    ),
                ],
                outcomes: vec![],
            },
        ),
        (
            "a stated line and its pair",
            stated,
            Widths {
                widened: vec![],
                outcomes: vec![o(0, STATED), o(1, UNIT_STATED)],
            },
        ),
        (
            "two lines at the least space",
            Scene::of(vec![line("a", -140), line("b", 420), ndmy()], BOX),
            Widths {
                widened: vec![],
                outcomes: vec![o(0, "no room: b's m3"), o(1, "no room: a's m3")],
            },
        ),
        (
            "a leg of the MIM plate",
            plate,
            Widths {
                widened: vec![w(2, vec![r(5600, 2370, 6060, 2400)])],
                outcomes: vec![],
            },
        ),
    ];
    for (name, scene, expected) in cases {
        assert_eq!(scene.widths(&gf), expected, "{name}");
    }
}

/// G13's check of the finished cells of two scenes whose lines stay, with
/// what explains each, as the old Python gave them.
#[test]
fn the_check_explains_each_line_left_with_room_as_the_old_python_did() {
    let gf = gf();
    let lines = [line("a", -1000), line("b", 720)];
    let mut near = Near::new();
    for l in &lines {
        near.add(kept(&l.shape.layer, l.shape.rect, &l.shape.net));
    }
    near.add(kept("ndmy", BOX, ""));
    let check = |lines: &[Drawn], outcomes: &[(Drawn, String)], statements: &[Relaxation]| {
        room_findings(
            &gf,
            &gf,
            &room(BOX),
            lines,
            &[],
            outcomes,
            &near,
            statements,
        )
        .expect("an answer")
    };
    let finding = |line: usize, explained: Explained| Finding {
        line,
        target: 310,
        drawn: 280,
        explained,
    };
    // Its net's mirror image has no line: the pass's outcome explains it.
    assert_eq!(
        check(&lines[..1], &[(lines[0].clone(), NO_IMAGE.into())], &[]),
        [finding(0, Explained::Outcome(NO_IMAGE.into()))]
    );
    // A statement explains its own line, and the outcome its pair's.
    assert_eq!(
        check(
            &lines,
            &[
                (lines[0].clone(), STATED.into()),
                (lines[1].clone(), UNIT_STATED.into())
            ],
            &[no_widening(&["a"], "matched")],
        ),
        [
            finding(0, Explained::Stated("matched".into())),
            finding(1, Explained::Outcome(UNIT_STATED.into())),
        ]
    );
    // A line that another drawing drew isn't the statement's to explain.
    let mut foreign = lines[0].clone();
    foreign.scope = "X1".into();
    assert_eq!(
        check(&[foreign.clone()], &[], &[no_widening(&["a"], "matched")]),
        [finding(0, Explained::Unexplained)]
    );
}

/// Two m3 lines at the least space, 20 um long, of nets a and b.
fn at_least_space() -> Vec<Drawn> {
    vec![
        drawn("m3", 0, 0, 280, 20000, "a"),
        drawn("m3", 560, 0, 840, 20000, "b"),
    ]
}

/// One m3 line, 20 um long, of net a.
fn lone() -> Vec<Drawn> {
    vec![drawn("m3", 0, 0, 280, 20000, "a")]
}

const WIDE: Rect = Rect {
    x0: -50000,
    y0: -50000,
    x1: 50000,
    y1: 50000,
};

/// A grid below 0 steps as Python's `range(delta, 0, -grid)` did, away from
/// 0: a line beside another at the least space has no grid step to take,
/// and the pass ends, where the port grew its additions without end
/// (commit 1f33ff9c9). An extreme grid's split is Python's ints' too, its
/// `//` rounding down. Each answer is the old Python's.
#[test]
fn a_grid_below_zero_ends_as_pythons_range_does() {
    let no_room = vec![(0, "no room".to_string()), (1, "no room".to_string())];
    for grid in [-5, i64::MIN] {
        let tech = gf_with(|pdk| pdk.grid_nm = grid);
        for bbox in [r(0, 0, 840, 20000), WIDE] {
            let found = Scene::of(at_least_space(), bbox).widths(&tech);
            assert!(found.widened.is_empty(), "{grid}");
            assert_eq!(found.outcomes, no_room, "{grid}");
        }
    }
    // A line alone takes the whole figure, which its box hasn't room for.
    let tech = gf_with(|pdk| pdk.grid_nm = -5);
    let found = Scene::of(lone(), r(0, 0, 280, 20000)).widths(&tech);
    assert_eq!(found.outcomes, [(0, "no room: the cell's box".to_string())]);
    // A grid of i64::MIN splits the figure into a half of 2^63, past 64
    // bits, and a strip beside the line that the old Python's `Rect`
    // refused as empty.
    let tech = gf_with(|pdk| pdk.grid_nm = i64::MIN);
    for bbox in [r(0, 0, 280, 20000), WIDE] {
        let found = Scene::of(lone(), bbox).widen(&tech);
        assert!(matches!(found, Err(Failure::Empty(_))), "{bbox:?}");
    }
}

/// m3's space at i64::MAX: a clearance of it and an addition passes 64
/// bits, which Python's ints held, and the room's reach reads the relaxed
/// space, which overflows: the OverflowError of the old Python's
/// `widen_lines` and `full_width_room`, where the port panicked (commit 1f33ff9c9's
/// review). In a box too small for the addition, the box's words come
/// first, as they did.
#[test]
fn a_clearance_past_64_bits_raises_where_python_did() {
    let tech = gf_with(|pdk| {
        let layout = pdk.layout.get_or_insert_default();
        for layer in layout.layers.iter_mut().filter(|l| l.name == "m3") {
            layer.min_space_nm = i64::MAX;
        }
    });
    for lines in [at_least_space(), lone()] {
        let found = Scene::of(lines, WIDE).widen(&tech);
        assert_eq!(found.err(), Some(Failure::Tech(Error::Overflow)));
    }
    let found = Scene::of(lone(), r(0, 0, 280, 20000)).widths(&tech);
    assert_eq!(found.outcomes, [(0, "no room: the cell's box".to_string())]);
    let line = lone().remove(0).shape;
    let mut near = Near::new();
    near.add(kept("m3", line.rect, "a"));
    assert_eq!(
        full_width_room(&tech, &tech, &room(WIDE), &line, &near),
        Err(Failure::Tech(Error::Overflow))
    );
}

/// The probes by shape that `found` makes, and what it gives.
fn probes_of<T>(found: impl FnOnce() -> T) -> (usize, T) {
    PROBES.with(|probes| probes.set(0));
    let given = found();
    (PROBES.with(std::cell::Cell::get), given)
}

/// The units' setup finds a line's equals, its statement's other owners
/// and its mirror image each by a probe of a map by shape, where scans of
/// the candidates made it quadratic (commit 1f33ff9c9: 16,000 lines under one
/// statement took 1.9 s). Of 16,000 lines of one net under one statement,
/// each is probed four times: the pool's, the owners', and the two
/// readings of whether its unit is stated. Of 16,000 lines of a net whose
/// image has none, five times: the pool's, the owners', and one for each of
/// the three mirror axes.
#[test]
fn the_units_setup_probes_each_line_a_fixed_number_of_times() {
    let gf = gf();
    let n: usize = 16_000;
    let lines = || -> Vec<Drawn> {
        (0..n as i64)
            .map(|i| drawn("m3", i * 2000, 0, i * 2000 + 280, 20000, "a"))
            .collect()
    };
    let bbox = r(-1000, -1000, n as i64 * 2000, 21000);
    let mut stated = Scene::of(lines(), bbox);
    stated.no_widening = vec![no_widening(&["a"], "stated")];
    let (probes, found) = probes_of(|| stated.widths(&gf));
    assert!(found.widened.is_empty());
    assert_eq!(found.outcomes.len(), n);
    assert_eq!(probes, 4 * n);
    let mut imaged = Scene::of(lines(), bbox);
    imaged.images = images(&[("a", "b")]);
    let (probes, found) = probes_of(|| imaged.widths(&gf));
    assert!(found.widened.is_empty());
    assert_eq!(found.outcomes.len(), n);
    assert_eq!(probes, 5 * n);
}

// The old relaxed_rules_test.py's `WideningTest`, ported (E-1a): each case's lines,
// on m3 as its `_widen` drew them with the cell's ndmy over its box, in the
// drawing program's canonical order (draw/finishing_relaxed.rs's
// `in_order`, as the old relaxed_rules.py's `_in_order` sorted them), so that the
// cases that permuted the lines' drawing give the pass one input, as they
// gave it the Python's.

/// The old relaxed_rules_test.py's `_widen`: the cell of `lines`, each a net and
/// its m3, within `bbox`, in the canonical order, the scene as `edit`
/// leaves it, and what the pass found.
fn widen_of(
    lines: &[(&str, Rect)],
    bbox: Rect,
    edit: impl FnOnce(&mut Scene),
) -> (Vec<Drawn>, Widths) {
    let mut shapes: Vec<Drawn> = (lines.iter())
        .map(|(net, r)| drawn("m3", r.x0, r.y0, r.x1, r.y1, net))
        .collect();
    shapes.push(drawn("ndmy", bbox.x0, bbox.y0, bbox.x1, bbox.y1, ""));
    in_order(&mut shapes);
    let mut scene = Scene::of(shapes.clone(), bbox);
    edit(&mut scene);
    let found = scene.widths(&gf());
    (shapes, found)
}

/// `shapes` sorted by their layer, rectangle and net, as the drawing
/// program's `in_order` sorts a cell's own shapes, stably.
fn in_order(shapes: &mut [Drawn]) {
    shapes.sort_by(|a, b| {
        let key = |d: &Drawn| {
            let r = d.shape.rect;
            (
                d.shape.layer.clone(),
                r.x0,
                r.y0,
                r.x1,
                r.y1,
                d.shape.net.clone(),
            )
        };
        key(a).cmp(&key(b))
    });
}

/// The old relaxed_rules_test.py's `_strips`: each strip that the pass adds, by its
/// line's net, sorted.
fn strips_of(lines: &[Drawn], found: &Widths) -> Vec<(String, Rect)> {
    let mut strips: Vec<(String, Rect)> = (found.widened.iter())
        .flat_map(|w| {
            w.strips
                .iter()
                .map(move |s| (lines[w.line].shape.net.clone(), *s))
        })
        .collect();
    strips.sort();
    strips
}

/// The old relaxed_rules_test.py's `_reasons`: why each line left isn't widened, by
/// its net.
fn reasons_of(lines: &[Drawn], found: &Widths) -> BTreeMap<String, String> {
    (found.outcomes.iter())
        .map(|(line, why)| (lines[*line].shape.net.clone(), why.clone()))
        .collect()
}

/// The old relaxed_rules_test.py's `_reflected`: `rect` mirrored about x = 0.
fn reflected(rect: Rect) -> Rect {
    r(-rect.x1, rect.y0, -rect.x0, rect.y1)
}

fn reasons(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    (pairs.iter())
        .map(|(net, why)| (net.to_string(), why.to_string()))
        .collect()
}

#[test]
fn a_line_on_the_mirror_axis_takes_its_one_free_side() {
    // WideningTest.test_a_line_on_the_mirror_axis_takes_its_one_free_side.
    let near = r(-900, -2000, -430, 2000);
    for (mirrored, expected) in [
        (false, r(140, -2000, 170, 2000)),
        (true, r(-170, -2000, -140, 2000)),
    ] {
        let other = if mirrored { reflected(near) } else { near };
        let (lines, found) = widen_of(
            &[("a", r(-140, -2000, 140, 2000)), ("a", other)],
            BOX,
            |_| {},
        );
        let added: Vec<Vec<Rect>> = found.widened.iter().map(|w| w.strips.clone()).collect();
        assert_eq!(added, [vec![expected]], "{mirrored}");
        assert_eq!(strips_of(&lines, &found), [("a".to_string(), expected)]);
    }
}

#[test]
fn a_mirror_pair_widens_alike_or_not_at_all() {
    // WideningTest.test_a_mirror_pair_widens_alike_or_not_at_all: b is
    // crowded, a free: neither widens; a, which had room, for want of its
    // image's, b by what stops it, whichever is drawn on which side.
    let given = [
        ("a", r(-1000, -2000, -720, 2000)),
        ("b", r(720, -2000, 1000, 2000)),
        ("c", r(300, -2000, 710, 2000)),
        ("d", r(1010, -2000, 1400, 2000)),
    ];
    for mirrored in [false, true] {
        let lines: Vec<(&str, Rect)> = (given.iter())
            .map(|&(n, rect)| (n, if mirrored { reflected(rect) } else { rect }))
            .collect();
        let (shapes, found) = widen_of(&lines, BOX, |scene| {
            scene.images = images(&[("a", "b"), ("b", "a")]);
        });
        assert!(found.widened.is_empty(), "{mirrored}");
        assert_eq!(
            reasons_of(&shapes, &found),
            reasons(&[
                ("a", "its mirror image has no room for the same addition"),
                ("b", "no room: c's m3")
            ]),
            "{mirrored}"
        );
    }
}

#[test]
fn a_matched_group_of_three_widens_alike_in_every_order() {
    // WideningTest.test_a_matched_group_of_three_widens_alike_in_every_order:
    // three matched lines equally spaced are one group, which splits each
    // line alike, whichever order they were drawn in.
    let routes = [
        ("a", r(-800, -2000, -520, 2000)),
        ("b", r(0, -2000, 280, 2000)),
        ("c", r(800, -2000, 1080, 2000)),
    ];
    let mut expected: Vec<(String, Rect)> = (routes.iter())
        .flat_map(|&(net, rect)| {
            [
                (net.to_string(), r(rect.x0 - 15, rect.y0, rect.x0, rect.y1)),
                (net.to_string(), r(rect.x1, rect.y0, rect.x1 + 15, rect.y1)),
            ]
        })
        .collect();
    expected.sort();
    for order in permutations(3) {
        let lines: Vec<(&str, Rect)> = order.iter().map(|&i| routes[i]).collect();
        let (shapes, found) = widen_of(&lines, BOX, |scene| {
            scene.matched = nets(&["a", "b", "c"]);
        });
        assert_eq!(strips_of(&shapes, &found), expected, "{order:?}");
        assert!(found.outcomes.is_empty(), "{order:?}");
    }
}

#[test]
fn a_matched_group_widens_none_where_one_member_has_no_room() {
    // WideningTest.test_a_matched_group_widens_none_where_one_member_has_no_room.
    let (shapes, found) = widen_of(
        &[
            ("a", r(-800, -2000, -520, 2000)),
            ("b", r(0, -2000, 280, 2000)),
            ("c", r(800, -2000, 1080, 2000)),
            ("d", r(1370, -2000, 2000, 2000)),
        ],
        BOX,
        |scene| scene.matched = nets(&["a", "b", "c"]),
    );
    assert!(found.widened.is_empty());
    let split = "no room to split, as its matched group widens alike: d's m3".to_string();
    assert_eq!(
        reasons_of(&shapes, &found),
        reasons(&[
            ("a", "its matched group has no room for the same addition"),
            ("b", "its matched group has no room for the same addition"),
            ("c", &split)
        ])
    );
}

#[test]
fn a_mirror_pair_and_a_matched_line_beside_it_add_each_strip_once() {
    // WideningTest.test_a_mirror_pair_and_a_matched_line_beside_it_add_each_strip_once:
    // a and c are mirror images, and b, on the axis, is matched with them:
    // one group, each line split once, not a twice, once with c and once
    // with b. The cell's relaxed strips, as the drawing program adds the
    // pass's strips to it (draw/finishing_relaxed/passes.rs), are six, each
    // once.
    let routes = [
        ("a", r(-1080, -2000, -800, 2000)),
        ("b", r(-140, -2000, 140, 2000)),
        ("c", r(800, -2000, 1080, 2000)),
    ];
    for order in permutations(3) {
        let lines: Vec<(&str, Rect)> = order.iter().map(|&i| routes[i]).collect();
        let (shapes, found) = widen_of(&lines, BOX, |scene| {
            scene.images = images(&[("a", "c"), ("c", "a")]);
            scene.matched = nets(&["a", "b", "c"]);
        });
        let mut widened: Vec<&str> = (found.widened.iter())
            .map(|w| shapes[w.line].shape.net.as_str())
            .collect();
        widened.sort();
        assert_eq!(widened, ["a", "b", "c"], "{order:?}");
        let strips: Vec<(String, i64, i64, i64, i64)> = (finished(&shapes, &found).into_iter())
            .filter(|k| k.relaxed_strip)
            .map(|k| (k.layer, k.rect.x0, k.rect.y0, k.rect.x1, k.rect.y1))
            .collect();
        let distinct: BTreeSet<&(String, i64, i64, i64, i64)> = strips.iter().collect();
        assert_eq!(distinct.len(), strips.len(), "{order:?}");
        assert_eq!(strips.len(), 6, "{order:?}");
    }
}

#[test]
fn competing_lines_take_mirror_images_in_either_order() {
    // WideningTest.test_competing_lines_take_mirror_images_in_either_order:
    // two lines 330 nm apart can't both split, which brings them 300 nm
    // apart, under the relaxed 310: neither takes the split, and each then
    // takes its outer side, mirror images, in either order.
    let a = ("a", r(-445, -2000, -165, 2000));
    let b = ("b", r(165, -2000, 445, 2000));
    let expected = vec![
        ("a".to_string(), r(-475, -2000, -445, 2000)),
        ("b".to_string(), r(445, -2000, 475, 2000)),
    ];
    for lines in [[a, b], [b, a]] {
        let (shapes, found) = widen_of(&lines, BOX, |_| {});
        assert_eq!(strips_of(&shapes, &found), expected);
    }
}

#[test]
fn permuting_or_mirroring_the_lines_changes_nothing_but_mirrors() {
    // WideningTest.test_permuting_or_mirroring_the_lines_changes_nothing_but_mirrors:
    // every order of the five lines gives the same strips and outcomes, and
    // the lines mirrored give the strips mirrored.
    let given = [
        ("p", r(-1500, -2000, -1220, 2000)),
        ("q", r(1220, -2000, 1500, 2000)),
        ("a", r(-445, -2000, -165, 2000)),
        ("b", r(165, -2000, 445, 2000)),
        ("s", r(2000, -1000, 2280, 1500)),
    ];
    let pairs = [("p", "q"), ("q", "p")];
    let found_of = |lines: &[(&str, Rect)]| {
        let (shapes, found) = widen_of(lines, BOX, |scene| scene.images = images(&pairs));
        let mut outcomes: Vec<(String, Rect, String)> = (found.outcomes.iter())
            .map(|(line, why)| {
                (
                    shapes[*line].shape.net.clone(),
                    shapes[*line].shape.rect,
                    why.clone(),
                )
            })
            .collect();
        outcomes.sort();
        (strips_of(&shapes, &found), outcomes)
    };
    let orders = permutations(given.len());
    assert_eq!(orders.len(), 120);
    let first = found_of(&given);
    for order in orders {
        let lines: Vec<(&str, Rect)> = order.iter().map(|&i| given[i]).collect();
        assert_eq!(found_of(&lines), first, "{order:?}");
    }
    let mirrored: Vec<(&str, Rect)> = given
        .iter()
        .map(|&(n, rect)| (n, reflected(rect)))
        .collect();
    let mut back: Vec<(String, Rect)> = (found_of(&mirrored).0.into_iter())
        .map(|(net, strip)| (net, reflected(strip)))
        .collect();
    back.sort();
    assert_eq!(back, first.0);
}

#[test]
fn a_wide_neighbour_keeps_its_own_space() {
    // WideningTest.test_a_wide_neighbour_keeps_its_own_space: a 10.1 x 12
    // um plate is wide metal, which GF180MCU keeps 300 nm from other
    // metal: a's step of 20 nm toward it, which the plate's 280 nm least
    // space had let it take, is too near.
    let (shapes, found) = widen_of(
        &[
            ("b", r(-560, 0, -280, 3000)),
            ("a", r(0, 0, 280, 3000)),
            ("plate", r(580, -6000, 10680, 6000)),
        ],
        r(-3000, -7000, 13000, 7000),
        |_| {},
    );
    let widened: Vec<&str> = found
        .widened
        .iter()
        .map(|w| shapes[w.line].shape.net.as_str())
        .collect();
    assert!(!widened.contains(&"a"), "{widened:?}");
}

#[test]
fn a_line_keeps_the_box_and_the_abutment_margin() {
    // WideningTest.test_keeps_the_box_and_the_abutment_margin: a stands the
    // abutment margin from the abutting right edge, 155 nm, half m3's drawn
    // space, so it widens left alone; b, crowded at the drawn space 310 nm
    // from it, leaves it nothing. No strip leaves the box.
    let bbox = r(-2000, -2000, 1000, 2000);
    for crowded in [false, true] {
        let mut lines = vec![("a", r(565, -1500, 845, 1500))];
        if crowded {
            lines.push(("b", r(-100, -1500, 255, 1500)));
        }
        let (shapes, found) = widen_of(&lines, bbox, |scene| {
            scene.room.abutting = vec![Side::Right]
        });
        let added: Vec<Vec<Rect>> = found.widened.iter().map(|w| w.strips.clone()).collect();
        // The Python's `cell.bbox`: the cell's shapes, its box drawn as
        // `_cell` draws it among them, with the strips added, bound the box
        // and no more.
        let rects: Vec<Rect> = (shapes.iter().map(|d| d.shape.rect))
            .chain(added.iter().flatten().copied())
            .collect();
        let bounds = r(
            rects.iter().map(|q| q.x0).min().unwrap(),
            rects.iter().map(|q| q.y0).min().unwrap(),
            rects.iter().map(|q| q.x1).max().unwrap(),
            rects.iter().map(|q| q.y1).max().unwrap(),
        );
        assert_eq!(bounds, bbox, "{crowded}");
        let expected: Vec<Vec<Rect>> = if crowded {
            vec![]
        } else {
            vec![vec![r(535, -1500, 565, 1500)]]
        };
        assert_eq!(added, expected, "{crowded}");
        for strip in added.iter().flatten() {
            assert!(
                bbox.x0 <= strip.x0
                    && strip.x1 <= bbox.x1
                    && bbox.y0 <= strip.y0
                    && strip.y1 <= bbox.y1,
                "{strip:?}"
            );
        }
    }
}

#[test]
fn a_dfm2_pair_takes_the_largest_step_that_fits() {
    // WideningTest.test_a_dfm2_pair_takes_the_largest_step_that_fits: a and
    // b at m3's least space, 280 nm, which a block's `allow_min_space` lets
    // them stand at where the layout draws two nets at the relaxed 310,
    // take the largest grid step that keeps it; at 310 they take the whole
    // figure.
    let stated = Relaxation {
        kind: statements::Relaxed::AllowMinSpace,
        nets: vec!["a".into()],
        layers: vec!["m3".into()],
        why: "a pitch-matched bus".into(),
        at: vec![],
    };
    for (gap, expected) in [(280, 25), (310, 30)] {
        let (shapes, found) = widen_of(
            &[
                ("a", r(0, 0, 280, 3000)),
                ("b", r(280 + gap, 0, 560 + gap, 3000)),
            ],
            r(-2000, -2000, 3000, 5000),
            |scene| scene.room.allow_min_space = vec![stated.clone()],
        );
        let nms: BTreeSet<i64> = found.widened.iter().map(|w| w.nm).collect();
        assert_eq!(nms, BTreeSet::from([expected]), "{gap}");
        let widened: BTreeSet<&str> = found
            .widened
            .iter()
            .map(|w| shapes[w.line].shape.net.as_str())
            .collect();
        assert_eq!(widened, BTreeSet::from(["a", "b"]), "{gap}");
        let why = if expected < 30 {
            reasons(&[
                (
                    "a",
                    "only a smaller grid step had room beside a line at the least space",
                ),
                (
                    "b",
                    "only a smaller grid step had room beside a line at the least space",
                ),
            ])
        } else {
            reasons(&[])
        };
        assert_eq!(reasons_of(&shapes, &found), why, "{gap}");
    }
}

#[test]
fn a_line_without_room_widens_a_supported_stretch() {
    // WideningTest.test_a_line_without_room_widens_a_supported_stretch.
    for (half_gap, expected) in [(600, true), (450, false)] {
        let mut shapes = vec![
            drawn("ndmy", BOX.x0, BOX.y0, BOX.x1, BOX.y1, ""),
            drawn("m3", -140, -2000, 140, 2000, "a"),
            drawn("m3", 140, -2000, 170, -half_gap, "a"),
            drawn("m3", 140, half_gap, 170, 2000, "a"),
            drawn("m3", 450, -2000, 700, -1000, "b"),
            drawn("m3", -700, -half_gap, -450, half_gap, "c"),
        ];
        in_order(&mut shapes);
        let line = (shapes.iter())
            .position(|d| d.shape.rect == r(-140, -2000, 140, 2000))
            .expect("the line");
        let found = Scene::of(shapes.clone(), BOX).widths(&gf());
        let partial: Vec<&Widened> = found.widened.iter().filter(|w| w.line == line).collect();
        assert_eq!(!partial.is_empty(), expected, "{half_gap}");
        if expected {
            assert!(partial[0].partial);
            assert_eq!(partial[0].strips, [r(140, -600, 170, 600)]);
            assert!(found.outcomes.contains(&(
                line,
                "only a stretch between wider metal had room".to_string()
            )));
        }
    }
}

#[test]
fn sky130a_has_no_width_figure() {
    // WideningTest.test_sky130a_has_no_width_figure: sky130A's rules give
    // no relaxed width, by which the drawing program's finishing runs no
    // width pass (draw/finishing_relaxed/passes.rs, where the descriptor
    // gives no `relaxed_line_width_percent`), as the old relaxed_rules.py's
    // `widen_lines` returned at once; the pass itself takes the figure as given.
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("SKY130A").expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let pdk = Pdk::decode_from_slice(&std::fs::read(file).expect("the descriptor's bytes"))
        .expect("the descriptor decodes");
    let sky = Tech::new(pdk).expect("it has layout rules");
    for layer in ["m1", "m2", "m3", "m4", "m5"] {
        assert_eq!(sky.relaxed_width(layer), Ok(None), "{layer}");
    }
}

// The old relaxed_rules_test.py's `RoomTest`, ported (E-1a): what keeps G13's whole
// figure from a line, a's m3, 0 to 280 nm, by the crate's
// `full_width_room`, as the old relaxed_rules.py's called it.

/// RoomTest's line: a's m3 from x = 0 to 280 nm, 3 um long.
fn room_line() -> Shape {
    drawn("m3", 0, 0, 280, 3000, "a").shape
}

/// Whether `line` has room for the whole figure among itself and
/// `shapes`, in `room` (RoomTest's `_room` and the cases'
/// `full_width_room`).
fn has_room(line: &Shape, shapes: &[Shape], room: &Room) -> bool {
    let gf = gf();
    let mut near = Near::new();
    near.add(kept(&line.layer, line.rect, &line.net));
    for s in shapes {
        near.add(kept(&s.layer, s.rect, &s.net));
    }
    full_width_room(&gf, &gf, room, line, &near).expect("an answer")
}

fn shape(layer: &str, rect: Rect, net: &str) -> Shape {
    drawn(layer, rect.x0, rect.y0, rect.x1, rect.y1, net).shape
}

/// The old relaxed_rules.py's `capacitor_spacing`, as the drawing program reads
/// it (`room_of`): each bottom plate under a top plate of `shapes`, with
/// its capacitor's space.
fn capacitor_bases(tech: &Tech, shapes: &[Shape]) -> Bases {
    let viewed: Vec<spacing::Shape> = (shapes.iter())
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect();
    Bases::new(
        spacing::capacitor_spaces(tech, &viewed)
            .into_iter()
            .map(|(i, space)| ((shapes[i].layer.clone(), shapes[i].rect), space)),
    )
}

/// spacing.py's `deck_plates` of `shapes`, as the room reads them
/// (`room_of`).
fn deck_plates_of(tech: &Tech, shapes: &[Shape]) -> Vec<relaxed_room::Plate> {
    let viewed: Vec<spacing::Shape> = (shapes.iter())
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect();
    spacing::deck_plates(tech, &viewed)
        .into_iter()
        .map(|p| relaxed_room::Plate {
            layer: p.layer.to_string(),
            space: p.space,
            parts: p
                .parts
                .iter()
                .map(|(_, part, reach)| (*part, *reach))
                .collect(),
        })
        .collect()
}

#[test]
fn a_line_alone_has_room() {
    // RoomTest.test_a_line_alone_has_room.
    assert!(has_room(&room_line(), &[], &room(BOX)));
}

#[test]
fn another_nets_cuts_under_the_strips_keep_a_line_from_its_room() {
    // RoomTest.test_another_nets_cuts_under_the_strips.
    let cuts = [r(-270, 1000, -10, 1260), r(290, 1000, 550, 1260)];
    let of = |net: &str| -> Vec<Shape> { cuts.iter().map(|&c| shape("via2", c, net)).collect() };
    assert!(has_room(&room_line(), &of("a"), &room(BOX)));
    assert!(!has_room(&room_line(), &of("b"), &room(BOX)));
}

#[test]
fn another_nets_pins_keep_a_line_from_its_room() {
    // RoomTest.test_another_nets_pins.
    let pins = [r(-20, 0, -5, 100), r(285, 0, 300, 100)];
    for (net, expected) in [("a", true), ("b", false)] {
        let mut room = room(BOX);
        room.pins = pins.iter().map(|&p| kept("m3", p, net)).collect();
        assert_eq!(has_room(&room_line(), &[], &room), expected, "{net}");
    }
}

#[test]
fn a_gate_kept_off_keeps_a_line_from_its_room_but_by_its_own_nets() {
    // RoomTest.test_a_gate_kept_off_but_by_its_own_nets.
    let gate = r(-100, 1000, 400, 1500);
    for (nets, expected) in [(vec![], false), (vec!["b"], false), (vec!["a"], true)] {
        let mut room = room(BOX);
        room.keep_off = vec![relaxed_room::KeepOff {
            rect: gate,
            nets: nets.iter().map(|n: &&str| n.to_string()).collect(),
        }];
        assert_eq!(has_room(&room_line(), &[], &room), expected, "{nets:?}");
    }
}

#[test]
fn a_spacing_statement_is_measured_as_its_check_measures() {
    // RoomTest.test_a_spacing_statement_measured_as_its_check_measures: b
    // stands 565 nm from a along x and 300 nm beyond its end, on both
    // sides: twice m3's space, 560, as the statement's check measures it
    // along x or along y, which each way to widen breaks, though the
    // corners stand further apart (Euclidean) than that.
    let b = [
        shape("m3", r(-565 - 280, 3300, -565, 3600), "b"),
        shape("m3", r(280 + 565, 3300, 280 + 565 + 280, 3600), "b"),
    ];
    assert!(has_room(&room_line(), &b, &room(BOX)));
    for (layer, expected) in [("m3", false), ("m2", true)] {
        let mut room = room(BOX);
        room.separations = vec![(("a".into(), "b".into(), layer.into()), 560)];
        assert_eq!(has_room(&room_line(), &b, &room), expected, "{layer}");
    }
}

#[test]
fn a_capacitors_bottom_plate_keeps_its_space() {
    // RoomTest.test_a_capacitor_bottom_plate_keeps_its_space: m4 plates of
    // net bot beside a's m4 keep the capacitor's space only where top
    // plates stand over them.
    let gf = gf();
    let line = shape("m4", r(0, 0, 280, 3000), "a");
    let plates = [
        shape("m4", r(-1210 - 600, -500, -1210, 3500), "bot"),
        shape("m4", r(280 + 1210, -500, 280 + 1210 + 600, 3500), "bot"),
    ];
    let tops: Vec<Shape> = (plates.iter())
        .map(|p| {
            shape(
                "capm",
                r(
                    p.rect.x0 + 100,
                    p.rect.y0 + 100,
                    p.rect.x1 - 100,
                    p.rect.y1 - 100,
                ),
                "top",
            )
        })
        .collect();
    for (with_tops, expected) in [(false, true), (true, false)] {
        let mut shapes = vec![line.clone()];
        shapes.extend(plates.iter().cloned());
        if with_tops {
            shapes.extend(tops.iter().cloned());
        }
        let mut room = room(BOX);
        room.capacitor_bases = capacitor_bases(&gf, &shapes);
        assert_eq!(
            has_room(&line, &shapes[1..], &room),
            expected,
            "{with_tops}"
        );
    }
}

#[test]
fn the_decks_grown_plate_keeps_its_space_from_its_own_net() {
    // RoomTest.test_the_decks_grown_plate_keeps_its_space_from_its_own_net:
    // a 5 um unit, its bottom plate enclosing its top plate by 0.6 um and a
    // leg 0.46 um long below it, whose foot stands where the decks' plate
    // ends, 1.06 um past the top plate (MIMTM.1's virtual plate). A line of
    // the plate's own net 1.21 um below the foot, which another net's metal
    // below keeps from widening down, has no room to widen up within the
    // capacitor's 1.2 um of the plate so grown, though it stands past it;
    // the leg, which the plate's metal grows, has room. Without the grown
    // plates, the line has room.
    let gf = gf();
    let top = shape("capm", r(0, 0, 5000, 5000), "top");
    let plate = shape("m4", r(-600, -600, 5600, 5600), "bot");
    let leg = shape("m4", r(2360, -1060, 2640, -600), "bot");
    let line = shape("m4", r(0, -1060 - 1210 - 280, 4000, -1060 - 1210), "bot");
    let gap = match gf.relaxed_space("m4", None, tech::LeastRows::default()) {
        Ok(Some(space)) => space,
        _ => gf.space("m4", None).expect("m4's space"),
    };
    let below = shape(
        "m4",
        r(0, line.rect.y0 - gap - 300, 4000, line.rect.y0 - gap),
        "c",
    );
    let shapes = vec![top, plate, leg.clone(), line.clone(), below];
    let grown = deck_plates_of(&gf, &shapes);
    assert_eq!(grown.len(), 1);
    let bbox = r(-5000, -5000, 10000, 10000);
    for (plates, expected) in [(vec![], true), (grown.clone(), false)] {
        let mut room = room(bbox);
        room.capacitor_bases = capacitor_bases(&gf, &shapes);
        room.deck_plates = plates.into();
        let others: Vec<Shape> = shapes.iter().filter(|s| **s != line).cloned().collect();
        assert_eq!(has_room(&line, &others, &room), expected);
    }
    let mut room = room(bbox);
    room.deck_plates = grown.into();
    let others: Vec<Shape> = shapes.iter().filter(|s| **s != leg).cloned().collect();
    assert!(has_room(&leg, &others, &room));
}

#[test]
fn a_same_net_notch_keeps_the_layers_space() {
    // RoomTest.test_a_same_net_notch_under_the_layers_space: pieces of a's
    // own net beside it keep m3's least space, 280, not G13's 310: 300 nm
    // away, a still splits; 290 nm away, it leaves a notch however it
    // widens. Another net 300 nm away blocks it.
    let both = |net: &str, gap: i64| {
        vec![
            shape("m3", r(-gap - 300, 0, -gap, 3000), net),
            shape("m3", r(280 + gap, 0, 580 + gap, 3000), net),
        ]
    };
    assert!(has_room(&room_line(), &both("a", 300), &room(BOX)));
    assert!(!has_room(&room_line(), &both("a", 290), &room(BOX)));
    assert!(!has_room(&room_line(), &both("b", 300), &room(BOX)));
}

#[test]
fn corners_are_measured_from_corner_to_corner() {
    // RoomTest.test_corners_are_measured_from_corner_to_corner: a shape
    // beyond a's end, diagonally, is as far as DRC measures, corner to
    // corner: 215 nm along x and 200 along y from a's split is 294 nm,
    // beyond m3's 280 for a's own net; 220 by 220 is 311, beyond G13's 310
    // for another's.
    let same = [
        shape("m3", r(-520, 3200, -230, 3500), "a"),
        shape("m3", r(510, 3200, 800, 3500), "a"),
    ];
    assert!(has_room(&room_line(), &same, &room(BOX)));
    let other = [
        shape("m3", r(-520, 3220, -235, 3500), "b"),
        shape("m3", r(515, 3220, 800, 3500), "b"),
    ];
    assert!(has_room(&room_line(), &other, &room(BOX)));
}

// The old relaxed_rules_test.py's `GrownPlateTest`'s cases of the width pass,
// ported (E-1a): G13 widens lines beside a gf180mcuD MIM unit, 5 um
// square, its bottom plate of net bot enclosing its top plate by 0.6 um,
// and what it adds keeps MIMTM.1's 1.2 um between the plate as the decks
// grow it, 1.06 um past the top plate within the metal that touches it,
// and every other Metal4, whatever its net.

/// GrownPlateTest's reach of the decks' plate past the top plate.
const REACH: i64 = 1060;

/// The old relaxed_rules.py's `grown_plates`, as the drawing program reads them
/// (`room_of`): the decks' plates of `shapes`, and the shapes on a plate's
/// layer within its space of one of its reaches.
fn grown_plates(tech: &Tech, shapes: &[Shape]) -> (Vec<relaxed_room::Plate>, Vec<Kept>) {
    let plates = deck_plates_of(tech, shapes);
    let mut reaches: Vec<(String, Rect)> = Vec::new();
    for plate in &plates {
        // Each reach once, in the order of its parts, as Python's
        // `dict.fromkeys` gave them.
        let mut seen: Vec<Rect> = Vec::new();
        for &(_, reach) in &plate.parts {
            if seen.contains(&reach) {
                continue;
            }
            seen.push(reach);
            reaches.push((
                plate.layer.clone(),
                r(
                    reach.x0 - plate.space,
                    reach.y0 - plate.space,
                    reach.x1 + plate.space,
                    reach.y1 + plate.space,
                ),
            ));
        }
    }
    let metal = (shapes.iter())
        .filter(|s| {
            reaches
                .iter()
                .any(|(l, w)| s.layer == *l && s.rect.overlaps(w))
        })
        .map(|s| kept(&s.layer, s.rect, &s.net))
        .collect();
    (plates, metal)
}

/// GrownPlateTest's `_widened`: the unit's cell, with `extra` on m4, its
/// ndmy over a box with room around them, widened, and its m4 then, the
/// strips with their lines' nets.
fn widened_beside_plate(extra: &[(Rect, &str)]) -> Vec<Shape> {
    let gf = gf();
    let bbox = r(-5000, -5000, 12000, 10000);
    let mut shapes = vec![
        drawn("ndmy", bbox.x0, bbox.y0, bbox.x1, bbox.y1, ""),
        drawn("capm", 0, 0, 5000, 5000, "top"),
        drawn("m4", -600, -600, 5600, 5600, "bot"),
    ];
    for (rect, net) in extra {
        shapes.push(drawn("m4", rect.x0, rect.y0, rect.x1, rect.y1, net));
    }
    in_order(&mut shapes);
    let plain: Vec<Shape> = shapes.iter().map(|d| d.shape.clone()).collect();
    let mut scene = Scene::of(shapes.clone(), bbox);
    scene.room.capacitor_bases = capacitor_bases(&gf, &plain);
    let (plates, metal) = grown_plates(&gf, &plain);
    scene.room.deck_plates = plates.into();
    scene.room.plate_metal = metal.into();
    let found = scene.widths(&gf);
    let mut m4: Vec<Shape> = plain.into_iter().filter(|s| s.layer == "m4").collect();
    for w in &found.widened {
        let line = &shapes[w.line].shape;
        for strip in &w.strips {
            m4.push(shape(&line.layer, *strip, &line.net));
        }
    }
    m4
}

/// The old relaxed_rules_test.py's `_apart_um`: how far apart two rectangles stand,
/// corner to corner, as DRC measures a space, in nm; 0 where they touch.
fn apart(a: Rect, b: Rect) -> f64 {
    let dx = 0.max(b.x0 - a.x1).max(a.x0 - b.x1) as f64;
    let dy = 0.max(b.y0 - a.y1).max(a.y0 - b.y1) as f64;
    (dx * dx + dy * dy).sqrt()
}

#[test]
fn a_legs_growth_keeps_its_space_from_other_metal() {
    // GrownPlateTest.test_a_legs_growth_keeps_its_space_from_other_metal: a
    // leg of the plate's metal, right of it and within the reach, and
    // another net's metal up and right of it, 1201 nm apart corner to
    // corner: the leg widened 15 nm up stood 1199.6 nm from it.
    let other = r(7255, 2800, 7655, 4800);
    let shapes = widened_beside_plate(&[(r(5600, 2400, 6060, 2680), "bot"), (other, "o")]);
    let leg: Vec<Rect> = (shapes.iter())
        .filter(|s| s.net == "bot" && s.rect.x0 >= 5600)
        .map(|s| s.rect)
        .collect();
    assert!(!leg.is_empty());
    for rect in leg {
        assert!(apart(rect, other) >= 1200.0, "{rect:?}");
    }
}

#[test]
fn a_strip_beside_one_leg_keeps_its_space_from_another() {
    // GrownPlateTest.test_a_strip_beside_one_leg_keeps_its_space_from_another:
    // two long legs of the plate's metal below it, 1.21 um apart, each
    // running on past the reach: a strip that widens one toward the other
    // stood 1.195 um from the other's metal within the reach.
    let shapes = widened_beside_plate(&[
        (r(1000, -3000, 1280, -600), "bot"),
        (r(2490, -3000, 2770, -600), "bot"),
    ]);
    let first: Vec<Rect> = (shapes.iter())
        .filter(|s| s.rect.x1 <= 1300 && s.rect.y1 <= -600)
        .map(|s| s.rect)
        .collect();
    let second: Vec<Rect> = (shapes.iter())
        .filter(|s| 2470 <= s.rect.x0 && s.rect.y1 <= -600)
        .map(|s| s.rect)
        .collect();
    assert!(!first.is_empty() && !second.is_empty());
    let gap =
        second.iter().map(|b| b.x0).min().unwrap() - first.iter().map(|a| a.x1).max().unwrap();
    assert!(gap >= 1200, "{gap}");
}

#[test]
fn one_rounds_strips_keep_the_space_of_the_plate_they_grow() {
    // GrownPlateTest.test_one_rounds_strips_keep_the_space_of_the_plate_they_grow:
    // a long leg of the plate's metal below it, 140 nm in from its side,
    // and a wire of the plate's net right of it, past the plate's side and
    // 100 nm below the reach, 1.229 um from the leg within it: a strip
    // beside either alone keeps 1.2 um, but the two that one round proposed
    // stood 1.199 um apart.
    let wire = r(6685, -3000, 6965, -REACH - 100);
    let shapes = widened_beside_plate(&[(r(5180, -3000, 5460, -600), "bot"), (wire, "bot")]);
    let within = r(-REACH, -REACH, 5000 + REACH, 5000 + REACH);
    let leg: Vec<Rect> = (shapes.iter())
        .filter(|s| {
            5100 <= s.rect.x0 && s.rect.x1 <= 5500 && s.rect.y1 <= -600 && s.rect.overlaps(&within)
        })
        .map(|s| s.rect)
        .collect();
    let wires: Vec<Rect> = shapes
        .iter()
        .filter(|s| s.rect.x0 >= 6600)
        .map(|s| s.rect)
        .collect();
    assert!(!leg.is_empty() && !wires.is_empty());
    for a in &leg {
        let clipped = r(a.x0, a.y0.max(within.y0), a.x1, a.y1);
        for b in &wires {
            assert!(apart(clipped, *b) >= 1200.0, "{a:?} {b:?}");
        }
    }
}

// The old relaxed_rules_test.py's `OutcomeTest`, ported (E-1a): why the pass leaves
// each line below the whole figure, and G13's check of the finished cell
// (`room_findings`), apart from the pass's pairing.

/// A `no_widening` statement of `nets` on `layers`, every metal where
/// none, for `why`.
fn stated_widths(nets: &[&str], layers: &[&str], why: &str) -> Relaxation {
    Relaxation {
        layers: layers.iter().map(|l| l.to_string()).collect(),
        ..no_widening(nets, why)
    }
}

/// The cell's shapes once the pass has drawn: `shapes`, and each strip of
/// `found`, a relaxed strip of its line's layer and net.
fn finished(shapes: &[Drawn], found: &Widths) -> Vec<Kept> {
    let mut cell: Vec<Kept> = (shapes.iter())
        .map(|d| kept(&d.shape.layer, d.shape.rect, &d.shape.net))
        .collect();
    for w in &found.widened {
        let line = &shapes[w.line].shape;
        for strip in &w.strips {
            cell.push(Kept {
                relaxed_strip: true,
                ..kept(&line.layer, *strip, &line.net)
            });
        }
    }
    cell
}

/// The pass's widenings as the check takes them: each line, its increase
/// and whether only a stretch had room.
fn widened_of(shapes: &[Drawn], found: &Widths) -> Vec<(Shape, i64, bool)> {
    (found.widened.iter())
        .map(|w| (shapes[w.line].shape.clone(), w.nm, w.partial))
        .collect()
}

/// The pass's outcomes as the check takes them: each line and its reason.
fn outcomes_of(shapes: &[Drawn], found: &Widths) -> Vec<(Drawn, String)> {
    (found.outcomes.iter())
        .map(|(line, why)| (shapes[*line].clone(), why.clone()))
        .collect()
}

/// The old relaxed_rules.py's `least_width_lines` of the finished cell, as the
/// Python read `cell.shapes` once the pass had drawn: `shapes`, then each
/// strip of `found`, a relaxed strip of the cell's own, so that the
/// selector reads the strips too.
fn least_lines(shapes: &[Drawn], found: &Widths) -> Vec<Drawn> {
    let mut cell: Vec<Drawn> = shapes.to_vec();
    for w in &found.widened {
        let line = &shapes[w.line].shape;
        for strip in &w.strips {
            cell.push(Drawn {
                shape: Shape {
                    relaxed_strip: true,
                    ..line_shape(&line.layer, *strip, &line.net)
                },
                source: 0,
                scope: String::new(),
            });
        }
    }
    let plain: Vec<Shape> = cell.iter().map(|d| d.shape.clone()).collect();
    (least_width_lines(&gf(), &plain)
        .expect("an answer")
        .into_iter())
    .map(|i| cell[i].clone())
    .collect()
}

fn line_shape(layer: &str, rect: Rect, net: &str) -> Shape {
    Shape {
        layer: layer.into(),
        rect,
        net: net.into(),
        relaxed_strip: false,
    }
}

/// G13's check of the finished cell `cell`, in the old relaxed_rules_test.py's
/// `Room(GF, BOX)`: each finding's line's net and scope, what explains it,
/// and its target and drawn widths.
fn findings_of(
    lines: &[Drawn],
    widened: &[(Shape, i64, bool)],
    outcomes: &[(Drawn, String)],
    cell: &[Kept],
    statements: &[Relaxation],
) -> Vec<(String, String, Explained, i64, i64)> {
    let gf = gf();
    let mut near = Near::new();
    for k in cell {
        near.add(k.clone());
    }
    (room_findings(
        &gf,
        &gf,
        &room(BOX),
        lines,
        widened,
        outcomes,
        &near,
        statements,
    )
    .expect("an answer")
    .into_iter())
    .map(|f| {
        let line = &lines[f.line];
        (
            line.shape.net.clone(),
            line.scope.clone(),
            f.explained,
            f.target,
            f.drawn,
        )
    })
    .collect()
}

#[test]
fn every_line_left_below_has_its_reason() {
    // OutcomeTest.test_every_line_left_below_has_its_reason.
    let (shapes, found) = widen_of(
        &[
            ("p", r(-1500, -2000, -1220, 2000)),
            ("s", r(1800, -2000, 2080, 2000)),
            ("m", r(-2500, -2000, -2220, 2000)),
            ("w", r(2500, -2000, 2780, 2000)),
        ],
        BOX,
        |scene| {
            scene.images = images(&[("p", "q"), ("q", "p"), ("w", "v"), ("v", "w")]);
            scene.matched = nets(&["m"]);
            scene.no_widening = vec![stated_widths(&["s"], &["m3"], "measured load")];
        },
    );
    assert!(found.widened.is_empty());
    assert_eq!(
        reasons_of(&shapes, &found),
        reasons(&[
            (
                "p",
                "its net's mirror image has no drawn line to widen alike"
            ),
            ("s", "no_widening"),
            (
                "m",
                "its matched net has no drawn partner line to widen alike"
            ),
            (
                "w",
                "its net's mirror image has no drawn line to widen alike"
            )
        ])
    );
}

#[test]
fn a_statement_on_one_of_a_pair_keeps_both() {
    // OutcomeTest.test_a_statement_on_one_of_a_pair_keeps_both.
    let (shapes, found) = widen_of(
        &[
            ("a", r(-1000, -2000, -720, 2000)),
            ("b", r(720, -2000, 1000, 2000)),
        ],
        BOX,
        |scene| {
            scene.images = images(&[("a", "b"), ("b", "a")]);
            scene.no_widening = vec![no_widening(&["a"], "measured load")];
        },
    );
    assert!(found.widened.is_empty());
    assert_eq!(
        reasons_of(&shapes, &found),
        reasons(&[
            ("a", "no_widening"),
            (
                "b",
                "no_widening keeps a line of its mirror pair or matched group"
            )
        ])
    );
}

#[test]
fn a_statement_of_the_cells_leaves_another_drawings_line() {
    // OutcomeTest.test_a_statement_of_the_cells_leaves_another_drawings_line:
    // a line of another drawing's, a `pass_through`'s copy of a placed
    // cell's pin (its scope), isn't the cell's to explain: the cell's
    // statement of its net leaves it to the pass, which widens it where it
    // has room, and the check doesn't take the statement for it, while the
    // cell's own line of the net stays stated.
    let stated = stated_widths(&["a"], &["m3"], "measured load");
    let mut copy = drawn("m3", 0, -2000, 280, 2000, "a");
    copy.scope = "X1".into();
    let mut shapes = vec![
        drawn("ndmy", BOX.x0, BOX.y0, BOX.x1, BOX.y1, ""),
        drawn("m3", -1500, -2000, -1220, 2000, "a"),
        copy.clone(),
    ];
    in_order(&mut shapes);
    let mut scene = Scene::of(shapes.clone(), BOX);
    scene.no_widening = vec![stated.clone()];
    let found = scene.widths(&gf());
    let widened: Vec<&Drawn> = found.widened.iter().map(|w| &shapes[w.line]).collect();
    assert_eq!(widened, [&copy]);
    let outcomes: Vec<(&str, &str)> = (found.outcomes.iter())
        .map(|(line, why)| (shapes[*line].scope.as_str(), why.as_str()))
        .collect();
    assert_eq!(outcomes, [("", "no_widening")]);
    let findings = findings_of(
        &least_lines(&shapes, &found),
        &[],
        &[],
        &finished(&shapes, &found),
        &[stated],
    );
    let got: Vec<(&str, &Explained)> = findings.iter().map(|f| (f.1.as_str(), &f.2)).collect();
    assert_eq!(
        got,
        [
            ("", &Explained::Stated("measured load".into())),
            ("X1", &Explained::Unexplained)
        ]
    );
}

#[test]
fn coincident_lines_keep_their_own_drawings() {
    // OutcomeTest.test_coincident_lines_keep_their_own_drawings: a line of
    // the cell's own and another drawing's on it, the same metal of one
    // net, whichever the cell drew first: the cell's statement of the net
    // covers its own line alone, so it leaves the metal to the pass, which
    // widens it; and the check takes the outcome of neither line for the
    // other's, as a shape's equality leaves its drawing out.
    let stated = stated_widths(&["a"], &["m3"], "measured load");
    let own = drawn("m3", 0, -2000, 280, 2000, "a");
    let mut copy = own.clone();
    copy.scope = "X1".into();
    for lines in [
        vec![own.clone(), copy.clone()],
        vec![copy.clone(), own.clone()],
    ] {
        let mut shapes = vec![drawn("ndmy", BOX.x0, BOX.y0, BOX.x1, BOX.y1, "")];
        shapes.extend(lines.iter().cloned());
        in_order(&mut shapes);
        let mut scene = Scene::of(shapes.clone(), BOX);
        scene.no_widening = vec![stated.clone()];
        let found = scene.widths(&gf());
        // The widened line by its shape, as the Python compared it: a
        // `Shape`'s equality leaves out its scope.
        let widened: Vec<(&Shape, bool)> = (found.widened.iter())
            .map(|w| (&shapes[w.line].shape, w.partial))
            .collect();
        assert_eq!(widened, [(&own.shape, false)], "{}", lines[0].scope);
        assert!(found.outcomes.is_empty(), "{}", lines[0].scope);
        let cell: Vec<Kept> = (lines.iter())
            .map(|d| kept(&d.shape.layer, d.shape.rect, &d.shape.net))
            .collect();
        let mut findings: Vec<(String, Explained)> = (findings_of(
            &lines,
            &[],
            &[(own.clone(), "no_widening".to_string())],
            &cell,
            std::slice::from_ref(&stated),
        )
        .into_iter())
        .map(|f| (f.1, f.2))
        .collect();
        findings.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            findings,
            [
                (String::new(), Explained::Stated("measured load".into())),
                ("X1".to_string(), Explained::Unexplained)
            ],
            "{}",
            lines[0].scope
        );
    }
}

#[test]
fn lines_that_want_the_same_room_and_no_other_are_found_with_that_reason() {
    // OutcomeTest.test_lines_that_want_the_same_room_and_no_other: a and b,
    // 330 nm apart, have room to split alone but not both, and, with wide
    // metal beside them, no other way: neither widens, and the check finds
    // each, with that reason.
    let (shapes, found) = widen_of(
        &[
            ("c", r(-1300, -2000, -775, 2000)),
            ("a", r(-445, -2000, -165, 2000)),
            ("b", r(165, -2000, 445, 2000)),
            ("d", r(775, -2000, 1300, 2000)),
        ],
        BOX,
        |_| {},
    );
    assert!(found.widened.is_empty());
    assert_eq!(
        reasons_of(&shapes, &found),
        reasons(&[
            (
                "a",
                "a facing line wants the same room, and neither takes it"
            ),
            (
                "b",
                "a facing line wants the same room, and neither takes it"
            )
        ])
    );
    let findings = findings_of(
        &least_lines(&shapes, &found),
        &widened_of(&shapes, &found),
        &outcomes_of(&shapes, &found),
        &finished(&shapes, &found),
        &[],
    );
    let got: Vec<(&str, &Explained)> = findings.iter().map(|f| (f.0.as_str(), &f.2)).collect();
    assert_eq!(
        got,
        [
            (
                "a",
                &Explained::Outcome(
                    "a facing line wants the same room, and neither takes it".into()
                )
            ),
            (
                "b",
                &Explained::Outcome(
                    "a facing line wants the same room, and neither takes it".into()
                )
            )
        ]
    );
}

#[test]
fn the_check_finds_a_line_that_the_pass_skips_by_its_pairing() {
    // OutcomeTest.test_the_check_finds_a_line_that_the_pass_skips_by_its_pairing:
    // a paired net's line with no mirror image has room, which the check
    // finds, apart from the pass: the pass's reason explains it, and
    // without one, nothing does, which the sign-off fails.
    let (shapes, found) = widen_of(&[("a", r(-140, -2000, 140, 2000))], BOX, |scene| {
        scene.images = images(&[("a", "b")]);
    });
    assert!(found.widened.is_empty());
    let lines = least_lines(&shapes, &found);
    let (widened, outcomes, cell) = (
        widened_of(&shapes, &found),
        outcomes_of(&shapes, &found),
        finished(&shapes, &found),
    );
    let explained = |outcomes: &[(Drawn, String)], statements: &[Relaxation]| {
        (findings_of(&lines, &widened, outcomes, &cell, statements).into_iter())
            .map(|f| (f.2, f.3, f.4))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        explained(&outcomes, &[]),
        [(
            Explained::Outcome("its net's mirror image has no drawn line to widen alike".into()),
            310,
            280
        )]
    );
    assert_eq!(explained(&[], &[]), [(Explained::Unexplained, 310, 280)]);
    assert_eq!(
        explained(&outcomes, &[no_widening(&["a"], "measured load")]),
        [(Explained::Stated("measured load".into()), 310, 280)]
    );
}

#[test]
fn the_check_skips_widened_lines_and_lines_without_room() {
    // OutcomeTest.test_the_check_skips_widened_lines_and_lines_without_room.
    let (shapes, found) = widen_of(
        &[
            ("a", r(-1500, -2000, -1220, 2000)),
            ("b", r(0, -2000, 280, 2000)),
            ("c", r(-300, -2000, -10, 2000)),
            ("c", r(290, -2000, 600, 2000)),
        ],
        BOX,
        |_| {},
    );
    let widened: Vec<&str> = found
        .widened
        .iter()
        .map(|w| shapes[w.line].shape.net.as_str())
        .collect();
    assert_eq!(widened, ["a"]);
    let findings = findings_of(
        &least_lines(&shapes, &found),
        &widened_of(&shapes, &found),
        &outcomes_of(&shapes, &found),
        &finished(&shapes, &found),
        &[],
    );
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn a_line_beside_a_wide_stub_keeps_the_wide_metal_space() {
    // gf180mcuD m5: a wide plate of net `top` with a narrow stub on its left,
    // and a least-width (440 nm) m5 line of net `bot` 600 nm left of the stub
    // (tight against the 600 nm wide-metal space, well above m5's 506 nm
    // relaxed space). `bot` widens left (away from the stub) instead of right
    // into the stub's 600 nm space; when pinned on the left too, it withholds
    // with `WIDE_STUB_SPACE` and `room_findings` reports no unexplained line.
    let gf = gf();
    let plate = drawn("m5", 0, 0, 12_000, 12_000, "top");
    let stub = drawn("m5", -1_000, 5_000, 0, 6_000, "top");
    let bot = drawn("m5", -2_040, 4_000, -1_600, 7_000, "bot");
    let left_plate = drawn("m5", -15_640, 0, -3_640, 12_000, "other");
    let left_stub = drawn("m5", -3_640, 5_000, -2_640, 6_000, "other");
    let bbox = r(-20_000, -5_000, 15_000, 15_000);

    let to_kept = |orig: &[Drawn]| -> Vec<Kept> {
        orig.iter()
            .map(|d| kept(&d.shape.layer, d.shape.rect, &d.shape.net))
            .collect()
    };

    // Free on the left: widens left (away from the stub) by the full 45 nm.
    let mut free = Scene::of(vec![plate.clone(), stub.clone(), bot.clone()], bbox);
    free.room.wide_metal = to_kept(&free.originals).into();
    let found = free.widths(&gf);
    assert_eq!(found.widened.len(), 1);
    assert_eq!(found.widened[0].strips, [r(-2_085, 4_000, -2_040, 7_000)]);

    // Flanked on both sides by wide stubs at 600 nm (above 506 nm relaxed
    // space): neither side has room -> withheld naming `WIDE_STUB_SPACE`, and
    // `room_findings` sees no room.
    let mut tight = Scene::of(vec![plate, stub, bot, left_plate, left_stub], bbox);
    let obstacles = to_kept(&tight.originals);
    tight.room.wide_metal = obstacles.clone().into();
    let found = tight.widths(&gf);
    assert!(found.widened.is_empty(), "{found:?}");
    assert_eq!(
        found.outcomes,
        [(2, format!("no room: {}", relaxed_room::WIDE_STUB_SPACE))]
    );
    let mut near = Near::new();
    for s in obstacles {
        near.add(s);
    }
    let findings = room_findings(
        &gf,
        &gf,
        &tight.room,
        &[tight.originals[2].clone()],
        &[],
        &[(tight.originals[2].clone(), found.outcomes[0].1.clone())],
        &near,
        &[],
    )
    .expect("room_findings");
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn width_competition_and_mirror_checks_preserve_earlier_round_bridge_connectivity() {
    // Two wide m5 plates on net "p" stand 650 nm apart, each with a 440 nm
    // stub line pinned on its outer side at m5's 600 nm wide-metal space so it
    // widens 45 nm inward. Each strip alone keeps 605 nm >= 600 nm from the
    // opposing piece; together they stand 560 nm apart (>= 510 nm relaxed
    // space, < 600 nm wide-metal space). When an earlier-round bridge joins
    // the two plates in `near` (absent from pre-pass `room.wide_metal`), both
    // `conflict` (competing units) and `attempt_room` (within-unit mirror /
    // partner check) accept the 560 nm gap in both original and reflected
    // orientations; without the bridge, both reject it, and end-to-end
    // `widen_lines` withholds at 560 nm while accepting at 600 nm.
    let gf = gf();
    let to_kept = |orig: &[Drawn]| -> Vec<Kept> {
        orig.iter()
            .map(|d| kept(&d.shape.layer, d.shape.rect, &d.shape.net))
            .collect()
    };
    let make = |rect: Rect, net: &str| drawn("m5", rect.x0, rect.y0, rect.x1, rect.y1, net);
    for reflect in [false, true] {
        let tx = |rect: Rect| {
            if reflect {
                r(-rect.x1, rect.y0, -rect.x0, rect.y1)
            } else {
                rect
            }
        };
        let p1 = make(tx(r(0, 0, 12_000, 12_000)), "p");
        let p2 = make(tx(r(12_650, 0, 24_650, 12_000)), "p");
        let l1 = make(tx(r(11_560, 12_000, 12_000, 15_000)), "p");
        let l2 = make(tx(r(12_650, 12_000, 13_090, 15_000)), "p");
        let q = make(tx(r(10_000, 12_600, 10_960, 15_000)), "q");
        let r_pin = make(tx(r(13_690, 12_600, 14_650, 15_000)), "r");
        let bridge = make(tx(r(12_000, 500, 12_650, 1_500)), "p");
        let bbox = tx(r(-5_000, -5_000, 29_650, 20_000));
        let pre_pass = vec![
            p1.clone(),
            p2.clone(),
            l1.clone(),
            l2.clone(),
            q.clone(),
            r_pin.clone(),
        ];
        let mut test_room = room(bbox);
        test_room.wide_metal = to_kept(&pre_pass).into();
        let mut unbridged_near = Near::new();
        for s in to_kept(&pre_pass) {
            unbridged_near.add(s);
        }
        let mut bridged_near = unbridged_near.clone();
        bridged_near.add(kept("m5", bridge.shape.rect, "p"));

        let s1 = tx(r(12_000, 12_000, 12_045, 15_000));
        let s2 = tx(r(12_605, 12_000, 12_650, 15_000));
        let clearance = i128::from(
            gf.relaxed_space("m5", None, test_room.least)
                .unwrap()
                .unwrap(),
        );

        // 1. Direct `conflict` between two competing units.
        let comp_units = vec![
            Unit {
                lines: vec![2],
                axis: None,
                parallel: false,
                group: false,
            },
            Unit {
                lines: vec![3],
                axis: None,
                parallel: false,
                group: false,
            },
        ];
        let comp_attempts = vec![
            vec![Attempt {
                strips: vec![vec![s1]],
                either: None,
                clearance,
                addition: 45,
                partial: false,
            }],
            vec![Attempt {
                strips: vec![vec![s2]],
                either: None,
                clearance,
                addition: 45,
                partial: false,
            }],
        ];
        let c0 = Choice {
            unit: 0,
            index: 0,
            strips: vec![vec![s1]],
        };
        let c1 = Choice {
            unit: 1,
            index: 0,
            strips: vec![vec![s2]],
        };
        assert_eq!(
            conflict(
                &gf,
                &test_room,
                &pre_pass,
                &comp_units,
                &comp_attempts,
                &c0,
                &c1,
                &bridged_near,
            ),
            Ok(false),
            "bridged conflict must allow (reflect={reflect})"
        );
        assert_eq!(
            conflict(
                &gf,
                &test_room,
                &pre_pass,
                &comp_units,
                &comp_attempts,
                &c0,
                &c1,
                &unbridged_near,
            ),
            Ok(true),
            "unbridged conflict must block (reflect={reflect})"
        );

        // 2. Direct within-unit check (`attempt_room`) for a mirrored pair.
        let mirror_unit = Unit {
            lines: vec![2, 3],
            axis: Some((Axis::X, bbox.x0 + bbox.x1)),
            parallel: false,
            group: false,
        };
        let mirror_attempt = Attempt {
            strips: vec![vec![s1], vec![s2]],
            either: None,
            clearance,
            addition: 45,
            partial: false,
        };
        let (bridged_strips, bridged_why) = attempt_room(
            &gf,
            &test_room,
            &pre_pass,
            &mirror_unit,
            &mirror_attempt,
            &bridged_near,
        )
        .expect("bridged attempt_room");
        assert_eq!(
            (bridged_strips, bridged_why.as_str()),
            (Some(vec![vec![s1], vec![s2]]), ""),
            "bridged mirrored unit must succeed (reflect={reflect})"
        );
        let (unbridged_strips, unbridged_why) = attempt_room(
            &gf,
            &test_room,
            &pre_pass,
            &mirror_unit,
            &mirror_attempt,
            &unbridged_near,
        )
        .expect("unbridged attempt_room");
        assert!(
            unbridged_strips.is_none() && !unbridged_why.is_empty(),
            "unbridged mirrored unit must refuse (reflect={reflect}): {unbridged_why}"
        );

        // 3. End-to-end `widen_lines` competition: without a bridge, `l1` and
        //    `l2` cannot both take the 560 nm gap (< 600 nm) in either
        //    orientation, while moving `p2`/`l2` 40 nm wider (690 nm -> 600 nm
        //    after widening) lets both widen cleanly.
        let mut unbridged = Scene::of(pre_pass, bbox);
        unbridged.room.wide_metal = to_kept(&unbridged.originals).into();
        let found = unbridged.widths(&gf);
        assert!(
            found.widened.is_empty(),
            "unbridged competing lines must not take 560 nm gap (reflect={reflect}): {found:?}"
        );

        let p2_clear = make(tx(r(12_690, 0, 24_690, 12_000)), "p");
        let l2_clear = make(tx(r(12_690, 12_000, 13_130, 15_000)), "p");
        let r_clear = make(tx(r(13_730, 12_600, 14_690, 15_000)), "r");
        let clear_shapes = vec![p1, p2_clear, l1, l2_clear, q, r_clear];
        let mut clear = Scene::of(clear_shapes, tx(r(-5_000, -5_000, 29_690, 20_000)));
        clear.room.wide_metal = to_kept(&clear.originals).into();
        let found = clear.widths(&gf);
        assert_eq!(
            found.widened.len(),
            2,
            "600 nm post-widening gap must allow both (reflect={reflect}): {found:?}"
        );
        assert_eq!(
            relaxed_room::offsets(&found.widened[0].strips[0], &found.widened[1].strips[0]).0,
            600,
            "reflect={reflect}"
        );
    }
}

/// Lines narrower than the layer's relaxed width — not only those at exact
/// `min_width_nm` — widen monotonically up to the relaxed width unless a
/// `no_widening` statement opts them out, and report their actual drawn width
/// in `room_findings`.
#[test]
fn lines_between_least_and_relaxed_width_widen_monotonically() {
    let tech = gf();
    // On gf180mcuD, m5's least width is 440 nm and relaxed width is 485 nm.
    // A 450 nm line widens by 35 nm (split 15 + 20 nm) to 485 nm, with no
    // STEP outcome and no remaining room_findings.
    let mid = vec![drawn("m5", 0, 0, 450, 20_000, "a")];
    let scene = Scene::of(mid.clone(), r(-5_000, -5_000, 10_000, 25_000));
    let found = scene.widths(&tech);
    assert_eq!(found.widened.len(), 1);
    assert_eq!(found.widened[0].nm, 35);
    assert!(!found.widened[0].partial);
    assert!(found.outcomes.is_empty(), "{:?}", found.outcomes);
    let end = finished(&mid, &found);
    let mut near = Near::new();
    for s in &end {
        near.add(s.clone());
    }
    let findings = room_findings(
        &tech,
        &tech,
        &scene.room,
        &least_lines(&mid, &found),
        &widened_of(&mid, &found),
        &outcomes_of(&mid, &found),
        &near,
        &[],
    )
    .expect("room_findings");
    assert!(findings.is_empty(), "{findings:?}");

    // With `no_widening`, the 450 nm line stays at 450 nm and `room_findings`
    // reports `drawn = 450`, `target = 485`, explained by `no_widening`.
    let mut opted_out = Scene::of(mid.clone(), r(-5_000, -5_000, 10_000, 25_000));
    opted_out.no_widening = vec![stated_widths(&["a"], &["m5"], "capacitance")];
    let found = opted_out.widths(&tech);
    assert!(found.widened.is_empty());
    assert_eq!(found.outcomes, [(0, STATED.to_string())]);
    let end = finished(&mid, &found);
    let mut near = Near::new();
    for s in &end {
        near.add(s.clone());
    }
    let findings = room_findings(
        &tech,
        &tech,
        &opted_out.room,
        &least_lines(&mid, &found),
        &widened_of(&mid, &found),
        &outcomes_of(&mid, &found),
        &near,
        &opted_out.no_widening,
    )
    .expect("room_findings");
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].drawn, 450);
    assert_eq!(findings[0].target, 485);
    assert_eq!(
        findings[0].explained,
        Explained::Stated("capacitance".into())
    );

    // A line already at the relaxed width (485 nm on m5) is not selected.
    let relaxed = [drawn("m5", 0, 0, 485, 20_000, "a")];
    let plain: Vec<Shape> = relaxed.iter().map(|d| d.shape.clone()).collect();
    assert!(least_width_lines(&tech, &plain).expect("ok").is_empty());

    // A mirror pair of 450 nm lines widens identically to 485 nm.
    let pair_shapes = vec![
        drawn("m5", -2_000, 0, -1_550, 20_000, "a"),
        drawn("m5", 1_550, 0, 2_000, 20_000, "b"),
    ];
    let mut paired = Scene::of(pair_shapes, r(-5_000, -5_000, 5_000, 25_000));
    paired.images = HashMap::from([("a".into(), "b".into()), ("b".into(), "a".into())]);
    let found = paired.widths(&tech);
    assert_eq!(found.widened.len(), 2);
    assert_eq!(found.widened[0].nm, 35);
    assert_eq!(found.widened[1].nm, 35);
    assert!(found.outcomes.is_empty());

    // A 290 nm m3 wire overlapping a 280 nm m3 via pad on the same net widens
    // both to 310 nm without contesting each other's strips.
    let wire_and_pad = vec![
        drawn("m3", 255, 1095, 545, 2475, "d"),
        drawn("m3", 260, 790, 540, 1690, "d"),
    ];
    let overlap_scene = Scene::of(wire_and_pad, r(-2_000, -2_000, 3_000, 5_000));
    let found = overlap_scene.widths(&tech);
    assert_eq!(found.widened.len(), 2, "{found:?}");
    assert!(found.outcomes.is_empty(), "{:?}", found.outcomes);
    let deltas: HashMap<usize, i64> = found.widened.iter().map(|w| (w.line, w.nm)).collect();
    assert_eq!(deltas.get(&0), Some(&20));
    assert_eq!(deltas.get(&1), Some(&30));
}

#[test]
fn nonrectangular_checked_site_keeps_widening_strips_inside_exact_region() {
    let tech = gf();
    // L-shaped checked m3 site: vertical arm [0, 400] × [0, 2000],
    // horizontal arm [0, 2000] × [0, 400].
    let l_region = physical_interface::Region::from_rects([r(0, 0, 400, 2000), r(0, 0, 2000, 400)])
        .expect("valid L-shape");
    let site = relaxed_room::CheckedSite {
        layer: "m3".into(),
        net: "a".into(),
        region: l_region.clone(),
    };

    // 1. A 280 nm vertical via pad flush against x = 0 (`[0, 280] × [800, 1700]`)
    //    cannot widen to the left past x = 0, so it widens strictly to the right
    //    inside `[0, 400]`.
    let mut flush_scene = Scene::of(
        vec![drawn("m3", 0, 800, 280, 1700, "a")],
        r(-2000, -2000, 4000, 4000),
    );
    flush_scene.room.checked_sites.push(site.clone());
    let found = flush_scene.widths(&tech);
    assert_eq!(found.widened.len(), 1, "{found:?}");
    for strip in &found.widened[0].strips {
        assert!(
            l_region.contains_rect(strip),
            "widening strip {strip:?} must stay inside exact L-shape"
        );
    }

    // 2. A 280 nm vertical pad in a narrow 280 nm arm (`[0, 280] × [0, 2000]`) has
    //    zero room inside the exact checked site on either side: `widen_lines`
    //    declines it with the checked-site blocker and `full_width_room` returns false.
    let tight_l = physical_interface::Region::from_rects([r(0, 0, 280, 2000), r(0, 0, 2000, 280)])
        .expect("valid tight L-shape");
    let mut tight_scene = Scene::of(
        vec![drawn("m3", 0, 800, 280, 1700, "a")],
        r(-2000, -2000, 4000, 4000),
    );
    tight_scene
        .room
        .checked_sites
        .push(relaxed_room::CheckedSite {
            layer: "m3".into(),
            net: "a".into(),
            region: tight_l,
        });
    let tight_found = tight_scene.widths(&tech);
    assert!(
        tight_found.widened.is_empty(),
        "must not widen outside exact L-shape: {tight_found:?}"
    );
    assert_eq!(
        tight_found.outcomes,
        vec![(0, "no room: checked child access site boundary".to_string())]
    );
    let pad_shape = drawn("m3", 0, 800, 280, 1700, "a").shape;
    assert!(
        !has_room(&pad_shape, &[], &tight_scene.room),
        "full_width_room must also respect exact checked site boundary"
    );
}
