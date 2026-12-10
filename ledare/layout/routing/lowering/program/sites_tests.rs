// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of first requests whose graphs have construction sites
//! (proposals/lowering_construction_choices.md, step 2): opposing joins on
//! a track, of rows' pins facing each other across a wire, each case on
//! both PDKs. Each checks what the joint solve chose against an oracle that
//! lowers every choice of alternatives alone (`oracle`): the joint solve's
//! drawing is the best of theirs by the objective's levels and then the
//! alternatives' tiers, and is drawn, its point checked by the draw pass, as
//! a graph without sites is.

use std::collections::BTreeMap;

use buffa::MessageField;
use cell_rust_proto::ledare::{Rect as RectMessage, Shape as ShapeMessage};
use circuit_rust_proto::ledare::{module, port};
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::correspondence::Transform;
use graph_rust_proto::ledare::routing::cover_edge::Side as Edge;
use graph_rust_proto::ledare::routing::segment::Direction;
use lowering_rust_proto::ledare::lowering;
use placed_rust_proto::ledare::rows as placed;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as StatementKind;
use statements_rust_proto::ledare::two_cuts::Axis as CutsAxis;
use statements_rust_proto::ledare::{Statement, TwoCuts};
use traces::Untraced;

use super::*;
use crate::tests::request_testing;

const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// A first request of `pdk` with nothing in it: the hand-written drawing
/// request's, its pins, objects, statements, rows and shapes left out.
fn empty(pdk: &str) -> lowering::Request {
    let mut m = request_testing::first(pdk);
    m.pins.clear();
    m.objects = MessageField::none();
    m.stated.clear();
    let placed = m.placed.get_or_insert_default();
    placed.native_rows = MessageField::none();
    placed.shapes.clear();
    placed.extent = MessageField::none();
    placed.frozen = false;
    m.graph = MessageField::some(graph::Graph::default());
    m
}

/// `net` among the circuit's nets and ports.
fn net(m: &mut lowering::Request, net: &str) {
    let module = m
        .circuit
        .get_or_insert_default()
        .module
        .get_or_insert_default();
    if !module.ports.iter().any(|p| p.name == net) {
        module.ports.push(circuit_rust_proto::ledare::Port {
            name: net.into(),
            direction: port::Direction::INPUT.into(),
            role: port::Role::SIGNAL.into(),
            ..Default::default()
        });
    }
    if !matches!(module.body, Some(module::Body::Netlist(_))) {
        module.body = Some(module::Body::Netlist(Box::default()));
    }
    if let Some(module::Body::Netlist(netlist)) = &mut module.body
        && !netlist.nets.iter().any(|n| n == net)
    {
        netlist.nets.push(net.into());
        netlist.nets.sort();
    }
}

