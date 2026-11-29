// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The width pass's answers on gf180mcuD's rules, each the old
//! relaxed_rules.py's on the same lines before its port; relaxed_rules_test.py
//! tests the pass through `_core`. The partners' cases are relaxed_rules_test.py's
//! PartnerTest, whose helpers are the crate's alone now.

use buffa::Message;
use pdk_rust_proto::ledare::Pdk;

use relaxed_room::Bases;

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
/// (relaxed_rules_test.py's `_line`).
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
/// fields as relaxed_rules.py's `capacitor_spacing` and `grown_plates` read
/// them, none where the scene has no capacitor.
fn room(bbox: Rect) -> Room {
    Room {
        bbox,
        least: tech::LeastRows::default(),
        pins: vec![],
        abutting: vec![],
        allowed: vec![],
        separations: vec![],
        keep_off: vec![],
        capacitor_bases: Bases::default(),
        least_spaces: vec![],
        deck_plates: vec![],
        plate_metal: vec![],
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

fn least_widths(nets: &[&str], why: &str) -> Relaxation {
    Relaxation {
        kind: statements::Relaxed::LeastWidths,
        nets: nets.iter().map(|n| n.to_string()).collect(),
        layers: vec![],
        why: why.into(),
        at: vec![],
    }
}

/// A scene: the cell's own shapes in `_in_order`'s order, its nets'
/// mirror images, its matched nets, its `least_widths`, and its room.
struct Scene {
    originals: Vec<Drawn>,
    images: HashMap<String, String>,
    matched: HashSet<String>,
    least_widths: Vec<Relaxation>,
    room: Room,
}

impl Scene {
    fn of(originals: Vec<Drawn>, bbox: Rect) -> Scene {
        Scene {
            originals,
            images: HashMap::new(),
            matched: HashSet::new(),
            least_widths: vec![],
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
            &self.least_widths,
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
    // A mirrored pair splits the free width, each its own mirror image.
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
    stated.least_widths = vec![least_widths(&["a"], "matched")];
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
    }];
    plate.room.plate_metal = vec![
        kept("m4", r(-600, -600, 5600, 5600), "bot"),
        kept("m4", r(5600, 2400, 6060, 2680), "bot"),
        kept("m4", r(7255, 2800, 7655, 4800), "o"),
    ];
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
            &[least_widths(&["a"], "matched")],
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
        check(&[foreign.clone()], &[], &[least_widths(&["a"], "matched")]),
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
/// (!1199's review). An extreme grid's split is Python's ints' too, its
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
/// `widen_lines` and `full_width_room`, where the port panicked (!1199's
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
/// the candidates made it quadratic (!1199's review: 16,000 lines under one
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
    stated.least_widths = vec![least_widths(&["a"], "stated")];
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
