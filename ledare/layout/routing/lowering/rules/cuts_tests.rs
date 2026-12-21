// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Matched contacts keep the enclosure figure, the proof's spacing and the
//! whole drawing's shields. Contact fills are derived from small conductor
//! windows, their legal cut centres and the partition between shared vias.

use lowering_rust_proto::ledare::lowering;

#[path = "../testing/request_testing.rs"]
mod request_testing;

#[path = "cuts_contact_tests.rs"]
mod contacts;

use contacts::CONTACT_CASES;

use super::*;
use request_testing::graph::pin::NativeArea;
use request_testing::graph::segment::Direction::{RIGHT, UP};
use request_testing::{junction, pin, segment, via};

fn first(pdk: &str) -> lowering::Request {
    let mut m = request_testing::first(pdk);
    m.graph.get_or_insert_default().orders.clear();
    m
}

fn matched_heads(m: &mut lowering::Request) {
    let head = m.placed.get_or_insert_default().matched_terminals[0].clone();
    m.pins[0].shape = buffa::MessageField::some(head);
    let pb = m.pins[1].shape.get_or_insert_default();
    pb.layer = "m1".into();
    pb.net = "a".into();
}

#[test]
fn a_matched_heads_square_left_empty_is_refused() {
    // Where the head's figure by m1 is half the cut, 130 nm, below 0, or
    // the cut has no size, the square within the head would be empty,
    // refused; at 125 nm below 0 it is 10 nm wide.
    let figures = |figure: i64, size: i64| -> Result<Matched, Error> {
        let mut m = first("gf180mcuD");
        matched_heads(&mut m);
        let rules = m.rules.get_or_insert_default();
        let signoff = rules.signoff.get_or_insert_default();
        let answer = signoff.matched_cuts.get_or_insert_default();
        let Some(pdk_rust_proto::ledare::__buffa::oneof::matched_cuts::Answer::Limits(limits)) =
            answer.answer.as_mut()
        else {
            panic!("gf180mcuD's matched cuts' limits");
        };
        for e in &mut limits.enclosures {
            if e.layer == "m1" {
                e.enclosure_nm = figure;
            }
        }
        for cut in &mut rules.layout.get_or_insert_default().cuts {
            if cut.name == "via1" {
                cut.size_nm = size;
            }
        }
        let req = request_testing::request(&m);
        let tech = Tech::new(req.rules.clone()).expect("its rules");
        let mut nodes = Ordered::new();
        for n in &req.graph.nodes {
            match &n.kind {
                Some(Kind::Pin(p)) => nodes.insert(p.name.clone(), n.clone()),
                Some(Kind::Via(v)) => nodes.insert(v.name.clone(), n.clone()),
                _ => continue,
            };
        }
        matched_vias(&req, &req.graph, &nodes, &req.pins, &tech)
    };
    let (_, within) = figures(-125, 260).expect("a square");
    let squares: Vec<Region> = within.iter().flat_map(|(_, s)| s.clone()).collect();
    assert_eq!(
        squares,
        [Region {
            x0: -5,
            y0: -5,
            x1: 5,
            y1: 5
        }]
    );
    assert_eq!(
        figures(-130, 260).err(),
        Some(Error::Layout(
            "v: its via1 cut held within its pin by -130 nm on every side, the PDK's figure for \
             a matched device's cuts by m1, which leaves no room"
                .into()
        ))
    );
    assert_eq!(
        figures(120, 0).err(),
        Some(Error::Layout(
            "v: its via1 cut 0 nm wide, which no square holds".into()
        ))
    );
}

/// `contact_cuts`' helpers' inputs on gf180mcuD, drawn before the lowering
/// (`base`), and nothing routed.
fn with_base<T>(base: &[Shape], each: impl FnOnce(&Given<'_>) -> T) -> T {
    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).expect("its rules");
    let mut by: HashMap<&str, Vec<&Shape>> = HashMap::new();
    for s in base {
        by.entry(s.layer.as_str()).or_default().push(s);
    }
    let routed = HashMap::new();
    let coordinates: Coordinates = [("$zero".to_string(), 0)].into();
    let kept_off = HashMap::new();
    let given = Given {
        tech: &tech,
        footprints: &[],
        coordinates: &coordinates,
        base: &by,
        routed: &routed,
        kept_off: &kept_off,
    };
    each(&given)
}

fn m1(r: (i64, i64, i64, i64), net: &str) -> Shape {
    Shape::new("m1", Rect::new(r.0, r.1, r.2, r.3), net)
}

#[test]
fn a_matched_vias_join_is_at_least_the_layers_width() {
    // On gf180mcuD, m1 is
    // 230 nm wide at least: metal of the net nearer than m1's space joined,
    // another net's not; a join across m1's width drawn, a grid step less
    // not; and metal that no join closes, or whose join would leave a gap
    // beside metal of the net, refused, metal joined across m1's width
    // kept.
    let rect = |f: &Footprint| {
        f.shape(&[("$zero".to_string(), 0)].into())
            .expect("a shape")
            .rect
    };
    let added = [m1((0, 0, 500, 500), "n")];
    let base = [
        m1((600, 0, 1100, 500), "n"),
        m1((0, 600, 500, 1100), "other"),
    ];
    let joins = with_base(&base, |given| {
        joined(given, &added, &[]).expect("the joins")
    });
    assert_eq!(
        joins.iter().map(rect).collect::<Vec<_>>(),
        [Rect::new(500, 0, 600, 500)]
    );
    assert_eq!(joins[0].owner, "$matched_join");
    let (width, grid) = (230, 5);
    for (across, joined_there) in [(width, true), (width - grid, false)] {
        let near = [m1((600, 500 - across, 1100, 1000), "n")];
        let joins = with_base(&near, |given| {
            joined(given, &added, &[]).expect("the joins")
        });
        let expected: Vec<Rect> = if joined_there {
            vec![Rect::new(500, 500 - across, 600, 500)]
        } else {
            Vec::new()
        };
        assert_eq!(joins.iter().map(rect).collect::<Vec<_>>(), expected);
    }
    let metal: Metal = [(0, vec![m1((0, 0, 500, 500), "n")])].into();
    let right = m1((600, 0, 1100, 500), "n");
    for (near, refused) in [
        (vec![m1((600, 500 - width + grid, 1100, 1000), "n")], true),
        (vec![right.clone()], false),
        (
            vec![
                right.clone(),
                m1((500 - width, -500, 600 + width, -100), "n"),
            ],
            true,
        ),
    ] {
        let found = with_base(&near, |given| unjoined(given, &metal).expect("the refused"));
        assert_eq!(
            found,
            if refused {
                BTreeSet::from([0])
            } else {
                BTreeSet::new()
            }
        );
    }
}

#[test]
fn a_narrow_track_is_drawn_as_wide_as_the_figure_asks() {
    // A track narrower across than the cut and the
    // figure each side made that wide about the cut's line; a wide one
    // stays.
    let cut = Rect::new(0, 0, 260, 260);
    assert_eq!(
        on_line(&[Rect::new(-1000, -60, 1000, 320)], &cut, 120),
        [Rect::new(-1000, -120, 1000, 380)]
    );
    let wide = Rect::new(-1000, -500, 1000, 760);
    assert_eq!(on_line(&[wide], &cut, 120), [wide]);
}

fn cases(text: &str) -> Vec<(String, Vec<Vec<String>>)> {
    let mut found: Vec<(String, Vec<Vec<String>>)> = Vec::new();
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim_end();
        if line.trim().is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix("== ") {
            found.push((name.trim().to_string(), Vec::new()));
        } else {
            let words = line.split_whitespace().map(String::from).collect();
            found.last_mut().expect("a case's name first").1.push(words);
        }
    }
    found
}

fn number(word: &str) -> i64 {
    word.parse().expect("a number")
}