fn shape(layer: &str, of: &str, (x0, y0, x1, y1): (i64, i64, i64, i64)) -> ShapeMessage {
    ShapeMessage {
        layer: layer.into(),
        rect: MessageField::some(RectMessage {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        net: of.into(),
        ..Default::default()
    }
}

fn the_graph(m: &mut lowering::Request) -> &mut graph::Graph {
    m.graph.get_or_insert_default()
}

/// A pin `name` of `of` on `layer` at `at`, a node of the graph.
fn pin(m: &mut lowering::Request, name: &str, of: &str, layer: &str, at: (i64, i64, i64, i64)) {
    net(m, of);
    m.pins.push(placed::Pin {
        name: name.into(),
        shape: MessageField::some(shape(layer, of, at)),
        ..Default::default()
    });
    the_graph(m).nodes.push(request_testing::pin(
        name,
        name,
        graph::pin::NativeArea::OFF,
    ));
}

/// A shape of `of` drawn before the routing.
fn drawn(m: &mut lowering::Request, layer: &str, of: &str, at: (i64, i64, i64, i64)) {
    net(m, of);
    m.placed
        .get_or_insert_default()
        .shapes
        .push(shape(layer, of, at));
}

/// A column's via `via`, m2 to m3, at an m3 pin of `of` about `(x, y)`, as a
/// diagram's column anchors a track.
fn anchor(m: &mut lowering::Request, via: &str, of: &str, (x, y): (i64, i64)) {
    let at = format!("{via}.pin");
    pin(m, &at, of, "m3", (x - 400, y - 400, x + 400, y + 400));
    the_graph(m)
        .nodes
        .push(request_testing::via(via, "m2", "m3", Some(&at), None));
}

fn junction(m: &mut lowering::Request, name: &str, layer: &str) {
    the_graph(m)
        .nodes
        .push(request_testing::junction(name, layer, false));
}

fn wire(m: &mut lowering::Request, name: &str, layer: &str, ends: (&str, &str), d: Direction) {
    the_graph(m).segments.push(request_testing::segment(
        name, layer, ends.0, ends.1, d, 0, false,
    ));
}

fn landed(name: &str, track: Option<(&str, &str)>) -> graph::Node {
    let mut node = request_testing::via(name, "m1", "m2", None, track);
    if let (Some(Kind::Via(v)), Some(_)) = (&mut node.kind, track) {
        v.on.get_or_insert_default().layer = "m2".into();
    }
    node
}

fn seg(name: &str, layer: &str, start: &str, end: &str, d: Direction) -> graph::Segment {
    request_testing::segment(name, layer, start, end, d, 0, false)
}

fn bind(slot: &str, node: &str) -> graph::SlotBinding {
    graph::SlotBinding {
        slot: slot.into(),
        node: node.into(),
        ..Default::default()
    }
}

fn edge(member: &str, side: Edge) -> graph::CoverEdge {
    graph::CoverEdge {
        member: member.into(),
        side: side.into(),
        ..Default::default()
    }
}

/// `name`'s alternatives of `opposing_joins_on_track`: the pins `upper`
/// and `lower`, one above and one below the track from `left` to `right`
/// on m2, joined by escapes on m1: `aligned`, one via for both; `two_vias`,
/// a via each; and `reach_<upper or lower>_<right or left>`, the via at
/// one join, the other's escape turned at the track into a piece that runs
/// right or left to it, one copper group with a cover over the corner.
fn on_track(name: &str, upper: &str, lower: &str, (left, right): (&str, &str)) -> graph::Site {
    let track = Some((left, right));
    let (up, low) = (format!("{name}.upper_via"), format!("{name}.lower_via"));
    let id = |alt: &str, item: &str| format!("{name}.{alt}.{item}");
    let mut alternatives = vec![
        graph::Alternative {
            name: "aligned".into(),
            nodes: vec![landed(&id("aligned", "v"), track)],
            segments: vec![
                seg(
                    &id("aligned", "eu"),
                    "m1",
                    upper,
                    &id("aligned", "v"),
                    Direction::DOWN,
                ),
                seg(
                    &id("aligned", "el"),
                    "m1",
                    lower,
                    &id("aligned", "v"),
                    Direction::UP,
                ),
            ],
            bindings: vec![
                bind(&up, &id("aligned", "v")),
                bind(&low, &id("aligned", "v")),
            ],
            ..Default::default()
        },
        graph::Alternative {
            name: "two_vias".into(),
            preference_tier: 1,
            nodes: vec![
                landed(&id("two_vias", "vu"), track),
                landed(&id("two_vias", "vl"), track),
            ],
            segments: vec![
                seg(
                    &id("two_vias", "eu"),
                    "m1",
                    upper,
                    &id("two_vias", "vu"),
                    Direction::DOWN,
                ),
                seg(
                    &id("two_vias", "el"),
                    "m1",
                    lower,
                    &id("two_vias", "vl"),
                    Direction::UP,
                ),
            ],
            bindings: vec![
                bind(&up, &id("two_vias", "vu")),
                bind(&low, &id("two_vias", "vl")),
            ],
            ..Default::default()
        },
    ];
    for (keeping, reaching, kept) in [("upper", lower, upper), ("lower", upper, lower)] {
        for (way, d) in [("right", Direction::RIGHT), ("left", Direction::LEFT)] {
            let alt = format!("reach_{keeping}_{way}");
            let (v, turn) = (id(&alt, "v"), id(&alt, "turn"));
            let (kept_escape, reach, piece) =
                (id(&alt, "kept"), id(&alt, "reach"), id(&alt, "piece"));
            let (kept_d, reach_d) = if keeping == "upper" {
                (Direction::DOWN, Direction::UP)
            } else {
                (Direction::UP, Direction::DOWN)
            };
            let (x0, x1) = if way == "right" {
                (edge(&reach, Edge::LEFT), edge(&v, Edge::RIGHT))
            } else {
                (edge(&v, Edge::LEFT), edge(&reach, Edge::RIGHT))
            };
            let (y0, y1) = if keeping == "upper" {
                (edge(&v, Edge::BOTTOM), edge(&reach, Edge::TOP))
            } else {
                (edge(&reach, Edge::BOTTOM), edge(&v, Edge::TOP))
            };
            alternatives.push(graph::Alternative {
                name: alt.clone(),
                preference_tier: 2,
                nodes: vec![
                    landed(&v, track),
                    request_testing::junction(&turn, "m1", false),
                ],
                segments: vec![
                    seg(&kept_escape, "m1", kept, &v, kept_d),
                    seg(&reach, "m1", reaching, &turn, reach_d),
                    seg(&piece, "m1", &turn, &v, d),
                ],
                copper_groups: vec![graph::CopperGroup {
                    name: id(&alt, "group"),
                    layer: "m1".into(),
                    net: String::new(),
                    members: vec![kept_escape.clone(), reach.clone(), piece.clone(), v.clone()],
                    covers: vec![graph::CoverRect {
                        owner: turn.clone(),
                        left: MessageField::some(x0),
                        right: MessageField::some(x1),
                        bottom: MessageField::some(y0),
                        top: MessageField::some(y1),
                        ..Default::default()
                    }],
                    area_waived: vec![piece.clone()],
                    ..Default::default()
                }],
                bindings: vec![bind(&up, &v), bind(&low, &v)],
                ..Default::default()
            });
        }
    }
    graph::Site {
        name: name.into(),
        family: "opposing_joins_on_track".into(),
        slots: vec![up, low],
        alternatives,
        ..Default::default()
    }
}

/// The copper groups' net, `of`, which the graph states.
fn of_net(site: &mut graph::Site, of: &str) {
    for a in &mut site.alternatives {
        for g in &mut a.copper_groups {
            g.net = of.into();
        }
    }
}

/// `opposing_joins_on_track` of a wire that joins its two pins alone, with
/// no stop, export or width on m2 (`two_join_only`): `aligned_m1`, a segment
/// between the pins on m1; `jog_<right or left>`, the two escapes turned
/// into a piece between them, one copper group; and `bridged_<right, left
/// or straight>`, a via at each pin's escape and an m2 bridge between them
/// that may stand past both ends, as the m1 crossing between them blocks
/// metal 1. No slot: an alternative of no via is a choice.
fn two_join_only(name: &str, upper: &str, lower: &str, of: &str) -> graph::Site {
    let id = |alt: &str, item: &str| format!("{name}.{alt}.{item}");
    let mut alternatives = vec![graph::Alternative {
        name: "aligned_m1".into(),
        segments: vec![seg(
            &id("aligned_m1", "w"),
            "m1",
            upper,
            lower,
            Direction::DOWN,
        )],
        ..Default::default()
    }];
    for (way, d) in [("right", Direction::RIGHT), ("left", Direction::LEFT)] {
        let alt = format!("jog_{way}");
        let (ju, jl) = (id(&alt, "ju"), id(&alt, "jl"));
        let (eu, el, piece) = (id(&alt, "eu"), id(&alt, "el"), id(&alt, "piece"));
        alternatives.push(graph::Alternative {
            name: alt.clone(),
            preference_tier: 1,
            nodes: vec![
                request_testing::junction(&ju, "m1", false),
                request_testing::junction(&jl, "m1", false),
            ],
            segments: vec![
                seg(&eu, "m1", upper, &ju, Direction::DOWN),
                seg(&el, "m1", lower, &jl, Direction::UP),
                seg(&piece, "m1", &ju, &jl, d),
            ],
            copper_groups: vec![graph::CopperGroup {
                name: id(&alt, "group"),
                net: of.into(),
                layer: "m1".into(),
                members: vec![eu.clone(), el.clone(), piece.clone()],
                area_waived: vec![piece.clone()],
                ..Default::default()
            }],
            ..Default::default()
        });
    }
    for (alt, d) in [
        ("bridged_right", Direction::RIGHT),
        ("bridged_left", Direction::LEFT),
        ("bridged_straight", Direction::DOWN),
    ] {
        let (vu, vl) = (id(alt, "vu"), id(alt, "vl"));
        alternatives.push(graph::Alternative {
            name: alt.into(),
            preference_tier: 2,
            nodes: vec![landed(&vu, None), landed(&vl, None)],
            segments: vec![
                seg(&id(alt, "eu"), "m1", upper, &vu, Direction::DOWN),
                seg(&id(alt, "el"), "m1", lower, &vl, Direction::UP),
                graph::Segment {
                    start_overhang: true,
                    end_overhang: true,
                    ..seg(&id(alt, "bridge"), "m2", &vu, &vl, d)
                },
            ],
            ..Default::default()
        });
    }
    graph::Site {
        name: name.into(),
        family: "opposing_joins_on_track".into(),
        alternatives,
        ..Default::default()
    }
}

/// The alternative of `on_track` that `transform` maps `alternative` onto:
/// each onto itself but the reaches, which a mirror across x turns left for
/// right, across y upper for lower, and a half turn both.
fn imaged(alternative: &str, transform: Transform) -> String {
    let Some(rest) = alternative.strip_prefix("reach_") else {
        return alternative.to_string();
    };
    let (keeping, way) = rest.split_once('_').expect("reach_<keeping>_<way>");
    let flip = |a: &str, b: &str, s: &str| if s == a { b.to_string() } else { a.to_string() };
    let (keeping, way) = match transform {
        Transform::MIRROR_X => (keeping.to_string(), flip("right", "left", way)),
        Transform::MIRROR_Y => (flip("upper", "lower", keeping), way.to_string()),
        _ => (flip("upper", "lower", keeping), flip("right", "left", way)),
    };
    format!("reach_{keeping}_{way}")
}

/// `first` and `second`, two sites of `on_track`, each the other's image
/// under the correspondence `c` by `transform`, their nodes paired: the
/// vias, and a reach's turns; `two_vias`' vias swapped where the transform
/// swaps upper and lower.
fn images(first: &mut graph::Site, second: &mut graph::Site, c: &str, transform: Transform) {
    let image = |from: &graph::Site, onto: &graph::Site| graph::SiteImage {
        correspondence: c.into(),
        site: onto.name.clone(),
        alternatives: from
            .alternatives
            .iter()
            .map(|a| {
                let to = imaged(&a.name, transform);
                let item = |site: &graph::Site, alt: &str, item: &str| {
                    format!("{}.{alt}.{item}", site.name)
                };
                let pair = |x: String, y: String| graph::Pair {
                    first: x,
                    second: y,
                    ..Default::default()
                };
                let nodes = match a.name.as_str() {
                    "aligned" => vec![pair(item(from, "aligned", "v"), item(onto, "aligned", "v"))],
                    "two_vias" => {
                        let swaps = transform != Transform::MIRROR_X;
                        let (u, l) = if swaps { ("vl", "vu") } else { ("vu", "vl") };
                        vec![
                            pair(item(from, "two_vias", "vu"), item(onto, "two_vias", u)),
                            pair(item(from, "two_vias", "vl"), item(onto, "two_vias", l)),
                        ]
                    }
                    reach => vec![
                        pair(item(from, reach, "v"), item(onto, &to, "v")),
                        pair(item(from, reach, "turn"), item(onto, &to, "turn")),
                    ],
                };
                graph::AlternativeImage {
                    alternative: a.name.clone(),
                    image: to,
                    nodes,
                    ..Default::default()
                }
            })
            .collect(),
        ..Default::default()
    };
    let (there, back) = (image(first, second), image(second, first));
    first.images.push(there);
    second.images.push(back);
}

/// A statement of two cuts along `along` at `at`.
fn two_cuts(m: &mut lowering::Request, at: &str, along: CutsAxis) {
    m.stated.push(Statement {
        kind: Some(StatementKind::TwoCuts(Box::new(TwoCuts {
            at: vec![at.into()],
            along: along.into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
}

/// A statement of one cut at `at`, of `of`'s vias.
fn one_cut(m: &mut lowering::Request, of: &str, at: &str) {
    m.stated.push(Statement {
        kind: Some(StatementKind::SingleCuts(Box::new(
            parameters_rust_proto::ledare::SingleCuts {
                nets: vec![of.into()],
                at: vec![at.into()],
                why: Some("the test's".into()),
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
}

/// The objective's levels of a drawing as the joint solve ranks them, then
/// the tiers of the alternatives that it drew.
type Key = (i64, i64, Vec<i64>, i128, i64, i64, i64);

fn key(drawn: &Drawn, tier: i64) -> Key {
    let o = &drawn.objective;
    let boxed = i128::from(o.box_height.unwrap_or(0)) + i128::from(o.box_width.unwrap_or(0));
    (
        o.connections_by_one_cut,
        o.line_ends,
        o.rows_between.clone(),
        i128::from(constraints::LENGTHS_K) * boxed + i128::from(o.wire_length),
        o.bounded_edges,
        o.choices_not_preferred,
        tier,
    )
}

/// Each choice of an alternative of every site of `m` that its images
/// keep, by the sites' names.
fn assignments(m: &lowering::Request) -> Vec<Vec<(String, String)>> {
    let sites = &m.graph.as_option().expect("a graph").sites;
    let mut found: Vec<Vec<(String, String)>> = vec![Vec::new()];
    for site in sites {
        let mut next = Vec::new();
        for partial in &found {
            for a in &site.alternatives {
                let mut more = partial.clone();
                more.push((site.name.clone(), a.name.clone()));
                next.push(more);
            }
        }
        found = next;
    }
    found.retain(|choice| {
        let of: BTreeMap<&str, &str> = choice
            .iter()
            .map(|(s, a)| (s.as_str(), a.as_str()))
            .collect();
        sites.iter().all(|site| {
            site.images.iter().all(|image| {
                let mapped = image
                    .alternatives
                    .iter()
                    .find(|m| m.alternative == of[site.name.as_str()])
                    .expect("a bijection");
                mapped.image == of[image.site.as_str()]
            })
        })
    });
    found
}

/// `m` with each site's alternatives but `choice`'s left out, its images
/// of those alone: the joint solve of no choice, which draws `choice` as
/// any first request of sites does.
fn restricted(m: &lowering::Request, choice: &[(String, String)]) -> lowering::Request {
    let mut m = m.clone();
    let of: BTreeMap<String, String> = choice.iter().cloned().collect();
    for site in &mut the_graph(&mut m).sites {
        let keep = of[&site.name].clone();
        site.alternatives.retain(|a| a.name == keep);
        for image in &mut site.images {
            image.alternatives.retain(|a| a.alternative == keep);
        }
    }
    m
}

/// The tiers of `choice`'s alternatives, added up.
fn tiers(m: &lowering::Request, choice: &[(String, String)]) -> i64 {
    let sites = &m.graph.as_option().expect("a graph").sites;
    choice
        .iter()
        .map(|(s, a)| {
            let site = sites.iter().find(|x| &x.name == s).expect("a site");
            let alt = site
                .alternatives
                .iter()
                .find(|x| &x.name == a)
                .expect("an alternative");
            i64::from(alt.preference_tier)
        })
        .sum()
}

/// What a first request gave, a drawing or its failure's words.
fn lowered(m: &lowering::Request) -> Result<Drawn, String> {
    match first(&request_testing::request(m), Limits::DEFAULT, &mut Untraced) {
        Ok(Lowered::Drawn(drawn)) => Ok(*drawn),
        Ok(other) => panic!("a drawing or a failure, not {other:?}"),
        Err(Stopped::Failed(failure)) => {
            if let Failure::Refused {
                kind: RefusedKind::Fault,
                text,
            } = failure.as_ref()
            {
                panic!("a fault: {text}");
            }
            Err(format!("{failure:?}"))
        }
    }
}

/// The joint solve of `m`'s sites, checked against the oracle: every
/// choice that its images keep, lowered alone (`restricted`); the joint
/// solve's drawing, its choice one of theirs, its key the least of theirs;
/// or, where none draws, its failure, which no fault is. What it drew.
fn oracle(label: &str, m: &lowering::Request) -> Option<Drawn> {
    let mut best: Option<(Key, Vec<(String, String)>)> = None;
    let mut seen: Vec<String> = Vec::new();
    for choice in assignments(m) {
        match lowered(&restricted(m, &choice)) {
            Ok(drawn) => {
                let k = key(&drawn, tiers(m, &choice));
                seen.push(format!("{choice:?} => {k:?}"));
                if best.as_ref().is_none_or(|(b, _)| k < *b) {
                    best = Some((k, choice));
                }
            }
            Err(failure) => seen.push(format!("{choice:?} => {failure}")),
        }
    }
    let joint = lowered(m);
    let Some((best, _)) = best else {
        assert!(
            joint.is_err(),
            "{label}: the joint solve drew what no choice draws:\n{}",
            seen.join("\n")
        );
        return None;
    };
    let drawn = joint.unwrap_or_else(|failure| {
        panic!(
            "{label}: the joint solve failed where a choice draws: {failure}\n{}",
            seen.join("\n")
        )
    });
    let tier = tiers(m, &drawn.choices.sites);
    assert_eq!(
        key(&drawn, tier),
        best,
        "{label}: the joint solve's {:?} is no best choice:\n{}",
        drawn.choices.sites,
        seen.join("\n")
    );
    Some(drawn)
}

/// The alternative that `drawn` chose of `site`.
fn chose<'d>(drawn: &'d Drawn, site: &str) -> &'d str {
    &drawn
        .choices
        .sites
        .iter()
        .find(|(s, _)| s == site)
        .expect("a site's choice")
        .1
}

/// One site `s` joining `u` and `l` of `g` across the track `t` from the
/// column `c` at x = -2500 to a junction: the pins' x as given.
fn one_site(pdk: &str, upper: (i64, i64), lower: (i64, i64)) -> lowering::Request {
    let mut m = empty(pdk);
    pin(&mut m, "u", "g", "m1", (upper.0, 2000, upper.1, 2600));
    pin(&mut m, "l", "g", "m1", (lower.0, -2600, lower.1, -2000));
    anchor(&mut m, "c", "g", (-2500, 0));
    junction(&mut m, "t.end", "m2");
    wire(&mut m, "t", "m2", ("c", "t.end"), Direction::RIGHT);
    let mut site = on_track("s", "u", "l", ("c", "t.end"));
    of_net(&mut site, "g");
    the_graph(&mut m).sites.push(site);
    m
}

#[test]
fn a_site_whose_pins_face_each_other_draws_one_via_for_both() {
    for pdk in PDKS {
        let m = one_site(pdk, (-150, 150), (-150, 150));
        let drawn = oracle(&format!("aligned/{pdk}"), &m).expect("a drawing");
        assert_eq!(chose(&drawn, "s"), "aligned", "{pdk}");
        // The drawing is of the graph that the alternative makes: its via
        // drawn, no other alternative's.
        assert!(drawn.shapes.iter().any(|(owner, _)| owner == "s.aligned.v"));
        assert!(
            !drawn
                .shapes
                .iter()
                .any(|(owner, _)| owner.starts_with("s.two_vias."))
        );
    }
}

#[test]
fn a_site_keeps_its_via_at_the_join_that_shortens_its_track() {
    for pdk in PDKS {
        // The column at the track's right end: the via over the lower pin,
        // right of the upper, leaves the track shorter, so the upper join
        // reaches it.
        let mut m = empty(pdk);
        pin(&mut m, "u", "g", "m1", (-150, 2000, 150, 2600));
        pin(&mut m, "l", "g", "m1", (100, -2600, 400, -2000));
        anchor(&mut m, "c", "g", (2500, 0));
        junction(&mut m, "t.start", "m2");
        wire(&mut m, "t", "m2", ("t.start", "c"), Direction::RIGHT);
        let mut site = on_track("s", "u", "l", ("t.start", "c"));
        of_net(&mut site, "g");
        the_graph(&mut m).sites.push(site);
        let drawn = oracle(&format!("column right/{pdk}"), &m).expect("a drawing");
        assert!(
            chose(&drawn, "s").starts_with("reach_lower_"),
            "{pdk}: {:?}",
            drawn.choices.sites
        );
    }
}

#[test]
fn a_site_whose_pins_stand_apart_reaches_or_takes_two_vias_by_the_objective() {
    for pdk in PDKS {
        for offset in [250, 1200] {
            let m = one_site(pdk, (-150, 150), (offset - 150, offset + 150));
            let drawn = oracle(&format!("offset {offset}/{pdk}"), &m).expect("a drawing");
            assert_ne!(chose(&drawn, "s"), "aligned", "{pdk} at {offset}");
        }
    }
}

/// The way of the cuts that `drawn` took at `via`, by the room that drew
/// it.
fn way_at(drawn: &Drawn, via: &str) -> results::Way {
    drawn
        .choices
        .rooms
        .iter()
        .find(|r| r.vias.iter().any(|v| v.via == via))
        .unwrap_or_else(|| panic!("a room of {via}: {:?}", drawn.choices.rooms))
        .way
}

/// The via that `drawn`'s chosen alternative of `site` binds to `slot`.
fn bound(m: &lowering::Request, drawn: &Drawn, site: &str, slot: &str) -> String {
    let sites = &m.graph.as_option().expect("a graph").sites;
    let s = sites.iter().find(|x| x.name == site).expect("a site");
    let a = s
        .alternatives
        .iter()
        .find(|a| a.name == chose(drawn, site))
        .expect("the chosen alternative");
    a.bindings
        .iter()
        .find(|b| b.slot == slot)
        .expect("a binding")
        .node
        .clone()
}

#[test]
fn a_wire_of_two_joins_alone_joins_them_on_metal_1_or_bridges_a_crossing_on_metal_2() {
    for pdk in PDKS {
        // Facing each other, nothing between: one m1 wire, no via.
        let mut m = empty(pdk);
        pin(&mut m, "u", "g", "m1", (-150, 2000, 150, 2600));
        pin(&mut m, "l", "g", "m1", (-150, -2600, 150, -2000));
        the_graph(&mut m)
            .sites
            .push(two_join_only("s", "u", "l", "g"));
        let drawn = oracle(&format!("direct/{pdk}"), &m).expect("a drawing");
        assert_eq!(chose(&drawn, "s"), "aligned_m1", "{pdk}");
        assert!(drawn.choices.rooms.is_empty(), "{pdk}: no via drawn");
        // Another net's m1 wire across the channel blocks metal 1: the
        // escapes bridge it on m2 by two vias.
        pin(&mut m, "w0", "other", "m1", (-3200, -150, -2800, 150));
        pin(&mut m, "w1", "other", "m1", (2800, -150, 3200, 150));
        wire(&mut m, "w", "m1", ("w0", "w1"), Direction::RIGHT);
        let drawn = oracle(&format!("blocked/{pdk}"), &m).expect("a drawing");
        assert!(
            chose(&drawn, "s").starts_with("bridged_"),
            "{pdk}: {:?}",
            drawn.choices.sites
        );
    }
}

#[test]
fn conflicting_cuts_on_the_two_joins_leave_a_via_each() {
    for pdk in PDKS {
        for (upper, lower) in [
            (Some(CutsAxis::X), Some(CutsAxis::Y)),
            (None, Some(CutsAxis::X)),
        ] {
            let mut m = one_site(pdk, (-150, 150), (1050, 1350));
            match upper {
                Some(axis) => two_cuts(&mut m, "s.upper_via", axis),
                None => one_cut(&mut m, "g", "s.upper_via"),
            }
            two_cuts(&mut m, "s.lower_via", lower.expect("an axis"));
            let drawn = oracle(&format!("conflicting {upper:?}/{pdk}"), &m).expect("a drawing");
            assert_eq!(chose(&drawn, "s"), "two_vias", "{pdk}");
            assert_eq!(
                way_at(&drawn, "s.two_vias.vl"),
                way_of(lower.expect("an axis"))
            );
        }
    }
}

/// The way of two cuts along `axis`.
fn way_of(axis: CutsAxis) -> results::Way {
    match axis {
        CutsAxis::X => results::Way::X,
        _ => results::Way::Y,
    }
}

#[test]
fn one_joins_cuts_are_the_shared_vias_where_one_via_serves_both() {
    for pdk in PDKS {
        for offset in [0, 250] {
            let mut m = one_site(pdk, (-150, 150), (offset - 150, offset + 150));
            two_cuts(&mut m, "s.upper_via", CutsAxis::X);
            let drawn = oracle(&format!("one-sided at {offset}/{pdk}"), &m).expect("a drawing");
            let via = bound(&m, &drawn, "s", "s.upper_via");
            assert_eq!(
                way_at(&drawn, &via),
                results::Way::X,
                "{pdk} at {offset}: {via}"
            );
        }
    }
}

#[test]
fn end_pads_released_at_one_join_alone_leave_a_via_each() {
    for pdk in PDKS {
        let mut m = one_site(pdk, (-150, 150), (1050, 1350));
        m.stated.push(Statement {
            kind: Some(StatementKind::NoEndPads(Box::new(
                cell_rust_proto::ledare::RelaxationStatement {
                    at: vec!["s.lower_via".into()],
                    why: "the test's".into(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        });
        let drawn = oracle(&format!("released/{pdk}"), &m).expect("a drawing");
        assert_eq!(chose(&drawn, "s"), "two_vias", "{pdk}");
    }
}

#[test]
fn an_order_of_the_two_joins_slots_leaves_a_via_each_in_its_order() {
    for pdk in PDKS {
        let mut m = one_site(pdk, (-150, 150), (1050, 1350));
        the_graph(&mut m).orders.push(graph::SpatialOrder {
            name: "joins".into(),
            direction: graph::spatial_order::Direction::LEFT_TO_RIGHT.into(),
            items: vec!["s.upper_via".into(), "s.lower_via".into()],
            ..Default::default()
        });
        let drawn = oracle(&format!("ordered/{pdk}"), &m).expect("a drawing");
        assert_eq!(chose(&drawn, "s"), "two_vias", "{pdk}");
        let x = |node: &str| {
            drawn
                .points
                .iter()
                .find(|(n, _, _)| n == node)
                .expect("a point")
                .1
        };
        assert!(x("s.two_vias.vu") < x("s.two_vias.vl"), "{pdk}");
    }
}

#[test]
fn a_within_of_a_slot_holds_the_via_that_the_chosen_alternative_binds() {
    for pdk in PDKS {
        // The upper join's via held within an object right of both pins:
        // only a via that stands there serves, as the pins face each other.
        let mut m = one_site(pdk, (-150, 150), (1050, 1350));
        m.objects
            .get_or_insert_default()
            .objects
            .push(request_testing::object(
                "window",
                request_testing::rect(900, -1000, 1500, 1000),
            ));
        the_graph(&mut m).withins.push(graph::Within {
            name: "held".into(),
            item: "s.upper_via".into(),
            object: "window".into(),
            end: graph::within::End::NEITHER.into(),
            points: true,
            ..Default::default()
        });
        let drawn = oracle(&format!("within/{pdk}"), &m).expect("a drawing");
        let via = bound(&m, &drawn, "s", "s.upper_via");
        let x = drawn
            .points
            .iter()
            .find(|(n, _, _)| *n == via)
            .expect("a point")
            .1;
        assert!((900..=1500).contains(&x), "{pdk}: {via} at {x}");
    }
}

/// Two sites, `s1` and `s2`, of pins `u<k>` and `l<k>` of `g<k>` on tracks
/// `t<k>` from columns, each the other's image under `c` by `transform`,
/// placed so: `upper` and `lower` the pins of `s1` and `track` its track's
/// y and columns' x, `s2`'s their images.
fn mirrored(pdk: &str, transform: Transform) -> lowering::Request {
    let mut m = empty(pdk);
    let (hw, off) = if pdk == "sky130A" {
        (110, 200)
    } else {
        (150, 250)
    };
    let image = |(x, y): (i64, i64)| match transform {
        Transform::MIRROR_X => (-x, y),
        Transform::MIRROR_Y => (x, -y),
        _ => (-x, -y),
    };
    let window = |(x, y): (i64, i64)| (x - hw, y - 300, x + hw, y + 300);
    let (u1, l1) = ((-2000, 5100), (-2000 + off, 900));
    let (c1, d1) = ((-4000, 3000), (-1000, 3000));
    pin(&mut m, "u1", "g1", "m1", window(u1));
    pin(&mut m, "l1", "g1", "m1", window(l1));
    anchor(&mut m, "c1", "g1", c1);
    anchor(&mut m, "d1", "g1", d1);
    // Under mirror_x the image of the upper pin is the other's upper pin; under
    // mirror_y and a half turn it is the other's lower pin.
    let swaps = transform != Transform::MIRROR_X;
    let (u2, l2) = if swaps {
        (image(l1), image(u1))
    } else {
        (image(u1), image(l1))
    };
    pin(&mut m, "u2", "g2", "m1", window(u2));
    pin(&mut m, "l2", "g2", "m1", window(l2));
    let (c2, d2) = (image(c1), image(d1));
    anchor(&mut m, "c2", "g2", c2);
    anchor(&mut m, "d2", "g2", d2);
    // Each track left to right.
    let (left2, right2) = if c2.0 < d2.0 {
        ("c2", "d2")
    } else {
        ("d2", "c2")
    };
    wire(&mut m, "t1", "m2", ("c1", "d1"), Direction::RIGHT);
    wire(&mut m, "t2", "m2", (left2, right2), Direction::RIGHT);
    let pair = |a: &str, b: &str| graph::Pair {
        first: a.into(),
        second: b.into(),
        ..Default::default()
    };
    let (pu, pl) = if swaps { ("l2", "u2") } else { ("u2", "l2") };
    the_graph(&mut m)
        .correspondences
        .push(graph::Correspondence {
            name: "c".into(),
            pairs: vec![
                pair("c1", "c2"),
                pair("d1", "d2"),
                pair("u1", pu),
                pair("l1", pl),
            ],
            about: MessageField::some(pair("c1.pin", "c2.pin")),
            transform: transform.into(),
            ..Default::default()
        });
    let mut s1 = on_track("s1", "u1", "l1", ("c1", "d1"));
    let mut s2 = on_track("s2", "u2", "l2", (left2, right2));
    of_net(&mut s1, "g1");
    of_net(&mut s2, "g2");
    images(&mut s1, &mut s2, "c", transform);
    the_graph(&mut m).sites.extend([s1, s2]);
    m
}

#[test]
fn mirrored_sites_choose_each_others_images_under_every_transform() {
    for pdk in PDKS {
        for transform in [
            Transform::MIRROR_X,
            Transform::MIRROR_Y,
            Transform::HALF_TURN,
        ] {
            let m = mirrored(pdk, transform);
            let drawn = oracle(&format!("{transform:?}/{pdk}"), &m).expect("a drawing");
            let (a1, a2) = (chose(&drawn, "s1"), chose(&drawn, "s2"));
            assert_eq!(imaged(a1, transform), a2, "{pdk} {transform:?}");
            assert!(
                a1.starts_with("reach_") || a1 == "two_vias",
                "{pdk} {transform:?}: {a1}"
            );
        }
    }
}

#[test]
fn two_sites_on_one_track_are_chosen_together() {
    for pdk in PDKS {
        // Two pairs of joins of one net along one track, near enough that
        // each pair's escapes and vias stand by the other's.
        let mut m = empty(pdk);
        pin(&mut m, "u1", "g", "m1", (-1150, 2000, -850, 2600));
        pin(&mut m, "l1", "g", "m1", (-900, -2600, -600, -2000));
        pin(&mut m, "u2", "g", "m1", (850, 2000, 1150, 2600));
        pin(&mut m, "l2", "g", "m1", (600, -2600, 900, -2000));
        anchor(&mut m, "c", "g", (-3000, 0));
        anchor(&mut m, "d", "g", (3000, 0));
        wire(&mut m, "t", "m2", ("c", "d"), Direction::RIGHT);
        for (name, u, l) in [("s1", "u1", "l1"), ("s2", "u2", "l2")] {
            let mut site = on_track(name, u, l, ("c", "d"));
            of_net(&mut site, "g");
            the_graph(&mut m).sites.push(site);
        }
        oracle(&format!("one track/{pdk}"), &m).expect("a drawing");
    }
}

/// A matched pair's gate, `device` of `drain`, `gate` and `source`, its
/// channel at `at`: its diffusion and its poly, drawn before the routing.
fn gate(
    m: &mut lowering::Request,
    device: &str,
    nets: (&str, &str, &str),
    at: (i64, i64, i64, i64),
) {
    let (d, g, s) = nets;
    let module = m
        .circuit
        .get_or_insert_default()
        .module
        .get_or_insert_default();
    if !matches!(module.body, Some(module::Body::Netlist(_))) {
        module.body = Some(module::Body::Netlist(Box::default()));
    }
    if let Some(module::Body::Netlist(netlist)) = &mut module.body {
        netlist.devices.push(circuit_rust_proto::ledare::Device {
            name: device.into(),
            kind: Some(circuit_rust_proto::ledare::device::Kind::Mosfet(Box::new(
                circuit_rust_proto::ledare::Mosfet {
                    d: d.into(),
                    g: g.into(),
                    s: s.into(),
                    b: "vss".into(),
                    fingers: 1,
                    multiplier: 1,
                    ..Default::default()
                },
            ))),
            ..Default::default()
        });
    }
    let (x0, y0, x1, y1) = at;
    drawn(m, "diff", "", at);
    drawn(m, "poly", g, (x0, y0 - 100, x1, y1 + 100));
    drawn(m, "diff", s, (x0 - 200, y0, x0, y1));
    drawn(m, "diff", d, (x1, y0, x1 + 200, y1));
}

#[test]
fn a_sites_metal_is_kept_off_a_matched_groups_gates_as_any_routing_is() {
    for pdk in PDKS {
        // Matched gates under the track's right end, which `none` keeps
        // every other net's metal off: the joins reach left of them.
        let mut m = one_site(pdk, (-150, 150), (100, 400));
        gate(&mut m, "M1", ("d1", "mg", "sm"), (100, 1600, 400, 2400));
        gate(&mut m, "M2", ("d2", "mg", "sm"), (4000, 1600, 4300, 2400));
        let module = m
            .circuit
            .get_or_insert_default()
            .module
            .get_or_insert_default();
        if let Some(module::Body::Netlist(netlist)) = &mut module.body {
            netlist.intents.push(circuit_rust_proto::ledare::Intent {
                kind: Some(circuit_rust_proto::ledare::intent::Kind::Match(Box::new(
                    circuit_rust_proto::ledare::MatchGroup {
                        members: vec!["M1".into(), "M2".into()],
                        geometry: vec![
                            circuit_rust_proto::ledare::match_group::Geometry::NO_UNRELATED_CONDUCTORS
                                .into(),
                            circuit_rust_proto::ledare::match_group::Geometry::EQUAL_METAL_COVERAGE
                                .into(),
                        ],
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            });
        }
        the_graph(&mut m).same_metals.push(graph::SameMetal {
            name: "kept".into(),
            members: vec!["M1".into(), "M2".into()],
            coverage: graph::same_metal::Coverage::NONE.into(),
            ..Default::default()
        });
        oracle(&format!("keep-off/{pdk}"), &m).expect("a drawing");
    }
}

#[test]
fn a_sites_vias_keep_the_arrays_rule_from_an_array_drawn_before_the_routing() {
    for pdk in PDKS {
        // A 4 by 4 array of via1 cuts of another net drawn beside the track,
        // which the arrays' rule holds the joins' vias apart from.
        let mut m = one_site(pdk, (-150, 150), (1050, 1350));
        let cut = if pdk == "sky130A" { "via" } else { "via1" };
        let (size, pitch) = if pdk == "sky130A" {
            (150, 320)
        } else {
            (260, 520)
        };
        for i in 0..4 {
            for j in 0..4 {
                let (x, y) = (1800 + i * pitch, -600 + j * pitch);
                drawn(&mut m, cut, "array", (x, y, x + size, y + size));
            }
        }
        oracle(&format!("arrays/{pdk}"), &m).expect("a drawing");
    }
}

#[test]
fn a_sites_vias_pads_take_their_sides_of_another_nets_metal() {
    for pdk in PDKS {
        // Another net's m1 just right of the upper pin's escape, which a
        // via's larger pads keep their side of.
        let mut m = one_site(pdk, (-150, 150), (1050, 1350));
        drawn(&mut m, "m1", "other", (420, 300, 900, 1500));
        drawn(&mut m, "m2", "other", (-1200, 420, 1800, 900));
        oracle(&format!("sides/{pdk}"), &m).expect("a drawing");
    }
}

/// A site `w` of two alternatives that draw the same: a wire on m3 between
/// two pins far from everything, the second of tier `tier`.
fn tied(m: &mut lowering::Request, tier: i32) {
    pin(m, "p0", "t", "m3", (-20400, 1600, -19600, 2400));
    pin(m, "p1", "t", "m3", (-20400, -2400, -19600, -1600));
    let alternative = |name: &str, tier: i32| graph::Alternative {
        name: name.into(),
        preference_tier: tier,
        segments: vec![seg(&format!("w.{name}"), "m3", "p0", "p1", Direction::DOWN)],
        ..Default::default()
    };
    the_graph(m).sites.push(graph::Site {
        name: "w".into(),
        alternatives: vec![alternative("first", 1), alternative("second", tier)],
        ..Default::default()
    });
}

#[test]
fn where_every_level_ties_the_lower_tier_is_chosen() {
    for pdk in PDKS {
        for (tier, taken) in [(0, "second"), (1, "first"), (2, "first")] {
            let mut m = empty(pdk);
            tied(&mut m, tier);
            let drawn = oracle(&format!("tier {tier}/{pdk}"), &m).expect("a drawing");
            assert_eq!(chose(&drawn, "w"), taken, "{pdk} tier {tier}");
        }
    }
}

/// `m`'s gap between its two rows at least as placed, so that its first
/// request decides.
fn free_gap(m: &mut lowering::Request) {
    use placed::__buffa::oneof::gap::Gap;
    let rows = m
        .placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default();
    rows.stated[0] = placed::Gap {
        gap: Some(Gap::AtLeast(400)),
        ..Default::default()
    };
}

#[test]
fn a_decision_of_sites_carries_their_choices_which_its_drawing_draws() {
    let mut m = crate::tests::rooms::track_request();
    free_gap(&mut m);
    tied(&mut m, 0);
    let req = request_testing::request(&m);
    let decision = match first(&req, Limits::DEFAULT, &mut Untraced) {
        Ok(Lowered::Decision(decision)) => *decision,
        found => panic!("a decision: {found:?}"),
    };
    assert_eq!(
        decision
            .site_choices
            .iter()
            .map(|(s, a)| (s.as_str(), a.as_str()))
            .collect::<Vec<_>>(),
        [("w", "second")]
    );
    let mut again = m.clone();
    crate::tests::rooms::move_upper(&mut again, decision.gaps[0] - 400);
    let placed = request_testing::request(&again).placed;
    let asked = |decision: Decision| Drawing {
        first: req.clone(),
        decision,
        native_rows: placed.native_rows.clone().expect("the rows"),
        shapes: placed.shapes.clone(),
        extent: placed.extent,
    };
    match drawing(&asked(decision.clone()), Limits::DEFAULT, &mut Untraced) {
        Ok(Lowered::Drawn(drawn)) => {
            assert_eq!(
                drawn.choices.sites,
                [("w".to_string(), "second".to_string())]
            );
            assert!(drawn.shapes.iter().any(|(owner, _)| owner == "w.second"));
            assert!(!drawn.shapes.iter().any(|(owner, _)| owner == "w.first"));
        }
        found => panic!("a drawing: {found:?}"),
    }
    // A decision that leaves a site's choice out, or chooses one that the
    // site lacks, draws no graph.
    let mut missing = decision.clone();
    missing.site_choices = Ordered::new();
    let mut unknown = decision.clone();
    unknown.site_choices.insert("w".into(), "third".into());
    for (wrong, text) in [
        (
            missing,
            "the choice of site 'w': missing, where a drawing chooses every site's alternative",
        ),
        (
            unknown,
            "the choice of site 'w': 'third' is no alternative of the site's",
        ),
    ] {
        match drawing(&asked(wrong), Limits::DEFAULT, &mut Untraced) {
            Err(Stopped::Failed(failure)) => {
                let Failure::Refused { kind, text: found } = failure.as_ref() else {
                    panic!("a refusal: {failure:?}");
                };
                assert_eq!(*kind, RefusedKind::Request);
                assert_eq!(found, &format!("probe: {text}"));
            }
            found => panic!("a refusal: {found:?}"),
        }
    }
    // A graph without sites refuses a decision that chooses one.
    let mut plain = crate::tests::rooms::track_request();
    free_gap(&mut plain);
    let plain_req = request_testing::request(&plain);
    let decided = match first(&plain_req, Limits::DEFAULT, &mut Untraced) {
        Ok(Lowered::Decision(decision)) => *decision,
        found => panic!("a decision: {found:?}"),
    };
    let mut chosen = decided.clone();
    chosen.site_choices.insert("w".into(), "first".into());
    let asked = Drawing {
        first: plain_req,
        decision: chosen,
        native_rows: placed.native_rows.clone().expect("the rows"),
        shapes: placed.shapes.clone(),
        extent: placed.extent,
    };
    match drawing(&asked, Limits::DEFAULT, &mut Untraced) {
        Err(Stopped::Failed(failure)) => assert!(
            matches!(failure.as_ref(), Failure::Refused { text, .. }
                if text == "probe: the decision chooses an alternative of site 'w', of a graph \
                            with no sites: a decision of another request's"),
            "{failure:?}"
        ),
        found => panic!("a refusal: {found:?}"),
    }
}

#[test]
fn a_census_that_cant_hold_offers_every_via_every_way() {
    // A within that holds the column's via far from its pin stops the
    // census, the single-cut pass: of a graph of sites, the lowering goes
    // on, every via that joins two conductors offered every way of its
    // cuts, those that a statement keeps at one cut alone, which the
    // decide pass then finds can't hold.
    let mut m = one_site("sky130A", (-150, 150), (1050, 1350));
    m.objects
        .get_or_insert_default()
        .objects
        .push(request_testing::object(
            "far",
            request_testing::rect(9000, -100, 9200, 100),
        ));
    the_graph(&mut m).withins.push(graph::Within {
        name: "far".into(),
        item: "c".into(),
        object: "far".into(),
        end: graph::within::End::NEITHER.into(),
        points: true,
        ..Default::default()
    });
    let req = request_testing::request(&m);
    let sites = sites::checked(&req.graph).expect("checked");
    let (graph, stated) = sites::materialized(&sites, &req.stated, &[], false).expect("the base");
    let base = Request {
        graph,
        stated,
        ..req.clone()
    };
    let tech = rules(&base).expect("the rules");
    let objects = base.objects.clone().unwrap_or_default();
    let (graph, _) = open_orders::stated_orders(&base, &base.graph, &objects);
    let mut untraced = Untraced;
    let recorder = Recorder::limited(metric::Native, Limits::DEFAULT, &mut untraced);
    assert!(matches!(
        choices_of(
            &base,
            &graph,
            &base.pins,
            base.objects.as_ref(),
            &[],
            &tech,
            &recorder
        ),
        Err(assembly::Error::Constraint { .. })
    ));
    let found = census(&base, &graph, Some(&sites), &[], &tech, &recorder).expect("a census");
    let offered: Vec<&str> = found
        .choices
        .iter()
        .flat_map(|c| c.members.iter().map(|(v, _)| v.as_str()))
        .collect();
    assert_eq!(offered, ["c"]);
    assert_eq!(found.choices[0].options.len(), 3);
    // With a statement of one cut at the column, it is offered one cut.
    let mut once = m.clone();
    one_cut(&mut once, "g", "c");
    let req = request_testing::request(&once);
    let sites = sites::checked(&req.graph).expect("checked");
    let (graph, stated) = sites::materialized(&sites, &req.stated, &[], false).expect("the base");
    let base = Request {
        graph,
        stated,
        ..req.clone()
    };
    let (graph, _) = open_orders::stated_orders(&base, &base.graph, &objects);
    let found = census(&base, &graph, Some(&sites), &[], &tech, &recorder).expect("a census");
    assert_eq!(found.stated, BTreeSet::from(["c".to_string()]));
    assert_eq!(found.choices[0].options.len(), 1);
}

#[test]
fn two_independent_sites_balance_equal_metal_coverage_across_orbits() {
    // Two sites in distinct orbits (no SiteImage) sit near two matched
    // transistors M1 and M2 under SameMetal(..., EQUAL). Site s1's shorter
    // alternative crosses M1's gate while its detour goes far left; site s2's
    // shorter alternative stays clear of M2 while its slightly longer
    // alternative crosses M2's gate. Balancing equal coverage across both
    // orbits requires picking (s1=over, s2=over), which only a joint
    // cross-orbit keep_off model can discover.
    for pdk in PDKS {
        let mut m = empty(pdk);
        gate(&mut m, "M1", ("d1", "mg", "sm"), (0, 1200, 400, 1800));
        gate(&mut m, "M2", ("d2", "mg", "sm"), (6000, 1200, 6400, 1800));
        let module = m
            .circuit
            .get_or_insert_default()
            .module
            .get_or_insert_default();
        if let Some(module::Body::Netlist(netlist)) = &mut module.body {
            netlist.intents.push(circuit_rust_proto::ledare::Intent {
                kind: Some(circuit_rust_proto::ledare::intent::Kind::Match(Box::new(
                    circuit_rust_proto::ledare::MatchGroup {
                        members: vec!["M1".into(), "M2".into()],
                        geometry: vec![
                            circuit_rust_proto::ledare::match_group::Geometry::EQUAL_METAL_COVERAGE
                                .into(),
                        ],
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            });
        }
        the_graph(&mut m).same_metals.push(graph::SameMetal {
            name: "balanced".into(),
            members: vec!["M1".into(), "M2".into()],
            coverage: graph::same_metal::Coverage::EQUAL.into(),
            ..Default::default()
        });
        // Site s1 (net n1): pins centered over M1 (x = 0..400).
        pin(&mut m, "u1", "n1", "m1", (0, 3000, 400, 3400));
        pin(&mut m, "l1", "n1", "m1", (0, -400, 400, 0));
        // Site s2 (net n2): pins shifted 1.4 um right of M2 (x = 7400..7800).
        pin(&mut m, "u2", "n2", "m1", (7400, 3000, 7800, 3400));
        pin(&mut m, "l2", "n2", "m1", (7400, -400, 7800, 0));
        let jog_site = |name: &str,
                        upper: &str,
                        lower: &str,
                        net_name: &str,
                        direct_name: &str,
                        jog_name: &str,
                        jog_dir: Direction,
                        back_dir: Direction|
         -> graph::Site {
            let (ju, jl) = (
                format!("{name}.{jog_name}.ju"),
                format!("{name}.{jog_name}.jl"),
            );
            let (su, sm, sl) = (
                format!("{name}.{jog_name}.su"),
                format!("{name}.{jog_name}.sm"),
                format!("{name}.{jog_name}.sl"),
            );
            graph::Site {
                name: name.into(),
                family: "cross_orbit_balance".into(),
                alternatives: vec![
                    graph::Alternative {
                        name: direct_name.into(),
                        segments: vec![seg(
                            &format!("{name}.{direct_name}.w"),
                            "m1",
                            upper,
                            lower,
                            Direction::DOWN,
                        )],
                        ..Default::default()
                    },
                    graph::Alternative {
                        name: jog_name.into(),
                        nodes: vec![
                            request_testing::junction(&ju, "m1", false),
                            request_testing::junction(&jl, "m1", false),
                        ],
                        segments: vec![
                            seg(&su, "m1", upper, &ju, jog_dir),
                            seg(&sm, "m1", &ju, &jl, Direction::DOWN),
                            seg(&sl, "m1", &jl, lower, back_dir),
                        ],
                        copper_groups: vec![graph::CopperGroup {
                            name: format!("{name}.{jog_name}.cg"),
                            net: net_name.into(),
                            layer: "m1".into(),
                            members: vec![su.clone(), sm.clone(), sl.clone()],
                            area_waived: vec![su, sl],
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }
        };
        let s1 = jog_site(
            "s1",
            "u1",
            "l1",
            "n1",
            "over",
            "detour",
            Direction::LEFT,
            Direction::RIGHT,
        );
        let s2 = jog_site(
            "s2",
            "u2",
            "l2",
            "n2",
            "clear",
            "over",
            Direction::LEFT,
            Direction::RIGHT,
        );
        // Force s1.detour to clear an obstacle on m1 left of M1 (huge detour),
        // while s2.over can step just 1.4 um left directly onto M2!
        drawn(&mut m, "m1", "blk", (-3600, 1200, -300, 1800));
        the_graph(&mut m).sites.push(s1);
        the_graph(&mut m).sites.push(s2);
        let drawn = oracle(&format!("cross-orbit-balance/{pdk}"), &m).expect("a drawing");
        assert_eq!(chose(&drawn, "s1"), "over", "{pdk}: s1 should stay over M1");
        assert_eq!(
            chose(&drawn, "s2"),
            "over",
            "{pdk}: s2 should jog over M2 to balance s1's gate coverage"
        );
    }
}

#[test]
fn self_mirrored_site_keeps_fixed_alternatives_and_matches_oracle() {
    for pdk in PDKS {
        // A single site centered on y = 0 with a MIRROR_Y self-image swapping
        // reach_upper <-> reach_lower while fixing aligned and two_vias.
        let mut m = one_site(pdk, (-150, 150), (-150, 150));
        the_graph(&mut m)
            .correspondences
            .push(graph::Correspondence {
                name: "sym_y".into(),
                about: MessageField::some(graph::Pair {
                    first: "u".into(),
                    second: "l".into(),
                    ..Default::default()
                }),
                transform: Transform::MIRROR_Y.into(),
                ..Default::default()
            });
        let site = the_graph(&mut m).sites[0].clone();
        let self_image = graph::SiteImage {
            correspondence: "sym_y".into(),
            site: site.name.clone(),
            alternatives: site
                .alternatives
                .iter()
                .map(|a| {
                    let to = imaged(&a.name, Transform::MIRROR_Y);
                    let item = |alt: &str, name: &str| format!("s.{alt}.{name}");
                    let p = |x: String, y: String| graph::Pair {
                        first: x,
                        second: y,
                        ..Default::default()
                    };
                    let nodes = match a.name.as_str() {
                        "aligned" => vec![p(item("aligned", "v"), item("aligned", "v"))],
                        "two_vias" => vec![
                            p(item("two_vias", "vu"), item("two_vias", "vl")),
                            p(item("two_vias", "vl"), item("two_vias", "vu")),
                        ],
                        reach => vec![
                            p(item(reach, "v"), item(&to, "v")),
                            p(item(reach, "turn"), item(&to, "turn")),
                        ],
                    };
                    graph::AlternativeImage {
                        alternative: a.name.clone(),
                        image: to,
                        nodes,
                        ..Default::default()
                    }
                })
                .collect(),
            ..Default::default()
        };
        the_graph(&mut m).sites[0].images.push(self_image);

        // Aligned pins: self-mirrored site picks fixed `aligned`.
        let drawn = oracle(&format!("self-mirror-aligned/{pdk}"), &m).expect("a drawing");
        assert_eq!(chose(&drawn, "s"), "aligned");
    }
    // Under HALF_TURN about (0, 0), `reach_upper_right <-> reach_lower_left`
    // and `reach_upper_left <-> reach_lower_right` swap while `aligned` and
    // `two_vias` stay fixed — and `two_vias` separates symmetrically in x!
    for pdk in PDKS {
        let mut m = one_site(pdk, (450, 750), (-750, -450));
        the_graph(&mut m)
            .correspondences
            .push(graph::Correspondence {
                name: "sym_ht".into(),
                about: MessageField::some(graph::Pair {
                    first: "u".into(),
                    second: "l".into(),
                    ..Default::default()
                }),
                transform: Transform::HALF_TURN.into(),
                ..Default::default()
            });
        let site = the_graph(&mut m).sites[0].clone();
        let self_image = graph::SiteImage {
            correspondence: "sym_ht".into(),
            site: site.name.clone(),
            alternatives: site
                .alternatives
                .iter()
                .map(|a| {
                    let to = imaged(&a.name, Transform::HALF_TURN);
                    let item = |alt: &str, name: &str| format!("s.{alt}.{name}");
                    let p = |x: String, y: String| graph::Pair {
                        first: x,
                        second: y,
                        ..Default::default()
                    };
                    let nodes = match a.name.as_str() {
                        "aligned" => vec![p(item("aligned", "v"), item("aligned", "v"))],
                        "two_vias" => vec![
                            p(item("two_vias", "vu"), item("two_vias", "vl")),
                            p(item("two_vias", "vl"), item("two_vias", "vu")),
                        ],
                        reach => vec![
                            p(item(reach, "v"), item(&to, "v")),
                            p(item(reach, "turn"), item(&to, "turn")),
                        ],
                    };
                    graph::AlternativeImage {
                        alternative: a.name.clone(),
                        image: to,
                        nodes,
                        ..Default::default()
                    }
                })
                .collect(),
            ..Default::default()
        };
        the_graph(&mut m).sites[0].images.push(self_image);
        let drawn = oracle(&format!("self-half-turn/{pdk}"), &m).expect("a drawing");
        assert_eq!(chose(&drawn, "s"), "two_vias");
    }
}

#[test]
fn twelve_sites_solve_jointly_in_one_pass() {
    for pdk in PDKS {
        // 12 independent opposing-join sites along one track (4^12 = 16.7M
        // combinations): verifies O(M * A) single-pass joint solve scalability.
        let mut m = empty(pdk);
        anchor(&mut m, "c", "g", (-20000, 0));
        anchor(&mut m, "d", "g", (20000, 0));
        wire(&mut m, "t", "m2", ("c", "d"), Direction::RIGHT);
        for i in 0..12i64 {
            let x = -16500 + i * 3000;
            let shift = if i % 2 == 0 { 0 } else { 250 };
            let u = format!("u{i}");
            let l = format!("l{i}");
            pin(&mut m, &u, "g", "m1", (x - 150, 2000, x + 150, 2600));
            pin(
                &mut m,
                &l,
                "g",
                "m1",
                (x + shift - 150, -2600, x + shift + 150, -2000),
            );
            let mut site = on_track(&format!("s{i}"), &u, &l, ("c", "d"));
            of_net(&mut site, "g");
            the_graph(&mut m).sites.push(site);
        }
        let drawn = lowered(&m).expect("12 sites draw cleanly");
        assert_eq!(drawn.choices.sites.len(), 12);
    }
}

#[test]
fn cross_orbit_order_and_distance_between_distinct_sites() {
    for pdk in PDKS {
        let mut m = empty(pdk);
        pin(&mut m, "u1", "g", "m1", (-150, 2000, 150, 2600));
        pin(&mut m, "l1", "g", "m1", (-150, -2600, 150, -2000));
        pin(&mut m, "u2", "g", "m1", (1850, 2000, 2150, 2600));
        pin(&mut m, "l2", "g", "m1", (1850, -2600, 2150, -2000));
        anchor(&mut m, "c", "g", (-3000, 0));
        anchor(&mut m, "d", "g", (4000, 0));
        wire(&mut m, "t", "m2", ("c", "d"), Direction::RIGHT);
        for (name, u, l) in [("s1", "u1", "l1"), ("s2", "u2", "l2")] {
            let mut site = on_track(name, u, l, ("c", "d"));
            of_net(&mut site, "g");
            the_graph(&mut m).sites.push(site);
        }
        // Cross-orbit SpatialOrder + Distance between s1.upper_via and s2.upper_via.
        the_graph(&mut m).orders.push(graph::SpatialOrder {
            name: "cross_ord".into(),
            direction: graph::spatial_order::Direction::LEFT_TO_RIGHT.into(),
            items: vec!["s1.upper_via".into(), "s2.upper_via".into()],
            layers: vec!["m1".into()],
            ..Default::default()
        });
        the_graph(&mut m).distances.push(graph::Distance {
            name: "cross_dist".into(),
            first: "s1.upper_via".into(),
            second: "s2.upper_via".into(),
            most: 2400,
            across_y: false,
            ..Default::default()
        });
        oracle(&format!("cross-orbit-order-dist/{pdk}"), &m).expect("a drawing");
    }
}
