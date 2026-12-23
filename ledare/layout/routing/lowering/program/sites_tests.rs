// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of first requests whose graphs have construction sites
//! (proposals/done/lowering_construction_choices.md, step 2): opposing joins on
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

/// Materialize `choice` completely into a plain request (with `sites` empty)
/// and run the plain-graph lowering pipeline (`lowered_plain`), so the oracle
/// compares the joint site engine against the untouched plain engine rather
/// than a restricted single-alternative site solve.
fn lowered_plain(m: &lowering::Request, choice: &[(String, String)]) -> Result<Drawn, String> {
    let req = request_testing::request(m);
    let checked = sites::checked(&req.graph)?;
    let tech = rules(&req).map_err(|e| format!("{e:?}"))?;
    let release = assembly::release_context(&tech, &req.pins);
    let (graph, stated) = sites::materialized(&checked, &req.stated, choice, true, Some(&release))?;
    assert!(graph.sites.is_empty());
    let plain = request::Request {
        graph,
        stated,
        ..req
    };
    match first(&plain, Limits::DEFAULT, &mut Untraced) {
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

/// The joint solve of `m`'s sites, checked against the plain-graph oracle:
/// every choice that its images keep, completely materialized into a plain
/// graph (`lowered_plain`); the joint solve's drawing, its choice one of
/// theirs, its key the least of theirs; or, where none draws, its failure,
/// which no fault is. What it drew.
fn oracle(label: &str, m: &lowering::Request) -> Option<Drawn> {
    let mut best: Option<(Key, Vec<(String, String)>)> = None;
    let mut seen: Vec<String> = Vec::new();
    for choice in assignments(m) {
        match lowered_plain(m, &choice) {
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
    let (graph, stated) =
        sites::materialized(&sites, &req.stated, &[], false, None).expect("the base");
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
    let (graph, stated) =
        sites::materialized(&sites, &req.stated, &[], false, None).expect("the base");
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

#[test]
fn pinned_order_slack_preserves_separation_at_large_offset() {
    // Regression for Finding 1: when a site's private escape must separate
    // from a shape at a large non-zero pinned coordinate (e.g. x = 20_000 nm),
    // `relaxed` must compute slack in the same unpinned coordinate system as
    // the emitted row instead of dropping the order with negative slack.
    for pdk in PDKS {
        let mut m = empty(pdk);
        pin(&mut m, "u", "g", "m1", (18_000, 2000, 22_000, 2600));
        pin(&mut m, "l", "g", "m1", (18_000, -2600, 22_000, -2000));
        anchor(&mut m, "c", "g", (16_000, 0));
        anchor(&mut m, "d", "g", (24_000, 0));
        wire(&mut m, "t", "m2", ("c", "d"), Direction::RIGHT);
        // Pinned base obstacle of another net right in the middle of the pin
        // window so the site's m1 escape has open left/right separation options.
        drawn(&mut m, "m1", "other", (19_800, -1500, 20_200, 1500));
        let mut site = on_track("s", "u", "l", ("c", "d"));
        of_net(&mut site, "g");
        the_graph(&mut m).sites.push(site);
        oracle(&format!("pinned-offset/{pdk}"), &m).expect("a drawing");
    }
}

#[test]
fn mixed_base_and_private_cut_group_via_access_envelope() {
    // Regression for Finding 2: a private access whose envelope names both a
    // base via `bv` and a private via `s.c.v` couples their cut choices when
    // that alternative is active, while leaving `bv` unconditional when an
    // uncoupled alternative is chosen.
    for pdk in PDKS {
        let make = |coupled_tier: i32, plain_tier: i32, block_coupled: bool| -> lowering::Request {
            let mut m = empty(pdk);
            let hw = if pdk == "gf180mcuD" { 115 } else { 70 };
            pin(&mut m, "pb", "g", "m1", (-hw, 0, hw, 2000));
            pin(&mut m, "ps", "g", "m1", (2000 - hw, 0, 2000 + hw, 2000));
            drawn(&mut m, "m1", "g", (-hw, 0, hw, 2000));
            drawn(&mut m, "m1", "g", (2000 - hw, 0, 2000 + hw, 2000));
            the_graph(&mut m)
                .nodes
                .push(request_testing::via("bv", "m1", "m2", None, None));
            wire(&mut m, "eb", "m1", ("pb", "bv"), Direction::UP);
            if block_coupled {
                // Pin `bv` to two cuts along X while blocking `s.c.v` in X so
                // `coupled` cannot match X and must yield to `plain`, proving
                // `bv` stays unconditional and chooses X.
                two_cuts(&mut m, "bv", CutsAxis::X);
                let dx = if pdk == "gf180mcuD" { 560 } else { 350 };
                drawn(
                    &mut m,
                    "m1",
                    "blk",
                    (2000 - dx - 300, 2200, 2000 - dx, 3600),
                );
                drawn(
                    &mut m,
                    "m1",
                    "blk",
                    (2000 + dx, 2200, 2000 + dx + 300, 3600),
                );
            }
            let coupled_alt = graph::Alternative {
                name: "coupled".into(),
                preference_tier: coupled_tier,
                nodes: vec![request_testing::via("s.c.v", "m1", "m2", None, None)],
                segments: vec![
                    seg("s.c.e", "m1", "ps", "s.c.v", Direction::UP),
                    seg("s.c.t", "m2", "bv", "s.c.v", Direction::RIGHT),
                ],
                accesses: vec![graph::NativeAccess {
                    name: "s.c.acc".into(),
                    pin: "ps".into(),
                    landing: "s.c.v".into(),
                    side: graph::native_access::Side::UP.into(),
                    envelope: vec!["bv".into(), "s.c.v".into()],
                    ..Default::default()
                }],
                bindings: vec![bind("s.v", "s.c.v")],
                ..Default::default()
            };
            let plain_alt = graph::Alternative {
                name: "plain".into(),
                preference_tier: plain_tier,
                nodes: vec![request_testing::via("s.p.v", "m1", "m2", None, None)],
                segments: vec![
                    seg("s.p.e", "m1", "ps", "s.p.v", Direction::UP),
                    seg("s.p.t", "m2", "bv", "s.p.v", Direction::RIGHT),
                ],
                accesses: vec![graph::NativeAccess {
                    name: "s.p.acc".into(),
                    pin: "ps".into(),
                    landing: "s.p.v".into(),
                    side: graph::native_access::Side::UP.into(),
                    ..Default::default()
                }],
                bindings: vec![bind("s.v", "s.p.v")],
                ..Default::default()
            };
            the_graph(&mut m).sites.push(graph::Site {
                name: "s".into(),
                family: "mixed_cut".into(),
                slots: vec!["s.v".into()],
                alternatives: vec![coupled_alt, plain_alt],
                ..Default::default()
            });
            m
        };
        // Case A: coupled alternative active -> `bv` and `s.c.v` share a cut way.
        let m_active = make(0, 1, false);
        let d_active = oracle(&format!("mixed-cut-active/{pdk}"), &m_active)
            .unwrap_or_else(|| panic!("active draws ({pdk}): {:?}", lowered(&m_active)));
        assert_eq!(chose(&d_active, "s"), "coupled");
        assert_eq!(way_at(&d_active, "bv"), way_at(&d_active, "s.c.v"));
        // Case B: coupled alternative inactive -> `bv` stays unconditional.
        let m_inactive = make(1, 0, true);
        let d_inactive = oracle(&format!("mixed-cut-inactive/{pdk}"), &m_inactive)
            .unwrap_or_else(|| panic!("inactive draws ({pdk}): {:?}", lowered(&m_inactive)));
        assert_eq!(chose(&d_inactive, "s"), "plain");
        assert_eq!(way_at(&d_inactive, "bv"), results::Way::X);
    }
}

#[test]
fn private_run_ending_at_base_via_enforces_base_cut_min_area_rows() {
    // Regression for Finding 3: a private short m1 segment terminating at a
    // base m1->m2 via `bv` adds per-cut-option minimum-area length rows keyed
    // only by `bv`. Those rows must survive local extraction and be enforced
    // under both the alternative's guard and `bv`'s option binary.
    for pdk in PDKS {
        let mut m = empty(pdk);
        pin(&mut m, "p_base", "g", "m1", (-150, 2000, 150, 2600));
        // Pin `ps` sits close below `bv` so a short vertical m1 segment from
        // `ps` to `bv` depends on `bv`'s m1 pad size for minimum area.
        pin(&mut m, "ps", "g", "m1", (-150, -900, 150, -500));
        anchor(&mut m, "c", "g", (-2000, 0));
        anchor(&mut m, "d", "g", (2000, 0));
        wire(&mut m, "t", "m2", ("c", "d"), Direction::RIGHT);
        the_graph(&mut m).nodes.push(landed("bv", Some(("c", "d"))));
        wire(&mut m, "eb", "m1", ("p_base", "bv"), Direction::DOWN);
        let attach = graph::Alternative {
            name: "attach".into(),
            preference_tier: 0,
            segments: vec![seg("s.a.run", "m1", "ps", "bv", Direction::UP)],
            ..Default::default()
        };
        let own_via = graph::Alternative {
            name: "own_via".into(),
            preference_tier: 1,
            nodes: vec![landed("s.o.v", Some(("c", "d")))],
            segments: vec![seg("s.o.run", "m1", "ps", "s.o.v", Direction::UP)],
            ..Default::default()
        };
        the_graph(&mut m).sites.push(graph::Site {
            name: "s".into(),
            family: "base_via_attach".into(),
            alternatives: vec![attach, own_via],
            ..Default::default()
        });
        oracle(&format!("base-via-min-area/{pdk}"), &m).expect("a drawing");
    }
}

#[test]
fn authored_stated_ordered_and_three_item_graph_order_are_enforced() {
    // Regression for Finding 4:
    // (a) `Stated::Ordered` touching a site slot must be emitted (not deferred
    //     to completion and suppressed by `offered_pairs`).
    // (b) A 3-item `graph.orders` `[site_A, base, site_B]` must retain both
    //     `(site_A, base)` and `(base, site_B)` during partial materialization.
    use statements_rust_proto::ledare::ordered::Relation as OrdRel;
    for pdk in PDKS {
        // (a) `Stated::Ordered` forces `s.upper_via` right of base via `bv`,
        // against wirelength (which pulls `s` toward left anchor `c`).
        let mut m = empty(pdk);
        pin(&mut m, "u", "g", "m1", (0, 2000, 3000, 2600));
        pin(&mut m, "l", "g", "m1", (0, -2600, 3000, -2000));
        pin(&mut m, "pb", "other", "m1", (1100, -2600, 1400, -2000));
        anchor(&mut m, "c", "g", (-1000, 0));
        anchor(&mut m, "d", "g", (4000, 0));
        wire(&mut m, "t", "m2", ("c", "d"), Direction::RIGHT);
        anchor(&mut m, "co", "other", (-1000, -1000));
        anchor(&mut m, "do", "other", (4000, -1000));
        wire(&mut m, "to", "m2", ("co", "do"), Direction::RIGHT);
        the_graph(&mut m)
            .nodes
            .push(landed("bv", Some(("co", "do"))));
        wire(&mut m, "eb", "m1", ("pb", "bv"), Direction::UP);
        let mut site = on_track("s", "u", "l", ("c", "d"));
        of_net(&mut site, "g");
        the_graph(&mut m).sites.push(site);
        m.stated.push(Statement {
            kind: Some(StatementKind::Ordered(Box::new(
                statements_rust_proto::ledare::Ordered {
                    first: "s.upper_via".into(),
                    second: "bv".into(),
                    relation: OrdRel::RIGHT_OF.into(),
                    layers: vec!["m1".into()],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        });
        let drawn = oracle(&format!("stated-ordered/{pdk}"), &m).expect("a drawing");
        let sv = bound(&m, &drawn, "s", "s.upper_via");
        let x_sv = drawn
            .shapes
            .iter()
            .filter(|(o, s)| o == &sv && s.layer == "m1")
            .map(|(_, s)| s.rect.x0)
            .min()
            .expect("site via m1");
        let x_bv = drawn
            .shapes
            .iter()
            .filter(|(o, s)| o == "bv" && s.layer == "m1")
            .map(|(_, s)| s.rect.x1)
            .max()
            .expect("base via m1");
        assert!(
            x_sv > x_bv,
            "{pdk}: Stated::Ordered must place {sv} ({x_sv}) right of bv ({x_bv})"
        );

        // (b) 3-item graph.orders `[s1.upper_via, bv, s2.upper_via]` LEFT_TO_RIGHT.
        let mut m3 = empty(pdk);
        pin(&mut m3, "u1", "g", "m1", (0, 2000, 3500, 2600));
        pin(&mut m3, "l1", "g", "m1", (0, -2600, 3500, -2000));
        pin(&mut m3, "u2", "g", "m1", (0, 2000, 3500, 2600));
        pin(&mut m3, "l2", "g", "m1", (0, -2600, 3500, -2000));
        pin(&mut m3, "pb", "other", "m1", (1600, -2600, 1900, -2000));
        anchor(&mut m3, "c", "g", (-1000, 0));
        anchor(&mut m3, "d", "g", (5000, 0));
        wire(&mut m3, "t", "m2", ("c", "d"), Direction::RIGHT);
        anchor(&mut m3, "co", "other", (-1000, -1000));
        anchor(&mut m3, "do", "other", (5000, -1000));
        wire(&mut m3, "to", "m2", ("co", "do"), Direction::RIGHT);
        the_graph(&mut m3)
            .nodes
            .push(landed("bv", Some(("co", "do"))));
        wire(&mut m3, "eb", "m1", ("pb", "bv"), Direction::UP);
        for (name, u, l) in [("s1", "u1", "l1"), ("s2", "u2", "l2")] {
            let mut s = on_track(name, u, l, ("c", "d"));
            of_net(&mut s, "g");
            the_graph(&mut m3).sites.push(s);
        }
        the_graph(&mut m3).orders.push(graph::SpatialOrder {
            name: "three_item".into(),
            direction: graph::spatial_order::Direction::LEFT_TO_RIGHT.into(),
            items: vec!["s1.upper_via".into(), "bv".into(), "s2.upper_via".into()],
            layers: vec!["m1".into()],
            ..Default::default()
        });
        let d3 = oracle(&format!("three-item-order/{pdk}"), &m3).expect("a drawing");
        let sv1 = bound(&m3, &d3, "s1", "s1.upper_via");
        let sv2 = bound(&m3, &d3, "s2", "s2.upper_via");
        let x1_max = d3
            .shapes
            .iter()
            .filter(|(o, s)| o == &sv1 && s.layer == "m1")
            .map(|(_, s)| s.rect.x1)
            .max()
            .expect("s1 m1");
        let xb_min = d3
            .shapes
            .iter()
            .filter(|(o, s)| o == "bv" && s.layer == "m1")
            .map(|(_, s)| s.rect.x0)
            .min()
            .expect("bv m1");
        let xb_max = d3
            .shapes
            .iter()
            .filter(|(o, s)| o == "bv" && s.layer == "m1")
            .map(|(_, s)| s.rect.x1)
            .max()
            .expect("bv m1");
        let x2_min = d3
            .shapes
            .iter()
            .filter(|(o, s)| o == &sv2 && s.layer == "m1")
            .map(|(_, s)| s.rect.x0)
            .min()
            .expect("s2 m1");
        assert!(
            x1_max < xb_min && xb_max < x2_min,
            "{pdk}: 3-item order must enforce s1 ({x1_max}) < bv ({xb_min}..{xb_max}) < s2 ({x2_min})"
        );
    }
}

#[test]
fn cross_orbit_array_spacing_holds_between_independent_sites_on_gf180() {
    // Regression for Finding 5 on gf180mcuD (via2: array_cuts=4,
    // array_space_nm=360, array_reach_nm=400, ordinary space_nm=260):
    // (a) Rule 1: a private 4x4 via2 array (16 cuts, width 2240 nm) in site
    //     `s1` pulled within 400 nm of a private 2-cut via2 in distinct-orbit
    //     site `s2` (ordinary m2/m3 spacing leaves 350 nm < 360 nm between
    //     cuts; only cross-orbit Rule 1 enforces >= 360 nm).
    {
        let mut m = empty("gf180mcuD");
        pin(&mut m, "p1", "n1", "m2", (-4500, -1500, -1500, 1500));
        pin(&mut m, "p1_hi", "n1", "m3", (-2500, -4500, 2500, -1800));
        pin(&mut m, "p2", "n2", "m2", (3000, -1500, 6000, 1500));
        pin(&mut m, "p2_hi", "n2", "m3", (-1000, 1800, 4000, 4500));
        let w1 = 2240;
        the_graph(&mut m).widths.push(graph::Width {
            name: "w1".into(),
            nets: vec!["n1".into()],
            nm: w1,
            layers: vec!["m2".into(), "m3".into()],
            ..Default::default()
        });
        let s1 = graph::Site {
            name: "s1".into(),
            family: "array_site".into(),
            slots: vec!["s1.v".into()],
            alternatives: vec![
                graph::Alternative {
                    name: "wide".into(),
                    preference_tier: 0,
                    nodes: vec![request_testing::via("s1.w.v", "m2", "m3", None, None)],
                    segments: vec![
                        request_testing::segment(
                            "s1.w.e1",
                            "m2",
                            "p1",
                            "s1.w.v",
                            Direction::RIGHT,
                            w1,
                            false,
                        ),
                        request_testing::segment(
                            "s1.w.e2",
                            "m3",
                            "p1_hi",
                            "s1.w.v",
                            Direction::UP,
                            w1,
                            false,
                        ),
                    ],
                    bindings: vec![bind("s1.v", "s1.w.v")],
                    ..Default::default()
                },
                graph::Alternative {
                    name: "wide_alt".into(),
                    preference_tier: 1,
                    nodes: vec![request_testing::via("s1.b.v", "m2", "m3", None, None)],
                    segments: vec![
                        request_testing::segment(
                            "s1.b.e1",
                            "m2",
                            "p1",
                            "s1.b.v",
                            Direction::RIGHT,
                            w1,
                            false,
                        ),
                        request_testing::segment(
                            "s1.b.e2",
                            "m3",
                            "p1_hi",
                            "s1.b.v",
                            Direction::UP,
                            w1,
                            false,
                        ),
                    ],
                    bindings: vec![bind("s1.v", "s1.b.v")],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let s2 = graph::Site {
            name: "s2".into(),
            family: "near_site".into(),
            slots: vec!["s2.v".into()],
            alternatives: vec![
                graph::Alternative {
                    name: "near".into(),
                    preference_tier: 0,
                    nodes: vec![request_testing::via("s2.a.v", "m2", "m3", None, None)],
                    segments: vec![
                        request_testing::segment(
                            "s2.a.e1",
                            "m2",
                            "p2",
                            "s2.a.v",
                            Direction::LEFT,
                            0,
                            false,
                        ),
                        request_testing::segment(
                            "s2.a.e2",
                            "m3",
                            "p2_hi",
                            "s2.a.v",
                            Direction::DOWN,
                            0,
                            false,
                        ),
                    ],
                    bindings: vec![bind("s2.v", "s2.a.v")],
                    ..Default::default()
                },
                graph::Alternative {
                    name: "alt".into(),
                    preference_tier: 1,
                    nodes: vec![request_testing::via("s2.b.v", "m2", "m3", None, None)],
                    segments: vec![
                        request_testing::segment(
                            "s2.b.e1",
                            "m2",
                            "p2",
                            "s2.b.v",
                            Direction::LEFT,
                            0,
                            false,
                        ),
                        request_testing::segment(
                            "s2.b.e2",
                            "m3",
                            "p2_hi",
                            "s2.b.v",
                            Direction::DOWN,
                            0,
                            false,
                        ),
                    ],
                    bindings: vec![bind("s2.v", "s2.b.v")],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        the_graph(&mut m).sites.push(s1);
        the_graph(&mut m).sites.push(s2);
        m.stated.push(Statement {
            kind: Some(StatementKind::NoEndPads(Box::new(
                cell_rust_proto::ledare::RelaxationStatement {
                    nets: vec!["n2".into()],
                    layers: vec!["m2".into(), "m3".into()],
                    why: "let cuts approach inside array reach".into(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        });
        m.stated.push(Statement {
            kind: Some(StatementKind::AllowMinSpace(Box::new(
                cell_rust_proto::ledare::RelaxationStatement {
                    nets: vec!["n1".into(), "n2".into()],
                    why: "let m2/m3 spacing sit at 280 nm and via2 array spacing at 360 nm".into(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        });
        the_graph(&mut m).distances.push(graph::Distance {
            name: "pull_near".into(),
            first: "s1.v".into(),
            second: "s2.v".into(),
            most: 2000,
            across_y: false,
            ..Default::default()
        });
        let drawn = oracle("cross-orbit-array-rule1/gf180mcuD", &m)
            .unwrap_or_else(|| panic!("rule1: {:?}", lowered(&m)));
        let cuts1: Vec<geometry::Rect> = drawn
            .shapes
            .iter()
            .filter(|(o, s)| o == "s1.w.v" && s.layer == "via2")
            .map(|(_, s)| s.rect)
            .collect();
        let cuts2: Vec<geometry::Rect> = drawn
            .shapes
            .iter()
            .filter(|(o, s)| o == "s2.a.v" && s.layer == "via2")
            .map(|(_, s)| s.rect)
            .collect();
        assert!(cuts1.len() >= 16, "rule1: s1.w.v cuts = {}", cuts1.len());
        assert!(!cuts2.is_empty(), "rule1: s2.a.v cuts = {}", cuts2.len());
        for a in &cuts1 {
            for b in &cuts2 {
                let dx = (b.x0 - a.x1).max(a.x0 - b.x1);
                let dy = (b.y0 - a.y1).max(a.y0 - b.y1);
                assert!(
                    dx.max(dy) >= 360,
                    "rule1: cross-orbit array cuts must keep >= 360 nm, got dx={dx}, dy={dy}"
                );
            }
        }
    }
    // (b) Rule 2: two 3x3 blocks (9 cuts each, width 1500 nm, neither an array
    //     alone) in distinct orbits `s1` and `s2` on one net, joined on m2 and
    //     m3 through base junctions `join_m2` and `join_m3` so wirelength pulls
    //     them together with zero m2/m3 spacing; together they reach 18 >= 16
    //     cuts inside array_reach_nm (400 nm) and must keep >= 360 nm.
    {
        let mut m = empty("gf180mcuD");
        pin(&mut m, "p_m2", "n1", "m2", (-2500, -4500, 2500, -2000));
        pin(&mut m, "p_m3", "n1", "m3", (-2500, 2000, 2500, 4500));
        let w = 1500;
        the_graph(&mut m).widths.push(graph::Width {
            name: "w1".into(),
            nets: vec!["n1".into()],
            nm: w,
            layers: vec!["m2".into(), "m3".into()],
            ..Default::default()
        });
        the_graph(&mut m)
            .nodes
            .push(request_testing::junction("join_m2", "m2", false));
        the_graph(&mut m)
            .nodes
            .push(request_testing::junction("join_m3", "m3", false));
        the_graph(&mut m).segments.push(request_testing::segment(
            "feed_m2",
            "m2",
            "p_m2",
            "join_m2",
            Direction::UP,
            w,
            false,
        ));
        the_graph(&mut m).segments.push(request_testing::segment(
            "feed_m3",
            "m3",
            "p_m3",
            "join_m3",
            Direction::DOWN,
            w,
            false,
        ));
        let s1 = graph::Site {
            name: "s1".into(),
            family: "block1".into(),
            slots: vec!["s1.v".into()],
            alternatives: vec![
                graph::Alternative {
                    name: "a".into(),
                    preference_tier: 0,
                    nodes: vec![request_testing::via("s1.a.v", "m2", "m3", None, None)],
                    segments: vec![
                        request_testing::segment(
                            "s1.a.e1",
                            "m2",
                            "join_m2",
                            "s1.a.v",
                            Direction::LEFT,
                            w,
                            false,
                        ),
                        request_testing::segment(
                            "s1.a.e2",
                            "m3",
                            "join_m3",
                            "s1.a.v",
                            Direction::LEFT,
                            w,
                            false,
                        ),
                    ],
                    bindings: vec![bind("s1.v", "s1.a.v")],
                    ..Default::default()
                },
                graph::Alternative {
                    name: "b".into(),
                    preference_tier: 1,
                    nodes: vec![request_testing::via("s1.b.v", "m2", "m3", None, None)],
                    segments: vec![
                        request_testing::segment(
                            "s1.b.e1",
                            "m2",
                            "join_m2",
                            "s1.b.v",
                            Direction::LEFT,
                            w,
                            false,
                        ),
                        request_testing::segment(
                            "s1.b.e2",
                            "m3",
                            "join_m3",
                            "s1.b.v",
                            Direction::LEFT,
                            w,
                            false,
                        ),
                    ],
                    bindings: vec![bind("s1.v", "s1.b.v")],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let s2 = graph::Site {
            name: "s2".into(),
            family: "block2".into(),
            slots: vec!["s2.v".into()],
            alternatives: vec![
                graph::Alternative {
                    name: "a".into(),
                    preference_tier: 0,
                    nodes: vec![request_testing::via("s2.a.v", "m2", "m3", None, None)],
                    segments: vec![
                        request_testing::segment(
                            "s2.a.e1",
                            "m2",
                            "join_m2",
                            "s2.a.v",
                            Direction::RIGHT,
                            w,
                            false,
                        ),
                        request_testing::segment(
                            "s2.a.e2",
                            "m3",
                            "join_m3",
                            "s2.a.v",
                            Direction::RIGHT,
                            w,
                            false,
                        ),
                    ],
                    bindings: vec![bind("s2.v", "s2.a.v")],
                    ..Default::default()
                },
                graph::Alternative {
                    name: "b".into(),
                    preference_tier: 1,
                    nodes: vec![request_testing::via("s2.b.v", "m2", "m3", None, None)],
                    segments: vec![
                        request_testing::segment(
                            "s2.b.e1",
                            "m2",
                            "join_m2",
                            "s2.b.v",
                            Direction::RIGHT,
                            w,
                            false,
                        ),
                        request_testing::segment(
                            "s2.b.e2",
                            "m3",
                            "join_m3",
                            "s2.b.v",
                            Direction::RIGHT,
                            w,
                            false,
                        ),
                    ],
                    bindings: vec![bind("s2.v", "s2.b.v")],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        the_graph(&mut m).sites.push(s1);
        the_graph(&mut m).sites.push(s2);
        let drawn = oracle("cross-orbit-array-rule2/gf180mcuD", &m)
            .unwrap_or_else(|| panic!("rule2: {:?}", lowered(&m)));
        let cuts1: Vec<geometry::Rect> = drawn
            .shapes
            .iter()
            .filter(|(o, s)| o == "s1.a.v" && s.layer == "via2")
            .map(|(_, s)| s.rect)
            .collect();
        let cuts2: Vec<geometry::Rect> = drawn
            .shapes
            .iter()
            .filter(|(o, s)| o == "s2.a.v" && s.layer == "via2")
            .map(|(_, s)| s.rect)
            .collect();
        assert_eq!(cuts1.len(), 9, "rule2: s1.a.v cuts = {}", cuts1.len());
        assert_eq!(cuts2.len(), 9, "rule2: s2.a.v cuts = {}", cuts2.len());
        for a in &cuts1 {
            for b in &cuts2 {
                let dx = (b.x0 - a.x1).max(a.x0 - b.x1);
                let dy = (b.y0 - a.y1).max(a.y0 - b.y1);
                assert!(
                    dx.max(dy) >= 360,
                    "rule2: cross-orbit Rule 2 cuts must keep >= 360 nm, got dx={dx}, dy={dy}"
                );
            }
        }
    }
}

#[test]
fn multiple_forced_single_cuts_accumulate_and_stated_single_cuts_are_exempt() {
    // Regression for Finding 7:
    // (a) Two forced single-cut choices sharing one alternative guard must
    //     accumulate cost 2 (not overwrite to 1), so a 1-single-cut alternative
    //     beats a 2-single-cut alternative even at a higher preference_tier.
    // (b) Explicitly stated `single_cuts` vias are exempt from `singles` (as
    //     `levels_at` exempts them), so stating both flips the winner back.
    for pdk in PDKS {
        let mut m = empty(pdk);
        pin(&mut m, "p1", "g", "m1", (-150, 2000, 150, 2600));
        pin(&mut m, "p2", "g", "m1", (1850, 2000, 2150, 2600));
        pin(&mut m, "p3", "g", "m1", (5350, 2000, 5650, 2600));
        // Tight y-window anchors on `c` and `d` so track `t` stays pinned near
        // y = 0 and is proved clear of the m2 blockers while still pinching
        // 2-cut Y pads at x = 0 and x = 2000.
        pin(&mut m, "c.pin", "g", "m3", (-2400, -180, -1600, 180));
        the_graph(&mut m)
            .nodes
            .push(request_testing::via("c", "m2", "m3", Some("c.pin"), None));
        pin(&mut m, "d.pin", "g", "m3", (6600, -180, 7400, 180));
        the_graph(&mut m)
            .nodes
            .push(request_testing::via("d", "m2", "m3", Some("d.pin"), None));
        wire(&mut m, "t", "m2", ("c", "d"), Direction::RIGHT);
        // Native m1/m2 blockers around x=0 and x=2000 sized per PDK so 1 cut
        // fits cleanly (including GF180 G13 end-pad room) while both 2-cut
        // orientations (X on m1, Y on m2) are ruled out by native metal;
        // x=4000 remains wide open for 2 cuts.
        let (dx, dy) = if pdk == "gf180mcuD" {
            (600i64, 660i64)
        } else {
            (380i64, 380i64)
        };
        for cx in [0i64, 2000] {
            drawn(&mut m, "m1", "blk", (cx - dx - 300, -400, cx - dx, 400));
            drawn(&mut m, "m1", "blk", (cx + dx, -400, cx + dx + 300, 400));
            drawn(&mut m, "m2", "blk", (cx - 400, -dy - 300, cx + 400, -dy));
            drawn(&mut m, "m2", "blk", (cx - 400, dy, cx + 400, dy + 300));
        }
        let two_forced = graph::Alternative {
            name: "two_forced".into(),
            preference_tier: 0,
            nodes: vec![
                landed("s.t.v1", Some(("c", "d"))),
                landed("s.t.v2", Some(("c", "d"))),
                landed("s.t.v3", Some(("c", "d"))),
            ],
            segments: vec![
                seg("s.t.e1", "m1", "p1", "s.t.v1", Direction::DOWN),
                seg("s.t.e2", "m1", "p2", "s.t.v2", Direction::DOWN),
                seg("s.t.e3", "m1", "p3", "s.t.v3", Direction::DOWN),
            ],
            bindings: vec![bind("s.v1", "s.t.v1"), bind("s.v2", "s.t.v2")],
            ..Default::default()
        };
        // `one_forced` uses one pinched via (`p1` at x=0) and bridges `p2`
        // directly to `p3` at y=2000..2600 (well above the blockers) onto
        // `p3`'s unblocked via (`v3` at x=4000), costing only 1 forced single
        // cut despite higher preference_tier and longer m1 wire.
        let one_forced = graph::Alternative {
            name: "one_forced".into(),
            preference_tier: 1,
            nodes: vec![
                landed("s.o.v1", Some(("c", "d"))),
                landed("s.o.v3", Some(("c", "d"))),
            ],
            segments: vec![
                seg("s.o.e1", "m1", "p1", "s.o.v1", Direction::DOWN),
                seg("s.o.br", "m1", "p2", "p3", Direction::RIGHT),
                seg("s.o.e3", "m1", "p3", "s.o.v3", Direction::DOWN),
            ],
            bindings: vec![bind("s.v1", "s.o.v1"), bind("s.v2", "s.o.v3")],
            ..Default::default()
        };
        the_graph(&mut m).sites.push(graph::Site {
            name: "s".into(),
            family: "single_cut_accum".into(),
            slots: vec!["s.v1".into(), "s.v2".into()],
            alternatives: vec![two_forced, one_forced],
            ..Default::default()
        });
        let d_unexempt = oracle(&format!("forced-singles-accum/{pdk}"), &m)
            .unwrap_or_else(|| panic!("accum draws ({pdk}): {:?}", lowered(&m)));
        assert_eq!(
            chose(&d_unexempt, "s"),
            "one_forced",
            "{pdk}: 1 forced single cut must beat 2 forced single cuts on same guard"
        );
        // Now explicitly accept single cuts on `s.v1` and `s.v2`: both singles
        // of `two_forced` become exempt, so `two_forced` (0 unexempt singles,
        // shorter wire, lower tier) must win and match the oracle!
        let mut m_exempt = m.clone();
        one_cut(&mut m_exempt, "g", "s.v1");
        one_cut(&mut m_exempt, "g", "s.v2");
        let d_exempt = oracle(&format!("stated-singles-exempt/{pdk}"), &m_exempt)
            .unwrap_or_else(|| panic!("exempt draws ({pdk}): {:?}", lowered(&m_exempt)));
        assert_eq!(
            chose(&d_exempt, "s"),
            "two_forced",
            "{pdk}: explicitly stated single cuts must be exempt as in levels_at"
        );
    }
}

#[test]
fn private_via_rules_error_propagates_instead_of_ruling_out_alternative() {
    // Regression for Finding 8: a rules error in `private_choices` (missing
    // cut rule between valid conductor layers `m3` and `m4`) must propagate as
    // a fatal error rather than silently excluding `bad` and drawing `good`.
    let mut m = empty("sky130A");
    // Drop `via3` from the PDK descriptor's cuts while keeping `m3` and `m4`
    // as valid conductors so `tech.stack("m3", "m4")` yields `Error::Rules`.
    m.rules
        .get_or_insert_default()
        .layout
        .get_or_insert_default()
        .cuts
        .retain(|c| c.name != "via3");
    pin(&mut m, "u", "g", "m1", (-150, 2000, 150, 2600));
    pin(&mut m, "l", "g", "m1", (-150, -2600, 150, -2000));
    pin(&mut m, "p3", "g", "m3", (1850, 2000, 2150, 2600));
    pin(&mut m, "p4", "g", "m4", (1850, -2600, 2150, -2000));
    anchor(&mut m, "c", "g", (-2000, 0));
    anchor(&mut m, "d", "g", (2000, 0));
    wire(&mut m, "t", "m2", ("c", "d"), Direction::RIGHT);
    let mut bad_via = request_testing::via("s.bad.v", "m3", "m4", None, None);
    if let Some(Kind::Via(v)) = &mut bad_via.kind {
        v.on = MessageField::none();
    }
    let bad_alt = graph::Alternative {
        name: "bad".into(),
        nodes: vec![bad_via, landed("s.bad.g", Some(("c", "d")))],
        segments: vec![
            seg("s.bad.eu", "m1", "u", "s.bad.g", Direction::DOWN),
            seg("s.bad.el", "m1", "l", "s.bad.g", Direction::UP),
            seg("s.bad.e3", "m3", "p3", "s.bad.v", Direction::DOWN),
            seg("s.bad.e4", "m4", "p4", "s.bad.v", Direction::UP),
        ],
        ..Default::default()
    };
    let good_alt = graph::Alternative {
        name: "good".into(),
        nodes: vec![landed("s.good.v", Some(("c", "d")))],
        segments: vec![
            seg("s.good.eu", "m1", "u", "s.good.v", Direction::DOWN),
            seg("s.good.el", "m1", "l", "s.good.v", Direction::UP),
        ],
        ..Default::default()
    };
    the_graph(&mut m).sites.push(graph::Site {
        name: "s".into(),
        family: "rules_err".into(),
        alternatives: vec![bad_alt, good_alt],
        ..Default::default()
    });
    let req = request_testing::request(&m);
    let res = first(&req, Limits::DEFAULT, &mut Untraced);
    assert!(
        matches!(res, Err(Stopped::Failed(_))),
        "missing cut rules error must propagate, not silently fall back to `good`: {res:?}"
    );
}

#[test]
fn copper_group_cover_is_kept_off_matched_gate_under_none_coverage() {
    // Verify a site alternative whose `CopperGroup` cover sits over a matched
    // transistor's gate under `SameMetal(..., NONE)` is kept off the gate,
    // steering the joint solve to the clear alternative and matching the oracle.
    for pdk in PDKS {
        let mut m = empty(pdk);
        pin(&mut m, "u", "g", "m1", (-150, 2000, 150, 2600));
        pin(&mut m, "l", "g", "m1", (1050, -2600, 1350, -2000));
        pin(&mut m, "mid", "g", "m1", (1050, -150, 1350, 150));
        gate(&mut m, "M1", ("d1", "mg", "sm"), (350, -600, 850, 600));
        gate(&mut m, "M2", ("d2", "mg", "sm"), (5000, -600, 5500, 600));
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
            name: "keep_clear".into(),
            members: vec!["M1".into(), "M2".into()],
            coverage: graph::same_metal::Coverage::NONE.into(),
            ..Default::default()
        });
        // `reach_cover` goes down from `u` to `s.r.ju` at `y = 0` (aligned with
        // `mid`), then RIGHT through M1's gate (`x = 350..850, y = -600..600`)
        // to `mid` and down to `l`, with a CopperGroup cover spanning the
        // corner over M1's gate.
        let reach_cg = graph::Alternative {
            name: "reach_cover".into(),
            preference_tier: 0,
            nodes: vec![request_testing::junction("s.r.ju", "m1", false)],
            segments: vec![
                seg("s.r.eu", "m1", "u", "s.r.ju", Direction::DOWN),
                seg("s.r.h", "m1", "s.r.ju", "mid", Direction::RIGHT),
                seg("s.r.el", "m1", "mid", "l", Direction::DOWN),
            ],
            copper_groups: vec![graph::CopperGroup {
                name: "s.r.cg".into(),
                net: "g".into(),
                layer: "m1".into(),
                members: vec!["s.r.eu".into(), "s.r.h".into(), "s.r.el".into()],
                covers: vec![graph::CoverRect {
                    owner: "s.r.ju".into(),
                    left: MessageField::some(edge("s.r.eu", Edge::LEFT)),
                    bottom: MessageField::some(edge("s.r.h", Edge::BOTTOM)),
                    right: MessageField::some(edge("s.r.h", Edge::RIGHT)),
                    top: MessageField::some(edge("s.r.h", Edge::TOP)),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        // `clear_above` crosses horizontally at `y = 1400` (above M1's gate!)
        // and drops down at `x = 1200` through `mid` to `l`, completely clear
        // of M1's gate (`x = 350..850`).
        let clear_above = graph::Alternative {
            name: "clear_above".into(),
            preference_tier: 1,
            nodes: vec![
                request_testing::junction("s.c.ju", "m1", false),
                request_testing::junction("s.c.jr", "m1", false),
            ],
            segments: vec![
                seg("s.c.eu", "m1", "u", "s.c.ju", Direction::DOWN),
                seg("s.c.h", "m1", "s.c.ju", "s.c.jr", Direction::RIGHT),
                seg("s.c.em", "m1", "s.c.jr", "mid", Direction::DOWN),
                seg("s.c.el", "m1", "mid", "l", Direction::DOWN),
            ],
            ..Default::default()
        };
        the_graph(&mut m).sites.push(graph::Site {
            name: "s".into(),
            family: "cg_keep_off".into(),
            alternatives: vec![reach_cg, clear_above],
            ..Default::default()
        });
        let drawn = oracle(&format!("copper-group-keep-off/{pdk}"), &m)
            .unwrap_or_else(|| panic!("cg keep_off draws ({pdk}): {:?}", lowered(&m)));
        assert_eq!(chose(&drawn, "s"), "clear_above");
    }
}

#[test]
fn rule2_array_spacing_matches_coactive_components_without_inactive_bridge_or_missed_same_orbit() {
    // Regression for Round-2 Finding 1 on gf180mcuD (via2: array_cuts=4 =>
    // 16 cuts threshold, array_space_nm=360, array_reach_nm=400, space=260;
    // width 1000 nm gives exact 2x2 = 4 cuts per via, 780 nm across):
    // (a) Inactive bridge: 3 base 2x2 vias (12 cuts < 16) pulled tight so
    //     ordinary 260 nm spacing fits (2*(780+260) = 2080 <= 2150) while
    //     360 nm does not (2*(780+360) = 2280 > 2150). Site `s1` has `bridge`
    //     (a 4th 2x2 via next to b3 -> 16 cuts -> infeasible) and `clear`
    //     (a 4th 2x2 via held far right at x >= 5000 -> 12 cuts -> feasible).
    //     An inactive bridge must NOT reject `clear`.
    {
        let mut m = empty("gf180mcuD");
        let w = 1000;
        pin(&mut m, "p_m2", "n1", "m2", (-2500, -600, -1500, 600));
        pin(&mut m, "p_m3", "n1", "m3", (-2500, -600, -1500, 600));
        pin(&mut m, "p_far_m2", "n1", "m2", (4500, -4000, 5500, -1800));
        pin(&mut m, "p_far_m3", "n1", "m3", (4500, 1800, 5500, 4000));
        the_graph(&mut m).widths.push(graph::Width {
            name: "w1".into(),
            nets: vec!["n1".into()],
            nm: w,
            layers: vec!["m2".into(), "m3".into()],
            ..Default::default()
        });
        for v in ["b1", "b2", "b3"] {
            the_graph(&mut m)
                .nodes
                .push(request_testing::via(v, "m2", "m3", None, None));
        }
        the_graph(&mut m)
            .nodes
            .push(request_testing::junction("j_far_m2", "m2", false));
        the_graph(&mut m)
            .nodes
            .push(request_testing::junction("j_far_m3", "m3", false));
        the_graph(&mut m).segments.extend([
            request_testing::segment("f1_m2", "m2", "p_m2", "b1", Direction::RIGHT, w, false),
            request_testing::segment("f1_m3", "m3", "p_m3", "b1", Direction::RIGHT, w, false),
            request_testing::segment("b12_m2", "m2", "b1", "b2", Direction::RIGHT, w, false),
            request_testing::segment("b12_m3", "m3", "b1", "b2", Direction::RIGHT, w, false),
            request_testing::segment("b23_m2", "m2", "b2", "b3", Direction::RIGHT, w, false),
            request_testing::segment("b23_m3", "m3", "b2", "b3", Direction::RIGHT, w, false),
            request_testing::segment(
                "ff_m2",
                "m2",
                "p_far_m2",
                "j_far_m2",
                Direction::UP,
                w,
                false,
            ),
            request_testing::segment(
                "ff_m3",
                "m3",
                "p_far_m3",
                "j_far_m3",
                Direction::DOWN,
                w,
                false,
            ),
        ]);
        the_graph(&mut m).distances.extend([
            graph::Distance {
                name: "tight_base".into(),
                first: "b1".into(),
                second: "b3".into(),
                most: 2150,
                across_y: false,
                ..Default::default()
            },
            graph::Distance {
                name: "hold_b1_left".into(),
                first: "p_m2".into(),
                second: "b1".into(),
                most: 1500,
                across_y: false,
                ..Default::default()
            },
        ]);
        m.stated.push(Statement {
            kind: Some(StatementKind::AllowMinSpace(Box::new(
                cell_rust_proto::ledare::RelaxationStatement {
                    nets: vec!["n1".into()],
                    why: "let ordinary via2 spacing sit at 260 nm".into(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        });
        // `bridge` puts a 4th 2x2 via right next to `b3` (within 400 nm reach).
        let bridge = graph::Alternative {
            name: "bridge".into(),
            preference_tier: 0,
            nodes: vec![request_testing::via("s1.br.v", "m2", "m3", None, None)],
            segments: vec![
                request_testing::segment(
                    "s1.br.e1",
                    "m2",
                    "b3",
                    "s1.br.v",
                    Direction::RIGHT,
                    w,
                    false,
                ),
                request_testing::segment(
                    "s1.br.e2",
                    "m3",
                    "b3",
                    "s1.br.v",
                    Direction::RIGHT,
                    w,
                    false,
                ),
                request_testing::segment(
                    "s1.br.e3",
                    "m2",
                    "s1.br.v",
                    "j_far_m2",
                    Direction::RIGHT,
                    w,
                    false,
                ),
                request_testing::segment(
                    "s1.br.e4",
                    "m3",
                    "s1.br.v",
                    "j_far_m3",
                    Direction::RIGHT,
                    w,
                    false,
                ),
            ],
            ..Default::default()
        };
        // `clear` places its via at `j_far` (x = 5000, > 2000 nm right of b3).
        let clear = graph::Alternative {
            name: "clear".into(),
            preference_tier: 1,
            nodes: vec![request_testing::via("s1.cl.v", "m2", "m3", None, None)],
            segments: vec![
                request_testing::segment(
                    "s1.cl.e1",
                    "m2",
                    "j_far_m2",
                    "s1.cl.v",
                    Direction::RIGHT,
                    w,
                    false,
                ),
                request_testing::segment(
                    "s1.cl.e2",
                    "m3",
                    "j_far_m3",
                    "s1.cl.v",
                    Direction::RIGHT,
                    w,
                    false,
                ),
            ],
            ..Default::default()
        };
        the_graph(&mut m).sites.push(graph::Site {
            name: "s1".into(),
            family: "bridge_site".into(),
            alternatives: vec![bridge, clear],
            ..Default::default()
        });
        let drawn = oracle("rule2-inactive-bridge/gf180mcuD", &m).unwrap_or_else(|| {
            panic!("inactive bridge must not reject `clear`: {:?}", lowered(&m))
        });
        assert_eq!(chose(&drawn, "s1"), "clear");
    }
    // (b) Same-orbit pair pushed over threshold by another orbit:
    //     Orbit 1 (`s1`) has two 2x2 vias (`s1.a.v1`, `s1.a.v2`, 8 cuts < 16);
    //     Orbit 2 (`s2`) has two 2x2 vias (`s2.a.v1`, `s2.a.v2`, 8 cuts < 16);
    //     joined through base junctions `jm2`/`jm3` so together all 4 reach
    //     16 cuts. Decide MUST enforce >= 360 nm even between the same-orbit
    //     pair `(s1.a.v1, s1.a.v2)`!
    {
        let mut m = empty("gf180mcuD");
        let w = 1000;
        pin(&mut m, "p_m2", "n1", "m2", (-3500, -4500, 3500, -2000));
        pin(&mut m, "p_m3", "n1", "m3", (-3500, 2000, 3500, 4500));
        the_graph(&mut m).widths.push(graph::Width {
            name: "w1".into(),
            nets: vec!["n1".into()],
            nm: w,
            layers: vec!["m2".into(), "m3".into()],
            ..Default::default()
        });
        the_graph(&mut m)
            .nodes
            .push(request_testing::junction("jm2", "m2", false));
        the_graph(&mut m)
            .nodes
            .push(request_testing::junction("jm3", "m3", false));
        the_graph(&mut m).segments.extend([
            request_testing::segment("fm2", "m2", "p_m2", "jm2", Direction::UP, w, false),
            request_testing::segment("fm3", "m3", "p_m3", "jm3", Direction::DOWN, w, false),
        ]);
        let mk_chain = |site: &str, dir: Direction| {
            let mk_alt = |aname: &str, tier: i32| graph::Alternative {
                name: aname.into(),
                preference_tier: tier,
                nodes: vec![
                    request_testing::via(&format!("{site}.{aname}.v1"), "m2", "m3", None, None),
                    request_testing::via(&format!("{site}.{aname}.v2"), "m2", "m3", None, None),
                ],
                segments: vec![
                    request_testing::segment(
                        &format!("{site}.{aname}.e1m2"),
                        "m2",
                        "jm2",
                        &format!("{site}.{aname}.v1"),
                        dir,
                        w,
                        false,
                    ),
                    request_testing::segment(
                        &format!("{site}.{aname}.e1m3"),
                        "m3",
                        "jm3",
                        &format!("{site}.{aname}.v1"),
                        dir,
                        w,
                        false,
                    ),
                    request_testing::segment(
                        &format!("{site}.{aname}.e2m2"),
                        "m2",
                        &format!("{site}.{aname}.v1"),
                        &format!("{site}.{aname}.v2"),
                        dir,
                        w,
                        false,
                    ),
                    request_testing::segment(
                        &format!("{site}.{aname}.e2m3"),
                        "m3",
                        &format!("{site}.{aname}.v1"),
                        &format!("{site}.{aname}.v2"),
                        dir,
                        w,
                        false,
                    ),
                ],
                ..Default::default()
            };
            graph::Site {
                name: site.into(),
                family: format!("chain_{site}"),
                alternatives: vec![mk_alt("a", 0), mk_alt("b", 1)],
                ..Default::default()
            }
        };
        the_graph(&mut m)
            .sites
            .push(mk_chain("s1", Direction::LEFT));
        the_graph(&mut m)
            .sites
            .push(mk_chain("s2", Direction::RIGHT));
        let drawn = oracle("rule2-same-orbit-pushed-by-other/gf180mcuD", &m)
            .unwrap_or_else(|| panic!("same-orbit Rule 2 must draw: {:?}", lowered(&m)));
        let cuts_v1: Vec<geometry::Rect> = drawn
            .shapes
            .iter()
            .filter(|(o, s)| o == "s1.a.v1" && s.layer == "via2")
            .map(|(_, s)| s.rect)
            .collect();
        let cuts_v2: Vec<geometry::Rect> = drawn
            .shapes
            .iter()
            .filter(|(o, s)| o == "s1.a.v2" && s.layer == "via2")
            .map(|(_, s)| s.rect)
            .collect();
        assert_eq!(cuts_v1.len(), 4);
        assert_eq!(cuts_v2.len(), 4);
        for a in &cuts_v1 {
            for b in &cuts_v2 {
                let dx = (b.x0 - a.x1).max(a.x0 - b.x1);
                let dy = (b.y0 - a.y1).max(a.y0 - b.y1);
                assert!(
                    dx.max(dy) >= 360,
                    "same-orbit pair in cross-orbit Rule 2 component must keep >= 360 nm, got dx={dx}, dy={dy}"
                );
            }
        }
    }
}

#[test]
fn overlapping_coupled_cut_groups_across_orbits_do_not_double_subtract_base_cost() {
    // Regression for Round-2 Finding 2:
    // Base via `bv` has horizontal wires (`axis = Some("x")`) and is forced to
    // vertical cuts (`Way::Y`) by tight obstacles, giving `not_preferred = 1`.
    // Two independent sites `s1` and `s2` each have geometrically identical
    // `couple` (with `NativeAccess.envelope = ["bv"]`, dropping the merged
    // group's preferred axis to `None`, delta = -1) and `separate` (same
    // `NativeAccess` with empty envelope) alternatives:
    //   s1: couple (tier 0), separate (tier 1)
    //   s2: couple (tier 1), separate (tier 0)
    // All 4 combinations have identical wirelength/cuts/ends:
    //   (separate, separate): pref = 1, tier = 1
    //   (couple, separate):   pref = 0, tier = 0  <-- plain-graph optimum!
    //   (couple, couple):     pref = 0, tier = 1  (double-subtracting `bv`
    //                         would wrongly give pref = -1 and beat tier 0!)
    let mut m = empty("sky130A");
    // Shared horizontal m2 collector track `tl --t_l-- bv --t_r-- tr` at y = 0
    // (140 nm exact min width fixes track y = 0 across all alternatives).
    pin(&mut m, "tl", "n", "m2", (-2500, -70, -2100, 70));
    pin(&mut m, "tr", "n", "m2", (2100, -70, 2500, 70));
    pin(&mut m, "bl", "n", "m1", (-900, -70, -500, 70));
    // Fixed-x (140 nm = sky130A m1 min width) access pins below the track.
    pin(&mut m, "p1_bot", "n", "m1", (-1570, -1500, -1430, -1100));
    pin(&mut m, "p2_bot", "n", "m1", (1430, -1500, 1570, -1100));
    drawn(&mut m, "m1", "n", (-1570, -1500, -1430, -1100));
    drawn(&mut m, "m1", "n", (1430, -1500, 1570, -1100));
    // Wall just right of `bv` on m1 blocks `bv`'s preferred horizontal 2-cut
    // orientation (`Way::X`, m1 half-x ~320 nm + 140 nm space = 460 > 360)
    // while easily permitting `Way::Y` (m1 half-x ~130 nm + 140 = 270 < 360).
    drawn(&mut m, "m1", "obs_r", (360, -250, 600, 250));
    the_graph(&mut m).nodes.extend([
        request_testing::junction("jl", "m2", false),
        request_testing::via("bv", "m1", "m2", None, None),
        request_testing::junction("jr", "m2", false),
    ]);
    the_graph(&mut m).segments.extend([
        seg("be1", "m1", "bl", "bv", Direction::RIGHT),
        seg("t_ll", "m2", "tl", "jl", Direction::RIGHT),
        seg("t_l", "m2", "jl", "bv", Direction::RIGHT),
        seg("t_r", "m2", "bv", "jr", Direction::RIGHT),
        seg("t_rr", "m2", "jr", "tr", Direction::RIGHT),
    ]);
    the_graph(&mut m).withins.push(graph::Within {
        name: "hold_bv".into(),
        item: "bv".into(),
        object: "bv_box".into(),
        end: graph::within::End::NEITHER.into(),
        points: true,
        ..Default::default()
    });
    m.objects
        .get_or_insert_default()
        .objects
        .push(request_testing::object(
            "bv_box",
            request_testing::rect(-10, -10, 10, 10),
        ));
    let top_via = |name: &str, first: &str, second: &str| {
        let mut node = request_testing::via(name, "m1", "m2", None, Some((first, second)));
        if let Some(graph::node::Kind::Via(v)) = &mut node.kind {
            v.on.get_or_insert_default().layer = "m2".into();
        }
        node
    };
    let s1 = graph::Site {
        name: "s1".into(),
        family: "c1".into(),
        alternatives: vec![
            graph::Alternative {
                name: "couple".into(),
                preference_tier: 0,
                nodes: vec![top_via("s1.c.v", "jl", "bv")],
                segments: vec![seg("s1.c.e1", "m1", "p1_bot", "s1.c.v", Direction::UP)],
                accesses: vec![graph::NativeAccess {
                    name: "s1.c.acc".into(),
                    pin: "p1_bot".into(),
                    landing: "s1.c.v".into(),
                    side: graph::native_access::Side::UP.into(),
                    envelope: vec!["bv".into()],
                    ..Default::default()
                }],
                ..Default::default()
            },
            graph::Alternative {
                name: "separate".into(),
                preference_tier: 1,
                nodes: vec![top_via("s1.s.v", "jl", "bv")],
                segments: vec![seg("s1.s.e1", "m1", "p1_bot", "s1.s.v", Direction::UP)],
                accesses: vec![graph::NativeAccess {
                    name: "s1.s.acc".into(),
                    pin: "p1_bot".into(),
                    landing: "s1.s.v".into(),
                    side: graph::native_access::Side::UP.into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let s2 = graph::Site {
        name: "s2".into(),
        family: "c2".into(),
        alternatives: vec![
            graph::Alternative {
                name: "couple".into(),
                preference_tier: 1,
                nodes: vec![top_via("s2.c.v", "bv", "jr")],
                segments: vec![seg("s2.c.e1", "m1", "p2_bot", "s2.c.v", Direction::UP)],
                accesses: vec![graph::NativeAccess {
                    name: "s2.c.acc".into(),
                    pin: "p2_bot".into(),
                    landing: "s2.c.v".into(),
                    side: graph::native_access::Side::UP.into(),
                    envelope: vec!["bv".into()],
                    ..Default::default()
                }],
                ..Default::default()
            },
            graph::Alternative {
                name: "separate".into(),
                preference_tier: 0,
                nodes: vec![top_via("s2.s.v", "bv", "jr")],
                segments: vec![seg("s2.s.e1", "m1", "p2_bot", "s2.s.v", Direction::UP)],
                accesses: vec![graph::NativeAccess {
                    name: "s2.s.acc".into(),
                    pin: "p2_bot".into(),
                    landing: "s2.s.v".into(),
                    side: graph::native_access::Side::UP.into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    the_graph(&mut m).sites.push(s1);
    the_graph(&mut m).sites.push(s2);
    let drawn = oracle("overlapping-coupled-groups/sky130A", &m)
        .unwrap_or_else(|| panic!("overlapping coupled groups must draw: {:?}", lowered(&m)));
    assert_eq!(chose(&drawn, "s1"), "couple");
    assert_eq!(chose(&drawn, "s2"), "separate");
    assert_eq!(drawn.objective.choices_not_preferred, 0);
}

#[test]
fn two_orbits_overriding_base_via_end_pad_room_reconcile_untouched_and_coactive() {
    // Regression for Round-2 Finding 3 on gf180mcuD (m2 has G13 end-pad room):
    // Base via `bv` (`m1 -> m2`) has a vertical `m2` segment going UP (line-end
    // on m2 in D_uncond). Two independent sites `s1` and `s2` can each attach a
    // horizontal `m2` segment directly to `bv` (changing `bv`'s `$room.bv.m2.*`
    // binding) or route to `pm2_up` without touching `bv`. Verify BOTH:
    // (a) Neither site touches `bv` -> `bv` retains its D_uncond room binding;
    // (b) Both sites attach to `bv` simultaneously -> co-active reconciliation
    //     succeeds and matches the plain-graph oracle.
    let build = |attach_shorter: bool| {
        let mut m = empty("gf180mcuD");
        pin(&mut m, "pm1", "n", "m1", (-200, -1400, 200, -900));
        let top_y = 2200;
        pin(&mut m, "pm2_up", "n", "m2", (-200, top_y, 200, top_y + 400));
        let side_y = if attach_shorter { 0 } else { top_y };
        pin(
            &mut m,
            "pl",
            "n",
            "m2",
            (-2200, side_y, -1600, side_y + 400),
        );
        pin(&mut m, "pr", "n", "m2", (1600, side_y, 2200, side_y + 400));
        the_graph(&mut m)
            .nodes
            .push(request_testing::via("bv", "m1", "m2", None, None));
        the_graph(&mut m).segments.extend([
            seg("b_m1", "m1", "pm1", "bv", Direction::UP),
            seg("b_m2", "m2", "bv", "pm2_up", Direction::UP),
        ]);
        let s1 = graph::Site {
            name: "s1".into(),
            family: "ov1".into(),
            alternatives: vec![
                // `attach` joins `pl` directly to `bv` on m2.
                if attach_shorter {
                    graph::Alternative {
                        name: "attach".into(),
                        preference_tier: 0,
                        segments: vec![seg("s1.a.e", "m2", "bv", "pl", Direction::LEFT)],
                        ..Default::default()
                    }
                } else {
                    graph::Alternative {
                        name: "attach".into(),
                        preference_tier: 1,
                        nodes: vec![request_testing::junction("s1.a.j", "m2", false)],
                        segments: vec![
                            seg("s1.a.e1", "m2", "pl", "s1.a.j", Direction::DOWN),
                            seg("s1.a.e2", "m2", "s1.a.j", "bv", Direction::RIGHT),
                        ],
                        ..Default::default()
                    }
                },
                // `skip` joins `pl` to `pm2_up` without touching `bv`.
                if attach_shorter {
                    graph::Alternative {
                        name: "skip".into(),
                        preference_tier: 1,
                        nodes: vec![request_testing::junction("s1.s.j", "m2", false)],
                        segments: vec![
                            seg("s1.s.e1", "m2", "pl", "s1.s.j", Direction::UP),
                            seg("s1.s.e2", "m2", "s1.s.j", "pm2_up", Direction::RIGHT),
                        ],
                        ..Default::default()
                    }
                } else {
                    graph::Alternative {
                        name: "skip".into(),
                        preference_tier: 0,
                        segments: vec![seg("s1.s.e", "m2", "pl", "pm2_up", Direction::RIGHT)],
                        ..Default::default()
                    }
                },
            ],
            ..Default::default()
        };
        let s2 = graph::Site {
            name: "s2".into(),
            family: "ov2".into(),
            alternatives: vec![
                if attach_shorter {
                    graph::Alternative {
                        name: "attach".into(),
                        preference_tier: 0,
                        segments: vec![seg("s2.a.e", "m2", "bv", "pr", Direction::RIGHT)],
                        ..Default::default()
                    }
                } else {
                    graph::Alternative {
                        name: "attach".into(),
                        preference_tier: 1,
                        nodes: vec![request_testing::junction("s2.a.j", "m2", false)],
                        segments: vec![
                            seg("s2.a.e1", "m2", "pr", "s2.a.j", Direction::DOWN),
                            seg("s2.a.e2", "m2", "s2.a.j", "bv", Direction::LEFT),
                        ],
                        ..Default::default()
                    }
                },
                if attach_shorter {
                    graph::Alternative {
                        name: "skip".into(),
                        preference_tier: 1,
                        nodes: vec![request_testing::junction("s2.s.j", "m2", false)],
                        segments: vec![
                            seg("s2.s.e1", "m2", "pr", "s2.s.j", Direction::UP),
                            seg("s2.s.e2", "m2", "s2.s.j", "pm2_up", Direction::LEFT),
                        ],
                        ..Default::default()
                    }
                } else {
                    graph::Alternative {
                        name: "skip".into(),
                        preference_tier: 0,
                        segments: vec![seg("s2.s.e", "m2", "pr", "pm2_up", Direction::LEFT)],
                        ..Default::default()
                    }
                },
            ],
            ..Default::default()
        };
        the_graph(&mut m).sites.push(s1);
        the_graph(&mut m).sites.push(s2);
        m
    };
    let m_untouched = build(false);
    let drawn_u = oracle("two-orbit-base-override-untouched/gf180mcuD", &m_untouched)
        .unwrap_or_else(|| panic!("untouched case must draw: {:?}", lowered(&m_untouched)));
    assert_eq!(chose(&drawn_u, "s1"), "skip");
    assert_eq!(chose(&drawn_u, "s2"), "skip");

    let m_both = build(true);
    let drawn_b = oracle("two-orbit-base-override-coactive/gf180mcuD", &m_both)
        .unwrap_or_else(|| panic!("co-active case must draw: {:?}", lowered(&m_both)));
    assert_eq!(chose(&drawn_b, "s1"), "attach");
    assert_eq!(chose(&drawn_b, "s2"), "attach");
}

#[test]
fn parallel_private_vias_connecting_same_conductors_incur_no_single_cut_penalty() {
    // Regression for Round-2 Finding 4:
    // Alternative `parallel` connects `pm1` (left) and `pm2` (right) with TWO
    // parallel single-cut `m1 -> m2` vias (`s.p.v1` inside the tight slot at
    // (0, 0), and `s.p.v2` via an upper branch). Alternative `one_squeezed`
    // has much shorter wirelength (only the single via in the tight slot at
    // (0, 0)), where `m1`/`m2` walls allow 1 cut (`Way::One`) but block both
    // 2-cut orientations (`connections_by_one_cut = 1`). Plain lowering
    // assigns 0 single-cut penalties to `parallel` (two vias join the same
    // `(pm1, pm2)` conductor pair), so `parallel` beats the shorter
    // `one_squeezed` on level 0.
    for pdk in PDKS {
        let mut m = empty(pdk);
        let (hy1, hy2, dx, dy) = if pdk == "gf180mcuD" {
            (115, 140, 560, 560)
        } else {
            (70, 70, 360, 360)
        };
        pin(&mut m, "pm1", "n", "m1", (-1100, -hy1, -650, hy1));
        pin(&mut m, "pm2", "n", "m2", (650, -hy2, 1100, hy2));
        // Metal walls around (0, 0) leave room for a 1-cut via while blocking
        // BOTH 2-cut orientations on `s.slot`:
        //   obs_l on m2 (left of slot, clear of m1 wire from pm1)
        //   obs_r on m1 (right of slot, clear of m2 wire to pm2)
        //   obs_b / obs_t on m1 (below/above slot, clear of horizontal wire)
        drawn(&mut m, "m2", "obs_l", (-dx - 300, -100, -dx, 100));
        drawn(&mut m, "m1", "obs_r", (dx, -100, dx + 300, 100));
        drawn(&mut m, "m1", "obs_b", (-150, -dy - 300, 150, -dy));
        // Put the top wall on a routed base segment so `open_orders` cleanly
        // routes `parallel`'s upper branch `s.p.v2` above it while still
        // blocking `Way::Y` on `s.slot`!
        pin(&mut m, "ot_l", "obs_t", "m1", (-400, dy, -100, dy + 300));
        pin(&mut m, "ot_r", "obs_t", "m1", (100, dy, 400, dy + 300));
        the_graph(&mut m)
            .segments
            .push(seg("ot_bar", "m1", "ot_l", "ot_r", Direction::RIGHT));
        let parallel = graph::Alternative {
            name: "parallel".into(),
            preference_tier: 0,
            nodes: vec![
                request_testing::via("s.p.v1", "m1", "m2", None, None),
                request_testing::junction("s.p.j1", "m1", false),
                request_testing::via("s.p.v2", "m1", "m2", None, None),
                request_testing::junction("s.p.j2", "m2", false),
            ],
            segments: vec![
                seg("s.p.e1a", "m1", "pm1", "s.p.v1", Direction::RIGHT),
                seg("s.p.e1b", "m2", "s.p.v1", "pm2", Direction::RIGHT),
                seg("s.p.e2a", "m1", "pm1", "s.p.j1", Direction::UP),
                seg("s.p.e2b", "m1", "s.p.j1", "s.p.v2", Direction::RIGHT),
                seg("s.p.e2c", "m2", "s.p.v2", "s.p.j2", Direction::RIGHT),
                seg("s.p.e2d", "m2", "s.p.j2", "pm2", Direction::DOWN),
            ],
            bindings: vec![bind("s.slot", "s.p.v1")],
            ..Default::default()
        };
        let one_squeezed = graph::Alternative {
            name: "one_squeezed".into(),
            preference_tier: 1,
            nodes: vec![request_testing::via("s.o.v", "m1", "m2", None, None)],
            segments: vec![
                seg("s.o.e1", "m1", "pm1", "s.o.v", Direction::RIGHT),
                seg("s.o.e2", "m2", "s.o.v", "pm2", Direction::RIGHT),
            ],
            bindings: vec![bind("s.slot", "s.o.v")],
            ..Default::default()
        };
        the_graph(&mut m).sites.push(graph::Site {
            name: "s".into(),
            family: "par_vias".into(),
            slots: vec!["s.slot".into()],
            alternatives: vec![parallel, one_squeezed],
            ..Default::default()
        });
        the_graph(&mut m).withins.push(graph::Within {
            name: "hold_slot".into(),
            item: "s.slot".into(),
            object: "slot_box".into(),
            end: graph::within::End::NEITHER.into(),
            points: true,
            ..Default::default()
        });
        m.objects
            .get_or_insert_default()
            .objects
            .push(request_testing::object(
                "slot_box",
                request_testing::rect(-10, -10, 10, 10),
            ));
        let drawn = oracle(&format!("parallel-private-vias/{pdk}"), &m)
            .unwrap_or_else(|| panic!("parallel vias must draw ({pdk}): {:?}", lowered(&m)));
        assert_eq!(chose(&drawn, "s"), "parallel", "{pdk}");
        assert_eq!(drawn.objective.connections_by_one_cut, 0, "{pdk}");
        let v1_cuts = drawn
            .shapes
            .iter()
            .filter(|(o, s)| o == "s.p.v1" && s.layer == "via1")
            .count();
        let v2_cuts = drawn
            .shapes
            .iter()
            .filter(|(o, s)| o == "s.p.v2" && s.layer == "via1")
            .count();
        assert_eq!((v1_cuts, v2_cuts), (1, 1), "{pdk}");
    }
}

#[test]
fn decide_selects_alternative_that_consumes_authored_width_unused_by_base() {
    // Regression for Round-2 Finding 5:
    // Authored `width("w_m2", nets=["n"], nm=600, layers=["m2"])` has no
    // consumer in the base graph. `m1_only` is shorter and preferred by tier
    // but leaves `w_m2` unused (Draw refuses it); `uses_m2` carries an `m2`
    // segment of `n` and satisfies `w_m2`. Decide must pick `uses_m2`.
    for pdk in PDKS {
        let mut m = empty(pdk);
        pin(&mut m, "p1", "n", "m1", (-1500, -400, -1000, 400));
        pin(&mut m, "p2", "n", "m1", (1000, -400, 1500, 400));
        the_graph(&mut m).widths.push(graph::Width {
            name: "w_m2".into(),
            nets: vec!["n".into()],
            nm: 600,
            layers: vec!["m2".into()],
            ..Default::default()
        });
        let m1_only = graph::Alternative {
            name: "m1_only".into(),
            preference_tier: 0,
            segments: vec![seg("s.m1.e", "m1", "p1", "p2", Direction::RIGHT)],
            ..Default::default()
        };
        let uses_m2 = graph::Alternative {
            name: "uses_m2".into(),
            preference_tier: 1,
            nodes: vec![
                request_testing::via("s.m2.v1", "m1", "m2", None, None),
                request_testing::via("s.m2.v2", "m1", "m2", None, None),
            ],
            segments: vec![
                seg("s.m2.e1", "m1", "p1", "s.m2.v1", Direction::RIGHT),
                request_testing::segment(
                    "s.m2.e2",
                    "m2",
                    "s.m2.v1",
                    "s.m2.v2",
                    Direction::RIGHT,
                    600,
                    false,
                ),
                seg("s.m2.e3", "m1", "s.m2.v2", "p2", Direction::RIGHT),
            ],
            ..Default::default()
        };
        the_graph(&mut m).sites.push(graph::Site {
            name: "s".into(),
            family: "width_use".into(),
            alternatives: vec![m1_only, uses_m2],
            ..Default::default()
        });
        let drawn = oracle(&format!("width-consumer/{pdk}"), &m)
            .unwrap_or_else(|| panic!("width consumer must draw ({pdk}): {:?}", lowered(&m)));
        assert_eq!(chose(&drawn, "s"), "uses_m2", "{pdk}");
    }
}

#[test]
fn site_metal_uses_mp10_one_percent_gate_coverage_allowance() {
    // Regression for Round-2 Finding 6:
    // Matched group (`M1`, `M2`) with `NO_UNRELATED_CONDUCTORS` (MP.10, 1%
    // gate area budget). `M1`'s gate is `(0, -500, 2000, 500)` (2.0 um^2,
    // 1% = 0.02 um^2, allowing up to 20 nm horizontal grazing across its
    // 1000 nm height). Verify:
    // (a) A 10 nm grazing crossing (`0.5% < 1%`) is permitted, so `graze` wins
    //     just as on the materialized plain graph;
    // (b) A 30 nm crossing (`1.5% > 1%`) exceeds the budget, so `clear` wins.
    for pdk in PDKS {
        let build = |graze_nm: i64| {
            let mut m = empty(pdk);
            let hw = if pdk == "gf180mcuD" { 115 } else { 70 };
            let cx = graze_nm - hw;
            pin(&mut m, "u", "other", "m1", (cx - hw, 1200, cx + hw, 1600));
            pin(&mut m, "l", "other", "m1", (cx - hw, -1600, cx + hw, -1200));
            gate(&mut m, "M1", ("d1", "mg", "sm"), (0, -500, 2000, 500));
            gate(&mut m, "M2", ("d2", "mg", "sm"), (4000, -500, 6000, 500));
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
                            ],
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                });
            }
            let graze = graph::Alternative {
                name: "graze".into(),
                preference_tier: 0,
                segments: vec![seg("s.g.e", "m1", "u", "l", Direction::DOWN)],
                ..Default::default()
            };
            let clear = graph::Alternative {
                name: "clear".into(),
                preference_tier: 1,
                nodes: vec![
                    request_testing::junction("s.c.ju", "m1", false),
                    request_testing::junction("s.c.jl", "m1", false),
                ],
                segments: vec![
                    seg("s.c.e1", "m1", "u", "s.c.ju", Direction::LEFT),
                    seg("s.c.e2", "m1", "s.c.ju", "s.c.jl", Direction::DOWN),
                    seg("s.c.e3", "m1", "s.c.jl", "l", Direction::RIGHT),
                ],
                ..Default::default()
            };
            the_graph(&mut m).sites.push(graph::Site {
                name: "s".into(),
                family: "mp10_budget".into(),
                alternatives: vec![graze, clear],
                ..Default::default()
            });
            m
        };
        let m_ok = build(10);
        let drawn_ok = oracle(&format!("mp10-graze-allowed/{pdk}"), &m_ok)
            .unwrap_or_else(|| panic!("0.5% graze must draw ({pdk}): {:?}", lowered(&m_ok)));
        assert_eq!(chose(&drawn_ok, "s"), "graze", "{pdk}");

        let m_over = build(30);
        let drawn_over =
            oracle(&format!("mp10-graze-over-budget/{pdk}"), &m_over).unwrap_or_else(|| {
                panic!(
                    "1.5% graze must fall back to clear ({pdk}): {:?}",
                    lowered(&m_over)
                )
            });
        assert_eq!(chose(&drawn_over, "s"), "clear", "{pdk}");
    }
}

#[test]
fn base_via_room_override_widening_past_uncond_edge_bounds_draws_and_matches_oracle() {
    // Regression for Round-3 Finding 2:
    // On gf180mcuD, base via `bv` (`m1 -> m2`) has only horizontal m1 and
    // horizontal m2 wires in `D_uncond` (`pl -> bv`), so `bv` has a horizontal
    // m2 line-end and NO vertical m2 line-end: `D_uncond`'s `edge_bounds` on
    // `$room.bv.m2.y0` stop at `Way::Y`'s bare pad edge (`-450 nm`).
    // Site `s`'s shorter alternative `attach_vert` attaches a vertical m2
    // segment `bv -> pt (UP)` directly to `bv`, creating a vertical m2
    // line-end whose `Way::Y` G13 end-pad extends further in `-Y` — strictly
    // outside `D_uncond`'s `edge_bounds`. An `m1` wall right of `bv` forces
    // `bv` into `Way::Y`. Relaxing stale `D_uncond` `edge_bounds` lets
    // `attach_vert` succeed in Decide and match the plain-graph oracle.
    let mut m = empty("gf180mcuD");
    pin(&mut m, "bl", "n", "m1", (-1200, -115, -600, 115));
    pin(&mut m, "pl", "n", "m2", (-2400, -140, -1800, 140));
    pin(&mut m, "pt", "n", "m2", (-140, 1800, 140, 2400));
    // Unrelated base wire below and right of `bv` fixes `$box.bottom` and
    // `$box.right` past `bv`'s widened room so `attach_vert` strictly wins on
    // wirelength.
    pin(&mut m, "al", "anc", "m1", (-2400, -1100, -2000, -800));
    pin(&mut m, "ar", "anc", "m1", (600, -1100, 1000, -800));
    // Wall just right of `bv` on m1 blocks `Way::X` (m1 half-x 450 + 230 = 680
    // > 560) while permitting `Way::Y` (m1 end-pad room 295 + 230 = 525 < 560).
    drawn(&mut m, "m1", "obs_r", (560, -300, 900, 300));
    the_graph(&mut m)
        .nodes
        .push(request_testing::via("bv", "m1", "m2", None, None));
    the_graph(&mut m).segments.extend([
        seg("b_m1", "m1", "bl", "bv", Direction::RIGHT),
        seg("b_m2", "m2", "pl", "bv", Direction::RIGHT),
        seg("anc_e", "m1", "al", "ar", Direction::RIGHT),
    ]);
    the_graph(&mut m).withins.push(graph::Within {
        name: "hold_bv".into(),
        item: "bv".into(),
        object: "bv_box".into(),
        end: graph::within::End::NEITHER.into(),
        points: true,
        ..Default::default()
    });
    m.objects
        .get_or_insert_default()
        .objects
        .push(request_testing::object(
            "bv_box",
            request_testing::rect(-10, -10, 10, 10),
        ));
    let attach_vert = graph::Alternative {
        name: "attach_vert".into(),
        preference_tier: 0,
        segments: vec![seg("s.v.e", "m2", "bv", "pt", Direction::UP)],
        ..Default::default()
    };
    let detour = graph::Alternative {
        name: "detour".into(),
        preference_tier: 1,
        nodes: vec![request_testing::junction("s.d.j", "m2", false)],
        segments: vec![
            seg("s.d.e1", "m2", "pl", "s.d.j", Direction::UP),
            seg("s.d.e2", "m2", "s.d.j", "pt", Direction::RIGHT),
        ],
        ..Default::default()
    };
    the_graph(&mut m).sites.push(graph::Site {
        name: "s".into(),
        family: "widen_room".into(),
        alternatives: vec![attach_vert, detour],
        ..Default::default()
    });
    let drawn = oracle("base-room-override-widen/gf180mcuD", &m)
        .unwrap_or_else(|| panic!("widened base room override must draw: {:?}", lowered(&m)));
    assert_eq!(chose(&drawn, "s"), "attach_vert");
}

#[test]
fn widened_base_via_room_discovers_clearance_order_against_base_wire() {
    // Regression for Round-4 Finding 1:
    // Same setup as `base_via_room_override_widening`, plus a movable base m2
    // wire `bar_e` below `bv` with pin y window `[-1300, -760]` (`y1 <= -760`).
    // Across EVERY cut mode in `D_uncond`, `$room.bv.m2.y0 >= -450`, so
    // `-450 - (-760) = 310 >= 280` (m2 space) — `D_uncond` proves `(bv, bar_e)`
    // already separated. When `attach_vert` widens `Way::Y`'s `$room.bv.m2.y0`
    // past `-450` (to `-555`), `-555 - (-760) = 205 < 280`, so Decide must
    // discover the clearance order `bv above bar_e` and push `bar_e` down so
    // `draw_pass` succeeds and matches the plain-graph oracle.
    let mut m = empty("gf180mcuD");
    pin(&mut m, "bl", "n", "m1", (-1200, -115, -600, 115));
    pin(&mut m, "pl", "n", "m2", (-2400, -140, -1800, 140));
    pin(&mut m, "pt", "n", "m2", (-140, 1800, 140, 2400));
    // Movable base m2 wire below `bv`: clear of `D_uncond`'s `-450` room at
    // its upper edge (`-760`), but collided by `attach_vert`'s widened room.
    pin(&mut m, "bar_l", "other", "m2", (-1200, -1300, -800, -760));
    pin(&mut m, "bar_r", "other", "m2", (800, -1300, 1200, -760));
    drawn(&mut m, "m1", "obs_r", (560, -300, 900, 300));
    the_graph(&mut m)
        .nodes
        .push(request_testing::via("bv", "m1", "m2", None, None));
    the_graph(&mut m).segments.extend([
        seg("b_m1", "m1", "bl", "bv", Direction::RIGHT),
        seg("b_m2", "m2", "pl", "bv", Direction::RIGHT),
        seg("bar_e", "m2", "bar_l", "bar_r", Direction::RIGHT),
    ]);
    the_graph(&mut m).withins.push(graph::Within {
        name: "hold_bv".into(),
        item: "bv".into(),
        object: "bv_box".into(),
        end: graph::within::End::NEITHER.into(),
        points: true,
        ..Default::default()
    });
    m.objects
        .get_or_insert_default()
        .objects
        .push(request_testing::object(
            "bv_box",
            request_testing::rect(-10, -10, 10, 10),
        ));
    let attach_vert = graph::Alternative {
        name: "attach_vert".into(),
        preference_tier: 0,
        segments: vec![seg("s.v.e", "m2", "bv", "pt", Direction::UP)],
        ..Default::default()
    };
    let detour = graph::Alternative {
        name: "detour".into(),
        preference_tier: 1,
        nodes: vec![request_testing::junction("s.d.j", "m2", false)],
        segments: vec![
            seg("s.d.e1", "m2", "pl", "s.d.j", Direction::UP),
            seg("s.d.e2", "m2", "s.d.j", "pt", Direction::RIGHT),
        ],
        ..Default::default()
    };
    the_graph(&mut m).sites.push(graph::Site {
        name: "s".into(),
        family: "widen_room_order".into(),
        alternatives: vec![attach_vert, detour],
        ..Default::default()
    });
    let drawn = oracle("base-room-override-clearance-order/gf180mcuD", &m)
        .unwrap_or_else(|| panic!("widened room clearance order must draw: {:?}", lowered(&m)));
    assert_eq!(chose(&drawn, "s"), "attach_vert");
}

#[test]
fn merged_coupled_groups_preserve_earliest_base_vias_line_axis_on_gf180() {
    // Regression for Round-3 Finding 3:
    // On gf180mcuD (where `via1` has G13 end-pad layers on m1/m2), base vias
    // `bv1` (`line = Some("x")`) and `bv2` (`line = Some("y")`) sit on one
    // horizontal m2 collector track (`bv1` precedes `bv2` in `graph.nodes`).
    // Site `s1` couples `[bv1, bv2]` (combined `line = Some("x")`) and site
    // `s2` couples `[bv2]` (`line = Some("y")`). When both couple, the merged
    // component must keep `bv1`'s `line = Some("x")` — matching plain
    // `via_choices::line_axis` — rather than erasing `line` to `None`.
    let mut m = empty("gf180mcuD");
    pin(&mut m, "tl", "n", "m2", (-4200, -140, -3700, 140));
    pin(&mut m, "tr", "n", "m2", (3700, -140, 4200, 140));
    // `bv1`: horizontal m1 pin/wire -> `line = Some("x")`.
    pin(&mut m, "b1_m1", "n", "m1", (-1800, -115, -1300, 115));
    // `bv2`: vertical m1 wire from below -> `line = Some("y")`.
    pin(&mut m, "b2_m1", "n", "m1", (885, -1800, 1115, -1300));
    // Fixed-x (230 nm = gf180mcuD m1 min width) access pins below the track.
    pin(&mut m, "p1_bot", "n", "m1", (-2715, -2200, -2485, -1700));
    pin(&mut m, "p2_bot", "n", "m1", (2485, -2200, 2715, -1700));
    drawn(&mut m, "m1", "n", (-2715, -2200, -2485, -1700));
    drawn(&mut m, "m1", "n", (2485, -2200, 2715, -1700));
    // Force `bv1` (and thus the merged group) to `Way::Y` so `line = Some("x")`
    // incurs a positive `line_ends` penalty while erasing `line` to `None` would
    // wrongly drop `line_ends` to 0!
    drawn(&mut m, "m1", "obs1", (-480, -300, -200, 300));
    the_graph(&mut m).nodes.extend([
        request_testing::junction("jl", "m2", false),
        request_testing::via("bv1", "m1", "m2", None, None),
        request_testing::via("bv2", "m1", "m2", None, None),
        request_testing::junction("jr", "m2", false),
    ]);
    the_graph(&mut m).segments.extend([
        seg("be1", "m1", "b1_m1", "bv1", Direction::RIGHT),
        seg("be2", "m1", "b2_m1", "bv2", Direction::UP),
        seg("t_ll", "m2", "tl", "jl", Direction::RIGHT),
        seg("t_l", "m2", "jl", "bv1", Direction::RIGHT),
        seg("t_m", "m2", "bv1", "bv2", Direction::RIGHT),
        seg("t_r", "m2", "bv2", "jr", Direction::RIGHT),
        seg("t_rr", "m2", "jr", "tr", Direction::RIGHT),
    ]);
    the_graph(&mut m).withins.push(graph::Within {
        name: "hold_bv1".into(),
        item: "bv1".into(),
        object: "bv1_box".into(),
        end: graph::within::End::NEITHER.into(),
        points: true,
        ..Default::default()
    });
    m.objects
        .get_or_insert_default()
        .objects
        .push(request_testing::object(
            "bv1_box",
            request_testing::rect(-1010, -10, -990, 10),
        ));
    let top_via = |name: &str, first: &str, second: &str| {
        let mut node = request_testing::via(name, "m1", "m2", None, Some((first, second)));
        if let Some(graph::node::Kind::Via(v)) = &mut node.kind {
            v.on.get_or_insert_default().layer = "m2".into();
        }
        node
    };
    let s1 = graph::Site {
        name: "s1".into(),
        family: "l1".into(),
        alternatives: vec![
            graph::Alternative {
                name: "couple_both".into(),
                preference_tier: 0,
                nodes: vec![top_via("s1.c.v", "jl", "bv1")],
                segments: vec![seg("s1.c.e1", "m1", "p1_bot", "s1.c.v", Direction::UP)],
                accesses: vec![graph::NativeAccess {
                    name: "s1.c.acc".into(),
                    pin: "p1_bot".into(),
                    landing: "s1.c.v".into(),
                    side: graph::native_access::Side::UP.into(),
                    envelope: vec!["bv1".into(), "bv2".into()],
                    ..Default::default()
                }],
                ..Default::default()
            },
            graph::Alternative {
                name: "separate".into(),
                preference_tier: 1,
                nodes: vec![top_via("s1.s.v", "jl", "bv1")],
                segments: vec![seg("s1.s.e1", "m1", "p1_bot", "s1.s.v", Direction::UP)],
                accesses: vec![graph::NativeAccess {
                    name: "s1.s.acc".into(),
                    pin: "p1_bot".into(),
                    landing: "s1.s.v".into(),
                    side: graph::native_access::Side::UP.into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let s2 = graph::Site {
        name: "s2".into(),
        family: "l2".into(),
        alternatives: vec![
            graph::Alternative {
                name: "couple_bv2".into(),
                preference_tier: 0,
                nodes: vec![top_via("s2.c.v", "bv2", "jr")],
                segments: vec![seg("s2.c.e1", "m1", "p2_bot", "s2.c.v", Direction::UP)],
                accesses: vec![graph::NativeAccess {
                    name: "s2.c.acc".into(),
                    pin: "p2_bot".into(),
                    landing: "s2.c.v".into(),
                    side: graph::native_access::Side::UP.into(),
                    envelope: vec!["bv2".into()],
                    ..Default::default()
                }],
                ..Default::default()
            },
            graph::Alternative {
                name: "separate".into(),
                preference_tier: 1,
                nodes: vec![top_via("s2.s.v", "bv2", "jr")],
                segments: vec![seg("s2.s.e1", "m1", "p2_bot", "s2.s.v", Direction::UP)],
                accesses: vec![graph::NativeAccess {
                    name: "s2.s.acc".into(),
                    pin: "p2_bot".into(),
                    landing: "s2.s.v".into(),
                    side: graph::native_access::Side::UP.into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    the_graph(&mut m).sites.push(s1);
    the_graph(&mut m).sites.push(s2);
    let drawn = oracle("merged-coupled-line-axis/gf180mcuD", &m)
        .unwrap_or_else(|| panic!("merged coupled line axis must draw: {:?}", lowered(&m)));
    assert_eq!(chose(&drawn, "s1"), "separate");
    assert_eq!(chose(&drawn, "s2"), "couple_bv2");
}

#[test]
fn many_orbits_coupled_to_one_collector_base_via_scale_linearly() {
    // Regression for Round-3 Finding 4:
    // 16 independent sites (16 distinct orbits -> 2^16 = 65,536 Cartesian
    // states under naive enumeration) all land on one horizontal m2 collector
    // track and offer an alternative coupling to the same base via `bv` via
    // `NativeAccess.envelope`. The linear O(|comp|) encoding handles all 16
    // orbits without Cartesian blowup, selects `couple` on `s0` (tier 0) and
    // `separate` on `s1..s15` (tier 0), and achieves `choices_not_preferred = 0`.
    let n_sites = 16usize;
    let pitch = 900i64;
    let half_span = (n_sites as i64 / 2 + 1) * pitch;
    let mut m = empty("sky130A");
    pin(
        &mut m,
        "tl",
        "n",
        "m2",
        (-half_span - 800, -70, -half_span - 400, 70),
    );
    pin(
        &mut m,
        "tr",
        "n",
        "m2",
        (half_span + 400, -70, half_span + 800, 70),
    );
    pin(&mut m, "bl", "n", "m1", (-650, -70, -350, 70));
    drawn(&mut m, "m1", "obs_r", (360, -250, 560, 250));
    the_graph(&mut m).nodes.extend([
        request_testing::junction("jl", "m2", false),
        request_testing::via("bv", "m1", "m2", None, None),
        request_testing::junction("jr", "m2", false),
    ]);
    the_graph(&mut m).segments.extend([
        seg("be1", "m1", "bl", "bv", Direction::RIGHT),
        seg("t_ll", "m2", "tl", "jl", Direction::RIGHT),
        seg("t_l", "m2", "jl", "bv", Direction::RIGHT),
        seg("t_r", "m2", "bv", "jr", Direction::RIGHT),
        seg("t_rr", "m2", "jr", "tr", Direction::RIGHT),
    ]);
    the_graph(&mut m).withins.push(graph::Within {
        name: "hold_bv".into(),
        item: "bv".into(),
        object: "bv_box".into(),
        end: graph::within::End::NEITHER.into(),
        points: true,
        ..Default::default()
    });
    m.objects
        .get_or_insert_default()
        .objects
        .push(request_testing::object(
            "bv_box",
            request_testing::rect(-10, -10, 10, 10),
        ));
    let top_via = |name: &str, first: &str, second: &str| {
        let mut node = request_testing::via(name, "m1", "m2", None, Some((first, second)));
        if let Some(graph::node::Kind::Via(v)) = &mut node.kind {
            v.on.get_or_insert_default().layer = "m2".into();
        }
        node
    };
    for i in 0..n_sites {
        let left = i < n_sites / 2;
        let idx = if left {
            (n_sites / 2 - i) as i64
        } else {
            (i - n_sites / 2 + 1) as i64
        };
        let cx = if left { -idx * pitch } else { idx * pitch };
        let (t0, t1) = if left { ("jl", "bv") } else { ("bv", "jr") };
        let pin_name = format!("p{i}_bot");
        pin(
            &mut m,
            &pin_name,
            "n",
            "m1",
            (cx - 70, -1500, cx + 70, -1100),
        );
        drawn(&mut m, "m1", "n", (cx - 70, -1500, cx + 70, -1100));
        let (couple_tier, sep_tier) = if i == 0 { (0, 1) } else { (1, 0) };
        let s = graph::Site {
            name: format!("s{i}"),
            family: format!("c{i}"),
            alternatives: vec![
                graph::Alternative {
                    name: "couple".into(),
                    preference_tier: couple_tier,
                    nodes: vec![top_via(&format!("s{i}.c.v"), t0, t1)],
                    segments: vec![seg(
                        &format!("s{i}.c.e1"),
                        "m1",
                        &pin_name,
                        &format!("s{i}.c.v"),
                        Direction::UP,
                    )],
                    accesses: vec![graph::NativeAccess {
                        name: format!("s{i}.c.acc"),
                        pin: pin_name.clone(),
                        landing: format!("s{i}.c.v"),
                        side: graph::native_access::Side::UP.into(),
                        envelope: vec!["bv".into()],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                graph::Alternative {
                    name: "separate".into(),
                    preference_tier: sep_tier,
                    nodes: vec![top_via(&format!("s{i}.s.v"), t0, t1)],
                    segments: vec![seg(
                        &format!("s{i}.s.e1"),
                        "m1",
                        &pin_name,
                        &format!("s{i}.s.v"),
                        Direction::UP,
                    )],
                    accesses: vec![graph::NativeAccess {
                        name: format!("s{i}.s.acc"),
                        pin: pin_name.clone(),
                        landing: format!("s{i}.s.v"),
                        side: graph::native_access::Side::UP.into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        the_graph(&mut m).sites.push(s);
    }
    let drawn = lowered(&m)
        .unwrap_or_else(|e| panic!("16-orbit coupled collector track must draw cleanly: {e:?}"));
    assert_eq!(chose(&drawn, "s0"), "couple");
    for i in 1..n_sites {
        assert_eq!(chose(&drawn, &format!("s{i}")), "separate", "site s{i}");
    }
    assert_eq!(drawn.objective.choices_not_preferred, 0);
}

/// Open-site rooms and the failure of a graph of sites said alternative by
/// alternative (proposals/done/lowering_construction_choices.md, step 2b-2): the
/// track between two rows pinned 400 nm apart (`rooms::track_request`) as
/// the alternatives of a site, each a track of its own width through a
/// junction that the rows' order holds between them by the site's slot.
mod open_sites {
    use super::*;
    use crate::tests::rooms::{move_upper, track_request};
    use graph_rust_proto::ledare::routing::spatial_order::Direction::TOP_TO_BOTTOM;
    use metric::Native;

    /// Items in order from the top down.
    fn order(items: &[&str]) -> graph::SpatialOrder {
        graph::SpatialOrder {
            direction: TOP_TO_BOTTOM.into(),
            items: items.iter().map(|n| n.to_string()).collect(),
            ..Default::default()
        }
    }

    /// Site `name` of slot `<name>.mid`: each of `tracks`, an alternative
    /// of its name, width and tier, the track from wide0 to wide1 on m3
    /// through a junction of its own that it binds to the slot; and of
    /// `unbound`, an alternative of the same width that binds none.
    fn track_site(name: &str, tracks: &[(&str, i64, i32)], unbound: bool) -> graph::Site {
        let slot = format!("{name}.mid");
        let mut alternatives: Vec<graph::Alternative> = tracks
            .iter()
            .map(|&(alt, width, tier)| {
                let id = |item: &str| format!("{name}.{alt}.{item}");
                graph::Alternative {
                    name: alt.into(),
                    preference_tier: tier,
                    nodes: vec![request_testing::junction(&id("j"), "m3", false)],
                    segments: vec![
                        request_testing::segment(
                            &id("a"),
                            "m3",
                            "wide0",
                            &id("j"),
                            Direction::RIGHT,
                            width,
                            false,
                        ),
                        request_testing::segment(
                            &id("b"),
                            "m3",
                            &id("j"),
                            "wide1",
                            Direction::RIGHT,
                            width,
                            false,
                        ),
                    ],
                    bindings: vec![bind(&slot, &id("j"))],
                    ..Default::default()
                }
            })
            .collect();
        if unbound {
            let id = |item: &str| format!("{name}.unbound.{item}");
            alternatives.push(graph::Alternative {
                name: "unbound".into(),
                preference_tier: 3,
                segments: vec![request_testing::segment(
                    &id("w"),
                    "m3",
                    "wide0",
                    "wide1",
                    Direction::RIGHT,
                    600,
                    false,
                )],
                ..Default::default()
            });
        }
        graph::Site {
            name: name.into(),
            family: "track".into(),
            slots: vec![slot],
            alternatives,
            ..Default::default()
        }
    }

    /// The track request of `pdk` with its track the sites `sites`, each
    /// held between the rows, in their order, by its slot.
    fn sited(pdk: &str, sites: Vec<graph::Site>) -> lowering::Request {
        let mut m = track_request();
        m.rules = MessageField::some(request_testing::descriptor(pdk));
        let g = the_graph(&mut m);
        g.segments.retain(|s| s.name != "wide");
        g.orders.clear();
        let mut items = vec!["row.upper".to_string()];
        items.extend(sites.iter().map(|s| format!("{}.mid", s.name)));
        items.push("row.lower".into());
        let items: Vec<&str> = items.iter().map(String::as_str).collect();
        g.orders.push(order(&items));
        g.sites = sites;
        m
    }

    /// The two tracks, 1000 and 600 nm wide, of one site `w`.
    fn two_widths(pdk: &str) -> lowering::Request {
        sited(
            pdk,
            vec![track_site(
                "w",
                &[("wide", 1000, 0), ("narrow", 600, 1)],
                false,
            )],
        )
    }

    /// `m`'s graph with `choice` drawn, a graph without sites.
    fn plain(m: &lowering::Request, choice: &[(&str, &str)]) -> Request {
        let req = request_testing::request(m);
        let checked = sites::checked(&req.graph).expect("checked");
        let choice: Vec<(String, String)> = choice
            .iter()
            .map(|(s, a)| (s.to_string(), a.to_string()))
            .collect();
        let tech = rules(&req).expect("rules");
        let release = assembly::release_context(&tech, &req.pins);
        let (graph, stated) =
            sites::materialized(&checked, &req.stated, &choice, true, Some(&release))
                .expect("materialized");
        Request {
            graph,
            stated,
            ..req
        }
    }

    /// The room's request of the failure of `req`'s first request.
    fn failed(req: &Request) -> RoomRequest {
        match first(req, Limits::DEFAULT, &mut Untraced) {
            Err(Stopped::Failed(failure)) => match *failure {
                Failure::Constraint(found) => RoomRequest {
                    request: req.clone(),
                    conflict: found.conflict.expect("a conflict"),
                    orders: found.orders,
                    crossings: found.crossings.expect("site conflict carries crossings"),
                },
                other => panic!("a constraint failure: {other:?}"),
            },
            found => panic!("a failure: {found:?}"),
        }
    }

    /// The least gaps of a room.
    fn least(found: Result<Lowered, Stopped>) -> Vec<i64> {
        match found {
            Ok(Lowered::Room(room)) => {
                assert!(
                    room.conflict.is_none() && room.undetermined.is_none(),
                    "{room:?}"
                );
                room.gaps
                    .as_ref()
                    .expect("gaps")
                    .iter()
                    .map(|g| g.least)
                    .collect()
            }
            found => panic!("a room: {found:?}"),
        }
    }

    /// The room that `room_of` gives, of each alternative of `w` alone, a
    /// graph without sites.
    fn rooms_alone(m: &lowering::Request, alternatives: &[&str]) -> Vec<Vec<i64>> {
        alternatives
            .iter()
            .map(|alt| {
                let alone = failed(&plain(m, &[("w", alt)]));
                least(room_of(&alone, Limits::DEFAULT, &mut Untraced))
            })
            .collect()
    }

    #[test]
    fn an_open_sites_room_is_the_least_of_its_alternatives_rooms() {
        // Neither track fits the 400 nm pinned gap. The room of the joint
        // failure keeps the site open, so it is the narrow track's, the
        // least of the rooms of each alternative drawn alone, not the
        // wide's, which the objective's tie-break prefers.
        for pdk in PDKS {
            let m = two_widths(pdk);
            let joint = failed(&request_testing::request(&m));
            let found = least(room_of(&joint, Limits::DEFAULT, &mut Untraced));
            let alone = rooms_alone(&m, &["wide", "narrow"]);
            assert!(alone[1] < alone[0], "{pdk}: {alone:?}");
            assert_eq!(found, alone[1], "{pdk}: {alone:?}");
        }
    }

    #[test]
    fn the_room_that_a_graph_of_sites_needs_is_its_least_alternatives() {
        // With the gap free, the room that the request needs, the pinned
        // gaps held, is the narrow track's, as needed alone.
        for pdk in PDKS {
            let mut m = two_widths(pdk);
            free_gap(&mut m);
            let found = least(needed_room(
                &request_testing::request(&m),
                Limits::DEFAULT,
                &mut Untraced,
            ));
            let alone: Vec<Vec<i64>> = ["wide", "narrow"]
                .iter()
                .map(|alt| {
                    least(needed_room(
                        &plain(&m, &[("w", alt)]),
                        Limits::DEFAULT,
                        &mut Untraced,
                    ))
                })
                .collect();
            assert!(alone[1] < alone[0], "{pdk}: {alone:?}");
            assert_eq!(found, alone[1], "{pdk}: {alone:?}");
            // And it is a room that the first request then decides at.
            let mut wider = m.clone();
            move_upper(&mut wider, found[0] - 400);
            match first(
                &request_testing::request(&wider),
                Limits::DEFAULT,
                &mut Untraced,
            ) {
                Ok(Lowered::Drawn(drawn)) => assert_eq!(chose(&drawn, "w"), "narrow"),
                Ok(Lowered::Decision(decision)) => assert_eq!(
                    decision.site_choices.get("w").map(String::as_str),
                    Some("narrow")
                ),
                found => panic!("{pdk}: a drawing at the room: {found:?}"),
            }
        }
    }

    #[test]
    fn a_lone_frames_room_of_sites_frees_its_rows_from_the_start() {
        // The rows in frame L alone, aligned at its top, which a first
        // request refuses but a room takes, of the stack's conflict: the
        // room's solve keeps the top row where it stands and frees the
        // bottom one, which the decide pass would hold; the site's build
        // frees it before it assembles anything, so its room is the narrow
        // track's alone, in frame L.
        for pdk in PDKS {
            let stack = two_widths(pdk);
            let mut m = stack.clone();
            let native = m
                .placed
                .get_or_insert_default()
                .native_rows
                .get_or_insert_default();
            for r in &mut native.rows {
                r.frame = "L".into();
            }
            let envelope = request_testing::rect(-3000, 0, 5000, 600);
            native.frames.push(placed::Frame {
                name: "L".into(),
                rows: vec!["upper".into(), "lower".into()],
                envelope: MessageField::some(envelope.clone()),
                extent: MessageField::some(envelope),
                ..Default::default()
            });
            native.align = MessageField::some(placed::Align {
                align: Some(placed::__buffa::oneof::align::Align::Side(
                    placed::align::Side::TOP.into(),
                )),
                ..Default::default()
            });
            let joint = RoomRequest {
                request: request_testing::request(&m),
                ..failed(&request_testing::request(&stack))
            };
            let found = least(room_of(&joint, Limits::DEFAULT, &mut Untraced));
            let alone: Vec<Vec<i64>> = ["wide", "narrow"]
                .iter()
                .map(|alt| {
                    let framed = RoomRequest {
                        request: plain(&m, &[("w", alt)]),
                        ..failed(&plain(&stack, &[("w", alt)]))
                    };
                    least(room_of(&framed, Limits::DEFAULT, &mut Untraced))
                })
                .collect();
            assert!(alone[1] < alone[0], "{pdk}: {alone:?}");
            assert_eq!(found, alone[1], "{pdk}: {alone:?}");
        }
    }

    #[test]
    fn a_room_holds_the_cuts_that_a_slots_statement_asks() {
        // The narrow track turned through a via from m3 to m4 at the slot:
        // two cuts along y at the slot, which the room keeps open as every
        // admitted way of the via's cuts, take more room than one cut, the
        // only way that a room of every via at one cut would hold.
        for pdk in PDKS {
            let mut m = two_widths(pdk);
            for pin in &mut m.pins {
                if pin.name == "wide1" {
                    pin.shape.get_or_insert_default().layer = "m4".into();
                }
            }
            let site = &mut the_graph(&mut m).sites[0];
            for a in &mut site.alternatives {
                let j = format!("w.{}.j", a.name);
                a.nodes = vec![request_testing::via(&j, "m3", "m4", None, None)];
                a.segments[1].layer = "m4".into();
            }
            let one = least(room_of(
                &failed(&request_testing::request(&m)),
                Limits::DEFAULT,
                &mut Untraced,
            ));
            let mut two = m.clone();
            two_cuts(&mut two, "w.mid", CutsAxis::Y);
            let both = least(room_of(
                &failed(&request_testing::request(&two)),
                Limits::DEFAULT,
                &mut Untraced,
            ));
            assert!(both[0] > one[0], "{pdk}: {one:?} {both:?}");
        }
    }

    /// `joint`'s request with a conflict of `w`'s binaries alone: each of
    /// its two alternatives ruled out (by `source`) and its one-hot row.
    fn binaries_alone(joint: &RoomRequest, source: &str) -> RoomRequest {
        let row = |terms: &[(&str, i64)], lower: i64, reason: &str, source: &str| conflicts::Row {
            source: source.into(),
            names: vec!["w".into()],
            ..conflicts::Row::new(terms, lower, Some(lower), reason)
        };
        RoomRequest {
            conflict: conflicts::Conflict {
                rows: vec![
                    row(&[("$site.w.0", 1)], 0, "site w's alternative wide", source),
                    row(
                        &[("$site.w.1", 1)],
                        0,
                        "site w's alternative narrow",
                        source,
                    ),
                    row(
                        &[("$site.w.0", 1), ("$site.w.1", 1)],
                        1,
                        "site w: one of its alternatives",
                        "",
                    ),
                ],
                grid: 5,
                factors: None,
                of: 3,
                stopped: String::new(),
                off_grid: false,
                chooses: true,
                parts: Vec::new(),
                sites: None,
            },
            ..joint.clone()
        }
    }

    #[test]
    fn a_conflict_of_binaries_alone_asks_for_room_where_geometry_ruled_them_out() {
        // A conflict of no row's coordinate: where a site's alternatives
        // were ruled out by their own geometry, more room may let them
        // draw, so the room is found as of any conflict across the rows;
        // where a statement or the graph ruled them out, none is.
        for pdk in PDKS {
            let m = two_widths(pdk);
            let joint = failed(&request_testing::request(&m));
            let expected = least(room_of(&joint, Limits::DEFAULT, &mut Untraced));
            let geometric = binaries_alone(&joint, conflicts::SITE_GEOMETRY);
            assert_eq!(
                least(room_of(&geometric, Limits::DEFAULT, &mut Untraced)),
                expected,
                "{pdk}"
            );
            let structural = binaries_alone(&joint, "");
            assert!(
                matches!(
                    room_of(&structural, Limits::DEFAULT, &mut Untraced),
                    Ok(Lowered::NoRoom)
                ),
                "{pdk}"
            );
        }
    }

    #[test]
    fn a_base_difference_conflict_in_a_sited_request_carries_crossings_and_finds_room() {
        // When a base track contradicts a pinned row gap after discovery
        // (`row_places::later` inside `site_decide::made`), `site_decide::made`
        // stamps `crossings: Some(...)` so `draw`'s room lookup runs `site_room_of`.
        for pdk in PDKS {
            let mut m = two_widths(pdk);
            // Put back a base m3 track that doesn't fit between the pinned rows.
            let g = the_graph(&mut m);
            g.segments.push(request_testing::segment(
                "wide",
                "m3",
                "wide0",
                "wide1",
                Direction::RIGHT,
                1000,
                false,
            ));
            g.orders.push(order(&["row.upper", "wide", "row.lower"]));
            let joint = failed(&request_testing::request(&m));
            let widened = least(room_of(&joint, Limits::DEFAULT, &mut Untraced));
            assert!(
                widened[0] > 400,
                "{pdk}: expected room to widen past placed 400 nm, got {widened:?}"
            );
        }
    }

    #[test]
    fn an_unconditional_base_difference_conflict_in_a_sited_request_carries_crossings() {
        // When D_uncond itself contradicts before site alternatives are built
        // (`site_decide::made`'s early `check_differences()`), the failure
        // carries `crossings: Some(empty)` and no site variables.
        for pdk in PDKS {
            let mut m = two_widths(pdk);
            // `wide0` is pinned left of `wide1`, so a LEFT segment between them
            // creates an unconditional difference cycle in D_uncond.
            the_graph(&mut m).segments.push(request_testing::segment(
                "backwards",
                "m3",
                "wide0",
                "wide1",
                Direction::LEFT,
                0,
                false,
            ));
            let req = request_testing::request(&m);
            let Err(Stopped::Failed(failure)) = first(&req, Limits::DEFAULT, &mut Untraced) else {
                panic!("{pdk}: expected D_uncond constraint failure");
            };
            let Failure::Constraint(found) = *failure else {
                panic!("{pdk}: expected Constraint failure, got {failure:?}");
            };
            assert_eq!(found.crossings, Some(BTreeSet::new()), "{pdk}");
            assert!(found.orders.is_empty(), "{pdk}: {:?}", found.orders);
            let conflict = found.conflict.expect("conflict");
            assert!(
                conflict
                    .rows
                    .iter()
                    .all(|r| r.terms.iter().all(|(v, _)| !v.starts_with("$site."))),
                "{pdk}: D_uncond conflict should precede site variables: {:?}",
                conflict.rows
            );
        }
    }

    #[test]
    fn a_failure_of_one_site_says_why_each_of_its_alternatives_fails() {
        // Neither track fits, and the alternative that binds no node to the
        // slot that the order names is ruled out before the solve: the
        // conflict says each, the tracks' each by its own rows.
        for pdk in PDKS {
            let m = sited(
                pdk,
                vec![track_site(
                    "w",
                    &[("wide", 1000, 0), ("narrow", 600, 1)],
                    true,
                )],
            );
            let joint = failed(&request_testing::request(&m));
            let sites = joint.conflict.sites.as_ref().expect("the site's");
            assert_eq!(sites.site, "w", "{pdk}");
            assert_eq!(sites.sites, ["w"], "{pdk}");
            let said: Vec<(&str, bool, bool)> = sites
                .alternatives
                .iter()
                .map(|a| {
                    (
                        a.alternative.as_str(),
                        a.excluded.is_empty(),
                        a.conflict.is_some(),
                    )
                })
                .collect();
            assert_eq!(
                said,
                [
                    ("wide", true, true),
                    ("narrow", true, true),
                    ("unbound", false, false)
                ],
                "{pdk}"
            );
            for a in &sites.alternatives[..2] {
                let rows = &a.conflict.as_ref().expect("a conflict").rows;
                // Its binaries resolved: no row of the site's own binary.
                assert!(
                    rows.iter()
                        .all(|r| r.terms.iter().all(|(n, _)| conflicts::site_of(n).is_none())),
                    "{pdk} {}: {rows:?}",
                    a.alternative
                );
            }
            // The message holds it both ways, but the rows' enforcement
            // literals, which no message holds.
            let message = messages::encoding::conflict_message(&joint.conflict).expect("written");
            let read = messages::conflict_of_message(&message).expect("read");
            assert_eq!(read.sites, joint.conflict.sites, "{pdk}");
            assert_eq!(
                messages::encoding::conflict_message(&read).expect("written"),
                message,
                "{pdk}"
            );
        }
    }

    #[test]
    fn a_room_of_no_gaps_says_why_each_alternative_of_its_site_fails() {
        // The track below the lower row and above the upper one, which no
        // gap between them lets either width be: the room's conflict, which
        // the drawing says in place of the first where the gaps may widen,
        // says why each alternative fails, as the first does.
        for pdk in PDKS {
            let mut m = two_widths(pdk);
            the_graph(&mut m).orders = vec![order(&["row.lower", "w.mid", "row.upper"])];
            let joint = failed(&request_testing::request(&m));
            let Ok(Lowered::Room(room)) = room_of(&joint, Limits::DEFAULT, &mut Untraced) else {
                panic!("{pdk}: a room");
            };
            assert!(room.gaps.is_none(), "{pdk}: {room:?}");
            let conflict = room.conflict.expect("what no gap cures");
            let sites = conflict.sites.expect("the site's");
            assert_eq!(sites.site, "w", "{pdk}");
            let said: Vec<(&str, &str)> = sites
                .alternatives
                .iter()
                .map(|a| (a.alternative.as_str(), a.excluded.as_str()))
                .collect();
            let why = "contradictory constraints";
            assert_eq!(said, [("wide", why), ("narrow", why)], "{pdk}");
        }
    }

    #[test]
    fn a_failure_of_no_sites_rows_is_said_as_it_is() {
        // The track of the graph's own, which no site's row bears on, and a
        // site elsewhere: the conflict names no site.
        for pdk in PDKS {
            let mut m = track_request();
            m.rules = MessageField::some(request_testing::descriptor(pdk));
            tied(&mut m, 0);
            let joint = failed(&request_testing::request(&m));
            assert!(
                joint.conflict.sites.is_none(),
                "{pdk}: {:?}",
                joint.conflict
            );
            assert!(
                joint
                    .conflict
                    .rows
                    .iter()
                    .all(|r| r.terms.iter().all(|(n, _)| conflicts::site_of(n).is_none())),
                "{pdk}"
            );
        }
    }

    #[test]
    fn a_failure_of_two_sites_together_names_both_and_tries_no_alternative() {
        // Two sites' tracks, stacked between the rows, each of which fits
        // the gap alone: the conflict is of both, said with their names.
        for pdk in PDKS {
            let mut m = sited(
                pdk,
                vec![
                    track_site("w1", &[("wide", 800, 0), ("narrow", 600, 1)], false),
                    track_site("w2", &[("wide", 800, 0), ("narrow", 600, 1)], false),
                ],
            );
            let space = rules(&request_testing::request(&m))
                .expect("rules")
                .space("m3", None)
                .expect("m3's space");
            move_upper(&mut m, 600 + 2 * space + 200 - 400);
            let joint = failed(&request_testing::request(&m));
            let sites = joint.conflict.sites.as_ref().expect("the sites'");
            assert_eq!(sites.site, "", "{pdk}");
            assert_eq!(sites.sites, ["w1", "w2"], "{pdk}");
            assert!(sites.alternatives.is_empty(), "{pdk}");
        }
    }

    /// The decide pass's error of `conflict`, a ConstraintError.
    fn error_of(conflict: conflicts::Conflict) -> assembly::Error {
        assembly::Error::Constraint {
            error: metric::Error::Constraint {
                held: None,
                reason: String::new(),
                conflict: Some(Box::new(conflict)),
            },
            orders: Vec::new(),
            crossings: None,
            unheld: None,
        }
    }

    /// The conflict of `rows`, as the joint solve would narrow it.
    fn conflict_of(rows: Vec<conflicts::Row>) -> conflicts::Conflict {
        conflicts::Conflict {
            of: i64::try_from(rows.len()).expect("a count"),
            rows,
            grid: 5,
            factors: None,
            stopped: String::new(),
            off_grid: false,
            chooses: true,
            parts: Vec::new(),
            sites: None,
        }
    }

    /// `tied`'s site `w`, of its alternatives `first` and `second`, and a
    /// model of `rows` beside its one-hot row; what the diagnosis of a
    /// conflict of the one-hot row alone gives.
    fn diagnosed_of(rows: &[conflicts::Row]) -> conflicts::Conflict {
        diagnosed_by(rows, Vec::new(), &Native)
    }

    /// `diagnosed_of`, the joint conflict's narrowing having kept `kept` of
    /// `solver`'s parts, `solver` each alternative's.
    fn diagnosed_by<S: metric::Solver + Clone>(
        rows: &[conflicts::Row],
        kept: Vec<conflicts::KeptParts>,
        solver: &S,
    ) -> conflicts::Conflict {
        let mut m = empty("sky130A");
        tied(&mut m, 0);
        let req = request_testing::request(&m);
        let checked = sites::checked(&req.graph).expect("checked");
        let mut c = constraints::Constraints::new(5, &[], solver.clone());
        let one_hot = conflicts::Row {
            names: vec!["w".into()],
            ..conflicts::Row::new(
                &[("$site.w.0", 1), ("$site.w.1", 1)],
                1,
                Some(1),
                "site w: one of its alternatives",
            )
        };
        c.add_row(one_hot.clone());
        for r in rows {
            c.add_row(r.clone());
        }
        let tried = [
            assembly::site_diagnosis::Tried {
                orbit: 0,
                alternative: "first".into(),
                excluded: None,
            },
            assembly::site_diagnosis::Tried {
                orbit: 0,
                alternative: "second".into(),
                excluded: None,
            },
        ];
        let joint = conflicts::Conflict {
            parts: kept,
            ..conflict_of(vec![one_hot])
        };
        let found =
            assembly::site_diagnosis::diagnosed(error_of(joint), &c, &checked, &tried, solver)
                .expect("no fault");
        let assembly::Error::Constraint {
            error:
                metric::Error::Constraint {
                    conflict: Some(conflict),
                    ..
                },
            ..
        } = found
        else {
            panic!("a conflict: {found:?}");
        };
        *conflict
    }

    fn at_least(name: &str, units: i64, reason: &str) -> conflicts::Row {
        conflicts::Row::new(&[(name, 1)], units, None, reason)
    }

    fn at_most(name: &str, units: i64, reason: &str) -> conflicts::Row {
        conflicts::Row::new(&[(name, 1)], i64::MIN / 2, Some(units), reason)
    }

    #[test]
    fn a_conflict_that_holds_whichever_alternative_is_said_alone() {
        // x at least 2 and at most 1, whatever the site takes: the first
        // alternative's rows say so with no binary of the site's changed,
        // so the diagnosis stops there and says them alone.
        let found = diagnosed_of(&[
            at_least("x", 2, "x at least 2"),
            at_most("x", 1, "x at most 1"),
        ]);
        assert!(found.sites.is_none(), "{found:?}");
        let mut reasons: Vec<&str> = found.rows.iter().map(|r| r.reason.as_str()).collect();
        reasons.sort_unstable();
        assert_eq!(reasons, ["x at least 2", "x at most 1"]);
    }

    #[test]
    fn where_an_alternative_holds_on_its_rows_the_joint_conflict_names_the_site() {
        // The first alternative can't hold, the second can: the joint
        // conflict, with the site named and no alternative said.
        let found = diagnosed_of(&[
            at_least("x", 2, "x at least 2 where w takes first")
                .with_enforcement("$site.w.0", false),
            at_most("x", 1, "x at most 1"),
        ]);
        let sites = found.sites.as_ref().expect("the site");
        assert_eq!(
            (sites.site.as_str(), &sites.sites[..]),
            ("", &["w".to_string()][..])
        );
        assert!(sites.alternatives.is_empty());
    }

    #[test]
    fn a_row_that_an_alternatives_binary_contradicts_is_its_conflict_alone() {
        // The first alternative ruled out by its geometry, which its row of
        // its binary at 0 says, and the second by y's bounds where it is
        // taken: each its own conflict, the first's that one row, never a
        // row of no terms asked of the solver.
        let dead = conflicts::Row {
            source: conflicts::SITE_GEOMETRY.into(),
            names: vec!["w".into()],
            ..conflicts::Row::new(
                &[("$site.w.0", 1)],
                0,
                Some(0),
                "site w's alternative first",
            )
        };
        let found = diagnosed_of(&[
            dead.clone(),
            at_least("y", 2, "y at least 2 where w takes second")
                .with_enforcement("$site.w.1", false),
            at_most("y", 1, "y at most 1"),
        ]);
        let sites = found.sites.as_ref().expect("the site");
        assert_eq!(sites.site, "w");
        let first = sites.alternatives[0].conflict.as_ref().expect("first's");
        assert_eq!(first.rows, [dead]);
        let second = sites.alternatives[1].conflict.as_ref().expect("second's");
        let mut reasons: Vec<&str> = second.rows.iter().map(|r| r.reason.as_str()).collect();
        reasons.sort_unstable();
        assert_eq!(
            reasons,
            ["y at least 2 where w takes second", "y at most 1"]
        );
    }

    #[test]
    fn an_orbits_alternative_takes_its_images_in_the_other_sites() {
        // Two sites, each the other's image: an alternative of the orbit
        // sets one binary of each site, the image's of the first's.
        for transform in [
            Transform::MIRROR_X,
            Transform::MIRROR_Y,
            Transform::HALF_TURN,
        ] {
            let m = mirrored("sky130A", transform);
            let req = request_testing::request(&m);
            let checked = sites::checked(&req.graph).expect("checked");
            assert_eq!(checked.orbits.len(), 1);
            let orbit = &checked.orbits[0];
            for (k, taken) in orbit.alternatives.iter().enumerate() {
                let values = assembly::site_diagnosis::taken(&checked, 0, k);
                for (j, &s) in orbit.sites.iter().enumerate() {
                    let site = &checked.graph.sites[s];
                    let set: Vec<usize> = (0..site.alternatives.len())
                        .filter(|&x| values[&sites::binary(&site.name, x)] == 1)
                        .collect();
                    assert_eq!(set, [taken[j]], "{transform:?} {k}");
                }
                let first = &checked.graph.sites[orbit.sites[0]].alternatives[taken[0]].name;
                let second = &checked.graph.sites[orbit.sites[1]].alternatives[taken[1]].name;
                assert_eq!(*second, imaged(first, transform), "{transform:?}");
            }
        }
    }

    /// Rows of `y` that no alternative of `w` holds, each where it is taken.
    fn neither_holds() -> Vec<conflicts::Row> {
        vec![
            at_least("y", 2, "y at least 2 where w takes first")
                .with_enforcement("$site.w.0", false),
            at_least("y", 2, "y at least 2 where w takes second")
                .with_enforcement("$site.w.1", false),
            at_most("y", 1, "y at most 1"),
        ]
    }

    #[test]
    fn an_alternatives_slice_holds_no_row_of_a_part_that_the_narrowing_dropped() {
        // Part a's x at most 0, and x at least 1 of parts a and b alike:
        // the joint narrowing kept a and dropped b, so, as the native
        // narrowing drops a row with any of its parts, the slice that each
        // alternative is tried on holds no x at least 1, and each
        // alternative fails by its own rows, never by x's.
        let parts = conflicts::Parts {
            levels: vec![vec![
                conflicts::Part {
                    name: "a".into(),
                    members: vec!["ia".into()],
                },
                conflicts::Part {
                    name: "b".into(),
                    members: vec!["ib".into()],
                },
            ]],
        };
        let named = |row: conflicts::Row, names: &[&str]| conflicts::Row {
            names: names.iter().map(|n| n.to_string()).collect(),
            ..row
        };
        let mut rows = neither_holds();
        rows.push(named(at_most("x", 0, "x at most 0"), &["ia"]));
        rows.push(named(at_least("x", 1, "x at least 1"), &["ia", "ib"]));
        let mut untraced = Untraced;
        let solver =
            traces::Recorder::limited(Native, Limits::DEFAULT, &mut untraced).parted(&parts);
        let found = diagnosed_by(
            &rows,
            vec![conflicts::KeptParts {
                kept: vec!["a".into()],
                needed: true,
            }],
            &solver,
        );
        let sites = found.sites.as_ref().expect("each alternative said");
        assert_eq!(sites.site, "w", "{found:?}");
        for a in &sites.alternatives {
            let conflict = a.conflict.as_ref().expect("its conflict");
            assert!(
                conflict.rows.iter().all(|r| !r.reason.starts_with("x ")),
                "{}: {conflict:?}",
                a.alternative
            );
        }
    }

    /// The native solver, whose every narrowing stops at the budget with no
    /// row found needed.
    #[derive(Clone, Copy, Debug, Default)]
    struct Stopping;

    impl metric::Solver for Stopping {
        fn minimize(
            &mut self,
            rows: &cpsat::Rows<'_>,
            objective: &cpsat::Objective<'_>,
            hint: &[i64],
            budget: f64,
            limits: cpsat::SolveLimits,
        ) -> Result<cpsat::Solution, cpsat::Fault> {
            Native.minimize(rows, objective, hint, budget, limits)
        }

        fn solve(
            &mut self,
            rows: &cpsat::Rows<'_>,
            levels: &cpsat::Levels<'_>,
            budget: f64,
            limits: cpsat::SolveLimits,
        ) -> Result<cpsat::Solved, cpsat::Fault> {
            Native.solve(rows, levels, budget, limits)
        }

        fn narrow(
            &mut self,
            _rows: &cpsat::Rows<'_>,
            _budget: f64,
            _limits: cpsat::SolveLimits,
        ) -> Result<cpsat::Conflict, cpsat::Fault> {
            Ok(cpsat::Conflict {
                outcome: cpsat::Outcome::Budget,
                rows: Vec::new(),
                kept: Vec::new(),
                needed: Vec::new(),
                work: 0.0,
                conflicts: 0,
                solves: 1,
            })
        }
    }

    #[test]
    fn an_alternative_whose_narrowing_stops_leaves_the_joint_conflict_naming_its_site() {
        // Each alternative's rows can't hold, but its narrowing stops at its
        // share of the budget before it shows its rows needed: no
        // alternative's conflict is said, the joint conflict names the site.
        let found = diagnosed_by(&neither_holds(), Vec::new(), &Stopping);
        let sites = found.sites.as_ref().expect("the site");
        assert_eq!(
            (sites.site.as_str(), &sites.sites[..]),
            ("", &["w".to_string()][..])
        );
        assert!(sites.alternatives.is_empty(), "{found:?}");
        // With the native solver, each is said.
        let said = diagnosed_of(&neither_holds());
        assert_eq!(said.sites.as_ref().expect("the site").alternatives.len(), 2);
    }

    #[test]
    fn a_site_joins_the_parts_that_its_copper_groups_and_accesses_envelopes_name() {
        // An alternative that names a base item only as a copper group's
        // member, a cover's owner or edge, or an access's envelope joins that
        // item's part, with its own items; a part of none of them, not.
        let edge = |member: &str| {
            MessageField::some(graph::CoverEdge {
                member: member.into(),
                ..Default::default()
            })
        };
        let graph = graph::Graph {
            sites: vec![graph::Site {
                name: "s".into(),
                alternatives: vec![graph::Alternative {
                    name: "only".into(),
                    accesses: vec![graph::NativeAccess {
                        name: "s.x".into(),
                        envelope: vec!["fence".into()],
                        ..Default::default()
                    }],
                    copper_groups: vec![graph::CopperGroup {
                        name: "s.g".into(),
                        members: vec!["rail".into()],
                        covers: vec![graph::CoverRect {
                            owner: "corner".into(),
                            left: edge("post"),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let part = |name: &str| conflicts::Part {
            name: name.into(),
            members: vec![name.into()],
        };
        let parts = conflicts::Parts {
            levels: vec![
                ["fence", "rail", "corner", "post", "elsewhere"]
                    .map(part)
                    .to_vec(),
            ],
        };
        let sited = sited_parts(&parts, &graph);
        for p in &sited.levels[0] {
            let joined = p.members.iter().any(|m| m == "s");
            assert_eq!(joined, p.name != "elsewhere", "{}: {:?}", p.name, p.members);
            if joined {
                assert!(
                    p.members.contains(&"s.g".to_string())
                        && p.members.contains(&"s.x".to_string()),
                    "{p:?}"
                );
            }
        }
    }

    /// Frames f0 and f1 side by side, each of one row and an n-well 1000 nm
    /// square that the row's edges hold, `gap` apart, the gap free, aligned
    /// at their bottoms.
    fn nwell_frames(gap: i64) -> placed::Rows {
        use placed::__buffa::oneof::align::Align;
        use placed::__buffa::oneof::gap::Gap;
        let mut rows = placed::Rows::default();
        for (k, (frame, row, x)) in [("f0", "r0", 0), ("f1", "r1", 1000 + gap)]
            .into_iter()
            .enumerate()
        {
            let envelope = request_testing::rect(x, 0, x + 1000, 1000);
            let well = shape("nwell", "", (x, 0, x + 1000, 1000));
            rows.rows.push(placed::Row {
                name: row.into(),
                frame: frame.into(),
                envelope: MessageField::some(envelope.clone()),
                ..Default::default()
            });
            rows.frames.push(placed::Frame {
                name: frame.into(),
                rows: vec![row.into()],
                offset: x,
                envelope: MessageField::some(envelope.clone()),
                extent: MessageField::some(envelope),
                shapes: vec![well.clone()],
                ..Default::default()
            });
            let at = |above: i64| {
                MessageField::some(placed::Edge {
                    row: row.into(),
                    above,
                    ..Default::default()
                })
            };
            rows.edges.push(placed::Edges {
                shape: i32::try_from(k).expect("a few shapes"),
                bottom: at(0),
                top: at(1000),
                ..Default::default()
            });
            rows.shapes.push(well);
        }
        rows.frame_gaps.push(placed::Gap {
            gap: Some(Gap::AtLeast(0)),
            ..Default::default()
        });
        rows.align = MessageField::some(placed::Align {
            align: Some(Align::Side(placed::align::Side::BOTTOM.into())),
            ..Default::default()
        });
        rows
    }

    #[test]
    fn a_room_of_sites_keeps_the_rules_between_frames_side_by_side() {
        // Two frames' n-wells 1395 nm apart, their gap free, and a site of
        // one alternative that has nothing to do with them: the room keeps
        // the n-wells' 1400 nm space, which the rules between frames ask
        // whatever the statements are.
        let mut m = request_testing::frames_request(nwell_frames(1395));
        m.rules = MessageField::some(request_testing::descriptor("gf180mcuD"));
        pin(&mut m, "p0", "t", "m3", (-20400, 1600, -19600, 2400));
        pin(&mut m, "p1", "t", "m3", (-20400, -2400, -19600, -1600));
        the_graph(&mut m).sites.push(graph::Site {
            name: "w".into(),
            alternatives: vec![graph::Alternative {
                name: "only".into(),
                segments: vec![seg("w.only", "m3", "p0", "p1", Direction::DOWN)],
                ..Default::default()
            }],
            ..Default::default()
        });
        let found = match needed_room(
            &request_testing::request(&m),
            Limits::DEFAULT,
            &mut Untraced,
        ) {
            Ok(Lowered::Room(room)) => *room,
            found => panic!("a room: {found:?}"),
        };
        assert!(found.framed, "{found:?}");
        let between: Vec<(i64, i64)> = found.frames.iter().map(|g| (g.placed, g.least)).collect();
        assert_eq!(between, [(1395, 1400)], "{found:?}");

        // Raising the authored frame minimum past the native n-well spacing
        // (`AtLeast(1600)`) raises the open-site room to 1600 nm too.
        m.placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default()
            .frame_gaps[0]
            .gap = Some(placed::__buffa::oneof::gap::Gap::AtLeast(1600));
        let found = match needed_room(
            &request_testing::request(&m),
            Limits::DEFAULT,
            &mut Untraced,
        ) {
            Ok(Lowered::Room(room)) => *room,
            found => panic!("a room with authored minimum: {found:?}"),
        };
        let between: Vec<(i64, i64)> = found.frames.iter().map(|g| (g.placed, g.least)).collect();
        assert_eq!(between, [(1395, 1600)], "{found:?}");
    }

    #[test]
    fn a_room_of_sites_keeps_stepped_latch_up_limits() {
        // Two 200 nm rows placed with an 800 nm gap (offset difference 1000 nm),
        // gap free, and a stepped latch-up limit whose first step is empty
        // (800 <= diff <= 700) and whose second step requires 1100 <= diff <= 1400:
        // the legal minimum gap is 1100 - 200 = 900 nm (not the placed 800 nm).
        let mut rows = placed::Rows::default();
        rows.rows.push(placed::Row {
            name: "upper".into(),
            offset: 1000,
            envelope: MessageField::some(request_testing::rect(0, 1000, 1000, 1200)),
            ..Default::default()
        });
        rows.rows.push(placed::Row {
            name: "lower".into(),
            offset: 0,
            envelope: MessageField::some(request_testing::rect(0, 0, 1000, 200)),
            ..Default::default()
        });
        rows.least = vec![200];
        rows.stated = vec![placed::Gap {
            gap: Some(placed::__buffa::oneof::gap::Gap::AtLeast(0)),
            ..Default::default()
        }];
        let step = |most: i64, least: i64| placed::StepReach {
            limit: most,
            reach: MessageField::some(placed::Reach {
                lower: "lower".into(),
                upper: "upper".into(),
                most,
                reason: "tap reach".into(),
                ..Default::default()
            }),
            apart: vec![placed::Apart {
                lower: "lower".into(),
                upper: "upper".into(),
                least,
                reason: "well space".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        rows.stepped.push(placed::Stepped {
            row: "upper".into(),
            steps: vec![step(700, 800), step(1400, 1100)],
            ..Default::default()
        });
        let mut m = request_testing::frames_request(rows);
        m.rules = MessageField::some(request_testing::descriptor("gf180mcuD"));
        pin(&mut m, "p0", "t", "m3", (-20400, 1600, -19600, 2400));
        pin(&mut m, "p1", "t", "m3", (-20400, -2400, -19600, -1600));
        the_graph(&mut m).sites.push(graph::Site {
            name: "w".into(),
            alternatives: vec![graph::Alternative {
                name: "only".into(),
                segments: vec![seg("w.only", "m3", "p0", "p1", Direction::DOWN)],
                ..Default::default()
            }],
            ..Default::default()
        });
        let req = request_testing::request(&m);
        let Ok(Lowered::Room(room)) = needed_room(&req, Limits::DEFAULT, &mut Untraced) else {
            panic!("needed_room holding stepped latch-up limits");
        };
        let gaps: Vec<(i64, i64)> = room
            .gaps
            .as_ref()
            .expect("row gaps")
            .iter()
            .map(|g| (g.placed, g.least))
            .collect();
        assert_eq!(gaps, [(800, 900)], "{room:?}");

        // With the gap pinned at 800 nm, first fails (neither step holds at
        // offset difference 1000 nm) and room_of still widens to 900 nm.
        m.placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default()
            .stated[0]
            .gap = Some(placed::__buffa::oneof::gap::Gap::Nm(800));
        let pinned = failed(&request_testing::request(&m));
        let Ok(Lowered::Room(room)) = room_of(&pinned, Limits::DEFAULT, &mut Untraced) else {
            panic!("room_of holding stepped latch-up limits");
        };
        let gaps: Vec<(i64, i64)> = room
            .gaps
            .as_ref()
            .expect("row gaps")
            .iter()
            .map(|g| (g.placed, g.least))
            .collect();
        assert_eq!(gaps, [(800, 900)], "{room:?}");
    }
}

/// The lowering's dead zones that Step 3's qualification found
/// (proposals/done/lowering_construction_choices.md, "Step 3's qualification";
/// the draw crate's `construction_qualification.rs`), each at an offset
/// that its run failed at: rows' gate straps of g facing each other across
/// a channel, joined by `opposing_joins_on_track` as the catalogue writes
/// it, with its accesses.
mod dead_zones {
    use super::*;

    /// A PDK's gate strap as the qualification's rows draw it: its m1's
    /// width and height, the pin's width within it, the channel's height
    /// between the two rows' straps, and the lower pin's centre's x.
    struct Strap {
        width: i64,
        height: i64,
        pin: i64,
        channel: i64,
        lower: i64,
    }

    fn strap(pdk: &str) -> Strap {
        match pdk {
            "sky130A" => Strap {
                width: 290,
                height: 590,
                pin: 140,
                channel: 370,
                lower: 390,
            },
            _ => Strap {
                width: 340,
                height: 700,
                pin: 230,
                channel: 370,
                lower: 510,
            },
        }
    }

    /// A pin `name` of `of` on m1 at `at` over its native metal, which
    /// an access lands from.
    fn native_pin(m: &mut lowering::Request, name: &str, of: &str, at: (i64, i64, i64, i64)) {
        net(m, of);
        m.pins.push(placed::Pin {
            name: name.into(),
            shape: MessageField::some(shape("m1", of, at)),
            ..Default::default()
        });
        the_graph(m).nodes.push(request_testing::pin(
            name,
            name,
            graph::pin::NativeArea::AUTO,
        ));
    }

    /// `site`'s accesses as the catalogue gives them, `<alternative>.au`
    /// from `upper` down to its via and `<alternative>.al` from `lower` up
    /// to its: both of `aligned` and `two_vias`, and of a reach the kept
    /// join's alone.
    fn accessed(site: &mut graph::Site, upper: &str, lower: &str) {
        let name = site.name.clone();
        for a in &mut site.alternatives {
            let id = |item: &str| format!("{name}.{}.{item}", a.name);
            let access = |id: String, pin: &str, landing: String, side| graph::NativeAccess {
                name: id,
                pin: pin.into(),
                landing,
                side: buffa::EnumValue::from(side),
                ..Default::default()
            };
            use graph::native_access::Side;
            let (au, al) = (id("au"), id("al"));
            let found = match a.name.as_str() {
                "aligned" => vec![
                    access(au, upper, id("v"), Side::DOWN),
                    access(al, lower, id("v"), Side::UP),
                ],
                "two_vias" => vec![
                    access(au, upper, id("vu"), Side::DOWN),
                    access(al, lower, id("vl"), Side::UP),
                ],
                reach if reach.starts_with("reach_upper_") => {
                    vec![access(au, upper, id("v"), Side::DOWN)]
                }
                _ => vec![access(al, lower, id("v"), Side::UP)],
            };
            a.accesses = found;
        }
    }

    fn rect_of((x0, y0, x1, y1): (i64, i64, i64, i64)) -> RectMessage {
        RectMessage {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }
    }

    /// `pdk`'s two straps of g, each a row's, the upper's pin `u` `offset`
    /// nm right of the lower's `l` (left where negative), `gap` nm apart
    /// across the channel, the lower's top at y = -185, the gap between the
    /// rows free, at least the channel's; the track t on m2 from the cell's
    /// left edge to a junction, between the rows, the net's port; and the
    /// site s joining the straps, with its accesses: as the qualification
    /// places them.
    fn facing(pdk: &str, offset: i64, gap: i64) -> lowering::Request {
        let s = strap(pdk);
        let at = |x: i64| Across {
            metal: (x - s.width / 2, x + s.width / 2),
            pin: (x - s.pin / 2, x + s.pin / 2),
        };
        facing_at(pdk, gap, at(s.lower + offset), at(s.lower), None)
    }

    /// A strap's m1 across, and its pin's window across within it.
    #[derive(Clone, Copy)]
    struct Across {
        metal: (i64, i64),
        pin: (i64, i64),
    }

    /// [`facing`]'s request with the upper strap and the lower one across
    /// at `upper` and `lower`, and, where given, a strap of another net, h,
    /// across at `neighbour`, in the lower row beside its strap of g, as
    /// tall as it.
    fn facing_at(
        pdk: &str,
        gap: i64,
        upper: Across,
        lower: Across,
        neighbour: Option<(i64, i64)>,
    ) -> lowering::Request {
        use placed::__buffa::oneof::gap::Gap;
        let s = strap(pdk);
        let mut m = empty(pdk);
        let bottom = -s.channel / 2;
        let rows = m
            .placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default();
        for (row, low) in [("upper", bottom + gap), ("lower", bottom - s.height)] {
            rows.rows.push(placed::Row {
                name: row.into(),
                offset: low,
                envelope: MessageField::some(rect_of((-3000, low, 3000, low + s.height))),
                ..Default::default()
            });
            let bound = format!("row.{row}");
            rows.objects.push(placed::Object {
                name: bound.clone(),
                rect: MessageField::some(rect_of((-3000, low, 3000, low + s.height))),
                row: row.into(),
                role: placed::object::Role::BOUND.into(),
                layers: vec!["m1".into()],
                ..Default::default()
            });
            rows.anchors.push(placed::Anchor {
                name: bound,
                row: row.into(),
                ..Default::default()
            });
        }
        rows.least = vec![gap + s.height];
        rows.stated = vec![placed::Gap {
            gap: Some(Gap::AtLeast(s.channel)),
            ..Default::default()
        }];
        let neighbour = neighbour.map(|metal| Across { metal, pin: metal });
        for (name, of, row, across, low) in [
            ("u", "g", "upper", Some(upper), bottom + gap),
            ("l", "g", "lower", Some(lower), bottom - s.height),
            ("h", "h", "lower", neighbour, bottom - s.height),
        ] {
            let Some(across) = across else {
                continue;
            };
            let high = low + s.height;
            let at = (across.metal.0, low, across.metal.1, high);
            let metal = shape("m1", of, at);
            if of == "g" {
                native_pin(&mut m, name, of, (across.pin.0, low, across.pin.1, high));
            } else {
                net(&mut m, of);
            }
            let rows = m
                .placed
                .get_or_insert_default()
                .native_rows
                .get_or_insert_default();
            if of == "g" {
                rows.pins.push(m.pins.last().expect("its pin").clone());
            }
            rows.owners.push(placed::Owner {
                shape: i32::try_from(rows.shapes.len()).expect("a shape's place"),
                row: row.into(),
                ..Default::default()
            });
            rows.shapes.push(metal.clone());
            // Held as a row holds its strap: its support and its metal.
            for (holder, role) in [
                (format!("native.{name}"), placed::object::Role::SUPPORT),
                (format!("metal.{name}"), placed::object::Role::METAL),
            ] {
                rows.objects.push(placed::Object {
                    name: holder.clone(),
                    rect: MessageField::some(rect_of(at)),
                    row: row.into(),
                    role: role.into(),
                    net: of.into(),
                    ..Default::default()
                });
                rows.anchors.push(placed::Anchor {
                    name: holder,
                    row: row.into(),
                    ..Default::default()
                });
            }
            if of == "g" {
                rows.anchors.push(placed::Anchor {
                    name: name.into(),
                    row: row.into(),
                    ..Default::default()
                });
            }
            m.placed.get_or_insert_default().shapes.push(metal);
        }
        let objects = m
            .placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default()
            .objects
            .clone();
        m.objects.get_or_insert_default().objects = objects;
        the_graph(&mut m).nodes.push(request_testing::boundary(
            "c",
            "m2",
            graph::boundary::Side::LEFT,
        ));
        m.placed.get_or_insert_default().extent =
            MessageField::some(rect_of((-3500, -2000, 3500, 2000 + gap)));
        junction(&mut m, "t.end", "m2");
        wire(&mut m, "t", "m2", ("c", "t.end"), Direction::RIGHT);
        let g = the_graph(&mut m);
        g.exports.push(graph::Export {
            net: "g".into(),
            segment: "t".into(),
            run: true,
            ..Default::default()
        });
        for items in [["row.upper", "t"], ["t", "row.lower"]] {
            g.orders.push(graph::SpatialOrder {
                direction: graph::spatial_order::Direction::TOP_TO_BOTTOM.into(),
                items: items.iter().map(|n| n.to_string()).collect(),
                own: true,
                ..Default::default()
            });
        }
        let mut site = on_track("s", "u", "l", ("c", "t.end"));
        of_net(&mut site, "g");
        accessed(&mut site, "u", "l");
        the_graph(&mut m).sites.push(site);
        m
    }

    /// What a first request of `m` gave: a drawing, a decision, or its
    /// failure's words; no fault.
    fn outcome(m: &lowering::Request) -> Result<Lowered, String> {
        match first(&request_testing::request(m), Limits::DEFAULT, &mut Untraced) {
            Ok(found) => Ok(found),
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

    /// The alternative of s that `found` drew, which a drawing is.
    fn drew(found: &Result<Lowered, String>) -> &str {
        match found {
            Ok(Lowered::Drawn(drawn)) => chose(drawn, "s"),
            other => panic!("a drawing: {other:?}"),
        }
    }

    #[test]
    fn a_sites_via_keeps_the_space_from_the_other_rows_strap() {
        // The qualification's dead zone of `two_vias` (sky130A 400-410 nm,
        // gf180mcuD 520-525 nm, either way across): its via's m1 pad met
        // the other row's strap, of g but of another pin, corner to corner
        // or across a notch that no fill could close, as the proof took the
        // pad and the strap as one conductor by their net and kept no order
        // between them. A site's landing joins only its own pin's metal
        // (`proofs::native_joints`), so the decide pass keeps the pad off
        // that strap: where it can't, the site reaches; 15 nm further on,
        // two vias draw.
        for (pdk, near, far) in [("sky130A", 400, 415), ("gf180mcuD", 520, 530)] {
            for sign in [1, -1] {
                let channel = strap(pdk).channel;
                let found = outcome(&facing(pdk, sign * near, channel));
                assert!(
                    drew(&found).starts_with("reach_"),
                    "{pdk} at {}: {found:?}",
                    sign * near
                );
                let found = outcome(&facing(pdk, sign * far, channel));
                assert_eq!(drew(&found), "two_vias", "{pdk} at {}", sign * far);
            }
        }
    }

    #[test]
    fn a_decision_that_keeps_a_sites_via_off_the_other_strap_draws_on_its_rows() {
        // `two_vias` alone where its pads would meet the other row's strap:
        // the decide pass widens the rows' gap and orders each via's pad
        // off the strap across the channel. The drawing request draws the
        // graph that the choice makes, whose proof, of a plain graph, takes
        // the pad and that strap as one conductor by their net: it draws the
        // decision's point, the orders held, on the rows at its gap.
        for (pdk, near) in [("sky130A", 400), ("gf180mcuD", 520)] {
            let mut m = facing(pdk, near, strap(pdk).channel);
            the_graph(&mut m).sites[0]
                .alternatives
                .retain(|a| a.name == "two_vias");
            let decision = match outcome(&m) {
                Ok(Lowered::Decision(decision)) => *decision,
                found => panic!("{pdk}: a decision: {found:?}"),
            };
            let orders: BTreeSet<Vec<&str>> = decision
                .orders
                .iter()
                .map(|o| {
                    let mut items: Vec<&str> = o.items.iter().map(String::as_str).collect();
                    items.sort_unstable();
                    items
                })
                .collect();
            for pair in [["metal.l", "s.two_vias.vu"], ["metal.u", "s.two_vias.vl"]] {
                assert!(orders.contains(&pair[..]), "{pdk}: {orders:?}");
            }
            let placed = request_testing::request(&facing(pdk, near, decision.gaps[0])).placed;
            let asked = Drawing {
                first: request_testing::request(&m),
                decision,
                native_rows: placed.native_rows.expect("the rows"),
                shapes: placed.shapes,
                extent: placed.extent,
            };
            match drawing(&asked, Limits::DEFAULT, &mut Untraced) {
                Ok(Lowered::Drawn(drawn)) => {
                    assert_eq!(chose(&drawn, "s"), "two_vias", "{pdk}");
                    assert!(
                        drawn
                            .shapes
                            .iter()
                            .any(|(owner, _)| owner == "s.two_vias.vu"),
                        "{pdk}"
                    );
                }
                found => panic!("{pdk}: a drawing: {found:?}"),
            }
        }
    }

    /// `pdk`'s rules, as the lowering reads them.
    fn tech_of(pdk: &str) -> Tech {
        rules(&request_testing::request(&empty(pdk))).expect("the rules")
    }

    /// What the first request of `make`'s request at the channel's least
    /// gap drew, or, where its decide pass moved the rows, what the drawing
    /// request at the gap that it decided drew: the decided bounds of the
    /// accesses held, of their sides in x too.
    fn drawn_at(pdk: &str, label: &str, make: impl Fn(i64) -> lowering::Request) -> Drawn {
        let m = make(strap(pdk).channel);
        match outcome(&m) {
            Ok(Lowered::Drawn(drawn)) => *drawn,
            Ok(Lowered::Decision(decision)) => {
                let placed = request_testing::request(&make(decision.gaps[0])).placed;
                let asked = Drawing {
                    first: request_testing::request(&m),
                    decision: *decision,
                    native_rows: placed.native_rows.expect("the rows"),
                    shapes: placed.shapes,
                    extent: placed.extent,
                };
                match drawing(&asked, Limits::DEFAULT, &mut Untraced) {
                    Ok(Lowered::Drawn(drawn)) => *drawn,
                    found => panic!("{label}: a drawing: {found:?}"),
                }
            }
            found => panic!("{label}: a drawing or a decision: {found:?}"),
        }
    }

    /// Whether every m1 shape that `drawn` routed keeps m1's space from
    /// the strap of h, which its name `h` gives where the rows stand:
    /// apart by the space along x or y at least, as DRC's distance, which
    /// is at least either, holds them.
    fn clear_of_h(drawn: &Drawn, space: i64) -> Result<(), String> {
        let h = drawn
            .access_bounds
            .iter()
            .find(|b| b.obstacle.net == "h")
            .map(|b| b.obstacle.rect)
            .ok_or("no bound by h's strap")?;
        for (owner, shape) in &drawn.shapes {
            if shape.layer != "m1" {
                continue;
            }
            let r = shape.rect;
            let apart = (h.x0 - r.x1)
                .max(r.x0 - h.x1)
                .max(h.y0 - r.y1)
                .max(r.y0 - h.y1);
            if apart < space {
                return Err(format!(
                    "{owner}'s m1 {r} stands {apart} nm from h's strap {h}"
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn a_wide_windows_landing_keeps_right_of_another_nets_strap_beside_it() {
        // Both straps' windows three escapes wide across, aligned, and a
        // strap of h beside the lower one's, m1's space left of it, in the
        // lower one's lane: no fixed lane, which the accesses refused
        // before; the lower access's landing bounded right of h's strap
        // (`BoundSide::Right`), as the room reads it with the rows free and
        // the drawing holds it, and every m1 shape routed keeps m1's space
        // from h's strap.
        for pdk in ["sky130A", "gf180mcuD"] {
            let s = strap(pdk);
            let tech = tech_of(pdk);
            let space = tech.space("m1", None).expect("m1's space");
            let wide = Across {
                metal: (0, 3 * s.pin),
                pin: (0, 3 * s.pin),
            };
            let h = (-space - s.pin, -space);
            let drawn = drawn_at(pdk, pdk, |gap| facing_at(pdk, gap, wide, wide, Some(h)));
            let right: Vec<_> = drawn
                .access_bounds
                .iter()
                .filter(|b| b.side == results::BoundSide::Right)
                .collect();
            assert!(
                !right.is_empty() && right.iter().all(|b| b.obstacle.net == "h"),
                "{pdk}: {:?}",
                drawn.access_bounds
            );
            clear_of_h(&drawn, space).unwrap_or_else(|said| panic!("{pdk}: {said}"));
        }
    }

    #[test]
    fn aligned_straps_whose_wide_windows_differ_beside_a_crowding_strap_draw() {
        // PR #441's trigger of a partial overlap (stick/expansion/
        // opposing_tests.rs's `WIDE` and `WIDE_OFF`): the upper strap's
        // window two escapes wide, the lower one's as wide and offset across
        // by less than an escape, and a strap of h, another net's, m1's space
        // left of the lower strap, in its lane: the site draws some
        // construction of the catalogue's, each access's landing in the
        // part of its window that h's strap leaves clear.
        for pdk in ["sky130A", "gf180mcuD"] {
            let s = strap(pdk);
            let tech = tech_of(pdk);
            let space = tech.space("m1", None).expect("m1's space");
            let off = if pdk == "gf180mcuD" { 100 } else { 60 };
            let upper = Across {
                metal: (0, 2 * s.pin),
                pin: (0, 2 * s.pin),
            };
            let lower = Across {
                metal: (off, off + 2 * s.pin),
                pin: (off, off + 2 * s.pin),
            };
            let h = (off - space - s.pin, off - space);
            let drawn = drawn_at(pdk, pdk, |gap| facing_at(pdk, gap, upper, lower, Some(h)));
            let chosen = chose(&drawn, "s");
            assert!(
                [
                    "aligned",
                    "two_vias",
                    "reach_upper_right",
                    "reach_upper_left",
                    "reach_lower_right",
                    "reach_lower_left"
                ]
                .contains(&chosen),
                "{pdk}: {chosen}"
            );
            clear_of_h(&drawn, space).unwrap_or_else(|said| panic!("{pdk} {chosen}: {said}"));
        }
    }

    /// The rows of the decide pass's model of `m`'s sites, as a room's
    /// build of it makes them (`site_room_built`), and its variables.
    fn model(m: &lowering::Request) -> (Vec<metric::Row>, BTreeSet<String>) {
        let req = request_testing::request(m);
        let tech = rules(&req).expect("the rules");
        let checked = sites::checked(&req.graph).expect("the sites");
        let alike = least_gaps::stated_alike(req.placed.native_rows.as_ref(), &req.stated)
            .expect("the rows alike");
        let free = room_freed(req.placed.native_rows.as_ref()).expect("the gaps");
        let mut events = Untraced;
        let recorder = Recorder::limited(metric::Native, Limits::DEFAULT, &mut events);
        let Ok(Some(built)) = site_room_built(&req, &checked, &free, &alike, &tech, &recorder)
        else {
            panic!("a room's build");
        };
        let built = built.constraints;
        (built.sums().to_vec(), built.variables.clone())
    }

    #[test]
    fn a_sites_own_coordinates_are_bounded_where_the_relaxation_sees_them() {
        // The qualification's work limits of `two_x` (sky130A 720-995 nm,
        // gf180mcuD 1025-1365 nm, one-sided; the cramped neighbour): the
        // track's height, and so its vias', has no bound above where the
        // rows' gap is free, so the probe bounded an alternative's own
        // coordinate on one side alone, and its alternative held it at 0
        // where not drawn by a row of one variable under its binary, which
        // CP-SAT's relaxation drops: where the objective's first level was
        // a lone binary, the search walked the coordinate's domain a value
        // at a time. Each such coordinate is bounded on both sides by rows
        // that its binary scales, so 0 where it isn't drawn, which the
        // relaxation sees (`site_decide::local_rows`).
        for (pdk, offset) in [("sky130A", 860), ("gf180mcuD", 1025)] {
            let mut m = facing(pdk, offset, strap(pdk).channel);
            two_cuts(&mut m, "s.upper_via", CutsAxis::X);
            let (rows, variables) = model(&m);
            let own: Vec<&String> = variables
                .iter()
                .filter(|v| {
                    !metric::binary(v) && ["s.", "$pad.s."].iter().any(|p| v.starts_with(p))
                })
                .collect();
            assert!(
                own.iter().any(|v| v.as_str() == "s.two_vias.vu.y"),
                "{pdk}: {own:?}"
            );
            for v in own {
                // A row of `v` and the sites' binaries alone, held always,
                // that bounds it below (`sign` 1) or above (-1).
                let bounded = |sign: i64| {
                    rows.iter().any(|r| {
                        r.enforcement.is_none()
                            && r.terms
                                .iter()
                                .all(|(n, _)| n == v || n.starts_with("$site.s."))
                            && r.terms
                                .iter()
                                .any(|(n, k)| n == v && (*k == sign || r.upper == Some(r.lower)))
                    })
                };
                assert!(bounded(1) && bounded(-1), "{pdk}: {v}");
                assert!(
                    !rows.iter().any(|r| r.enforcement.is_some()
                        && r.terms.len() == 1
                        && &r.terms[0].0 == v),
                    "{pdk}: {v} held under a literal alone"
                );
            }
            // And the first request draws two vias, its decide pass well
            // within its work limit.
            let Ok(Lowered::Drawn(drawn)) = outcome(&m) else {
                panic!("{pdk}: a drawing");
            };
            assert_eq!(chose(&drawn, "s"), "two_vias", "{pdk}");
            let decide: f64 = drawn
                .work
                .passes
                .iter()
                .filter(|p| p.pass == Pass::Decide)
                .map(|p| p.units)
                .sum();
            assert!(decide < 1.0, "{pdk}: {decide}");
        }
    }

    #[test]
    fn a_sites_private_junction_reaches_a_distant_within_object() {
        // Shapes and terminals lie inside [-1000, 1000], while a placed object
        // `far` sits at x = [200_000, 201_000] (past `placing::big` of the
        // initial shapes alone). Site A has an open-right private junction `ja`
        // linked by cross-orbit Distance(0) to site B's private junction `jb`,
        // which `Within.points` holds inside `far`. `reach_of` includes placed
        // objects, so the LP-visible box does not clip `ja` short of `far`.
        let mut m = empty("gf180mcuD");
        pin(&mut m, "pa", "a", "m2", (-200, 200, 200, 600));
        pin(&mut m, "pb", "b", "m2", (-200, -600, 200, -200));
        drawn(&mut m, "m1", "g", (-1000, -1000, 1000, 1000));
        m.objects
            .get_or_insert_default()
            .objects
            .push(placed::Object {
                name: "far".into(),
                rect: MessageField::some(request_testing::rect(200_000, -1000, 201_000, 1000)),
                ..Default::default()
            });
        the_graph(&mut m).sites.push(graph::Site {
            name: "sa".into(),
            slots: vec!["sa.end".into()],
            alternatives: vec![graph::Alternative {
                name: "only".into(),
                nodes: vec![request_testing::junction("sa.ja", "m2", false)],
                segments: vec![seg("sa.seg", "m2", "pa", "sa.ja", Direction::RIGHT)],
                bindings: vec![bind("sa.end", "sa.ja")],
                ..Default::default()
            }],
            ..Default::default()
        });
        the_graph(&mut m).sites.push(graph::Site {
            name: "sb".into(),
            slots: vec!["sb.end".into()],
            alternatives: vec![graph::Alternative {
                name: "only".into(),
                nodes: vec![request_testing::junction("sb.jb", "m2", false)],
                segments: vec![seg("sb.seg", "m2", "pb", "sb.jb", Direction::RIGHT)],
                bindings: vec![bind("sb.end", "sb.jb")],
                ..Default::default()
            }],
            ..Default::default()
        });
        the_graph(&mut m).withins.push(graph::Within {
            name: "sb_in_far".into(),
            item: "sb.end".into(),
            object: "far".into(),
            end: graph::within::End::NEITHER.into(),
            points: true,
            ..Default::default()
        });
        the_graph(&mut m).distances.push(graph::Distance {
            name: "link_ab".into(),
            first: "sa.end".into(),
            second: "sb.end".into(),
            most: 0,
            ..Default::default()
        });
        let Ok(Lowered::Drawn(drawn)) = outcome(&m) else {
            panic!("distant Within.points object must remain feasible");
        };
        let sa_seg = drawn
            .shapes
            .iter()
            .find(|(owner, _)| owner == "sa.seg")
            .expect("sa.seg drawn")
            .1
            .rect;
        assert!(sa_seg.x1 >= 200_000, "{sa_seg:?}");
    }

    #[test]
    fn cross_held_groups_pad_and_end_pad_room_into_one_order_on_gf180() {
        // Two independent sites on gf180mcuD, each landing a via1 (m1 -> m2) on
        // its own horizontal m2 wire (free in y, tracks on the same band), with
        // the two vias pinned 800 nm apart in x (-400 and +400 nm). Each via's
        // m2 pad (+/-190 nm) fits horizontally (690 <= 800 nm), whereas its
        // Way::Y m2 end-pad room (+/-265 nm) needs 840 nm horizontally. Grouping
        // cross_held by (object_a, object_b, layers) ensures Decide cannot pick
        // LEFT_TO_RIGHT on pads and BOTTOM_TO_TOP on rooms and emit a
        // LEFT_TO_RIGHT SpatialOrder that draw_pass then rejects on rooms.
        let mut m = empty("gf180mcuD");
        pin(&mut m, "pa", "a", "m1", (-515, 900, -285, 1300));
        pin(&mut m, "pb", "b", "m1", (285, 900, 515, 1300));
        pin(&mut m, "a_l", "a", "m2", (-2400, -1500, -2000, 700));
        pin(&mut m, "b_r", "b", "m2", (2000, -1500, 2400, 700));
        drawn(&mut m, "m1", "a", (-515, 900, -285, 1300));
        drawn(&mut m, "m1", "b", (285, 900, 515, 1300));
        the_graph(&mut m).nodes.extend([
            request_testing::junction("a_l_j", "m2", false),
            request_testing::junction("a_r", "m2", false),
            request_testing::junction("b_l", "m2", false),
            request_testing::junction("b_r_j", "m2", false),
        ]);
        the_graph(&mut m).segments.extend([
            seg("a_in", "m2", "a_l", "a_l_j", Direction::RIGHT),
            seg("track_a", "m2", "a_l_j", "a_r", Direction::RIGHT),
            seg("track_b", "m2", "b_l", "b_r_j", Direction::RIGHT),
            seg("b_out", "m2", "b_r_j", "b_r", Direction::RIGHT),
        ]);
        the_graph(&mut m).withins.extend([
            graph::Within {
                name: "hold_a_r".into(),
                item: "a_r".into(),
                object: "a_r_box".into(),
                end: graph::within::End::NEITHER.into(),
                points: true,
                ..Default::default()
            },
            graph::Within {
                name: "hold_b_l".into(),
                item: "b_l".into(),
                object: "b_l_box".into(),
                end: graph::within::End::NEITHER.into(),
                points: true,
                ..Default::default()
            },
        ]);
        m.objects.get_or_insert_default().objects.extend([
            request_testing::object("a_r_box", request_testing::rect(-265, -1500, -255, 700)),
            request_testing::object("b_l_box", request_testing::rect(255, -1500, 265, 700)),
        ]);
        let landing_via = |name: &str, first: &str, second: &str| {
            let mut node = request_testing::via(name, "m1", "m2", None, Some((first, second)));
            if let Some(graph::node::Kind::Via(v)) = &mut node.kind {
                v.on.get_or_insert_default().layer = "m2".into();
            }
            node
        };
        the_graph(&mut m).sites.extend([
            graph::Site {
                name: "sa".into(),
                family: "land".into(),
                slots: vec!["sa.v".into()],
                alternatives: vec![graph::Alternative {
                    name: "land".into(),
                    nodes: vec![landing_via("sa.v_node", "a_l_j", "a_r")],
                    segments: vec![seg("sa.eu", "m1", "pa", "sa.v_node", Direction::DOWN)],
                    bindings: vec![bind("sa.v", "sa.v_node")],
                    ..Default::default()
                }],
                ..Default::default()
            },
            graph::Site {
                name: "sb".into(),
                family: "land".into(),
                slots: vec!["sb.v".into()],
                alternatives: vec![graph::Alternative {
                    name: "land".into(),
                    nodes: vec![landing_via("sb.v_node", "b_l", "b_r_j")],
                    segments: vec![seg("sb.eu", "m1", "pb", "sb.v_node", Direction::DOWN)],
                    bindings: vec![bind("sb.v", "sb.v_node")],
                    ..Default::default()
                }],
                ..Default::default()
            },
        ]);
        two_cuts(&mut m, "sa.v", CutsAxis::Y);
        two_cuts(&mut m, "sb.v", CutsAxis::Y);
        let drawn = oracle("cross-held-end-room/gf180mcuD", &m).unwrap_or_else(|| {
            panic!(
                "grouped cross_held must draw cleanly and match plain lowering: {:?}",
                lowered(&m)
            )
        });
        // With both vias taking Way::Y (two vertical cuts), their m2 end-pad
        // rooms need 840 nm horizontally (> 800 nm pinned x separation), so
        // the emitted m2 order between them must be vertical.
        let ways = drawn.choices.ways();
        assert_eq!(ways.get("sa.v_node"), Some(&results::Way::Y));
        assert_eq!(ways.get("sb.v_node"), Some(&results::Way::Y));
        let m2_order = drawn
            .orders
            .iter()
            .find(|o| {
                let items: BTreeSet<&str> = o.items.iter().map(String::as_str).collect();
                items == BTreeSet::from(["sa.v_node", "sb.v_node"])
                    && o.layers.iter().any(|l| l == "m2")
            })
            .expect("an emitted m2 order between sa.v_node and sb.v_node");
        assert!(
            matches!(
                m2_order.direction.as_known(),
                Some(
                    graph::spatial_order::Direction::BOTTOM_TO_TOP
                        | graph::spatial_order::Direction::TOP_TO_BOTTOM
                )
            ),
            "expected a vertical m2 order for Way::Y end-pad rooms, got {m2_order:?}"
        );
    }

    #[test]
    fn cross_clusters_does_not_mark_open_choice_vias_tight_on_gf180() {
        // On gf180mcuD, a drawn-before 4x4 via1 array with 380 nm cut spacing
        // (>= array_space 360 nm, <= reach 400 nm) is an uncrowded array. An
        // open-choice base via `v_open` stands 370 nm from the drawn array
        // (>= 360 nm for Way::One, < 405 nm past). An unrelated site enters
        // `sites_first`: `CrossClusters::project` must not mark `v_open` tight
        // when Decide chooses Way::One (which would fail draw_pass with
        // Unproven 0.405 um).
        let mut m = empty("gf180mcuD");
        // Uncrowded 4x4 via1 array drawn before routing: 260 nm cuts at 640 nm
        // pitch (380 nm gap: >= 360 nm array_space, <= 400 nm reach), spanning
        // x = [-2200, -20], y = [-1090, 1090].
        for row in 0..4 {
            for col in 0..4 {
                let x0 = -2200 + col * 640;
                let y0 = -1090 + row * 640;
                drawn(&mut m, "via1", "arr", (x0, y0, x0 + 260, y0 + 260));
            }
        }
        // Base open-choice via `v_open` pinned at (480, 0) by a vertical m1
        // pin at x = 480 and a horizontal m2 pin at y = 0 (cut x0 = 350, gap
        // to drawn array's x1 = -20 is 370 nm: >= 360 array_space, < 405 past).
        pin(&mut m, "p_open_1", "n_open", "m1", (365, -1800, 595, -1400));
        pin(&mut m, "p_open_2", "n_open", "m2", (1800, -140, 2200, 140));
        the_graph(&mut m)
            .nodes
            .push(request_testing::via("v_open", "m1", "m2", None, None));
        the_graph(&mut m).segments.extend([
            seg("s_open_1", "m1", "p_open_1", "v_open", Direction::UP),
            seg("s_open_2", "m2", "v_open", "p_open_2", Direction::RIGHT),
        ]);
        m.objects
            .get_or_insert_default()
            .objects
            .push(request_testing::object(
                "block_r",
                request_testing::rect(910, -500, 1400, 500),
            ));
        // Block `Way::X` from sliding right past `past` while keeping plenty
        // of room for `Way::One` (`m1` pad x1 <= 670, 910 - 670 = 240 >= 230).
        // `Way::Y` is blocked on the left by `arr` (370 < 405 past).
        drawn(&mut m, "m1", "block_r", (910, -500, 1400, 500));
        // Unrelated site far to the right with a via1 so cross_clusters runs on
        // via1. Both pins centered at x = 4120.
        pin(&mut m, "p_s1", "n_s", "m1", (4005, -1800, 4235, -1400));
        pin(&mut m, "p_s2", "n_s", "m2", (3980, 1400, 4260, 1800));
        the_graph(&mut m).sites.push(graph::Site {
            name: "s".into(),
            family: "simple".into(),
            slots: vec!["s.v".into()],
            alternatives: vec![graph::Alternative {
                name: "only".into(),
                nodes: vec![request_testing::via("s.v_node", "m1", "m2", None, None)],
                segments: vec![
                    seg("s.e1", "m1", "p_s1", "s.v_node", Direction::UP),
                    seg("s.e2", "m2", "s.v_node", "p_s2", Direction::UP),
                ],
                bindings: vec![bind("s.v", "s.v_node")],
                ..Default::default()
            }],
            ..Default::default()
        });
        let drawn =
            oracle("cross-clusters-open-choice-not-tight/gf180mcuD", &m).unwrap_or_else(|| {
                panic!(
                    "open-choice base via at 370 nm from uncrowded array must draw cleanly: {:?}",
                    lowered(&m)
                )
            });
        assert_eq!(
            drawn.choices.ways().get("v_open"),
            Some(&results::Way::One),
            "v_open at 370 nm from uncrowded 4x4 array must stay Way::One"
        );
    }

    #[test]
    fn cross_clusters_separates_base_blocks_across_moving_rows_on_gf180() {
        // Three native rows on gf180mcuD with both row gaps free (>= 1500 nm):
        // `middle` and `top` both move upward with unbounded row offsets, so
        // absolute `$zero`-relative box bounds leave both rows' `max_y` open.
        // `middle` holds two drawn 2x2 via2 blocks (8 cuts < 16) and `top`
        // holds two routed base 2x2 via2 blocks `u1` and `u2` (8 cuts < 16)
        // placed 300 nm apart (>= 260 nm ordinary via2 space, < 405 nm past).
        // `cross_clusters` must separate `middle` and `top` via difference
        // bounds (and never project un-enforced empty-witness base pairs) so
        // `u1` and `u2` do not get pulled into a 16-cut array cluster and fail
        // `draw_pass` with `Unproven 0.405 um`.
        let mut m = empty("gf180mcuD");
        {
            use placed::__buffa::oneof::gap::Gap;
            let placed = m.placed.get_or_insert_default();
            let rows = placed.native_rows.get_or_insert_default();
            // Three rows top-to-bottom:
            // - top:    y=[5000, 7100], offset=5000
            // - middle: y=[2500, 3500], offset=2500
            // - bottom: y=[0, 1000],    offset=0
            // Both gaps are free >= 1500 nm, so middle and top both have
            // unbounded upper y in absolute coordinates while staying >= 1500 nm
            // apart in difference coordinates.
            rows.rows = vec![
                placed::Row {
                    name: "top".into(),
                    offset: 5000,
                    envelope: MessageField::some(request_testing::rect(-2000, 5000, 5000, 7100)),
                    ..Default::default()
                },
                placed::Row {
                    name: "middle".into(),
                    offset: 2500,
                    envelope: MessageField::some(request_testing::rect(-2000, 2500, 5000, 3500)),
                    ..Default::default()
                },
                placed::Row {
                    name: "bottom".into(),
                    offset: 0,
                    envelope: MessageField::some(request_testing::rect(-2000, 0, 5000, 1000)),
                    ..Default::default()
                },
            ];
            rows.least = vec![1500, 1500];
            rows.stated = vec![
                placed::Gap {
                    gap: Some(Gap::AtLeast(1500)),
                    ..Default::default()
                },
                placed::Gap {
                    gap: Some(Gap::AtLeast(1500)),
                    ..Default::default()
                },
            ];
            // Two 2x2 via2 blocks owned by the moving `middle` row
            // (y in [2600, 3380]), 8 cuts total.
            for (bx, idx) in [(-1500, 0), (1000, 1)] {
                for r in 0..2 {
                    for c in 0..2 {
                        let x0 = bx + c * 520;
                        let y0 = 2600 + r * 520;
                        let shape = cell_rust_proto::ledare::Shape {
                            layer: "via2".into(),
                            net: format!("b{idx}"),
                            rect: MessageField::some(request_testing::rect(
                                x0,
                                y0,
                                x0 + 260,
                                y0 + 260,
                            )),
                            ..Default::default()
                        };
                        rows.owners.push(placed::Owner {
                            shape: i32::try_from(rows.shapes.len()).expect("a few shapes"),
                            row: "middle".into(),
                            ..Default::default()
                        });
                        rows.shapes.push(shape.clone());
                        placed.shapes.push(shape);
                    }
                }
            }
        }
        // Two 2x2 routed base vias `u1` and `u2` on the moving `top` row,
        // joined on m2 and m3 (same net `nu`, so only via2 cuts keep space:
        // centers 1080 nm apart, 2x2 cut span 780 nm -> 300 nm cut gap,
        // >= 260 nm ordinary via2 space and < 405 nm array past).
        let w2 = 920;
        the_graph(&mut m).widths.push(graph::Width {
            name: "w2".into(),
            nets: vec!["nu".into()],
            nm: w2,
            layers: vec!["m2".into(), "m3".into()],
            ..Default::default()
        });
        pin(&mut m, "pu1_1", "nu", "m2", (-1500, 5000, -580, 5920));
        pin(&mut m, "pu2_1", "nu", "m2", (-420, 5000, 500, 5920));
        pin(&mut m, "pu_m3", "nu", "m3", (-1500, 6100, -580, 7100));
        the_graph(&mut m).nodes.extend([
            request_testing::via("u1", "m2", "m3", Some("pu1_1"), None),
            request_testing::via("u2", "m2", "m3", Some("pu2_1"), None),
        ]);
        the_graph(&mut m).segments.extend([
            request_testing::segment("su_m2", "m2", "u1", "u2", Direction::RIGHT, w2, false),
            request_testing::segment("su_m3", "m3", "u1", "u2", Direction::RIGHT, w2, false),
            request_testing::segment("su1_m3", "m3", "u1", "pu_m3", Direction::UP, w2, false),
        ]);
        // Unrelated site on `bottom` row so `sites_first` runs on via2.
        pin(&mut m, "ps1", "ns", "m2", (4000, 100, 4280, 500));
        pin(&mut m, "ps2", "ns", "m3", (4000, 600, 4280, 900));
        the_graph(&mut m).sites.push(graph::Site {
            name: "s".into(),
            family: "simple".into(),
            slots: vec!["s.v".into()],
            alternatives: vec![graph::Alternative {
                name: "only".into(),
                nodes: vec![request_testing::via("s.v_node", "m2", "m3", None, None)],
                segments: vec![
                    seg("s.e1", "m2", "ps1", "s.v_node", Direction::UP),
                    seg("s.e2", "m3", "s.v_node", "ps2", Direction::UP),
                ],
                bindings: vec![bind("s.v", "s.v_node")],
                ..Default::default()
            }],
            ..Default::default()
        });
        let drawn = oracle("cross-clusters-moving-rows/gf180mcuD", &m).unwrap_or_else(|| {
            panic!(
                "moving-row base 2x2 blocks must draw cleanly without Unproven 0.405 um: {:?}",
                lowered(&m)
            )
        });
        assert_eq!(
            drawn.choices.gaps.iter().map(|g| g.nm).collect::<Vec<_>>(),
            vec![1500, 1500]
        );
    }

    #[test]
    fn cross_clusters_separates_private_blocks_across_moving_rows_on_gf180() {
        // Two independent sites on different moving native rows (`middle` and
        // `top`, both with unbounded absolute `max_y` and >= 1500 nm gap): each
        // site owns two private 2x2 via2 blocks (8 cuts < 16) placed 300 nm
        // apart in x (>= 260 nm ordinary space, < 405 nm past) and aligned
        // across rows in x. Because every block is private (non-empty witness),
        // only cross-orbit row-anchor separation prevents merging the two
        // 8-cut groups into a 16-cut array and rejecting the 300 nm gap.
        let mut m = empty("gf180mcuD");
        {
            use placed::__buffa::oneof::gap::Gap;
            let rows = m
                .placed
                .get_or_insert_default()
                .native_rows
                .get_or_insert_default();
            rows.rows = vec![
                placed::Row {
                    name: "top".into(),
                    offset: 6100,
                    envelope: MessageField::some(request_testing::rect(-2000, 6100, 5000, 8200)),
                    ..Default::default()
                },
                placed::Row {
                    name: "middle".into(),
                    offset: 2500,
                    envelope: MessageField::some(request_testing::rect(-2000, 2500, 5000, 4600)),
                    ..Default::default()
                },
                placed::Row {
                    name: "bottom".into(),
                    offset: 0,
                    envelope: MessageField::some(request_testing::rect(-2000, 0, 5000, 1000)),
                    ..Default::default()
                },
            ];
            rows.least = vec![1500, 1500];
            rows.stated = vec![
                placed::Gap {
                    gap: Some(Gap::AtLeast(1500)),
                    ..Default::default()
                },
                placed::Gap {
                    gap: Some(Gap::AtLeast(1500)),
                    ..Default::default()
                },
            ];
        }
        let w2 = 920;
        the_graph(&mut m).widths.push(graph::Width {
            name: "w2".into(),
            nets: vec!["nm".into(), "nt".into()],
            nm: w2,
            layers: vec!["m2".into(), "m3".into()],
            ..Default::default()
        });
        // Site `s_mid` on moving row `middle` (y in [2500, 4600]).
        pin(&mut m, "pm1_1", "nm", "m2", (-1500, 2500, -580, 3420));
        pin(&mut m, "pm2_1", "nm", "m2", (-420, 2500, 500, 3420));
        pin(&mut m, "pm_m3", "nm", "m3", (-1500, 3600, -580, 4600));
        // Site `s_top` on moving row `top` (y in [6100, 8200]), aligned in x.
        pin(&mut m, "pt1_1", "nt", "m2", (-1500, 6100, -580, 7020));
        pin(&mut m, "pt2_1", "nt", "m2", (-420, 6100, 500, 7020));
        pin(&mut m, "pt_m3", "nt", "m3", (-1500, 7200, -580, 8200));
        the_graph(&mut m).sites.extend([
            graph::Site {
                name: "s_mid".into(),
                family: "blocks".into(),
                slots: vec!["s_mid.v1".into(), "s_mid.v2".into()],
                alternatives: vec![graph::Alternative {
                    name: "only".into(),
                    nodes: vec![
                        request_testing::via("s_mid.v1_n", "m2", "m3", Some("pm1_1"), None),
                        request_testing::via("s_mid.v2_n", "m2", "m3", Some("pm2_1"), None),
                    ],
                    segments: vec![
                        request_testing::segment(
                            "s_mid.m2",
                            "m2",
                            "s_mid.v1_n",
                            "s_mid.v2_n",
                            Direction::RIGHT,
                            w2,
                            false,
                        ),
                        request_testing::segment(
                            "s_mid.m3",
                            "m3",
                            "s_mid.v1_n",
                            "s_mid.v2_n",
                            Direction::RIGHT,
                            w2,
                            false,
                        ),
                        request_testing::segment(
                            "s_mid.up",
                            "m3",
                            "s_mid.v1_n",
                            "pm_m3",
                            Direction::UP,
                            w2,
                            false,
                        ),
                    ],
                    bindings: vec![
                        bind("s_mid.v1", "s_mid.v1_n"),
                        bind("s_mid.v2", "s_mid.v2_n"),
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            },
            graph::Site {
                name: "s_top".into(),
                family: "blocks".into(),
                slots: vec!["s_top.v1".into(), "s_top.v2".into()],
                alternatives: vec![graph::Alternative {
                    name: "only".into(),
                    nodes: vec![
                        request_testing::via("s_top.v1_n", "m2", "m3", Some("pt1_1"), None),
                        request_testing::via("s_top.v2_n", "m2", "m3", Some("pt2_1"), None),
                    ],
                    segments: vec![
                        request_testing::segment(
                            "s_top.m2",
                            "m2",
                            "s_top.v1_n",
                            "s_top.v2_n",
                            Direction::RIGHT,
                            w2,
                            false,
                        ),
                        request_testing::segment(
                            "s_top.m3",
                            "m3",
                            "s_top.v1_n",
                            "s_top.v2_n",
                            Direction::RIGHT,
                            w2,
                            false,
                        ),
                        request_testing::segment(
                            "s_top.up",
                            "m3",
                            "s_top.v1_n",
                            "pt_m3",
                            Direction::UP,
                            w2,
                            false,
                        ),
                    ],
                    bindings: vec![
                        bind("s_top.v1", "s_top.v1_n"),
                        bind("s_top.v2", "s_top.v2_n"),
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            },
        ]);
        let drawn = oracle("cross-clusters-private-moving-rows/gf180mcuD", &m).unwrap_or_else(
            || {
                panic!(
                    "cross-orbit private 2x2 blocks on separate moving rows must draw cleanly: {:?}",
                    lowered(&m)
                )
            },
        );
        assert_eq!(
            drawn.choices.gaps.iter().map(|g| g.nm).collect::<Vec<_>>(),
            vec![1500, 1500]
        );
    }

    #[test]
    fn site_widening_base_pin_via_reconciles_two_cuts_and_natural_arrays() {
        // Two 800 x 10000 nm m3 terminal pins on gf180mcuD, 3000 nm apart,
        // with base vias `v0`/`v1` (`m3 -> m4`) and a 2000 nm width stated on
        // `m3` and `m4`. When a site alternative supplies the 2000 nm m4
        // connecting segment, `v0` and `v1` become 1x4 vertical natural arrays
        // (4 cuts each). Verify:
        // (a) With `two_cuts(..., along="x")` and only the widening
        //     alternative, the sited request refuses the statement just like
        //     the materialized plain graph (never drawing 4 vertical cuts
        //     while reporting `STATED X`).
        // (b) With `two_cuts(..., along="x")` and a second non-widening
        //     alternative, the widening alternative is ruled out and the
        //     non-widening alternative wins with `STATED X`, matching oracle().
        // (c) Without `two_cuts`, both single-alternative and two-alternative
        //     (either tier winner) match oracle(), with `v0`/`v1` omitted from
        //     `drawn.choices.cuts` when the widening alternative wins.
        let build = |with_plain_alt: bool, wide_tier: i32, plain_tier: i32, state_two: bool| {
            let mut m = empty("gf180mcuD");
            net(&mut m, "vref");
            let pin_specs = [
                ("cells.X0.vref", "p0", (0, 0, 800, 10000)),
                ("cells.X1.vref", "p1", (3800, 0, 4600, 10000)),
                // Auxiliary base pins far to the right so `width` on `vref` is
                // always consumed even when the non-widening alternative runs.
                ("cells.A0.vref", "a0", (12000, 0, 14500, 10000)),
                ("cells.A1.vref", "a1", (16000, 0, 18500, 10000)),
            ];
            let mut rows = placed::Rows {
                rows: vec![placed::Row {
                    name: "cells".into(),
                    envelope: MessageField::some(RectMessage {
                        x0: -1000,
                        y0: -1000,
                        x1: 20000,
                        y1: 12000,
                        ..Default::default()
                    }),
                    contacts: pin_specs
                        .iter()
                        .map(|(cname, _, (x0, y0, x1, y1))| placed::Contact {
                            name: (*cname).into(),
                            shape: MessageField::some(shape("m3", "vref", (*x0, *y0, *x1, *y1))),
                            region: MessageField::some(RectMessage {
                                x0: *x0,
                                y0: *y0,
                                x1: *x1,
                                y1: *y1,
                                ..Default::default()
                            }),
                            kind: placed::contact::Kind::TERMINAL.into(),
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                }],
                ..Default::default()
            };
            for (cname, node_name, r) in pin_specs {
                let s = shape("m3", "vref", r);
                let pin_msg = placed::Pin {
                    name: cname.into(),
                    shape: MessageField::some(s.clone()),
                    ..Default::default()
                };
                rows.pins.push(pin_msg.clone());
                let obj = placed::Object {
                    name: format!("native.{cname}"),
                    rect: MessageField::some(RectMessage {
                        x0: r.0,
                        y0: r.1,
                        x1: r.2,
                        y1: r.3,
                        ..Default::default()
                    }),
                    row: "cells".into(),
                    role: placed::object::Role::SUPPORT.into(),
                    net: "vref".into(),
                    ..Default::default()
                };
                rows.objects.push(obj.clone());
                for anchor in [cname.to_string(), format!("native.{cname}")] {
                    rows.anchors.push(placed::Anchor {
                        name: anchor,
                        row: "cells".into(),
                        ..Default::default()
                    });
                }
                m.placed.get_or_insert_default().shapes.push(s);
                m.pins.push(pin_msg);
                m.objects.get_or_insert_default().objects.push(obj);
                the_graph(&mut m).nodes.push(request_testing::pin(
                    node_name,
                    cname,
                    graph::pin::NativeArea::OFF,
                ));
            }
            m.placed.get_or_insert_default().native_rows = MessageField::some(rows);
            the_graph(&mut m).nodes.extend([
                request_testing::via("v0", "m3", "m4", Some("p0"), None),
                request_testing::via("v1", "m3", "m4", Some("p1"), None),
                request_testing::via("va0", "m3", "m4", Some("a0"), None),
                request_testing::via("va1", "m3", "m4", Some("a1"), None),
            ]);
            the_graph(&mut m)
                .segments
                .push(seg("aux_m4", "m4", "va0", "va1", Direction::RIGHT));
            the_graph(&mut m).widths.push(graph::Width {
                name: "supply".into(),
                nets: vec!["vref".into()],
                nm: 2000,
                layers: vec!["m3".into(), "m4".into()],
                ..Default::default()
            });
            if state_two {
                two_cuts(&mut m, "v0", CutsAxis::X);
                two_cuts(&mut m, "v1", CutsAxis::X);
            }
            let wide_alt = if wide_tier > plain_tier {
                // Place an m4 obstacle across the pin span so `wide` must
                // detour above the pins, making `plain` strictly shorter when
                // exercising the `plain`-wins branch.
                drawn(&mut m, "m4", "obs", (1800, -500, 2800, 10500));
                graph::Alternative {
                    name: "wide".into(),
                    preference_tier: wide_tier,
                    nodes: vec![
                        request_testing::junction("s.wide.j0", "m4", false),
                        request_testing::junction("s.wide.j1", "m4", false),
                    ],
                    segments: vec![
                        seg("s.wide.m4a", "m4", "v0", "s.wide.j0", Direction::UP),
                        seg(
                            "s.wide.m4b",
                            "m4",
                            "s.wide.j0",
                            "s.wide.j1",
                            Direction::RIGHT,
                        ),
                        seg("s.wide.m4c", "m4", "s.wide.j1", "v1", Direction::DOWN),
                    ],
                    ..Default::default()
                }
            } else {
                graph::Alternative {
                    name: "wide".into(),
                    preference_tier: wide_tier,
                    segments: vec![seg("s.wide.m4", "m4", "v0", "v1", Direction::RIGHT)],
                    ..Default::default()
                }
            };
            let mut alts = vec![wide_alt];
            if with_plain_alt {
                // Connects `p0` and `p1` on `m2` (outside `width`'s `layers`),
                // leaving `v0`/`v1` as single-cut targets without an m4 wire.
                alts.push(graph::Alternative {
                    name: "plain".into(),
                    preference_tier: plain_tier,
                    nodes: vec![
                        request_testing::via("s.plain.u0", "m2", "m3", Some("p0"), None),
                        request_testing::via("s.plain.u1", "m2", "m3", Some("p1"), None),
                    ],
                    segments: vec![seg(
                        "s.plain.m2",
                        "m2",
                        "s.plain.u0",
                        "s.plain.u1",
                        Direction::RIGHT,
                    )],
                    ..Default::default()
                });
            }
            the_graph(&mut m).sites.push(graph::Site {
                name: "s".into(),
                family: "wide_pin".into(),
                alternatives: alts,
                ..Default::default()
            });
            m
        };

        // (a) `two_cuts(..., along="x")` with only `wide`: refused like plain graph.
        let m_only_stated = build(false, 0, 1, true);
        let plain_err = lowered_plain(&m_only_stated, &[("s".into(), "wide".into())])
            .expect_err("plain graph must refuse two_cuts on 1x4 natural array");
        assert!(
            plain_err.contains("makes no connection by one cut"),
            "unexpected plain error: {plain_err}"
        );
        let sited_err =
            lowered(&m_only_stated).expect_err("sited graph must refuse two_cuts on 1x4 array");
        assert!(
            sited_err.contains("makes no connection by one cut"),
            "unexpected sited error: {sited_err}"
        );
        assert!(oracle("site-widening-stated-only/gf180mcuD", &m_only_stated).is_none());

        // (b) `two_cuts(..., along="x")` with `wide` + `plain`: `wide` ruled
        // out structurally, `plain` wins with genuine 2 cuts along x.
        let m_both_stated = build(true, 0, 1, true);
        let d_both_stated = oracle("site-widening-stated-both/gf180mcuD", &m_both_stated)
            .expect("plain alternative must succeed");
        assert_eq!(chose(&d_both_stated, "s"), "plain");
        for v in ["v0", "v1"] {
            let cuts: Vec<_> = d_both_stated
                .shapes
                .iter()
                .filter(|(o, s)| o == v && s.layer == "via3")
                .collect();
            assert_eq!(cuts.len(), 2, "{v} must draw 2 cuts along x");
            assert_eq!(cuts[0].1.rect.y0, cuts[1].1.rect.y0, "{v} must be along x");
        }

        // (c) Without `two_cuts`: single-alt (`wide`), two-alt (`wide` wins),
        // and two-alt (`plain` wins) all match oracle() cleanly.
        let m_only_open = build(false, 0, 1, false);
        let d_only_open =
            oracle("site-widening-open-only/gf180mcuD", &m_only_open).expect("wide draws");
        assert_eq!(chose(&d_only_open, "s"), "wide");
        for v in ["v0", "v1"] {
            let count = d_only_open
                .shapes
                .iter()
                .filter(|(o, s)| o == v && s.layer == "via3")
                .count();
            assert_eq!(count, 4, "{v} must draw 1x4 natural array");
            assert!(
                !d_only_open.choices.ways().contains_key(v),
                "{v} must not appear in drawn.choices.rooms: {:?}",
                d_only_open.choices.rooms
            );
        }

        let m_wide_wins = build(true, 0, 1, false);
        let d_wide_wins =
            oracle("site-widening-open-wide-wins/gf180mcuD", &m_wide_wins).expect("wide wins");
        assert_eq!(chose(&d_wide_wins, "s"), "wide");
        for v in ["v0", "v1"] {
            let count = d_wide_wins
                .shapes
                .iter()
                .filter(|(o, s)| o == v && s.layer == "via3")
                .count();
            assert_eq!(count, 4, "{v} must draw 1x4 natural array");
            assert!(
                !d_wide_wins.choices.ways().contains_key(v),
                "{v} must not appear in drawn.choices.rooms: {:?}",
                d_wide_wins.choices.rooms
            );
        }

        let m_plain_wins = build(true, 1, 0, false);
        let d_plain_wins =
            oracle("site-widening-open-plain-wins/gf180mcuD", &m_plain_wins).expect("plain wins");
        assert_eq!(chose(&d_plain_wins, "s"), "plain");
        for v in ["v0", "v1"] {
            let count = d_plain_wins
                .shapes
                .iter()
                .filter(|(o, s)| o == v && s.layer == "via3")
                .count();
            assert_eq!(count, 2, "{v} must draw 2-cut room when plain wins");
            assert!(
                d_plain_wins.choices.ways().contains_key(v),
                "{v} must appear in drawn.choices.rooms when plain wins: {:?}",
                d_plain_wins.choices.rooms
            );
        }
    }

    /// Helper building a GF180 native-row request with m3 terminal pins on
    /// `vref`, base vias `v0..v{k-1}` from `m3` to `via_top`, and a `width`
    /// statement on `vref` (`width_nm` on `width_layers`).
    fn gf180_terminal_pins_base(
        pin_rects: &[(i64, i64, i64, i64)],
        via_top: &str,
        width_nm: i64,
        width_layers: &[&str],
    ) -> lowering::Request {
        let mut m = empty("gf180mcuD");
        net(&mut m, "vref");
        let max_x = pin_rects.iter().map(|r| r.2).max().unwrap_or(0) + 2000;
        let max_y = pin_rects.iter().map(|r| r.3).max().unwrap_or(0) + 2000;
        let mut rows = placed::Rows {
            rows: vec![placed::Row {
                name: "cells".into(),
                envelope: MessageField::some(RectMessage {
                    x0: -1000,
                    y0: -1000,
                    x1: max_x,
                    y1: max_y,
                    ..Default::default()
                }),
                contacts: pin_rects
                    .iter()
                    .enumerate()
                    .map(|(i, (x0, y0, x1, y1))| placed::Contact {
                        name: format!("cells.X{i}.vref"),
                        shape: MessageField::some(shape("m3", "vref", (*x0, *y0, *x1, *y1))),
                        region: MessageField::some(RectMessage {
                            x0: *x0,
                            y0: *y0,
                            x1: *x1,
                            y1: *y1,
                            ..Default::default()
                        }),
                        kind: placed::contact::Kind::TERMINAL.into(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
            ..Default::default()
        };
        for (i, &r) in pin_rects.iter().enumerate() {
            let cname = format!("cells.X{i}.vref");
            let pnode = format!("p{i}");
            let vnode = format!("v{i}");
            let s = shape("m3", "vref", r);
            let pin_msg = placed::Pin {
                name: cname.clone(),
                shape: MessageField::some(s.clone()),
                ..Default::default()
            };
            rows.pins.push(pin_msg.clone());
            let obj = placed::Object {
                name: format!("native.{cname}"),
                rect: MessageField::some(RectMessage {
                    x0: r.0,
                    y0: r.1,
                    x1: r.2,
                    y1: r.3,
                    ..Default::default()
                }),
                row: "cells".into(),
                role: placed::object::Role::SUPPORT.into(),
                net: "vref".into(),
                ..Default::default()
            };
            rows.objects.push(obj.clone());
            for anchor in [cname.clone(), format!("native.{cname}")] {
                rows.anchors.push(placed::Anchor {
                    name: anchor,
                    row: "cells".into(),
                    ..Default::default()
                });
            }
            m.placed.get_or_insert_default().shapes.push(s);
            m.pins.push(pin_msg);
            m.objects.get_or_insert_default().objects.push(obj);
            the_graph(&mut m).nodes.push(request_testing::pin(
                &pnode,
                &cname,
                graph::pin::NativeArea::OFF,
            ));
            the_graph(&mut m).nodes.push(request_testing::via(
                &vnode,
                "m3",
                via_top,
                Some(&pnode),
                None,
            ));
        }
        m.placed.get_or_insert_default().native_rows = MessageField::some(rows);
        the_graph(&mut m).widths.push(graph::Width {
            name: "supply".into(),
            nets: vec!["vref".into()],
            nm: width_nm,
            layers: width_layers.iter().map(|l| (*l).into()).collect(),
            ..Default::default()
        });
        m
    }

    #[test]
    fn two_sites_dropping_shared_base_choice_filter_local_near_pairs_without_panic() {
        // Three 380 x 10000 nm m3 terminal pins, 280 nm apart, with base m3-m4
        // vias v0..v2 and two independent single-alternative sites supplying
        // consecutive 2000 nm m4 segments v0-v1 and v1-v2. Orbit 0 drops v0/v1
        // while orbit 1 can collect a local near pair mentioning v0/v1 (and
        // vice versa); local near pairs on dropped choices must be filtered
        // rather than panicking in `choose_cuts_guarded`.
        let mut m = gf180_terminal_pins_base(
            &[
                (0, 0, 380, 10000),
                (660, 0, 1040, 10000),
                (1320, 0, 1700, 10000),
            ],
            "m4",
            2000,
            &["m3", "m4"],
        );
        the_graph(&mut m).sites.extend([
            graph::Site {
                name: "s0".into(),
                family: "left".into(),
                alternatives: vec![graph::Alternative {
                    name: "m4".into(),
                    segments: vec![seg("s0.m4", "m4", "v0", "v1", Direction::RIGHT)],
                    ..Default::default()
                }],
                ..Default::default()
            },
            graph::Site {
                name: "s1".into(),
                family: "right".into(),
                alternatives: vec![graph::Alternative {
                    name: "m4".into(),
                    segments: vec![seg("s1.m4", "m4", "v1", "v2", Direction::RIGHT)],
                    ..Default::default()
                }],
                ..Default::default()
            },
        ]);
        let d = oracle("two-sites-dropped-choice-near/gf180mcuD", &m)
            .expect("two consecutive m4 sites must draw without panic");
        for v in ["v0", "v1", "v2"] {
            let count = d
                .shapes
                .iter()
                .filter(|(o, s)| o == v && s.layer == "via3")
                .count();
            assert_eq!(count, 4, "{v} must draw 1x4 via3 array");
        }
    }

    #[test]
    fn site_joining_base_vias_drops_stale_base_metal_separation_order() {
        // (a) Two 2000 x 10000 nm m3 terminal pins, 280 nm apart, with a single
        //     site supplying their 2000 nm m4 connecting segment. `D_uncond`
        //     must not retain a stale `m4` separation order on (v0, v1) that
        //     faults in `draw_pass` against the 2000 nm pads.
        let mut m_wide = gf180_terminal_pins_base(
            &[(0, 0, 2000, 10000), (2280, 0, 4280, 10000)],
            "m4",
            2000,
            &["m3", "m4"],
        );
        the_graph(&mut m_wide).sites.push(graph::Site {
            name: "s".into(),
            family: "join".into(),
            alternatives: vec![graph::Alternative {
                name: "m4".into(),
                segments: vec![seg("s.m4", "m4", "v0", "v1", Direction::RIGHT)],
                ..Default::default()
            }],
            ..Default::default()
        });
        let d_wide = oracle("site-join-2000x2000/gf180mcuD", &m_wide)
            .expect("site joining 2000 nm pins on m4 must succeed without FAULT");
        for v in ["v0", "v1"] {
            let count = d_wide
                .shapes
                .iter()
                .filter(|(o, s)| o == v && s.layer == "via3")
                .count();
            assert_eq!(count, 9, "{v} must draw 3x3 via3 array");
        }

        // (b) 1420 / 380 nm mixed-array geometry as a single-site connection.
        let mut m_mixed = gf180_terminal_pins_base(
            &[(0, 0, 1420, 10000), (1700, 0, 2080, 10000)],
            "m4",
            2000,
            &["m3", "m4"],
        );
        the_graph(&mut m_mixed).sites.push(graph::Site {
            name: "s".into(),
            family: "join".into(),
            alternatives: vec![graph::Alternative {
                name: "m4".into(),
                segments: vec![seg("s.m4", "m4", "v0", "v1", Direction::RIGHT)],
                ..Default::default()
            }],
            ..Default::default()
        });
        let d_mixed = oracle("site-join-1420x380/gf180mcuD", &m_mixed)
            .expect("1420/380 nm mixed array via single site must draw cleanly");
        assert_eq!(
            d_mixed
                .shapes
                .iter()
                .filter(|(o, s)| o == "v0" && s.layer == "via3")
                .count(),
            12
        );
        assert_eq!(
            d_mixed
                .shapes
                .iter()
                .filter(|(o, s)| o == "v1" && s.layer == "via3")
                .count(),
            4
        );

        // (c) Conditional-join two-alternative site (`m4` joins v0-v1 on m4,
        //     `m2` leaves v0-v1 disjoint on m4) matches oracle() under both
        //     winners.
        for (tag, block_m2, want) in [
            ("site-cond-join-m4-wins/gf180mcuD", true, "m4"),
            ("site-cond-join-m2-wins/gf180mcuD", false, "m2"),
        ] {
            // Keep an aux m4 segment so `width` stays used even when `m2` wins.
            let mut m = gf180_terminal_pins_base(
                &[
                    (0, 0, 2000, 10000),
                    (2280, 0, 4280, 10000),
                    (10000, 0, 10800, 10000),
                    (13000, 0, 13800, 10000),
                ],
                "m4",
                2000,
                &["m3", "m4"],
            );
            the_graph(&mut m)
                .segments
                .push(seg("aux_m4", "m4", "v2", "v3", Direction::RIGHT));
            let m2_alt = if block_m2 {
                // Force `m2` to detour over an obstacle so `m4` strictly wins
                // on wire length in both oracle() and lowered().
                drawn(&mut m, "m2", "obs", (1800, -500, 2500, 10500));
                graph::Alternative {
                    name: "m2".into(),
                    preference_tier: 1,
                    nodes: vec![
                        request_testing::via("s.m2.u0", "m2", "m3", Some("p0"), None),
                        request_testing::via("s.m2.u1", "m2", "m3", Some("p1"), None),
                        request_testing::junction("s.m2.j0", "m2", false),
                        request_testing::junction("s.m2.j1", "m2", false),
                    ],
                    segments: vec![
                        seg("s.m2.wa", "m2", "s.m2.u0", "s.m2.j0", Direction::UP),
                        seg("s.m2.wb", "m2", "s.m2.j0", "s.m2.j1", Direction::RIGHT),
                        seg("s.m2.wc", "m2", "s.m2.j1", "s.m2.u1", Direction::DOWN),
                    ],
                    ..Default::default()
                }
            } else {
                graph::Alternative {
                    name: "m2".into(),
                    preference_tier: 0,
                    nodes: vec![
                        request_testing::via("s.m2.u0", "m2", "m3", Some("p0"), None),
                        request_testing::via("s.m2.u1", "m2", "m3", Some("p1"), None),
                    ],
                    segments: vec![seg("s.m2.w", "m2", "s.m2.u0", "s.m2.u1", Direction::RIGHT)],
                    ..Default::default()
                }
            };
            the_graph(&mut m).sites.push(graph::Site {
                name: "s".into(),
                family: "cond_join".into(),
                alternatives: vec![
                    graph::Alternative {
                        name: "m4".into(),
                        preference_tier: if block_m2 { 0 } else { 1 },
                        segments: vec![seg("s.m4", "m4", "v0", "v1", Direction::RIGHT)],
                        ..Default::default()
                    },
                    m2_alt,
                ],
                ..Default::default()
            });
            let d = oracle(tag, &m).expect("conditional join must draw cleanly");
            assert_eq!(chose(&d, "s"), want, "{tag}");
        }
    }

    #[test]
    fn combined_m4_and_m5_sites_reconcile_parallel_via4_and_stated_two_cuts() {
        // Two 800 x 10000 nm m3 pins 3000 nm apart with m3-m5 base vias v0, v1
        // and 2000 nm width restricted to m3/m4. Site `sm4` connects v0-v1 on
        // m4 (turning via3 into 1x4 natural arrays); site `sm5` connects v0-v1
        // on m5 (together with `sm4` making v0/v1 parallel across via4 so
        // neither via retains any single-cut connection).
        let build = |state_two: bool| {
            let mut m = gf180_terminal_pins_base(
                &[(0, 0, 800, 10000), (3800, 0, 4600, 10000)],
                "m5",
                2000,
                &["m3", "m4"],
            );
            if state_two {
                two_cuts(&mut m, "v0", CutsAxis::X);
                two_cuts(&mut m, "v1", CutsAxis::X);
            }
            the_graph(&mut m).sites.extend([
                graph::Site {
                    name: "sm4".into(),
                    family: "m4".into(),
                    alternatives: vec![graph::Alternative {
                        name: "m4".into(),
                        segments: vec![seg("sm4.w", "m4", "v0", "v1", Direction::RIGHT)],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                graph::Site {
                    name: "sm5".into(),
                    family: "m5".into(),
                    alternatives: vec![graph::Alternative {
                        name: "m5".into(),
                        segments: vec![seg("sm5.w", "m5", "v0", "v1", Direction::RIGHT)],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ]);
            m
        };

        // (a) With `two_cuts(..., along="x")`: both plain and sited refuse.
        let m_stated = build(true);
        let plain_err = lowered_plain(
            &m_stated,
            &[("sm4".into(), "m4".into()), ("sm5".into(), "m5".into())],
        )
        .expect_err("plain graph must refuse two_cuts when via3 is array and via4 is parallel");
        assert!(
            plain_err.contains("makes no connection by one cut"),
            "unexpected plain error: {plain_err}"
        );
        let sited_err = lowered(&m_stated)
            .expect_err("sited graph must refuse two_cuts under co-active m4+m5 sites");
        assert!(
            sited_err.contains("makes no connection by one cut"),
            "unexpected sited error: {sited_err}"
        );
        assert!(oracle("combined-m4-m5-two-cuts/gf180mcuD", &m_stated).is_none());

        // (b) Without `two_cuts`: both draw 4 via3 + 1 via4 per via with no
        //     cut choice exposed in `drawn.choices.rooms`.
        let m_open = build(false);
        let d_open = oracle("combined-m4-m5-open/gf180mcuD", &m_open)
            .expect("open m4+m5 sites must draw cleanly");
        for v in ["v0", "v1"] {
            let via3_n = d_open
                .shapes
                .iter()
                .filter(|(o, s)| o == v && s.layer == "via3")
                .count();
            let via4_n = d_open
                .shapes
                .iter()
                .filter(|(o, s)| o == v && s.layer == "via4")
                .count();
            assert_eq!(via3_n, 4, "{v} must draw 4 via3 cuts");
            assert_eq!(via4_n, 1, "{v} must draw 1 via4 cut");
            assert!(
                !d_open.choices.ways().contains_key(v),
                "{v} must expose no cut choice: {:?}",
                d_open.choices.rooms
            );
        }
    }

    #[test]
    fn partial_cut_drop_trims_named_single_cuts_report() {
        // Same m3-m5 stack with only the m4 site and named `single_cuts` for
        // v0 and v1: via3 becomes a 1x4 natural array while via4 stays a
        // stated single-cut connection. `drawn.choices.rooms` must report only
        // `via4` (never `via3`), matching the materialized plain graph.
        let mut m = gf180_terminal_pins_base(
            &[(0, 0, 800, 10000), (3800, 0, 4600, 10000)],
            "m5",
            2000,
            &["m3", "m4"],
        );
        one_cut(&mut m, "vref", "v0");
        one_cut(&mut m, "vref", "v1");
        the_graph(&mut m).sites.push(graph::Site {
            name: "sm4".into(),
            family: "m4".into(),
            alternatives: vec![graph::Alternative {
                name: "m4".into(),
                segments: vec![seg("sm4.w", "m4", "v0", "v1", Direction::RIGHT)],
                ..Default::default()
            }],
            ..Default::default()
        });
        let d_sited = oracle("partial-drop-single-cuts/gf180mcuD", &m)
            .expect("single_cuts on m3-m5 stack with m4 site must draw cleanly");
        let d_plain = lowered_plain(&m, &[("sm4".into(), "m4".into())])
            .expect("plain graph must draw cleanly");
        assert_eq!(
            d_sited.choices.rooms, d_plain.choices.rooms,
            "sited and plain single_cuts reports must match"
        );
        for v in ["v0", "v1"] {
            assert_eq!(
                d_sited
                    .shapes
                    .iter()
                    .filter(|(o, s)| o == v && s.layer == "via3")
                    .count(),
                4
            );
            assert_eq!(
                d_sited
                    .shapes
                    .iter()
                    .filter(|(o, s)| o == v && s.layer == "via4")
                    .count(),
                1
            );
            let room = d_sited
                .choices
                .rooms
                .iter()
                .find(|r| r.vias.iter().any(|rv| rv.via == v))
                .unwrap_or_else(|| panic!("expected single_cuts room for {v}"));
            assert!(room.stated, "{v} room must be stated");
            assert_eq!(room.way, results::Way::One);
            let cuts: BTreeSet<String> = room
                .vias
                .iter()
                .filter(|rv| rv.via == v)
                .flat_map(|rv| rv.cuts.iter().cloned())
                .collect();
            assert_eq!(
                cuts,
                BTreeSet::from(["via4".to_string()]),
                "{v} single_cuts report must list only via4, not dropped via3: {room:?}"
            );
        }
    }

    #[test]
    fn two_sites_single_cut_bridging_3x4_and_1x3_draws_without_fault() {
        // Two-site variant of `3x4 + 1x1 + 1x3`: two single-alternative sites
        // connect consecutive m3-m4 base vias on 2000 nm m4. `cross_clusters`
        // must discover the 1x1 bridge between the 3x4 and 1x3 blocks so the
        // joint solve keeps past-reach separation instead of tripping FAULT.
        let mut m = gf180_terminal_pins_base(
            &[
                (0, 0, 1420, 10000),
                (1700, 4810, 2080, 5190),
                (2360, 4290, 2740, 5710),
            ],
            "m4",
            2000,
            &["m3", "m4"],
        );
        the_graph(&mut m).sites.extend([
            graph::Site {
                name: "s0".into(),
                family: "left".into(),
                alternatives: vec![graph::Alternative {
                    name: "m4".into(),
                    segments: vec![seg("s0.m4", "m4", "v0", "v1", Direction::RIGHT)],
                    ..Default::default()
                }],
                ..Default::default()
            },
            graph::Site {
                name: "s1".into(),
                family: "right".into(),
                alternatives: vec![graph::Alternative {
                    name: "m4".into(),
                    segments: vec![seg("s1.m4", "m4", "v1", "v2", Direction::RIGHT)],
                    ..Default::default()
                }],
                ..Default::default()
            },
        ]);
        let d = oracle("two-sites-3x4-1x1-1x3-bridge/gf180mcuD", &m)
            .expect("two-site 3x4 + 1x1 + 1x3 bridge must draw cleanly without FAULT");
        assert_eq!(
            d.shapes
                .iter()
                .filter(|(o, s)| o == "v0" && s.layer == "via3")
                .count(),
            12
        );
        assert_eq!(
            d.shapes
                .iter()
                .filter(|(o, s)| o == "v1" && s.layer == "via3")
                .count(),
            1
        );
        assert_eq!(
            d.shapes
                .iter()
                .filter(|(o, s)| o == "v2" && s.layer == "via3")
                .count(),
            3
        );
    }

    #[test]
    fn partial_cut_drop_clears_stale_base_pin_window_exclusions_and_bounds() {
        // (a) Two 380 x 10000 nm m3 pins separated by 3000 nm, m3-m5 base vias,
        //     width 2000 on m3/m4, one m4 site, and `two_cuts(v0, along="x")`.
        //     `D_uncond` dropped `Way::X` on `v0` due to `via3`'s m3 pin window,
        //     but the m4 site turns `via3` into a 1x4 natural array leaving only
        //     `via4`, where `Way::X` is legal. Site lowering must match plain
        //     lowering and draw 4 `via3` + 2 X-oriented `via4` cuts on `v0`.
        let mut m380 = gf180_terminal_pins_base(
            &[(0, 0, 380, 10000), (3380, 0, 3760, 10000)],
            "m5",
            2000,
            &["m3", "m4"],
        );
        two_cuts(&mut m380, "v0", CutsAxis::X);
        the_graph(&mut m380).sites.push(graph::Site {
            name: "s".into(),
            family: "m4".into(),
            alternatives: vec![graph::Alternative {
                name: "m4".into(),
                segments: vec![seg("s.m4", "m4", "v0", "v1", Direction::RIGHT)],
                ..Default::default()
            }],
            ..Default::default()
        });
        let d380 = oracle("partial-drop-380-two-cuts-x/gf180mcuD", &m380)
            .expect("380 nm pin partial drop must allow two_cuts(v0, along=x) on via4");
        assert_eq!(
            d380.shapes
                .iter()
                .filter(|(o, s)| o == "v0" && s.layer == "via3")
                .count(),
            4
        );
        assert_eq!(
            d380.shapes
                .iter()
                .filter(|(o, s)| o == "v0" && s.layer == "via4")
                .count(),
            2
        );
        assert_eq!(d380.choices.ways().get("v0"), Some(&results::Way::X));

        // (b) Same setup on 800 x 10000 nm pins: clearing stale `via3` `Way::X`
        //     pin-window bounds lets `v0` slide freely inside its 800 nm pin,
        //     matching plain lowering's exact wire length (3280 nm vs 3540 nm).
        let mut m800 = gf180_terminal_pins_base(
            &[(0, 0, 800, 10000), (3800, 0, 4600, 10000)],
            "m5",
            2000,
            &["m3", "m4"],
        );
        two_cuts(&mut m800, "v0", CutsAxis::X);
        the_graph(&mut m800).sites.push(graph::Site {
            name: "s".into(),
            family: "m4".into(),
            alternatives: vec![graph::Alternative {
                name: "m4".into(),
                segments: vec![seg("s.m4", "m4", "v0", "v1", Direction::RIGHT)],
                ..Default::default()
            }],
            ..Default::default()
        });
        let d800 = oracle("partial-drop-800-two-cuts-x/gf180mcuD", &m800)
            .expect("800 nm pin partial drop must match plain wire length");
        assert_eq!(d800.objective.wire_length, 3280);

        // (c) Conditional 380 nm pin with m4 (drops via3, allows Way::X on via4)
        //     vs m5 (keeps via3, barred by m3 pin window): joint solve must bar
        //     m5 and select m4, matching plain lowering.
        let mut m380_cond = gf180_terminal_pins_base(
            &[(0, 0, 380, 10000), (3380, 0, 3760, 10000)],
            "m5",
            2000,
            &["m3", "m4"],
        );
        two_cuts(&mut m380_cond, "v0", CutsAxis::X);
        the_graph(&mut m380_cond).sites.push(graph::Site {
            name: "s".into(),
            family: "choice".into(),
            alternatives: vec![
                graph::Alternative {
                    name: "m5".into(),
                    preference_tier: 0,
                    segments: vec![seg("s.m5", "m5", "v0", "v1", Direction::RIGHT)],
                    ..Default::default()
                },
                graph::Alternative {
                    name: "m4".into(),
                    preference_tier: 1,
                    segments: vec![seg("s.m4", "m4", "v0", "v1", Direction::RIGHT)],
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
        let d380_cond = oracle("partial-drop-380-cond-two-cuts-x/gf180mcuD", &m380_cond)
            .expect("conditional m4/m5 on 380 nm pin must bar m5 and pick m4");
        assert_eq!(d380_cond.choices.sites, vec![("s".into(), "m4".into())]);
        assert_eq!(d380_cond.choices.ways().get("v0"), Some(&results::Way::X));
    }

    #[test]
    fn conditional_m4_or_m5_alternatives_avoid_false_conflict_on_private_rooms() {
        // Three 800 x 10000 nm m3 pins separated by 3000 nm, m3-m5 base vias,
        // width 2000 on m3/m4, and two sites each offering an m4 segment at
        // tier 0 or an m5 segment at tier 1. Unconditional `edge_bounds` must
        // never be emitted for alternative-only `$room.*.m5.*` variables that
        // are pinned to 0 when inactive, and conditional partial drops on v0..v2
        // must reconcile cleanly across all surviving combinations.
        let build = |s0_m4: bool| {
            let mut m = gf180_terminal_pins_base(
                &[
                    (0, 0, 800, 10000),
                    (3800, 0, 4600, 10000),
                    (7600, 0, 8400, 10000),
                ],
                "m5",
                2000,
                &["m3", "m4"],
            );
            let mut s0_alts = Vec::new();
            if s0_m4 {
                s0_alts.push(graph::Alternative {
                    name: "m4".into(),
                    preference_tier: 0,
                    segments: vec![seg("s0.m4", "m4", "v0", "v1", Direction::RIGHT)],
                    ..Default::default()
                });
            }
            s0_alts.push(graph::Alternative {
                name: "m5".into(),
                preference_tier: 1,
                segments: vec![seg("s0.m5", "m5", "v0", "v1", Direction::RIGHT)],
                ..Default::default()
            });
            the_graph(&mut m).sites.extend([
                graph::Site {
                    name: "s0".into(),
                    family: "seg0".into(),
                    alternatives: s0_alts,
                    ..Default::default()
                },
                graph::Site {
                    name: "s1".into(),
                    family: "seg1".into(),
                    alternatives: vec![
                        graph::Alternative {
                            name: "m4".into(),
                            preference_tier: 0,
                            segments: vec![seg("s1.m4", "m4", "v1", "v2", Direction::RIGHT)],
                            ..Default::default()
                        },
                        graph::Alternative {
                            name: "m5".into(),
                            preference_tier: 1,
                            segments: vec![seg("s1.m5", "m5", "v1", "v2", Direction::RIGHT)],
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
            ]);
            m
        };
        // (a) Both sites offer m4 (tier 0) or m5 (tier 1): joint solve matches
        //     plain M4/M4 with 7080 nm wire length.
        let d_m4 = oracle("cond-m4-m5-prefer-m4/gf180mcuD", &build(true))
            .expect("conditional m4/m5 sites must succeed with M4/M4");
        assert_eq!(
            d_m4.choices.sites,
            vec![("s0".into(), "m4".into()), ("s1".into(), "m4".into())]
        );
        assert_eq!(d_m4.objective.wire_length, 7080);

        // (b) When s0 offers only m5 and s1 offers m4/m5: joint solve selects
        //     M5/M4 (since M5/M5 leaves width unused) and matches plain lowering.
        let d_m5m4 = oracle("cond-m4-m5-only-s0-m5/gf180mcuD", &build(false))
            .expect("conditional m5 + m4/m5 sites must solve cleanly for M5/M4");
        assert_eq!(
            d_m5m4.choices.sites,
            vec![("s0".into(), "m5".into()), ("s1".into(), "m4".into())]
        );
    }

    #[test]
    fn nine_site_m4_or_m5_chain_scales_without_combination_blowup() {
        // Ten 800 x 10000 nm m3 pins separated by 3000 nm, m3-m5 base vias,
        // and nine consecutive sites each offering m4 (tier 0) or m5 (tier 1).
        // Neither Rule A (filtered by 2-edge-connected components on G_comb)
        // nor per-choice Rules B/C/D should transitively merge the chain into
        // 2^9 = 512 combinations.
        let pins: Vec<(i64, i64, i64, i64)> = (0..10)
            .map(|i| (i * 3800, 0, i * 3800 + 800, 10000))
            .collect();
        for width_layers in [vec!["m3", "m4", "m5"], vec!["m3", "m4"]] {
            let mut m = gf180_terminal_pins_base(&pins, "m5", 2000, &width_layers);
            for i in 0..9 {
                the_graph(&mut m).sites.push(graph::Site {
                    name: format!("s{i}"),
                    family: format!("seg{i}"),
                    alternatives: vec![
                        graph::Alternative {
                            name: "m4".into(),
                            preference_tier: 0,
                            segments: vec![seg(
                                &format!("s{i}.m4"),
                                "m4",
                                &format!("v{i}"),
                                &format!("v{}", i + 1),
                                Direction::RIGHT,
                            )],
                            ..Default::default()
                        },
                        graph::Alternative {
                            name: "m5".into(),
                            preference_tier: 1,
                            segments: vec![seg(
                                &format!("s{i}.m5"),
                                "m5",
                                &format!("v{i}"),
                                &format!("v{}", i + 1),
                                Direction::RIGHT,
                            )],
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                });
            }
            let d_sited = lowered(&m).unwrap_or_else(|e| {
                panic!("9-site m4/m5 chain ({width_layers:?}) must not blow up: {e}")
            });
            let all_m4: Vec<(String, String)> =
                (0..9).map(|i| (format!("s{i}"), "m4".into())).collect();
            let d_plain = lowered_plain(&m, &all_m4).expect("all-m4 plain chain must draw");
            assert_eq!(d_sited.choices.sites, all_m4);
            assert_eq!(d_sited.objective.wire_length, d_plain.objective.wire_length);
            for i in 0..10 {
                let v = format!("v{i}");
                let via3_n = d_sited
                    .shapes
                    .iter()
                    .filter(|(o, s)| o == &v && s.layer == "via3")
                    .count();
                let via4_n = d_sited
                    .shapes
                    .iter()
                    .filter(|(o, s)| o == &v && s.layer == "via4")
                    .count();
                assert_eq!(via3_n, 4, "{v} must draw 4 via3 cuts");
                if width_layers.contains(&"m5") {
                    assert_eq!(
                        via4_n, 9,
                        "{v} must draw 9 via4 cuts when m5 is width-sized"
                    );
                } else {
                    assert_eq!(via4_n, 2, "{v} must draw 2 via4 cuts when m5 is unsized");
                }
            }
        }
    }

    #[test]
    fn ten_site_dense_chain_collapses_identical_array_overrides_in_cross_clusters() {
        // Eleven 1420 x 10000 nm m3 pins at 1720 nm pitch, m3-m5 base vias,
        // 900 nm width on m3/m4/m5, and ten consecutive m4/m5 sites. Every
        // alternative forms identical 2x2 via3 and via4 cut arrays, so
        // `cross_clusters` must collapse identical per-orbit base-via cut
        // overrides instead of hitting the 512-state Cartesian limit (2^10).
        let pins: Vec<(i64, i64, i64, i64)> = (0..11)
            .map(|i| (i * 1720, 0, i * 1720 + 1420, 10000))
            .collect();
        let mut m = gf180_terminal_pins_base(&pins, "m5", 900, &["m3", "m4", "m5"]);
        for i in 0..10 {
            the_graph(&mut m).sites.push(graph::Site {
                name: format!("s{i}"),
                family: format!("seg{i}"),
                alternatives: vec![
                    graph::Alternative {
                        name: "m4".into(),
                        preference_tier: 0,
                        segments: vec![seg(
                            &format!("s{i}.m4"),
                            "m4",
                            &format!("v{i}"),
                            &format!("v{}", i + 1),
                            Direction::RIGHT,
                        )],
                        ..Default::default()
                    },
                    graph::Alternative {
                        name: "m5".into(),
                        preference_tier: 1,
                        segments: vec![seg(
                            &format!("s{i}.m5"),
                            "m5",
                            &format!("v{i}"),
                            &format!("v{}", i + 1),
                            Direction::RIGHT,
                        )],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            });
        }
        let d_sited = lowered(&m)
            .unwrap_or_else(|e| panic!("10-site dense m4/m5 chain must draw without blowup: {e}"));
        let all_m4: Vec<(String, String)> =
            (0..10).map(|i| (format!("s{i}"), "m4".into())).collect();
        let d_plain = lowered_plain(&m, &all_m4).expect("all-m4 plain chain must draw");
        assert_eq!(d_sited.choices.sites, all_m4);
        assert_eq!(d_sited.objective.wire_length, d_plain.objective.wire_length);
        assert_eq!(d_sited.objective.wire_length, 16580);
        let via3_total = d_sited
            .shapes
            .iter()
            .filter(|(_, s)| s.layer == "via3")
            .count();
        let via4_total = d_sited
            .shapes
            .iter()
            .filter(|(_, s)| s.layer == "via4")
            .count();
        assert_eq!(via3_total, 44);
        assert_eq!(via4_total, 44);
    }

    #[test]
    fn collapsed_always_site_via_near_unheld_existing_geometry_draws_cleanly() {
        // Round 5 Finding 1: two wide m3 pins (0..2800) and (3100..5900),
        // m3-m5 vias, width 2500 on all three layers, one site offering m4 or
        // m5 rightward segment v0-v1, plus a pre-existing unheld via3 cut on
        // net `obs` at (6600, 1200, 6860, 1460). Both plain alternatives draw;
        // sited lowering must never project an invalid `SpatialOrder` naming
        // `"existing geometry"` nor lose orbit-hull pin-window bounds.
        let pins = [(0, 0, 2800, 4000), (3100, 0, 5900, 4000)];
        let mut m = gf180_terminal_pins_base(&pins, "m5", 2500, &["m3", "m4", "m5"]);
        m.placed.get_or_insert_default().shapes.push(shape(
            "via3",
            "obs",
            (6600, 1200, 6860, 1460),
        ));
        the_graph(&mut m).sites.push(graph::Site {
            name: "s0".into(),
            family: "seg0".into(),
            alternatives: vec![
                graph::Alternative {
                    name: "m4".into(),
                    preference_tier: 0,
                    segments: vec![seg("s0.m4", "m4", "v0", "v1", Direction::RIGHT)],
                    ..Default::default()
                },
                graph::Alternative {
                    name: "m5".into(),
                    preference_tier: 1,
                    segments: vec![seg("s0.m5", "m5", "v0", "v1", Direction::RIGHT)],
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
        let plain_m4 =
            lowered_plain(&m, &[("s0".into(), "m4".into())]).expect("plain m4 must draw");
        let plain_m5 =
            lowered_plain(&m, &[("s0".into(), "m5".into())]).expect("plain m5 must draw");
        assert_eq!(plain_m4.objective.wire_length, 2600);
        assert_eq!(plain_m5.objective.wire_length, 2520);
        let d_sited = lowered(&m)
            .unwrap_or_else(|e| panic!("sited lowering must draw against unheld cut: {e}"));
        assert_eq!(d_sited.choices.sites, vec![("s0".into(), "m5".into())]);
        assert_eq!(
            d_sited.objective.wire_length,
            plain_m5.objective.wire_length
        );
    }

    #[test]
    fn widened_local_order_adding_cut_layers_syncs_base_order_without_conflict() {
        // Round 5 Finding 2: four 900 x 4000 nm m3 pins at x = 0, 1200, 2400,
        // 3600, m3-m5 vias, width 900 on all three layers, one site offering
        // m4 or m5 with rightward segments v0-v1 and v2-v3. Base discovers an
        // open order on [v1, v2] covering [m4, m5], while local widens them
        // into 2x2 arrays forming a 16-cut cluster on [m4, m5, via3, via4].
        // Sited lowering must synchronize the overlapping base order with the
        // widened local order instead of projecting a stale `v1 left of v2`.
        let pins = [
            (0, 0, 900, 4000),
            (1200, 0, 2100, 4000),
            (2400, 0, 3300, 4000),
            (3600, 0, 4500, 4000),
        ];
        let mut m = gf180_terminal_pins_base(&pins, "m5", 900, &["m3", "m4", "m5"]);
        the_graph(&mut m).sites.push(graph::Site {
            name: "s0".into(),
            family: "seg0".into(),
            alternatives: vec![
                graph::Alternative {
                    name: "m4".into(),
                    preference_tier: 0,
                    segments: vec![
                        seg("s0.m4a", "m4", "v0", "v1", Direction::RIGHT),
                        seg("s0.m4b", "m4", "v2", "v3", Direction::RIGHT),
                    ],
                    ..Default::default()
                },
                graph::Alternative {
                    name: "m5".into(),
                    preference_tier: 1,
                    segments: vec![
                        seg("s0.m5a", "m5", "v0", "v1", Direction::RIGHT),
                        seg("s0.m5b", "m5", "v2", "v3", Direction::RIGHT),
                    ],
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
        let plain_m4 =
            lowered_plain(&m, &[("s0".into(), "m4".into())]).expect("plain m4 must draw");
        let plain_m5 =
            lowered_plain(&m, &[("s0".into(), "m5".into())]).expect("plain m5 must draw");
        assert_eq!(plain_m4.objective.wire_length, 2520);
        assert_eq!(plain_m5.objective.wire_length, 2370);
        let d_sited = lowered(&m)
            .unwrap_or_else(|e| panic!("sited m4/m5 must sync base order and draw: {e}"));
        assert_eq!(d_sited.choices.sites, vec![("s0".into(), "m5".into())]);
        assert_eq!(
            d_sited.objective.wire_length,
            plain_m5.objective.wire_length
        );

        // Single m4 alternative must also draw and match plain m4 exactly.
        let mut m_m4 = m.clone();
        the_graph(&mut m_m4).sites[0].alternatives.remove(1);
        let d_m4 = lowered(&m_m4)
            .unwrap_or_else(|e| panic!("single m4 alternative must sync base order and draw: {e}"));
        assert_eq!(d_m4.objective.wire_length, plain_m4.objective.wire_length);

        // Single m5 alternative must also draw and match plain m5 exactly.
        let mut m_m5 = m.clone();
        the_graph(&mut m_m5).sites[0].alternatives.remove(0);
        let d_m5 = lowered(&m_m5)
            .unwrap_or_else(|e| panic!("single m5 alternative must sync base order and draw: {e}"));
        assert_eq!(d_m5.objective.wire_length, plain_m5.objective.wire_length);
    }

    #[test]
    fn collapsed_always_site_preserves_common_local_separation_proofs() {
        // Round 5 Finding 3: four 900 x 4000 nm m3 pins at x = 0, 1180, 2580,
        // 3760 (500 nm middle gap > 400 nm reach), m3-m5 vias, width 900 on
        // all three layers, one site offering m4 or m5 with rightward segments
        // v0-v1 and v2-v3. Both alternatives prove v1 and v2 > 400 nm apart,
        // so collapsing their identical 2x2 array overrides must preserve those
        // common local proofs instead of forming a spurious 16-cut cluster
        // that worsens wire length from 2360 nm to 2370 nm.
        let pins = [
            (0, 0, 900, 4000),
            (1180, 0, 2080, 4000),
            (2580, 0, 3480, 4000),
            (3760, 0, 4660, 4000),
        ];
        let mut m = gf180_terminal_pins_base(&pins, "m5", 900, &["m3", "m4", "m5"]);
        the_graph(&mut m).sites.push(graph::Site {
            name: "s0".into(),
            family: "seg0".into(),
            alternatives: vec![
                graph::Alternative {
                    name: "m5".into(),
                    preference_tier: 0,
                    segments: vec![
                        seg("s0.m5a", "m5", "v0", "v1", Direction::RIGHT),
                        seg("s0.m5b", "m5", "v2", "v3", Direction::RIGHT),
                    ],
                    ..Default::default()
                },
                graph::Alternative {
                    name: "m4".into(),
                    preference_tier: 1,
                    segments: vec![
                        seg("s0.m4a", "m4", "v0", "v1", Direction::RIGHT),
                        seg("s0.m4b", "m4", "v2", "v3", Direction::RIGHT),
                    ],
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
        let plain_m5 =
            lowered_plain(&m, &[("s0".into(), "m5".into())]).expect("plain m5 must draw");
        assert_eq!(plain_m5.objective.wire_length, 2360);
        let d_sited = lowered(&m)
            .unwrap_or_else(|e| panic!("sited lowering must draw without spurious cluster: {e}"));
        assert_eq!(d_sited.choices.sites, vec![("s0".into(), "m5".into())]);
        assert_eq!(
            d_sited.objective.wire_length,
            plain_m5.objective.wire_length
        );
    }

    /// One site's wide m4 widens the pads of the base's vias on two narrow
    /// pins, and another's via stands above and left of the first. Alone with
    /// the narrow pads it stands left of them; with the wide, above alone.
    #[test]
    fn a_via_beside_pads_that_another_site_widens_is_ordered_by_the_wide_pads() {
        let mut m = gf180_terminal_pins_base(
            &[
                (0, 0, 380, 1500),
                (660, 0, 1040, 1500),
                (12000, 0, 13420, 3000),
                (16000, 0, 17420, 3000),
            ],
            "m4",
            1420,
            &["m3", "m4"],
        );
        one_cut(&mut m, "vref", "v0");
        let far = seg("far", "m4", "v2", "v3", Direction::RIGHT);
        the_graph(&mut m).segments.push(far);
        the_graph(&mut m).widths.push(graph::Width {
            name: "of the other net".into(),
            nets: vec!["n2".into()],
            nm: 900,
            layers: vec!["m3".into(), "m4".into()],
            ..Default::default()
        });
        pin(&mut m, "west", "n2", "m4", (-11000, 1665, -8000, 2765));
        pin(&mut m, "above", "n2", "m3", (-1055, 8000, 245, 11000));
        for (site, nodes, segments) in [
            (
                "s1",
                vec![],
                vec![seg("s1.wide", "m4", "v0", "v1", Direction::RIGHT)],
            ),
            (
                "s2",
                vec![request_testing::via("s2.v", "m3", "m4", None, None)],
                vec![
                    seg("s2.in", "m4", "west", "s2.v", Direction::RIGHT),
                    seg("s2.up", "m3", "s2.v", "above", Direction::UP),
                ],
            ),
        ] {
            the_graph(&mut m).sites.push(graph::Site {
                name: site.into(),
                family: "test".into(),
                alternatives: vec![graph::Alternative {
                    name: "only".into(),
                    nodes,
                    segments,
                    ..Default::default()
                }],
                ..Default::default()
            });
        }
        let drawn = lowered(&m).expect("a drawing");
        let chosen = drawn.choices.sites.clone();
        let plain = lowered_plain(&m, &chosen).expect("a plain drawing");
        assert_eq!(key(&drawn, 0), key(&plain, 0));
    }
}

/// A base via whose m3 a site alone wires, on a net that a statement keeps at
/// one cut: the via's pad on m3, which it has alone in the base, is larger than
/// the one that the site leaves it. The site's m3 comes back below it, too near
/// for the larger pad, and stays ordered below it.
#[test]
fn a_wire_below_a_via_whose_pad_a_site_shrinks_stays_ordered_below_it() {
    let mut m = empty("sky130A");
    m.stated.push(Statement {
        kind: Some(StatementKind::SingleCuts(Box::new(
            parameters_rust_proto::ledare::SingleCuts {
                nets: vec!["n1".into()],
                why: Some("the test's".into()),
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    let via =
        |name: &str, below: &str, above: &str| request_testing::via(name, below, above, None, None);
    pin(&mut m, "up", "n1", "m2", (-250, 8000, 250, 11000));
    pin(&mut m, "right", "n1", "m2", (8000, -250, 11000, 250));
    pin(&mut m, "out", "n1", "m3", (8000, -4000, 11000, 0));
    the_graph(&mut m).nodes.push(via("w", "m2", "m3"));
    the_graph(&mut m).segments.extend([
        seg("u", "m2", "w", "up", Direction::UP),
        seg("r", "m2", "w", "right", Direction::RIGHT),
    ]);
    the_graph(&mut m).sites.push(graph::Site {
        name: "s1".into(),
        family: "test".into(),
        alternatives: vec![graph::Alternative {
            name: "only".into(),
            nodes: vec![
                via("s1.a", "m3", "m4"),
                via("s1.b", "m3", "m4"),
                request_testing::junction("s1.k", "m4", false),
            ],
            segments: vec![
                seg("s1.1", "m3", "w", "s1.a", Direction::UP),
                seg("s1.2", "m4", "s1.a", "s1.k", Direction::LEFT),
                seg("s1.3", "m4", "s1.k", "s1.b", Direction::DOWN),
                seg("s1.4", "m3", "s1.b", "out", Direction::RIGHT),
            ],
            ..Default::default()
        }],
        ..Default::default()
    });
    let plain = lowered_plain(&m, &[("s1".into(), "only".into())]).expect("a plain drawing");
    let drawn = lowered(&m).expect("a drawing");
    assert_eq!(key(&drawn, 0), key(&plain, 0));
}

/// A site's wide m4 that ends at a base via, of narrow wires of its own, and
/// another site's via beside it, right of the via's pads and not of the wide
/// wire's end, which it stands below.
#[test]
fn a_via_beside_a_wide_wires_end_at_a_base_via_is_ordered_by_the_end() {
    let mut m = empty("gf180mcuD");
    let via =
        |name: &str, below: &str, above: &str| request_testing::via(name, below, above, None, None);
    the_graph(&mut m).widths.push(graph::Width {
        name: "wide".into(),
        nets: vec!["n1".into()],
        nm: 1420,
        layers: vec!["m4".into()],
        ..Default::default()
    });
    pin(&mut m, "u.up", "n1", "m3", (-3570, 8000, -3190, 11000));
    pin(&mut m, "w.up", "n1", "m3", (-190, 8000, 190, 11000));
    pin(&mut m, "s1.up", "n1", "m3", (-3000, 8000, -2620, 11000));
    pin(&mut m, "right", "n2", "m4", (8000, -190, 11000, 190));
    pin(&mut m, "below", "n2", "m3", (810, -11000, 1190, -8000));
    the_graph(&mut m)
        .nodes
        .extend([via("u", "m2", "m3"), via("w", "m2", "m4")]);
    the_graph(&mut m).segments.extend([
        seg("u.3", "m3", "u.up", "u", Direction::DOWN),
        seg("between", "m2", "u", "w", Direction::RIGHT),
        seg("w.3", "m3", "w.up", "w", Direction::DOWN),
    ]);
    for (site, node, segments) in [
        (
            "s1",
            "s1.v",
            vec![
                seg("s1.wide", "m4", "w", "s1.v", Direction::LEFT),
                seg("s1.3", "m3", "s1.v", "s1.up", Direction::UP),
            ],
        ),
        (
            "s2",
            "s2.v",
            vec![
                seg("s2.4", "m4", "right", "s2.v", Direction::LEFT),
                seg("s2.3", "m3", "s2.v", "below", Direction::DOWN),
            ],
        ),
    ] {
        the_graph(&mut m).sites.push(graph::Site {
            name: site.into(),
            family: "test".into(),
            alternatives: vec![graph::Alternative {
                name: "only".into(),
                nodes: vec![via(node, "m3", "m4")],
                segments,
                ..Default::default()
            }],
            ..Default::default()
        });
    }
    let drawn = lowered(&m).expect("a drawing");
    let chosen = drawn.choices.sites.clone();
    let plain = lowered_plain(&m, &chosen).expect("a plain drawing");
    assert_eq!(key(&drawn, 0), key(&plain, 0));
}

/// A base wire of m2 that one site's alternative takes on to the right, and
/// above the two, past the base wire's end, another site's via. Its pad stands
/// right of the base wire and above it, and of the run that the two wires make
/// only above.
#[test]
fn a_pad_past_a_wires_end_stands_above_the_run_that_a_site_makes_of_it() {
    let mut m = empty("gf180mcuD");
    the_graph(&mut m).widths.push(graph::Width {
        name: "wide".into(),
        nets: vec!["n1".into()],
        nm: 1420,
        layers: vec!["m2".into(), "m3".into()],
        ..Default::default()
    });
    // The base wire ends at x = 0, or up to 100 nm from there, and the
    // site's at 1720; the other's via stands between, at 240, and y = 1150.
    pin(&mut m, "left", "n1", "m2", (-11000, -710, -8000, 710));
    pin(&mut m, "below", "n1", "m3", (1010, -11000, 2430, -8000));
    pin(&mut m, "west", "n2", "m2", (-11000, 960, -8000, 1840));
    pin(&mut m, "above", "n2", "m3", (50, 8000, 530, 11000));
    let via = |name: &str| request_testing::via(name, "m2", "m3", None, None);
    the_graph(&mut m).nodes.push(via("v"));
    let base = seg("base", "m2", "left", "v", Direction::RIGHT);
    the_graph(&mut m).segments.push(base);
    for (site, node, segments) in [
        (
            "s1",
            "s1.v",
            vec![
                seg("s1.on", "m2", "v", "s1.v", Direction::RIGHT),
                seg("s1.down", "m3", "s1.v", "below", Direction::DOWN),
            ],
        ),
        (
            "s2",
            "s2.v",
            vec![
                seg("s2.in", "m2", "west", "s2.v", Direction::RIGHT),
                seg("s2.up", "m3", "s2.v", "above", Direction::UP),
            ],
        ),
    ] {
        the_graph(&mut m).sites.push(graph::Site {
            name: site.into(),
            family: "test".into(),
            alternatives: vec![graph::Alternative {
                name: "only".into(),
                nodes: vec![via(node)],
                segments,
                ..Default::default()
            }],
            ..Default::default()
        });
    }
    let drawn = lowered(&m).expect("a drawing");
    let sides: Vec<statements::Relation> = drawn
        .choices
        .sides
        .iter()
        .filter(|s| s.via == "s2.v" && s.layer == "m2" && s.other == "base")
        .map(|s| s.relation)
        .collect();
    assert_eq!(sides, [statements::Relation::Above]);
}