fn contact_input(lines: &[Vec<String>]) -> ContactInput {
    let pdk = lines
        .iter()
        .find(|w| w[0] == "pdk")
        .map_or("sky130A", |w| w[1].as_str());
    let mut descriptor = request_testing::descriptor(pdk);
    let mut nodes = Vec::new();
    let mut accesses = Vec::new();
    let mut nets: Ordered<String, String> = Ordered::new();
    let mut coordinates: Coordinates = Coordinates::from([("$zero".to_string(), 0)]);
    let mut footprints = Vec::new();
    let mut base = Vec::new();
    let mut around: Ordered<String, Around> = Ordered::new();
    let mut shields = Vec::new();
    let mut correspondences: Vec<request_testing::graph::Correspondence> = Vec::new();
    let mut drawn = false;
    for words in lines {
        let rest = &words[1..];
        match words[0].as_str() {
            "pdk" => {}
            "cut" => {
                let layout = descriptor.layout.get_or_insert_default();
                let cut = layout
                    .cuts
                    .iter_mut()
                    .find(|c| c.name == rest[0])
                    .expect("the cut");
                let value = number(&rest[2]);
                match rest[1].as_str() {
                    "size_nm" => cut.size_nm = value,
                    "space_nm" => cut.space_nm = value,
                    "array_space_nm" => cut.array_space_nm = value,
                    "array_cuts" => cut.array_cuts = i32::try_from(value).expect("a count"),
                    field => panic!("no field {field}"),
                }
            }
            "enclosure" => {
                let layout = descriptor.layout.get_or_insert_default();
                let rule = layout
                    .rules
                    .iter_mut()
                    .find(|r| r.layer == rest[0] && r.other == rest[1])
                    .expect("the rule");
                rule.enclosure_nm = Some(number(&rest[2]));
                rule.end_enclosure_nm = Some(number(&rest[3]));
            }
            "grid" => descriptor.grid_nm = number(&rest[0]),
            "via" => {
                nodes.push(request_testing::via(
                    &rest[0], &rest[1], &rest[2], None, None,
                ));
                nets.insert(rest[0].clone(), rest[3].clone());
            }
            "access" => {
                let pin = format!("p.{}", rest[0]);
                nodes.push(request_testing::pin(
                    &pin,
                    &pin,
                    request_testing::graph::pin::NativeArea::OFF,
                ));
                nets.insert(pin.clone(), String::new());
                accesses.push(request_testing::graph::NativeAccess {
                    name: format!("a.{}", rest[0]),
                    pin,
                    landing: rest[0].clone(),
                    ..Default::default()
                });
            }
            "point" => {
                coordinates.insert(format!("{}.x", rest[0]), number(&rest[1]).into());
                coordinates.insert(format!("{}.y", rest[0]), number(&rest[2]).into());
            }
            "fp" => {
                let (x, y) = match rest.get(7) {
                    Some(point) => (format!("{point}.x"), format!("{point}.y")),
                    None => ("$zero".to_string(), "$zero".to_string()),
                };
                let edge = |k: usize, v: &str| Expr::new(v, number(&rest[k]).into());
                footprints.push(Footprint {
                    owner: rest[0].clone(),
                    layer: rest[1].clone(),
                    net: rest[2].clone(),
                    x0: edge(3, &x),
                    y0: edge(4, &y),
                    x1: edge(5, &x),
                    y1: edge(6, &y),
                    joins: BTreeSet::from([rest[0].clone()]),
                    of: Vec::new(),
                });
            }
            "base" => base.push(Shape::new(
                &rest[0],
                Rect::new(
                    number(&rest[2]),
                    number(&rest[3]),
                    number(&rest[4]),
                    number(&rest[5]),
                ),
                &rest[1],
            )),
            "around" => {
                let by_cut = around.setdefault(rest[0].clone(), Vec::new);
                let at = match by_cut.iter().position(|(c, _)| *c == rest[1]) {
                    Some(at) => at,
                    None => {
                        by_cut.push((rest[1].clone(), Vec::new()));
                        by_cut.len() - 1
                    }
                };
                by_cut[at].1.push((rest[2].clone(), number(&rest[3])));
            }
            "shield" => shields.push(Shielded {
                net: rest[0].clone(),
                by: rest[1].clone(),
            }),
            // A pair of a correspondence, by its name, its transform and
            // the pair's two nodes; the cuts read no centre.
            "pair" => {
                use request_testing::graph::correspondence::Transform;
                let transform = match rest[1].as_str() {
                    "x" => Transform::MIRROR_X,
                    "y" => Transform::MIRROR_Y,
                    "turn" => Transform::HALF_TURN,
                    other => panic!("no transform {other}"),
                };
                let at = match correspondences.iter().position(|c| c.name == rest[0]) {
                    Some(at) => at,
                    None => {
                        correspondences.push(request_testing::graph::Correspondence {
                            name: rest[0].clone(),
                            transform: buffa::EnumValue::from(transform),
                            ..Default::default()
                        });
                        correspondences.len() - 1
                    }
                };
                correspondences[at]
                    .pairs
                    .push(request_testing::graph::Pair {
                        first: rest[2].clone(),
                        second: rest[3].clone(),
                        ..Default::default()
                    });
            }
            "drawn" => drawn = true,
            other => panic!("unknown line {other}"),
        }
    }
    let tech = Tech::new(descriptor).expect("its rules");
    let graph = Graph {
        nodes,
        accesses,
        correspondences,
        ..Default::default()
    };
    // The layout's drawn space between any two nets, which no statement
    // relaxes (`spaces_asked` of no spacing).
    let spaced = drawn.then(|| spacings::spaces_asked(&tech, &[], &[]).expect("the spaces"));
    ContactInput {
        tech,
        graph,
        nets,
        footprints,
        base,
        coordinates,
        around,
        spaced,
        shields,
        pin_landings: Ordered::new(),
    }
}

/// A small contact input, shared by the obstacle, spacing and shield controls.
struct ContactInput {
    tech: Tech,
    graph: Graph,
    nets: Ordered<String, String>,
    footprints: Vec<Footprint>,
    base: Vec<Shape>,
    coordinates: Coordinates,
    around: Ordered<String, Around>,
    spaced: Option<Asked>,
    shields: Vec<Shielded>,
    pin_landings: Ordered<(String, String), PinLanding>,
}

impl ContactInput {
    fn set_window(&mut self, via: &str, window: Shape) {
        let key = (via.to_string(), window.layer.clone());
        self.pin_landings.insert(
            key,
            PinLanding {
                direct: Some(SiteClamp {
                    window: Some(window),
                    region: None,
                }),
                access: Vec::new(),
            },
        );
    }

    fn set_window_region(&mut self, via: &str, window: Shape, region: physical_interface::Region) {
        let key = (via.to_string(), window.layer.clone());
        self.pin_landings.insert(
            key,
            PinLanding {
                direct: Some(SiteClamp {
                    window: Some(window),
                    region: Some(region),
                }),
                access: Vec::new(),
            },
        );
    }

    fn draw(&self) -> Result<Vec<Footprint>, Error> {
        contact_cuts(
            &self.tech,
            &self.graph,
            &self.nets,
            &self.footprints,
            &self.base,
            &self.coordinates,
            &self.around,
            self.spaced.as_ref(),
            &self.shields,
            &self.pin_landings,
        )
    }

    fn shapes(&self, out: &[Footprint]) -> Vec<Shape> {
        out.iter()
            .map(|f| f.shape(&self.coordinates).expect("a shape"))
            .collect()
    }

    fn shield_problems(&self, out: &[Footprint]) -> Vec<String> {
        let drawn = self.shapes(out);
        let shapes: Vec<spacing::Shape<'_>> = self
            .base
            .iter()
            .chain(&drawn)
            .map(|s| spacing::Shape {
                layer: &s.layer,
                net: &s.net,
                rect: s.rect,
            })
            .collect();
        let pins: Vec<statements::Pin<'_>> = shapes
            .iter()
            .filter(|s| self.shields.iter().any(|g| g.by == s.net))
            .map(|s| statements::Pin {
                layer: s.layer,
                net: s.net,
                rect: s.rect,
            })
            .collect();
        statements::unshielded_columns(&self.tech, &shapes, &pins, &self.shields)
            .expect("the shield check")
    }

    fn cuts(&self, out: &[Footprint], owner: &str, layer: &str) -> Vec<Rect> {
        out.iter()
            .filter(|f| f.owner == owner && f.layer == layer)
            .map(|f| f.shape(&self.coordinates).expect("a cut").rect)
            .collect()
    }

    fn metal(&self, out: &[Footprint], net: &str, layer: &str) -> Vec<Rect> {
        self.shapes(out)
            .into_iter()
            .filter(|s| s.net == net && s.layer == layer)
            .map(|s| s.rect)
            .collect()
    }
}

fn input(text: &str) -> ContactInput {
    let lines: Vec<Vec<String>> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.split_whitespace().map(String::from).collect())
        .collect();
    contact_input(&lines)
}

fn named_input(name: &str) -> ContactInput {
    named_input_with(name, "")
}

/// The case named `name` with the lines of `more` after its own, as a via's
/// image and the `pair` that makes it one.
fn named_input_with(name: &str, more: &str) -> ContactInput {
    let (_, mut lines) = cases(CONTACT_CASES)
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("no contact input {name}"));
    lines.extend(
        more.lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| line.split_whitespace().map(String::from).collect()),
    );
    contact_input(&lines)
}

fn fixed(owner: &str, layer: &str, net: &str, r: Rect) -> Footprint {
    placing::fixed(owner, &Shape::new(layer, r, net))
}

const PAD: Rect = Rect {
    x0: -250,
    y0: -250,
    x1: 250,
    y1: 250,
};
const BAR: Rect = Rect {
    x0: -2000,
    y0: -250,
    x1: 2000,
    y1: 250,
};
const TRACK: Rect = Rect {
    x0: -2000,
    y0: -140,
    x1: 2000,
    y1: 140,
};

fn matched_contact() -> ContactInput {
    let mut c = input("pdk gf180mcuD\nvia v m1 m2 n\naround v via1 m1 120\naround v via1 m2 120");
    c.footprints = vec![
        fixed("v", "via1", "n", Rect::new(-130, -130, 130, 130)),
        fixed("v", "m1", "n", PAD),
        fixed("v", "m2", "n", PAD),
        fixed("wire", "m2", "n", BAR),
    ];
    c.base = vec![Shape::new("m1", BAR, "n")];
    c
}

/// Seven centres: (-1560,-1040,-520,0,520,1040,1560), at y=0.
/// The 4000 nm bar leaves 3760 after 120 each end; 260+6*520=3380
/// fits, while 260+7*520=3900 does not. Both 500 nm heights fix y=0.
fn bar_cuts() -> Vec<Rect> {
    (-3..=3)
        .map(|i| Rect::new(i * 520 - 130, -130, i * 520 + 130, 130))
        .collect()
}

#[test]
fn a_narrow_notch_keeps_one_cut_but_a_covered_gap_keeps_seven() {
    let mut c = matched_contact();
    let out = c.draw().expect("the bar");
    assert_eq!(c.cuts(&out, "v", "via1"), bar_cuts());
    // The last cut ends at 1690; 120 of metal gives the right edge 1810.
    // The metal is y=-250..250. This neighbour faces its top across
    // 230-5=225 nm, too narrow for an m1 join, with a 100 nm notch.
    let around = Rect::new(-1810, -250, 1810, 250);
    assert!(c.metal(&out, "n", "m1").contains(&around));
    c.base.push(m1((1810 - 230 + 5, 350, 2810, 850), "n"));
    let out = c.draw().expect("one cut at the notch");
    assert_eq!(c.cuts(&out, "v", "via1"), [Rect::new(-130, -130, 130, 130)]);
    assert_eq!(c.metal(&out, "n", "m1"), [PAD]);

    let cover = m1((-2500, -750, 3310, 1350), "n");
    assert!(cover.rect.contains(&c.base[1].rect));
    // The union with this cover has no notch; a contained rectangle changes
    // neither that union nor the seven places under the unchanged m2 bar.
    c.base.push(cover);
    let covered = c.draw().expect("covered notch");
    assert_eq!(c.cuts(&covered, "v", "via1"), bar_cuts());
    c.base.remove(1);
    assert_eq!(
        c.cuts(&c.draw().expect("the same union"), "v", "via1"),
        bar_cuts()
    );
}

#[test]
fn matched_metal_keeps_least_drawn_and_stated_spacing() {
    let mut c = matched_contact();
    c.footprints[3] = fixed("wire", "m2", "n", TRACK);
    for (bottom, twice, relaxed, keeps) in [
        (540, false, false, false),
        (540, false, true, true),
        (700, false, false, true),
        (700, true, false, false),
        (810, true, false, true),
    ] {
        c.base.truncate(1);
        c.base.push(Shape::new(
            "m2",
            Rect::new(810, bottom, 2000, bottom + 500),
            "other",
        ));
        let spacing = request_testing::graph::Spacing {
            name: "double".into(),
            a: vec!["n".into()],
            b: vec!["other".into()],
            times: 2,
            ..Default::default()
        };
        let least = statements::Relaxation {
            kind: statements::Relaxed::LeastSpaces,
            nets: vec!["other".into()],
            layers: vec!["m2".into()],
            why: "least space".into(),
            at: Vec::new(),
        };
        let spacings = [spacing];
        let relaxations = [least];
        c.spaced = Some(
            spacings::spaces_asked(
                &c.tech,
                if twice { &spacings } else { &[] },
                if relaxed { &relaxations } else { &[] },
            )
            .expect("spacing"),
        );
        let out = c.draw().expect("the spacing control");
        // The enclosing metal reaches y=250, 110 past the track. Gaps
        // 540-250=290, 700-250=450, 810-250=560 straddle least 280,
        // drawn 310 and twice least 560. The remote x end cannot be reached
        // by shrinking only one side: the equally distant end cuts go together.
        assert_eq!(c.cuts(&out, "v", "via1").len() > 1, keeps);
        let metal = c.metal(&out, "n", "m2");
        if keeps {
            assert!(metal.iter().any(|r| r.x1 > 810 && r.y1 == 250));
            let required = if twice {
                560
            } else if relaxed {
                280
            } else {
                310
            };
            for r in metal.iter().filter(|r| r.x1 > 810) {
                assert!(bottom - r.y1 >= required);
            }
        } else {
            assert_eq!(metal, [PAD, TRACK]);
        }
    }
    // With no drawn-space map the layer's 280 nm still applies.
    c.base[1] = Shape::new("m2", Rect::new(600, 540, 2000, 1000), "other");
    c.spaced = Some(Asked::default());
    assert!(c.cuts(&c.draw().expect("least only"), "v", "via1").len() > 1);
}

#[test]
fn two_nets_matched_metal_keeps_the_space_in_both_directions() {
    // Each track has 2500 nm of bar beneath it, hence four cuts at pitch
    // 520. Their enclosing pads face across separation-500: 290 or 310 nm.
    // At 280 both sets remain; at 310 the 290 nm pair reverts, so graph order gives
    // neither net priority. Transposing tests the other spatial direction.
    for (transpose, separation) in [(false, 790), (true, 790), (false, 810), (true, 810)] {
        let turn = |r: Rect| {
            if transpose {
                Rect::new(r.y0, r.x0, r.y1, r.x1)
            } else {
                r
            }
        };
        let mut c = matched_contact();
        c.graph.nodes.push(via("w", "m1", "m2", None, None));
        c.nets.insert("w".into(), "o".into());
        c.around
            .insert("w".into(), c.around.get("v").expect("figures").clone());
        c.footprints.truncate(3);
        for (layer, r) in [
            ("via1", Rect::new(-130, -130, 130, 130)),
            ("m1", PAD),
            ("m2", PAD),
        ] {
            c.footprints
                .push(fixed("w", layer, "o", r.moved(3000, separation)));
        }
        c.footprints.extend([
            fixed("tn", "m2", "n", Rect::new(-500, -140, 4000, 140)),
            fixed(
                "to",
                "m2",
                "o",
                Rect::new(-1000, separation - 140, 3500, separation + 140),
            ),
        ]);
        c.base = vec![
            m1((-500, -250, 2000, 250), "n"),
            m1((1000, separation - 250, 3500, separation + 250), "o"),
        ];
        for f in &mut c.footprints {
            *f = fixed(
                &f.owner,
                &f.layer,
                &f.net,
                turn(f.shape(&c.coordinates).expect("fixed").rect),
            );
        }
        for s in &mut c.base {
            s.rect = turn(s.rect);
        }
        for required in [280, 310] {
            c.spaced = Some(if required == 280 {
                Asked::default()
            } else {
                spacings::spaces_asked(&c.tech, &[], &[]).expect("drawn space")
            });
            let out = c.draw().expect("two nets");
            for owner in ["v", "w"] {
                assert_eq!(
                    c.cuts(&out, owner, "via1").len(),
                    if separation - 500 >= required { 4 } else { 1 }
                );
            }
            let n = c.metal(&out, "n", "m2");
            let o = c.metal(&out, "o", "m2");
            for a in &n {
                for b in &o {
                    let dx = (b.x0 - a.x1).max(a.x0 - b.x1);
                    let dy = (b.y0 - a.y1).max(a.y0 - b.y1);
                    assert!(dx.max(dy) >= required, "{a:?} {b:?}");
                }
            }
        }
    }
}

#[test]
fn the_whole_drawing_preserves_shields_when_safe_pads_join_into_a_column() {
    let mut c = matched_contact();
    c.nets.insert("v".into(), "a".into());
    c.graph.nodes.push(via("w", "m1", "m2", None, None));
    c.nets.insert("w".into(), "a".into());
    c.around
        .insert("w".into(), c.around.get("v").expect("figures").clone());
    c.footprints.clear();
    c.base.clear();
    for (owner, y) in [("v", 0), ("w", 560)] {
        for (layer, r) in [
            ("via1", Rect::new(-130, -130, 130, 130)),
            ("m1", PAD),
            ("m2", PAD),
        ] {
            c.footprints.push(fixed(owner, layer, "a", r.moved(0, y)));
        }
        c.footprints.push(fixed(
            &format!("t{owner}"),
            "m2",
            "a",
            Rect::new(-250, y - 140, 770, y + 140),
        ));
        c.base.push(m1((-250, y - 250, 770, y + 250), "a"));
    }
    c.base.extend([
        Shape::new("m3", Rect::new(-900, -1000, -200, 2000), "vss"),
        Shape::new("m3", Rect::new(680, -1000, 1400, 2000), "vss"),
        Shape::new("m3", Rect::new(100, -1000, 380, 2000), "b"),
    ]);
    let statement = Shielded {
        net: "b".into(),
        by: "vss".into(),
    };
    c.shields = vec![statement.clone()];
    assert!(c.shield_problems(&c.footprints).is_empty());
    c.shields.clear();
    let bare = c.draw().expect("no shield constraint");
    // Available length 1020-2*120=780 is exactly 260+520: centres
    // 0 and 520. Each bounding pad is [-250,770] by [y-250,y+250].
    for (owner, y) in [("v", 0), ("w", 560)] {
        assert_eq!(
            c.cuts(&bare, owner, "via1"),
            [
                Rect::new(-130, y - 130, 130, y + 130),
                Rect::new(390, y - 130, 650, y + 130)
            ]
        );
    }
    c.shields.push(statement);
    let pads = [
        Rect::new(-250, -250, 770, 250),
        Rect::new(-250, 310, 770, 810),
    ];
    for pad in pads {
        let mut one = c.footprints.clone();
        one.push(fixed("pad", "m2", "a", pad));
        assert!(c.shield_problems(&one).is_empty());
    }
    // The 60 nm gap is narrower than m2's space and faces a full 1020 nm
    // width, so the join makes a 1060 nm tall column, y=-250..810, under b.
    assert!(
        c.metal(&bare, "a", "m2")
            .contains(&Rect::new(-250, 250, 770, 310))
    );
    assert_eq!(c.shield_problems(&bare).len(), 1);
    let kept = c.draw().expect("whole drawing shielded");
    assert!(c.shield_problems(&kept).is_empty());
    for owner in ["v", "w"] {
        assert_eq!(c.cuts(&kept, owner, "via1").len(), 1);
    }
}

#[test]
fn shields_shrink_only_the_contact_that_enters_the_window() {
    let mut c = named_input("matched vias that the shields shrink beside one alone");
    let shields = c.shields.clone();
    c.shields.clear();
    let bare = c.draw().expect("unshielded control");
    // Both 4000 nm tracks hold the seven centres -1560..1560 at 520.
    for owner in ["v", "u"] {
        assert_eq!(c.cuts(&bare, owner, "via1").len(), 7);
    }
    c.shields = shields;
    assert!(c.shield_problems(&c.footprints).is_empty());
    assert!(!c.shield_problems(&bare).is_empty());
    let out = c.draw().expect("shielded");
    // v's metal reaches to centre+250. The shield window starts at y=1000;
    // paired removal of ±1560 and ±1040 leaves -520,0,520, reaching 770.
    assert_eq!(
        c.cuts(&out, "v", "via1"),
        [-520, 0, 520].map(|y| Rect::new(-130, y - 130, 130, y + 130))
    );
    assert_eq!(c.cuts(&out, "u", "via1").len(), 7);
    assert!(c.shield_problems(&out).is_empty());
}

/// A request with visible pins and no unrelated placed geometry.
fn small_request(pdk: &str) -> request::Request {
    let mut req = request_testing::request(&first(pdk));
    req.graph = Graph::default();
    req.circuit.module.body = Some(circuit_rust_proto::ledare::module::Body::Netlist(Box::new(
        circuit_rust_proto::ledare::Netlist {
            nets: vec!["a".into(), "b".into(), "vss".into()],
            ..Default::default()
        },
    )));
    req.pins = Ordered::new();
    req.objects = None;
    req.stated.clear();
    req.placed.shapes.clear();
    req.placed.native_rows = None;
    req.placed.matched_terminals.clear();
    req.placed.extent = None;
    req.placed.abutting.clear();
    req.placed.pin_positions = Ordered::new();
    req.placed.frozen = false;
    req
}

fn draw_request(req: &request::Request) -> results::Drawn {
    match passes::first(req, metric::Limits::DEFAULT, &mut traces::Untraced) {
        Ok(passes::Lowered::Drawn(drawn)) => *drawn,
        other => panic!("expected a drawing: {other:?}"),
    }
}

fn one_cut(req: &mut request::Request) {
    req.stated
        .push(statements::Stated::SingleCuts(statements::SingleCuts {
            nets: vec!["a".into()],
            at: vec![],
            why: "one cut's room".into(),
        }));
}

#[test]
fn matched_head_and_row_contacts_enclose_the_cut_and_refuse_a_short_head() {
    for (size, row) in [(500, false), (495, false), (500, true)] {
        let mut req = small_request("gf180mcuD");
        let y = if row { 700 } else { 0 };
        // 260+2*120=500 nm is exactly one cut and its matched enclosure;
        // 495 nm leaves contradictory x bounds. A native row translates
        // that construction by 700 nm: cut [570,830], enclosure [450,950].
        let head = Shape::new("m1", Rect::new(-250, y - 250, size - 250, y + 250), "a");
        req.placed.shapes.push(head.clone());
        if row {
            let mut native = request_testing::request(&first("gf180mcuD"))
                .placed
                .native_rows
                .expect("one empty row");
            native.rows[0].name = "device".into();
            native.rows[0].offset = y;
            native.rows[0].envelope = head.rect;
            native.rows[0].contacts.push(lowered_rows::Contact {
                name: "head".into(),
                shape: head.clone(),
                region: head.rect,
                matched: true,
                upright: false,
                no_cuts: Vec::new(),
                kind: lowered_rows::Kind::Terminal,
                up: None,
                checked_site: None,
                continuable: None,
            });
            native.pins.insert("head".into(), head.clone());
            native.anchors.insert("head".into(), "device".into());
            native.owners.insert(head.clone(), "device".into());
            native.shapes.push(head.clone());
            req.placed.native_rows = Some(native);
        } else {
            req.placed.matched_terminals.insert(head.clone());
        }
        req.pins.insert("head".into(), head.clone());
        req.graph.nodes = vec![
            pin("h", "head", NativeArea::OFF),
            via("v", "m1", "m2", Some("h"), None),
        ];
        one_cut(&mut req);
        let result = passes::first(&req, metric::Limits::DEFAULT, &mut traces::Untraced);
        if size == 495 {
            assert!(
                matches!(result,Err(passes::Stopped::Failed(ref f))
                if matches!(f.as_ref(),failures::Failure::Constraint(_))),
                "{result:?}"
            );
            continue;
        }
        let Ok(passes::Lowered::Drawn(out)) = result else {
            panic!("a 500 nm head fits: {result:?}");
        };
        let cuts: Vec<Rect> = out
            .shapes
            .iter()
            .filter(|(_, s)| s.layer == "via1")
            .map(|(_, s)| s.rect)
            .collect();
        assert_eq!(cuts, [Rect::new(-130, y - 130, 130, y + 130)]);
        assert!(
            head.rect
                .contains(&cuts[0].grown(120, 120).expect("enclosure"))
        );
        // The ordinary 380x280 m2 pad first meets area 144400:
        // ceil(144400/280)=516, rounded symmetrically to 520. Union
        // with the matched 500x500 square is therefore 520x500.
        let pads: Vec<Rect> = out
            .shapes
            .iter()
            .filter(|(o, s)| o == "v" && s.layer == "m2")
            .map(|(_, s)| s.rect)
            .collect();
        assert_eq!(pads, [Rect::new(-260, y - 250, 260, y + 250)]);
    }
}

#[test]
fn strap_branches_and_a_joined_rail_receive_matched_pads_on_their_lowest_metal() {
    for (pdk, marked, joined_rail, native_row) in [
        ("gf180mcuD", true, false, false),
        ("gf180mcuD", true, true, false),
        ("gf180mcuD", false, false, false),
        ("sky130A", true, false, false),
        ("sky130A", true, true, false),
        ("sky130A", true, false, true),
        ("sky130A", true, true, true),
    ] {
        let mut req = small_request(pdk);
        let strap = Shape::new("m1", PAD, "a");
        let rail = Shape::new("m1", PAD.moved(6000, 0), "a");
        req.pins.insert("strap".into(), strap.clone());
        req.pins.insert("rail".into(), rail.clone());
        if native_row {
            let mut native = request_testing::request(&first(pdk))
                .placed
                .native_rows
                .expect("empty native row");
            for (name, shape) in [("strap", strap), ("rail", rail)] {
                native.rows[0].contacts.push(lowered_rows::Contact {
                    name: name.into(),
                    region: shape.rect,
                    shape: shape.clone(),
                    matched: marked && (name == "strap" || joined_rail),
                    upright: false,
                    no_cuts: Vec::new(),
                    kind: lowered_rows::Kind::Terminal,
                    up: None,
                    checked_site: None,
                    continuable: None,
                });
                native.pins.insert(name.into(), shape);
            }
            req.placed.native_rows = Some(native);
        } else {
            if marked {
                req.placed.matched_terminals.insert(strap);
            }
            if marked && joined_rail {
                req.placed.matched_terminals.insert(rail);
            }
        }
        req.graph.nodes = vec![
            pin("p", "strap", NativeArea::OFF),
            pin("p2", "strap", NativeArea::OFF),
            pin("r", "rail", NativeArea::OFF),
            via("a", "m1", "m2", None, None),
            junction("j", "m1", false),
            via("b", "m1", "m2", None, None),
            via("c", "m1", "m2", None, None),
            via("d", "m1", "m3", Some("r"), None),
            via("e", "m1", "m2", Some("p2"), None),
        ];
        req.graph.segments = vec![
            segment("s1", "m1", "a", "j", RIGHT, 0, false),
            segment("s2", "m1", "j", "b", UP, 0, false),
            segment("s3", "m2", "a", "c", RIGHT, 0, false),
        ];
        req.graph
            .accesses
            .push(request_testing::graph::NativeAccess {
                name: "acc".into(),
                pin: "p".into(),
                landing: "a".into(),
                ..Default::default()
            });
        let mut nodes = Ordered::new();
        for n in &req.graph.nodes {
            let name = match n.kind.as_ref().expect("node") {
                Kind::Pin(p) => &p.name,
                Kind::Via(v) => &v.name,
                Kind::Junction(j) => &j.name,
                Kind::Boundary(b) => &b.name,
            };
            nodes.insert(name.clone(), n.clone());
        }
        let tech = Tech::new(req.rules.clone()).expect("rules");
        let (around, _) =
            matched_vias(&req, &req.graph, &nodes, &req.pins, &tech).expect("figures");
        // p -> access a -> m1 junction -> b, and p2 aliases p's metal.
        // c is reached only on m2, so its first m1/m2 cut is ordinary.
        // Adding the rail to that native conductor also holds d's first cut.
        for name in ["a", "b", "c", "d", "e"] {
            // With no matched device, or on a PDK with no matched-cut
            // figure, even a connected branch keeps ordinary pads.
            let held = pdk == "gf180mcuD"
                && marked
                && (matches!(name, "a" | "b" | "e") || name == "d" && joined_rail);
            let stack = devices::primitives::Stack {
                around: around.get(name).cloned().unwrap_or_default(),
                ..Default::default()
            };
            let shapes = devices::primitives::via(
                &tech,
                "m1",
                if name == "d" { "m3" } else { "m2" },
                0,
                0,
                "a",
                &stack,
            )
            .expect("the via drawing");
            if !held {
                let ordinary = devices::primitives::via(
                    &tech,
                    "m1",
                    if name == "d" { "m3" } else { "m2" },
                    0,
                    0,
                    "a",
                    &devices::primitives::Stack::default(),
                )
                .expect("ordinary via");
                assert_eq!(shapes, ordinary, "{pdk} {name}: no matched figure");
            }
            // A first-cut matched pad is 260+2*120=500 on each axis.
            // This applies below AND above the cut. At a named pin (e/d),
            // the native head/rail encloses it below instead of a new pad;
            // a/b, reached along the strap, require their own lower pad.
            // Ordinary m1/m2
            // enclosures (0/60 and 10/60) do not reach 500 on both axes.
            let cut = shapes.iter().find(|s| s.layer == "via1").expect("cut");
            let enclosure = cut.rect.grown(120, 120).expect("matched enclosure");
            for layer in ["m1", "m2"] {
                let pad = shapes.iter().find(|s| s.layer == layer).expect("pad").rect;
                let native_enclosure = layer == "m1" && matches!(name, "d" | "e");
                assert_eq!(
                    pad.width() >= 500 && pad.height() >= 500,
                    held && !native_enclosure,
                    "{pdk} {name} {joined_rail} {layer}"
                );
                if held {
                    // Both native windows are PAD about their via's point;
                    // the rail at x=6000 is translated back for this drawing.
                    let enclosing = if native_enclosure { PAD } else { pad };
                    assert!(
                        enclosing.contains(&enclosure),
                        "{pdk} {name} {joined_rail} {layer}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_entrys_added_contact_metal_keeps_the_proofs_drawn_space() {
    let mut req = small_request("gf180mcuD");
    let head = Shape::new("m1", PAD, "a");
    let other = Shape::new("m2", Rect::new(600, 540, 2000, 1000), "b");
    req.placed.shapes = vec![Shape::new("m1", BAR, "a"), head.clone(), other.clone()];
    req.placed.matched_terminals.insert(head.clone());
    req.pins.insert("head".into(), head);
    req.pins.insert(
        "left".into(),
        Shape::new("m2", Rect::new(-2500, -140, -2220, 140), "a"),
    );
    req.pins.insert(
        "right".into(),
        Shape::new("m2", Rect::new(2220, -140, 2500, 140), "a"),
    );
    req.graph.nodes = vec![
        pin("h", "head", NativeArea::OFF),
        pin("l", "left", NativeArea::OFF),
        pin("r", "right", NativeArea::OFF),
        via("v", "m1", "m2", Some("h"), None),
    ];
    req.graph.segments = vec![
        segment("left_wire", "m2", "l", "v", RIGHT, 0, false),
        segment("right_wire", "m2", "v", "r", RIGHT, 0, false),
    ];
    one_cut(&mut req);
    let out = draw_request(&req);
    // The pin window fixes v at zero. Its pad ends at x=250, 350 nm
    // from b, and the track ends at y=140, 400 nm below b. The proof
    // therefore permits the one-cut drawing. Filled matched metal would
    // face b across 290: it must fall back to that original cut.
    assert_eq!(
        out.shapes.iter().filter(|(_, s)| s.layer == "via1").count(),
        1
    );
    // The track is 280 tall, but matched contact metal is 500 tall. Above
    // it, 540-250=290 is legal at 280 and illegal at the proof's 310.
    // Any added rectangle facing b must therefore keep 310, after the entry
    // has passed its proof's spacings into the contact realization.
    let metal: Vec<&Shape> = out
        .shapes
        .iter()
        .filter(|(_, s)| s.layer == "m2" && s.net == "a")
        .map(|(_, s)| s)
        .collect();
    assert!(!metal.is_empty());
    for s in metal {
        if s.rect.x0 < other.rect.x1 && other.rect.x0 < s.rect.x1 {
            assert!(other.rect.y0 - s.rect.y1 >= 310, "{:?}", s.rect);
        }
    }
}

#[test]
fn shared_conductors_partition_cut_centres_at_the_midpoint_on_both_pdks() {
    for (pdk, size, space, side_low, side_high, end) in [
        ("sky130A", 150, 170, 55, 55, 85),
        ("gf180mcuD", 260, 260, 0, 10, 60),
    ] {
        let mut c = input(&format!("pdk {pdk}\nvia u m1 m2 a\nvia v m1 m2 a"));
        for (owner, x) in [("u", -500), ("v", 500)] {
            c.footprints.push(fixed(
                owner,
                "via1",
                "a",
                Rect::new(x - size / 2, -size / 2, x + size / 2, size / 2),
            ));
        }
        c.footprints.extend([
            fixed(
                "low",
                "m1",
                "a",
                Rect::new(-2000, -size / 2 - side_low, 2000, size / 2 + side_low),
            ),
            fixed(
                "high",
                "m2",
                "a",
                Rect::new(-2000, -size / 2 - side_high, 2000, size / 2 + side_high),
            ),
        ]);
        let pitch = size + space;
        // Original centres -500,+500 have midpoint 0. Left cuts end at
        // -space/2, right cuts start at space/2: centre bounds ±pitch/2.
        // The conductor end gives the other centre bound -2000+end+size/2.
        // SKY: [-1840,-160], six at pitch 320, centred at -1800..-200.
        // GF: [-1810,-260], three at pitch 520, centred at -1555..-515.
        let lo = -2000 + end + size / 2;
        let hi = -pitch / 2;
        let count = (hi - lo) / pitch + 1;
        let start = lo + (hi - lo - (count - 1) * pitch) / 2;
        let left: Vec<i64> = (0..count).map(|i| start + i * pitch).collect();
        let right: Vec<i64> = left.iter().rev().map(|&x| -x).collect();
        for reverse in [false, true] {
            if reverse {
                c.graph.nodes.reverse();
            }
            let out = c.draw().expect("shared conductor");
            let mut all = BTreeSet::new();
            for (owner, expected) in [("u", &left), ("v", &right)] {
                let cuts = c.cuts(&out, owner, "via1");
                let centres: Vec<i64> = cuts.iter().map(Rect::cx).collect();
                assert_eq!(&centres, expected, "{pdk} {owner}");
                for cut in cuts {
                    assert!(all.insert((cut.cx(), cut.cy())), "no duplicate centre");
                    assert_eq!(cut.cy(), 0);
                    if owner == "u" {
                        assert!(cut.x1 <= -space / 2);
                    } else {
                        assert!(cut.x0 >= space / 2);
                    }
                }
            }
        }
    }
}

/// A parent's via3 landing on a child's g pin, as `placing` lands on
/// gf180mcuD: the pin a column at m3's least width, 280 nm, beside which
/// the child's own m3 of the net, the pad of its via2, runs 900 nm wide,
/// and the parent's m4 track running on past the pin both ways.
fn landing_on_a_childs_pin(pin: Rect) -> ContactInput {
    let mut c = input("pdk gf180mcuD\nvia v m3 m4 g");
    c.footprints = vec![
        fixed("v", "via3", "g", Rect::new(-130, -130, 130, 130)),
        fixed("v", "m3", "g", Rect::new(-140, -190, 140, 190)),
        fixed("v", "m4", "g", Rect::new(-190, -140, 190, 140)),
        fixed("track", "m4", "g", Rect::new(-2000, -140, 2000, 140)),
    ];
    c.base = vec![
        Shape::new("m3", pin, "g"),
        Shape::new("m3", Rect::new(-450, -300, 450, 320), "g"),
    ];
    c
}

#[test]
fn a_via_at_a_childs_pin_fills_its_cuts_within_the_pin_alone() {
    let pin = Rect::new(-140, -590, 140, 0);
    let one = Rect::new(-130, -130, 130, 130);
    // Without the pin's window the child's pad beside the pin holds two
    // cuts, neither over the pin, as the fill drew them before.
    let mut c = landing_on_a_childs_pin(pin);
    let out = c.draw().expect("the cuts");
    let cuts = c.cuts(&out, "v", "via3");
    assert_eq!(cuts.len(), 2, "{cuts:?}");
    assert!(cuts.iter().all(|cut| !pin.contains(cut)), "{cuts:?}");
    // Within the pin's window, which holds no second cut, the solved one
    // stays.
    c.set_window("v", Shape::new("m3", pin, "g"));
    let out = c.draw().expect("the cut");
    assert_eq!(c.cuts(&out, "v", "via3"), [one]);
}

#[test]
fn a_via_at_a_wide_pin_fills_cuts_and_their_enclosure_within_it() {
    // A pin wide enough for two cuts across: they stand within it, each
    // with m3's enclosure of via3 on every side.
    let window = Rect::new(-450, -590, 450, 400);
    let mut c = landing_on_a_childs_pin(window);
    c.set_window("v", Shape::new("m3", window, "g"));
    let out = c.draw().expect("the cuts");
    let cuts = c.cuts(&out, "v", "via3");
    assert_eq!(cuts.len(), 2, "{cuts:?}");
    let (sides, ends) = sides_and_ends(&c.tech, "m3", "via3").expect("the rule");
    let enclosure = sides.max(ends);
    for cut in &cuts {
        let enclosed = cut.grown(enclosure, enclosure).expect("a rectangle");
        assert!(window.contains(&enclosed), "{enclosed:?} beyond {window:?}");
    }
}

#[test]
fn a_stacked_via_fills_its_first_cut_whatever_its_pins_window_above() {
    // An m1 to m3 via landing on an m3 terminal from below, as a procedural
    // layout's may: its first cut is via1, between m1 and m2, which the
    // pin's window on m3 doesn't hold, so it fills the m1 bar and the m2
    // pad as a via at no pin does.
    let mut c = input("pdk gf180mcuD\nvia v m1 m3 n");
    c.footprints = vec![
        fixed("v", "via1", "n", Rect::new(-130, -130, 130, 130)),
        fixed("v", "m1", "n", PAD),
        fixed("v", "m2", "n", BAR),
    ];
    c.base = vec![Shape::new("m1", BAR, "n")];
    let free = c.draw().expect("the cuts");
    let filled = c.cuts(&free, "v", "via1");
    assert!(filled.len() >= 2, "{filled:?}");
    c.set_window("v", Shape::new("m3", Rect::new(-140, -140, 140, 140), "n"));
    let out = c.draw().expect("the cuts");
    assert_eq!(c.cuts(&out, "v", "via1"), filled);
}

#[test]
fn a_via_under_a_pin_fills_its_cuts_within_the_pin_above() {
    // A pin right above the cut, the via's top, on sky130A, where m3
    // encloses via2 by more than m2 does: the window holds two cuts side by
    // side by m2's enclosure but not by m3's, which the pin's metal, above,
    // must give them, so one cut stays; the metal above it, a child's wide
    // pad beside the pin, would hold two.
    let mut c = input("pdk sky130A\nvia v m2 m3 g");
    let cut = c
        .tech
        .pdk()
        .layout
        .cuts
        .iter()
        .find(|k| k.name == "via2")
        .expect("via2");
    let (size, space) = (cut.size_nm, cut.space_nm);
    let (low_sides, low_ends) = sides_and_ends(&c.tech, "m2", "via2").expect("m2's");
    let (high_sides, high_ends) = sides_and_ends(&c.tech, "m3", "via2").expect("m3's");
    let least = |a: i64, b: i64| a.min(b);
    assert!(least(low_sides, low_ends) < least(high_sides, high_ends));
    // Two cuts across with m2's least enclosure each side, but not m3's;
    // as tall as a cut and the most of either's enclosure both ways.
    let width = 2 * size + space + 2 * least(low_sides, low_ends);
    let height = size + 2 * low_sides.max(low_ends).max(high_sides).max(high_ends);
    let pin = Rect::new(
        -width / 2,
        -height / 2,
        width - width / 2,
        height - height / 2,
    );
    let one = Rect::new(-size / 2, -size / 2, size - size / 2, size - size / 2);
    c.footprints = vec![
        fixed("v", "via2", "g", one),
        fixed("track", "m2", "g", Rect::new(-2000, -height, 2000, height)),
    ];
    c.base = vec![
        Shape::new("m3", pin, "g"),
        Shape::new("m3", Rect::new(-1000, -height, 1000, height), "g"),
    ];
    let free = c.draw().expect("the cuts");
    assert!(c.cuts(&free, "v", "via2").len() >= 2);
    c.set_window("v", Shape::new("m3", pin, "g"));
    let out = c.draw().expect("the cut");
    assert_eq!(c.cuts(&out, "v", "via2"), [one]);
}

#[test]
fn two_landings_on_one_rail_pin_share_it_halfway_after_its_window() {
    // Two vias of one net land on a rail pin, an m2 window 4000 nm long:
    // the rail's metal overhangs its left end, and so does a shorter shape
    // under v1 alone, which sorted after the rail by their left edges and,
    // cut to one edge, sorts before it. Sorted again, v2 finds the rail
    // among v1's shapes, the two share it, and each fills its own side of
    // the line halfway between them, where without the partition v2's cuts
    // would reach v1's, which clash, and both would keep one.
    let window = Rect::new(-2000, -140, 2000, 140);
    let mut c = input("pdk gf180mcuD\nvia v1 m2 m3 s\nvia v2 m2 m3 s");
    c.footprints = vec![
        fixed("v1", "via2", "s", Rect::new(-1130, -130, -870, 130)),
        fixed("v2", "via2", "s", Rect::new(870, -130, 1130, 130)),
        fixed("track", "m3", "s", Rect::new(-2000, -300, 2000, 300)),
    ];
    c.base = vec![
        Shape::new("m2", Rect::new(-3000, -140, 2000, 140), "s"),
        Shape::new("m2", Rect::new(-2500, -140, -500, 140), "s"),
    ];
    for v in ["v1", "v2"] {
        c.set_window(v, Shape::new("m2", window, "s"));
    }
    let out = c.draw().expect("the cuts");
    let (left, right) = (c.cuts(&out, "v1", "via2"), c.cuts(&out, "v2", "via2"));
    assert!(left.len() >= 2 && right.len() >= 2, "{left:?} {right:?}");
    assert!(left.iter().all(|r| r.x1 <= 0), "{left:?}");
    assert!(right.iter().all(|r| r.x0 >= 0), "{right:?}");
}

#[test]
fn a_stacked_via_fills_its_first_cut_within_a_pin_on_its_middle_layer() {
    // An m2 to m4 via at an m3 pin, the metal right above its first cut,
    // via2, though not the via's top: the child's wide m3 pad beside the
    // narrow pin would hold a second cut, which the pin's window, on m3,
    // doesn't, so one cut stays.
    let pin = Rect::new(-140, -300, 140, 300);
    let one = Rect::new(-130, -130, 130, 130);
    let mut c = input("pdk gf180mcuD\nvia v m2 m4 g");
    c.footprints = vec![
        fixed("v", "via2", "g", one),
        fixed("v", "m2", "g", Rect::new(-190, -140, 190, 140)),
        fixed("v", "m3", "g", Rect::new(-140, -190, 140, 190)),
        fixed("track", "m2", "g", Rect::new(-2000, -140, 2000, 140)),
    ];
    c.base = vec![
        Shape::new("m3", pin, "g"),
        Shape::new("m3", Rect::new(-450, -300, 450, 320), "g"),
    ];
    let free = c.draw().expect("the cuts");
    assert!(c.cuts(&free, "v", "via2").len() >= 2);
    c.set_window("v", Shape::new("m3", pin, "g"));
    let out = c.draw().expect("the cut");
    assert_eq!(c.cuts(&out, "v", "via2"), [one]);
}

#[test]
fn matched_vias_walks_same_layer_through_a_top_landing_and_copper_group() {
    // A matched m2 terminal feeds an m2 track (`j1 -> j2`). An m1->m2 via
    // `v_top` lands on that m2 track via its top pad (`on.layer = "m2"`), and
    // joins an m2 copper group with downstream m2->m3 via `v_down`. An m1
    // wire connects `v_top` to `v_m1` on m1. The walk must reach `v_down` on
    // m2 through `v_top`'s upper pad without crossing down into m1 (so
    // `v_top` and `v_m1` receive no matched enclosure).
    let mut req = small_request("gf180mcuD");
    let head = Shape::new("m2", PAD, "a");
    req.pins.insert("head".into(), head.clone());
    req.placed.matched_terminals.insert(head);
    let mut v_top = via("v_top", "m1", "m2", None, Some(("j1", "j2")));
    if let Some(Kind::Via(v)) = &mut v_top.kind {
        v.on.get_or_insert_default().layer = "m2".into();
    }
    req.graph.nodes = vec![
        pin("h", "head", NativeArea::OFF),
        junction("j1", "m2", false),
        junction("j2", "m2", false),
        v_top,
        via("v_down", "m2", "m3", None, None),
        via("v_m1", "m1", "m2", None, None),
    ];
    req.graph.segments = vec![
        segment("lead", "m2", "h", "j1", RIGHT, 0, false),
        segment("track", "m2", "j1", "j2", RIGHT, 0, false),
        segment("low", "m1", "v_top", "v_m1", UP, 0, false),
    ];
    req.graph.copper_groups = vec![request_testing::graph::CopperGroup {
        name: "g".into(),
        net: "a".into(),
        layer: "m2".into(),
        members: vec!["v_top".into(), "v_down".into()],
        ..Default::default()
    }];
    let mut nodes = Ordered::new();
    for n in &req.graph.nodes {
        let name = match n.kind.as_ref().expect("node") {
            Kind::Pin(p) => &p.name,
            Kind::Via(v) => &v.name,
            Kind::Junction(j) => &j.name,
            Kind::Boundary(b) => &b.name,
        };
        nodes.insert(name.clone(), n.clone());
    }
    // Give `via2` a matched enclosure figure on `m2` so `matched_vias` reports
    // any via2 reached on `m2`.
    if let Some(pdk_rust_proto::ledare::matched_cuts::Answer::Limits(limits)) = &mut req
        .rules
        .signoff
        .get_or_insert_default()
        .matched_cuts
        .get_or_insert_default()
        .answer
    {
        limits
            .enclosures
            .push(pdk_rust_proto::ledare::CutEnclosure {
                cut: "via2".into(),
                layer: "m2".into(),
                enclosure_nm: 120,
                ..Default::default()
            });
    }
    let tech = Tech::new(req.rules.clone()).expect("rules");
    let (around, _) = matched_vias(&req, &req.graph, &nodes, &req.pins, &tech).expect("figures");
    assert!(
        around.contains_key("v_down"),
        "expected v_down matched through v_top's upper pad: {around:?}"
    );
    assert!(
        !around.contains_key("v_top") && !around.contains_key("v_m1"),
        "must not leak matched enclosure across cuts to m1: {around:?}"
    );
}

#[test]
fn nonrectangular_l_and_u_sites_clip_cuts_to_exact_region_both_pdks() {
    for (pdk, layer, cut_layer, top_layer) in [
        ("gf180mcuD", "m3", "via3", "m4"),
        ("sky130A", "m3", "via3", "m4"),
    ] {
        let mut c = input(&format!("pdk {pdk}\nvia v {layer} {top_layer} g"));
        let cut = c
            .tech
            .pdk()
            .layout
            .cuts
            .iter()
            .find(|k| k.name == cut_layer)
            .expect("via3 rule");
        let size = cut.size_nm;
        let enc = sides_and_ends(&c.tech, layer, cut_layer).expect("enclosure");
        let e_max = enc.0.max(enc.1);
        let grid = c.tech.grid();
        let snap = |v: i64| ((v + grid - 1) / grid) * grid;
        let arm = snap(size + 2 * e_max + 200);
        let long_span = snap(arm + 2 * (size + cut.space_nm) + 400);

        // L-shaped site on `layer`: horizontal bottom arm [0, long_span] × [0, arm]
        // plus vertical left arm [0, arm] × [0, long_span]. Empty corner: (arm, long_span] × (arm, long_span].
        let l_region = physical_interface::Region::from_rects([
            Rect::new(0, 0, long_span, arm),
            Rect::new(0, 0, arm, long_span),
        ])
        .expect("valid L-shape");
        assert!(!l_region.is_rectangle());
        let l_bounds = l_region.bounds().expect("bounds");

        // Place initial single cut inside the horizontal arm (near left corner)
        // with wide parent top metal covering the ENTIRE bounding box (including
        // the empty upper-right corner!), and child metal covering the whole bbox
        // to prove clipping uses exact `site_region`, NOT just `base` or `window.rect`.
        let cx = snap(e_max + 50);
        let cy = snap(e_max + 50);
        let one_cut = Rect::new(cx, cy, cx + size, cy + size);
        c.footprints = vec![
            fixed("v", cut_layer, "g", one_cut),
            fixed(
                "v",
                layer,
                "g",
                one_cut.grown(e_max, e_max).expect("low pad"),
            ),
            fixed("v", top_layer, "g", l_bounds),
        ];
        // Child base metal covers the whole bounding box, while the exported site
        // is strictly the L-shape.
        c.base = vec![Shape::new(layer, l_bounds, "g")];
        c.set_window_region("v", Shape::new(layer, l_bounds, "g"), l_region.clone());

        let out = c.draw().expect("clipped L-shape cuts");
        let cuts = c.cuts(&out, "v", cut_layer);
        assert!(
            cuts.len() >= 2,
            "{pdk}: L-shape arms should hold at least 2 cuts, got {cuts:?}"
        );
        for placed in &cuts {
            assert!(
                l_region.contains_rect(placed),
                "{pdk}: cut {placed:?} exited exact L-shape region"
            );
            let enclosed_ok = [(enc.0, enc.1), (enc.1, enc.0)]
                .into_iter()
                .any(|(ex, ey)| {
                    placed
                        .grown(ex, ey)
                        .is_ok_and(|r| l_region.contains_rect(&r))
                });
            assert!(
                enclosed_ok,
                "{pdk}: cut {placed:?} lacks valid enclosure inside exact L-shape"
            );
        }

        // Inverted-U site with an empty bottom cavity: verify no filled cut or its
        // enclosure ever enters the cavity.
        let u_w = snap(2 * arm + 800);
        let u_h = snap(arm + 800);
        let u_region = physical_interface::Region::from_rects([
            Rect::new(0, 0, arm, u_h),
            Rect::new(u_w - arm, 0, u_w, u_h),
            Rect::new(0, u_h - arm, u_w, u_h),
        ])
        .expect("valid inverted-U");
        let u_bounds = u_region.bounds().expect("u bounds");
        let cavity = Rect::new(arm, 0, u_w - arm, u_h - arm);
        let u_cx = snap(e_max + 50);
        let u_cy = snap(u_h - arm + e_max + 50);
        let u_one = Rect::new(u_cx, u_cy, u_cx + size, u_cy + size);
        c.footprints = vec![
            fixed("v", cut_layer, "g", u_one),
            fixed("v", layer, "g", u_one.grown(e_max, e_max).expect("u pad")),
            fixed("v", top_layer, "g", u_bounds),
        ];
        c.base = vec![Shape::new(layer, u_bounds, "g")];
        c.set_window_region("v", Shape::new(layer, u_bounds, "g"), u_region.clone());

        let u_out = c.draw().expect("clipped inverted-U cuts");
        let u_cuts = c.cuts(&u_out, "v", cut_layer);
        assert!(
            u_cuts.len() >= 2,
            "{pdk}: inverted-U crossbar should hold at least 2 cuts, got {u_cuts:?}"
        );
        for placed in &u_cuts {
            assert!(
                u_region.contains_rect(placed) && !placed.overlaps(&cavity),
                "{pdk}: cut {placed:?} entered inverted-U cavity"
            );
            let enclosed_ok = [(enc.0, enc.1), (enc.1, enc.0)]
                .into_iter()
                .any(|(ex, ey)| {
                    placed
                        .grown(ex, ey)
                        .is_ok_and(|r| u_region.contains_rect(&r))
                });
            assert!(
                enclosed_ok,
                "{pdk}: cut {placed:?} lacks valid enclosure inside exact inverted-U"
            );
        }
    }
}

#[test]
fn existing_child_cut_in_nonrectangular_site_kept_clear_and_never_counted_twice() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let mut c = input(&format!("pdk {pdk}\nvia v m3 m4 g"));
        let cut = c
            .tech
            .pdk()
            .layout
            .cuts
            .iter()
            .find(|k| k.name == "via3")
            .expect("via3 rule");
        let size = cut.size_nm;
        let space = cut.space_nm;
        let enc = sides_and_ends(&c.tech, "m3", "via3").expect("enclosure");
        let e_max = enc.0.max(enc.1);
        let grid = c.tech.grid();
        let snap = |v: i64| ((v + grid - 1) / grid) * grid;
        let arm = snap(size + 2 * e_max + 40);
        // Horizontal arm fits exactly 2 cuts side by side: one existing child cut
        // on the right half and the parent's initial cut on the left half.
        let horiz_w = snap(2 * size + space + 2 * e_max + 20);
        let vert_h = snap(arm + 400);
        let l_region = physical_interface::Region::from_rects([
            Rect::new(0, 0, horiz_w, arm),
            Rect::new(0, 0, arm, vert_h),
        ])
        .expect("L-shape");
        let bounds = l_region.bounds().expect("bounds");
        let parent_x = snap(e_max + 10);
        let parent_y = snap(e_max + 10);
        let parent_cut = Rect::new(parent_x, parent_y, parent_x + size, parent_y + size);
        let child_x = snap(parent_x + size + space);
        let child_cut = Rect::new(child_x, parent_y, child_x + size, parent_y + size);
        assert!(l_region.contains_rect(&child_cut));

        // Parent top metal only covers the horizontal arm; an existing child cut
        // already occupies the right slot in `base`.
        let horiz_rect = Rect::new(0, 0, horiz_w, arm);
        c.footprints = vec![
            fixed("v", "via3", "g", parent_cut),
            fixed("v", "m3", "g", parent_cut.grown(e_max, e_max).expect("pad")),
            fixed("v", "m4", "g", horiz_rect),
        ];
        c.base = vec![
            Shape::new("m3", horiz_rect, "g"),
            Shape::new("m3", Rect::new(0, 0, arm, vert_h), "g"),
            Shape::new("via3", child_cut, "g"),
        ];
        c.set_window_region("v", Shape::new("m3", bounds, "g"), l_region.clone());

        let out = c.draw().expect("cuts with existing child cut");
        let parent_cuts = c.cuts(&out, "v", "via3");
        // Existing child cut occupies the second slot, so parent must keep only its
        // own 1 cut (never overlapping/duplicating the child cut and never counting
        // the child cut toward parent's count).
        assert_eq!(
            parent_cuts,
            vec![parent_cut],
            "{pdk}: existing child cut must neither be overlapped nor counted twice"
        );
        assert!(
            parent_cuts
                .iter()
                .all(|p| !p.overlaps(&child_cut) && gap(p, &child_cut) >= i128::from(space)),
            "{pdk}: parent cuts must keep spacing from existing child cut"
        );
    }
}

#[test]
fn access_landing_pin_windows_and_site_regions_clip_inside_site_and_skip_when_escaped() {
    for pdk in ["gf180mcuD", "sky130A"] {
        for with_junction in [false, true] {
            let mut c = input(&format!("pdk {pdk}\nvia acc_v m3 m4 sig"));
            if with_junction {
                c.graph.nodes.push(junction("landing_j", "m3", false));
                if let Some(request_testing::graph::Node {
                    kind: Some(request_testing::graph::node::Kind::Via(v)),
                    ..
                }) = c.graph.nodes.first_mut()
                {
                    v.at = Some("landing_j".into());
                }
            }
            let cut = c
                .tech
                .pdk()
                .layout
                .cuts
                .iter()
                .find(|k| k.name == "via3")
                .expect("via3 rule");
            let size = cut.size_nm;
            let enc = sides_and_ends(&c.tech, "m3", "via3").expect("enclosure");
            let e_max = enc.0.max(enc.1);

            let l_region = physical_interface::Region::from_rects([
                Rect::new(0, 0, 440, 2200),
                Rect::new(0, 0, 2200, 440),
            ])
            .expect("L-shape");
            let l_bounds = l_region.bounds().expect("bounds");

            // Wire `acc_v` as an access landing (bare or aliased at `landing_j`)
            // targeting pin `p_l`.
            c.graph.nodes.push(request_testing::graph::Node {
                kind: Some(request_testing::graph::node::Kind::Pin(Box::new(
                    request_testing::graph::Pin {
                        name: "p_l".into(),
                        source: "XL.y".into(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            });
            c.graph.accesses.push(request_testing::graph::NativeAccess {
                name: "acc_l".into(),
                pin: "p_l".into(),
                landing: "acc_v".into(),
                side: buffa::EnumValue::from(request_testing::graph::native_access::Side::DOWN),
                ..Default::default()
            });

            let mut req = small_request(pdk);
            let mut native = request_testing::request(&first(pdk))
                .placed
                .native_rows
                .expect("one empty row");
            native.rows[0].name = "child".into();
            native.rows[0].offset = 0;
            native.rows[0].envelope = l_bounds;
            native.rows[0].contacts.push(lowered_rows::Contact {
                name: "XL.y".into(),
                shape: Shape::new("m3", l_bounds, "sig"),
                region: l_bounds,
                matched: false,
                upright: false,
                no_cuts: Vec::new(),
                kind: lowered_rows::Kind::Terminal,
                up: None,
                checked_site: Some(lowered_rows::SiteInfo {
                    instance: "XL".into(),
                    port: "y".into(),
                    site_key: "sole".into(),
                    region: l_region.clone(),
                }),
                continuable: None,
            });
            req.placed.native_rows = Some(native);

            let mut terminals = Ordered::new();
            terminals.insert("p_l".into(), Shape::new("m3", l_bounds, "sig"));
            let mut pin_sites = Ordered::new();
            pin_sites.insert(
                "p_l".into(),
                lowered_rows::SiteInfo {
                    instance: "XL".into(),
                    port: "y".into(),
                    site_key: "sole".into(),
                    region: l_region.clone(),
                },
            );

            let landings = pin_landings(&req, &c.graph, &terminals, &pin_sites);
            let m3_key = ("acc_v".to_string(), "m3".to_string());
            let landing = landings.get(&m3_key).unwrap_or_else(|| {
                panic!(
                    "{pdk} (junction={with_junction}): pin_landings must resolve access landing \
                     via (acc_v, m3)"
                )
            });
            assert_eq!(landing.access.len(), 1);
            let acc = &landing.access[0];
            assert!(landing.direct.is_none() && acc.window.is_some() && acc.region.is_some());
            c.pin_landings = landings;

            // 1. Landing inside the L-shape with backing metal extending to x = 3600 nm
            //    and a 400 nm m4 collector: cuts must fill inside x <= 2200 nm only.
            let in_cut = Rect::new(1000, 220 - size / 2, 1000 + size, 220 + size / 2);
            c.footprints = vec![
                fixed("acc_v", "via3", "sig", in_cut),
                fixed(
                    "acc_v",
                    "m3",
                    "sig",
                    in_cut.grown(e_max, e_max).expect("pad"),
                ),
                fixed("acc_v", "m4", "sig", Rect::new(0, 20, 3600, 420)),
            ];
            c.base = vec![
                Shape::new("m3", Rect::new(0, 0, 440, 2200), "sig"),
                Shape::new("m3", Rect::new(0, 0, 3600, 440), "sig"),
            ];
            let out_in = c.draw().expect("in-site access cuts");
            let in_cuts = c.cuts(&out_in, "acc_v", "via3");
            assert!(
                in_cuts.len() >= 2,
                "{pdk} (junction={with_junction}): expected multiple cuts inside L-shape arm, got {in_cuts:?}"
            );
            for placed in &in_cuts {
                assert!(
                    placed.x1 <= 2200 && l_region.contains_rect(placed),
                    "{pdk} (junction={with_junction}): in-site access cut {placed:?} escaped L-shape boundary"
                );
            }

            // 2. Landing escaped strictly below the L-shape onto separate same-net
            //    native metal: the bypassed site window must not clip cuts outside it.
            let esc_cut = Rect::new(1000, -500 - size / 2, 1000 + size, -500 + size / 2);
            c.footprints = vec![
                fixed("acc_v", "via3", "sig", esc_cut),
                fixed(
                    "acc_v",
                    "m3",
                    "sig",
                    esc_cut.grown(e_max, e_max).expect("pad"),
                ),
                fixed("acc_v", "m4", "sig", Rect::new(0, -700, 3000, -300)),
            ];
            c.base = vec![
                Shape::new("m3", Rect::new(0, 0, 440, 2200), "sig"),
                Shape::new("m3", Rect::new(0, 0, 2200, 440), "sig"),
                Shape::new("m3", Rect::new(0, -720, 3000, -280), "sig"),
            ];
            let out_esc = c.draw().expect("escaped access cuts");
            let esc_cuts = c.cuts(&out_esc, "acc_v", "via3");
            assert!(
                esc_cuts.len() >= 2,
                "{pdk} (junction={with_junction}): escaped access landing on separate native metal should fill normally, got {esc_cuts:?}"
            );
            for placed in &esc_cuts {
                assert!(
                    !l_region.overlaps_interior_rect(placed),
                    "{pdk} (junction={with_junction}): escaped access cut {placed:?} should remain outside bypassed site"
                );
            }
        }
    }
}

#[test]
fn two_layer_landing_keeps_both_direct_and_access_site_constraints_per_layer() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let mut c = input(&format!("pdk {pdk}\nvia v m3 m4 sig"));
        if let Some(request_testing::graph::Node {
            kind: Some(request_testing::graph::node::Kind::Via(v)),
            ..
        }) = c.graph.nodes.first_mut()
        {
            v.at = Some("q".into());
        }
        let cut = c
            .tech
            .pdk()
            .layout
            .cuts
            .iter()
            .find(|k| k.name == "via3")
            .expect("via3 rule");
        let size = cut.size_nm;
        let enc = sides_and_ends(&c.tech, "m3", "via3").expect("enclosure");
        let e_max = enc.0.max(enc.1);

        let l_region = physical_interface::Region::from_rects([
            Rect::new(0, 0, 440, 2200),
            Rect::new(0, 0, 2200, 440),
        ])
        .expect("L-shape");
        let l_bounds = l_region.bounds().expect("l bounds");
        let q_rect = Rect::new(0, 0, 3600, 440);
        let q_region = physical_interface::Region::from_rects([q_rect]).expect("q rect");

        for (name, source) in [("p", "XL.y"), ("q", "XU.y")] {
            c.graph.nodes.push(request_testing::graph::Node {
                kind: Some(request_testing::graph::node::Kind::Pin(Box::new(
                    request_testing::graph::Pin {
                        name: name.into(),
                        source: source.into(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            });
        }
        c.graph.accesses.push(request_testing::graph::NativeAccess {
            name: "acc_p".into(),
            pin: "p".into(),
            landing: "v".into(),
            side: buffa::EnumValue::from(request_testing::graph::native_access::Side::DOWN),
            ..Default::default()
        });

        let mut req = small_request(pdk);
        let mut native = request_testing::request(&first(pdk))
            .placed
            .native_rows
            .expect("one empty row");
        native.rows[0].name = "child".into();
        native.rows[0].offset = 0;
        native.rows[0].envelope = Rect::new(0, 0, 3600, 2200);
        native.rows[0].contacts.push(lowered_rows::Contact {
            name: "XL.y".into(),
            shape: Shape::new("m3", l_bounds, "sig"),
            region: l_bounds,
            matched: false,
            upright: false,
            no_cuts: Vec::new(),
            kind: lowered_rows::Kind::Terminal,
            up: None,
            checked_site: Some(lowered_rows::SiteInfo {
                instance: "XL".into(),
                port: "y".into(),
                site_key: "sole".into(),
                region: l_region.clone(),
            }),
            continuable: None,
        });
        native.rows[0].contacts.push(lowered_rows::Contact {
            name: "XU.y".into(),
            shape: Shape::new("m4", q_rect, "sig"),
            region: q_rect,
            matched: false,
            upright: false,
            no_cuts: Vec::new(),
            kind: lowered_rows::Kind::Terminal,
            up: None,
            checked_site: Some(lowered_rows::SiteInfo {
                instance: "XU".into(),
                port: "y".into(),
                site_key: "sole".into(),
                region: q_region.clone(),
            }),
            continuable: None,
        });
        req.placed.native_rows = Some(native);

        let mut terminals = Ordered::new();
        terminals.insert("p".into(), Shape::new("m3", l_bounds, "sig"));
        terminals.insert("q".into(), Shape::new("m4", q_rect, "sig"));
        let mut pin_sites = Ordered::new();
        pin_sites.insert(
            "p".into(),
            lowered_rows::SiteInfo {
                instance: "XL".into(),
                port: "y".into(),
                site_key: "sole".into(),
                region: l_region.clone(),
            },
        );
        pin_sites.insert(
            "q".into(),
            lowered_rows::SiteInfo {
                instance: "XU".into(),
                port: "y".into(),
                site_key: "sole".into(),
                region: q_region.clone(),
            },
        );

        let landings = pin_landings(&req, &c.graph, &terminals, &pin_sites);
        assert!(
            landings.contains_key(&("v".to_string(), "m3".to_string())),
            "{pdk}: missing lower access landing entry on m3"
        );
        assert!(
            landings.contains_key(&("v".to_string(), "m4".to_string())),
            "{pdk}: missing upper direct landing entry on m4"
        );
        c.pin_landings = landings;

        let one_cut = Rect::new(1000, 220 - size / 2, 1000 + size, 220 + size / 2);
        c.footprints = vec![
            fixed("v", "via3", "sig", one_cut),
            fixed(
                "v",
                "m3",
                "sig",
                one_cut.grown(e_max, e_max).expect("m3 pad"),
            ),
            fixed("v", "m4", "sig", q_rect),
        ];
        c.base = vec![
            Shape::new("m3", Rect::new(0, 0, 440, 2200), "sig"),
            Shape::new("m3", Rect::new(0, 0, 3600, 440), "sig"),
            Shape::new("m4", q_rect, "sig"),
        ];
        let out = c.draw().expect("two-layer clipped cuts");
        let cuts = c.cuts(&out, "v", "via3");
        assert!(
            cuts.len() >= 2,
            "{pdk}: expected multiple cuts inside L-shape arm, got {cuts:?}"
        );
        for placed in &cuts {
            assert!(
                placed.x1 <= 2200 && l_region.contains_rect(placed) && q_rect.contains(placed),
                "{pdk}: cut {placed:?} escaped lower m3 site or upper m4 site"
            );
        }
    }
}

#[test]
fn escaped_same_layer_access_preserves_direct_landing_cut_filling() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let mut c = input(&format!("pdk {pdk}\nvia v m3 m4 sig"));
        if let Some(request_testing::graph::Node {
            kind: Some(request_testing::graph::node::Kind::Via(v)),
            ..
        }) = c.graph.nodes.first_mut()
        {
            v.at = Some("q".into());
        }
        let cut = c
            .tech
            .pdk()
            .layout
            .cuts
            .iter()
            .find(|k| k.name == "via3")
            .expect("via3 rule");
        let size = cut.size_nm;
        let enc = sides_and_ends(&c.tech, "m3", "via3").expect("enclosure");
        let e_max = enc.0.max(enc.1);

        let p_rect = Rect::new(0, 1800, 2200, 2240);
        let q_rect = Rect::new(0, 0, 2200, 440);
        let p_region = physical_interface::Region::from_rects([p_rect]).expect("p rect");
        let q_region = physical_interface::Region::from_rects([q_rect]).expect("q rect");

        for (name, source) in [("p", "XP.y"), ("q", "XQ.y")] {
            c.graph.nodes.push(request_testing::graph::Node {
                kind: Some(request_testing::graph::node::Kind::Pin(Box::new(
                    request_testing::graph::Pin {
                        name: name.into(),
                        source: source.into(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            });
        }
        c.graph.accesses.push(request_testing::graph::NativeAccess {
            name: "acc_p".into(),
            pin: "p".into(),
            landing: "v".into(),
            side: buffa::EnumValue::from(request_testing::graph::native_access::Side::DOWN),
            ..Default::default()
        });

        let mut req = small_request(pdk);
        let mut native = request_testing::request(&first(pdk))
            .placed
            .native_rows
            .expect("one empty row");
        native.rows[0].name = "child".into();
        native.rows[0].offset = 0;
        native.rows[0].envelope = Rect::new(0, 0, 2200, 2240);
        for (src, inst, rect, reg) in [
            ("XP.y", "XP", p_rect, &p_region),
            ("XQ.y", "XQ", q_rect, &q_region),
        ] {
            native.rows[0].contacts.push(lowered_rows::Contact {
                name: src.into(),
                shape: Shape::new("m3", rect, "sig"),
                region: rect,
                matched: false,
                upright: false,
                no_cuts: Vec::new(),
                kind: lowered_rows::Kind::Terminal,
                up: None,
                checked_site: Some(lowered_rows::SiteInfo {
                    instance: inst.into(),
                    port: "y".into(),
                    site_key: "sole".into(),
                    region: reg.clone(),
                }),
                continuable: None,
            });
        }
        req.placed.native_rows = Some(native);

        let mut terminals = Ordered::new();
        terminals.insert("p".into(), Shape::new("m3", p_rect, "sig"));
        terminals.insert("q".into(), Shape::new("m3", q_rect, "sig"));
        let mut pin_sites = Ordered::new();
        pin_sites.insert(
            "p".into(),
            lowered_rows::SiteInfo {
                instance: "XP".into(),
                port: "y".into(),
                site_key: "sole".into(),
                region: p_region,
            },
        );
        pin_sites.insert(
            "q".into(),
            lowered_rows::SiteInfo {
                instance: "XQ".into(),
                port: "y".into(),
                site_key: "sole".into(),
                region: q_region,
            },
        );

        let landings = pin_landings(&req, &c.graph, &terminals, &pin_sites);
        let entry = landings
            .get(&("v".to_string(), "m3".to_string()))
            .expect("v m3 entry");
        assert!(entry.direct.is_some() && !entry.access.is_empty());
        c.pin_landings = landings;

        let one_cut = Rect::new(1000, 220 - size / 2, 1000 + size, 220 + size / 2);
        c.footprints = vec![
            fixed("v", "via3", "sig", one_cut),
            fixed(
                "v",
                "m3",
                "sig",
                one_cut.grown(e_max, e_max).expect("m3 pad"),
            ),
            fixed("v", "m4", "sig", Rect::new(0, 20, 2200, 420)),
        ];
        c.base = vec![
            Shape::new("m3", p_rect, "sig"),
            Shape::new("m3", q_rect, "sig"),
        ];
        let out = c.draw().expect("escaped same-layer access cuts");
        let cuts = c.cuts(&out, "v", "via3");
        assert!(
            cuts.len() >= 2,
            "{pdk}: direct landing at q must retain redundant cuts despite escaped access from p, got {cuts:?}"
        );
        for placed in &cuts {
            assert!(
                q_rect.contains(placed),
                "{pdk}: cut {placed:?} escaped direct site q"
            );
        }
    }
}
