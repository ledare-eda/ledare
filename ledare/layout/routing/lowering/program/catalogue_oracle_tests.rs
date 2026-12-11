// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The construction catalogue's joint-enumeration oracle
//! (proposals/lowering_construction_choices.md, §5, layer 2): small
//! requests whose sites the catalogue instantiates (`constructions::site`,
//! `images`, `self_image`), never written by hand, each on both PDKs, each
//! lowered jointly (`passes::first`) and checked against an oracle that
//! materializes every choice of alternatives that the images keep into a
//! plain graph (`sites::materialized`) and lowers it by the plain lowering:
//!
//! - sound: the joint solve's drawing is one of a choice that the oracle
//!   draws, drawn and checked by the draw pass (`Constraints::check`,
//!   `proofs::lacks`, the arrays' rule, keep-off, `drew_checked`, the
//!   realization), naming nothing of an alternative that it didn't choose;
//! - optimal: where any choice draws, the joint solve draws, its objective's
//!   levels and then its tiers at least as good as every choice's;
//! - clean: where none draws, the joint solve fails, with no fault.

use std::collections::BTreeMap;

use buffa::MessageField;
use cell_rust_proto::ledare::{Rect as RectMessage, Shape as ShapeMessage};
use circuit_rust_proto::ledare::{module, port};
use constructions::{Access, Bindings, DIRECT, ON_TRACK};
use failures::{Failure, RefusedKind};
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::correspondence::Transform;
use graph_rust_proto::ledare::routing::segment::Direction;
use lowering_rust_proto::ledare::lowering;
use metric::Limits;
use passes::{Lowered, Stopped, first, release_context};
use placed_rust_proto::ledare::rows as placed;
use results::Drawn;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as StatementKind;
use statements_rust_proto::ledare::two_cuts::Axis as CutsAxis;
use statements_rust_proto::ledare::{Statement, TwoCuts};
use tech::Tech;
use traces::Untraced;

#[path = "../testing/request_testing.rs"]
mod request_testing;

const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// A first request of `pdk` with nothing in it.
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
fn before(m: &mut lowering::Request, layer: &str, of: &str, at: (i64, i64, i64, i64)) {
    net(m, of);
    m.placed
        .get_or_insert_default()
        .shapes
        .push(shape(layer, of, at));
}

/// A column's via `via`, m2 to m3, at an m3 pin of `of` about `(x, y)`.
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

/// The on-track family instantiated as the site `name` of `of`, the pins
/// `upper` and `lower` across the m2 track from `left` to `right`, escapes
/// on m1, every intent allowed.
fn on_track(
    name: &str,
    of: &str,
    upper: &str,
    lower: &str,
    (left, right): (&str, &str),
) -> graph::Site {
    let family = constructions::family(ON_TRACK).expect("the family");
    let b = Bindings::new(
        name,
        of,
        &[
            ("upper_pin", upper),
            ("lower_pin", lower),
            ("track_left", left),
            ("track_right", right),
            ("escape", "m1"),
            ("wire", "m2"),
        ],
    );
    constructions::site(family, &b).expect("a site")
}

/// The direct family instantiated as the site `name` of `of`, the pins
/// `upper` and `lower`, on m1 and bridged on m2.
fn direct(name: &str, of: &str, upper: &str, lower: &str) -> graph::Site {
    let family = constructions::family(DIRECT).expect("the family");
    let b = Bindings::new(
        name,
        of,
        &[
            ("upper_pin", upper),
            ("lower_pin", lower),
            ("escape", "m1"),
            ("wire", "m2"),
        ],
    );
    constructions::site(family, &b).expect("a site")
}

/// `a` and `b` each other's images under `c` by `transform`, as the
/// catalogue maps their family.
fn paired(a: &mut graph::Site, b: &mut graph::Site, c: &str, transform: Transform) {
    let family = constructions::family(&a.family).expect("the family");
    constructions::images(family, transform, c, a, b).expect("images");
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
/// keep.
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

/// The structured outcome of a first request: a drawing, a clean non-stopped
/// constraint conflict, or a plain-branch proof/exclusion rejection. Unexpected
/// failures (`Fault`, `Refused`, `WorkLimit`, `Unanchored`, `BoxDependent`,
/// `Invalid`, or stopped narrowing) panic immediately so malformed fixtures
/// cannot pass as "no choice".
enum Outcome {
    Drawn(Box<Drawn>),
    Conflict(String),
    BranchRejected(String),
}

fn outcome(request: &request::Request) -> Outcome {
    match first(request, Limits::DEFAULT, &mut Untraced) {
        Ok(Lowered::Drawn(drawn)) => Outcome::Drawn(drawn),
        Ok(other) => panic!("a drawing or a failure, not {other:?}"),
        Err(Stopped::Failed(failure)) => match failure.as_ref() {
            Failure::Constraint(cf) => {
                let Some(conflict) = &cf.conflict else {
                    return Outcome::BranchRejected(format!("Held({:?}: {})", cf.held, cf.reason));
                };
                assert!(
                    conflict.stopped.is_empty(),
                    "narrowing stopped at limit: {}",
                    conflict.stopped
                );
                if let Some(sites) = &conflict.sites {
                    for alt in &sites.alternatives {
                        if let Some(inner) = &alt.conflict {
                            assert!(
                                inner.stopped.is_empty(),
                                "alternative {} narrowing stopped: {}",
                                alt.alternative,
                                inner.stopped
                            );
                        }
                    }
                }
                Outcome::Conflict(format!("{cf:?}"))
            }
            Failure::Unproven(unproven) => {
                Outcome::BranchRejected(format!("Unproven({unproven:?})"))
            }
            Failure::Refused {
                kind: RefusedKind::Fault,
                text,
            } => panic!("a fault: {text}"),
            Failure::Refused {
                kind: RefusedKind::Request,
                text,
            } => panic!("malformed request refused: {text}"),
            other => panic!("unexpected lowering failure: {other:?}"),
        },
    }
}

/// `choice` materialized completely into a plain request and lowered by the
/// plain lowering.
fn lowered_plain(m: &lowering::Request, choice: &[(String, String)]) -> Outcome {
    let req = request_testing::request(m);
    let checked = sites::checked(&req.graph).expect("valid sites");
    let tech = Tech::new(req.rules.clone()).expect("valid rules");
    let release = release_context(&tech, &req.pins);
    let (graph, stated) =
        match sites::materialized(&checked, &req.stated, choice, true, Some(&release)) {
            Ok(materialized) => materialized,
            Err(why) => return Outcome::BranchRejected(format!("materialized: {why}")),
        };
    assert!(graph.sites.is_empty());
    outcome(&request::Request {
        graph,
        stated,
        ..req
    })
}

/// The names of every item of the alternatives of `m`'s sites that
/// `choice` doesn't choose.
fn unchosen(m: &lowering::Request, choice: &[(String, String)]) -> Vec<String> {
    let sites = &m.graph.as_option().expect("a graph").sites;
    let mut names = Vec::new();
    for site in sites {
        let chosen = choice
            .iter()
            .find(|(s, _)| *s == site.name)
            .map(|(_, a)| a.as_str());
        for a in &site.alternatives {
            if Some(a.name.as_str()) == chosen {
                continue;
            }
            names.extend(a.nodes.iter().map(|n| sites::node_name(n).to_string()));
            names.extend(a.segments.iter().map(|s| s.name.clone()));
        }
    }
    names
}

/// The joint solve of `m`'s sites checked against the oracle, as the
/// module says. What it drew, if anything.
fn oracle(label: &str, m: &lowering::Request) -> Option<Drawn> {
    let mut best: Option<Key> = None;
    let mut seen: Vec<String> = Vec::new();
    for choice in assignments(m) {
        match lowered_plain(m, &choice) {
            Outcome::Drawn(drawn) => {
                let k = key(&drawn, tiers(m, &choice));
                seen.push(format!("{choice:?} => {k:?}"));
                if best.as_ref().is_none_or(|b| k < *b) {
                    best = Some(k);
                }
            }
            Outcome::Conflict(why) | Outcome::BranchRejected(why) => {
                seen.push(format!("{choice:?} => {why}"));
            }
        }
    }
    let joint = outcome(&request_testing::request(m));
    let Some(best) = best else {
        match joint {
            Outcome::Conflict(_) => {}
            Outcome::Drawn(_) => {
                panic!(
                    "{label}: the joint solve drew what no choice draws:\n{}",
                    seen.join("\n")
                );
            }
            Outcome::BranchRejected(why) => {
                panic!(
                    "{label}: expected a structured conflict when no choice draws, got {why}\n{}",
                    seen.join("\n")
                );
            }
        }
        if std::env::var_os("ORACLE_SEEN").is_some() {
            eprintln!("{label}: no choice draws:\n{}", seen.join("\n"));
        }
        return None;
    };
    let drawn = match joint {
        Outcome::Drawn(drawn) => *drawn,
        Outcome::Conflict(failure) | Outcome::BranchRejected(failure) => {
            panic!(
                "{label}: the joint solve failed where a choice draws: {failure}\n{}",
                seen.join("\n")
            );
        }
    };
    let choice = drawn.choices.sites.clone();
    // Sound: its choice is one that the images keep and the oracle drew,
    // and its drawing names nothing of what it didn't choose.
    assert!(
        assignments(m).contains(&choice),
        "{label}: the joint solve chose {choice:?}, which the images don't keep"
    );
    let plain = match lowered_plain(m, &choice) {
        Outcome::Drawn(plain) => *plain,
        Outcome::Conflict(failure) | Outcome::BranchRejected(failure) => {
            panic!("{label}: the joint solve's choice {choice:?} doesn't draw plainly: {failure}");
        }
    };
    assert!(!plain.shapes.is_empty(), "{label}: no shapes");
    let others = unchosen(m, &choice);
    for (owner, _) in &drawn.shapes {
        assert!(
            !others.contains(owner),
            "{label}: drew {owner}, of an unchosen alternative"
        );
    }
    for (node, _, _) in drawn.points.iter().chain(&drawn.decided_points) {
        assert!(
            !others.contains(node),
            "{label}: placed {node}, of an unchosen alternative"
        );
    }
    // Optimal: at least as good as every choice that draws.
    let k = key(&drawn, tiers(m, &choice));
    assert!(
        k <= best,
        "{label}: the joint solve's {choice:?} at {k:?} is worse than {best:?}:\n{}",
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

/// One on-track site `s` of `g`: `u` above and `l` below the track `t` on
/// m2 from the column `c` at x = -2500 to a junction, the pins' x as given.
fn one_site(pdk: &str, upper: (i64, i64), lower: (i64, i64)) -> lowering::Request {
    let mut m = empty(pdk);
    pin(&mut m, "u", "g", "m1", (upper.0, 2000, upper.1, 2600));
    pin(&mut m, "l", "g", "m1", (lower.0, -2600, lower.1, -2000));
    anchor(&mut m, "c", "g", (-2500, 0));
    junction(&mut m, "t.end", "m2");
    wire(&mut m, "t", "m2", ("c", "t.end"), Direction::RIGHT);
    let site = on_track("s", "g", "u", "l", ("c", "t.end"));
    the_graph(&mut m).sites.push(site);
    m
}

#[test]
fn an_on_track_site_draws_its_best_construction_at_each_offset() {
    for pdk in PDKS {
        for offset in [0, 250, 600, 1200] {
            let m = one_site(pdk, (-150, 150), (offset - 150, offset + 150));
            let drawn = oracle(&format!("on track {offset}/{pdk}"), &m).expect("a drawing");
            if offset == 0 {
                assert_eq!(chose(&drawn, "s"), "aligned", "{pdk}");
            } else {
                assert_ne!(chose(&drawn, "s"), "aligned", "{pdk} at {offset}");
            }
        }
    }
}

/// A direct site `s` of `g`: `u` above and `l` below, their x as given.
fn direct_site(pdk: &str, upper: (i64, i64), lower: (i64, i64)) -> lowering::Request {
    let mut m = empty(pdk);
    pin(&mut m, "u", "g", "m1", (upper.0, 2000, upper.1, 2600));
    pin(&mut m, "l", "g", "m1", (lower.0, -2600, lower.1, -2000));
    let site = direct("s", "g", "u", "l");
    the_graph(&mut m).sites.push(site);
    m
}

/// Another net's m1 wire across the channel at y = 0, from x0 to x1.
fn crossing(m: &mut lowering::Request, (x0, x1): (i64, i64)) {
    pin(m, "w0", "other", "m1", (x0 - 200, -150, x0 + 200, 150));
    pin(m, "w1", "other", "m1", (x1 - 200, -150, x1 + 200, 150));
    wire(m, "w", "m1", ("w0", "w1"), Direction::RIGHT);
}

#[test]
fn a_direct_site_joins_on_metal_1_or_bridges_a_crossing_on_metal_2() {
    for pdk in PDKS {
        let m = direct_site(pdk, (-150, 150), (-150, 150));
        let drawn = oracle(&format!("direct facing/{pdk}"), &m).expect("a drawing");
        assert_eq!(chose(&drawn, "s"), "aligned_m1", "{pdk}");
        assert!(drawn.choices.rooms.is_empty(), "{pdk}: no via drawn");
        let m = direct_site(pdk, (-150, 150), (850, 1150));
        let drawn = oracle(&format!("direct offset/{pdk}"), &m).expect("a drawing");
        assert_eq!(chose(&drawn, "s"), "jog_right", "{pdk}");
        let m = direct_site(pdk, (850, 1150), (-150, 150));
        let drawn = oracle(&format!("direct offset left/{pdk}"), &m).expect("a drawing");
        assert_eq!(chose(&drawn, "s"), "jog_left", "{pdk}");
        // Another net's m1 wire across the channel blocks metal 1 between
        // facing pins: a straight bridge over it on m2.
        let mut m = direct_site(pdk, (-150, 150), (-150, 150));
        crossing(&mut m, (-3000, 4000));
        let straight = oracle(&format!("direct blocked straight/{pdk}"), &m).expect("a drawing");
        assert_eq!(chose(&straight, "s"), "bridged_straight", "{pdk}");
        // Another net's m1 escape up the channel between offset pins blocks
        // a jog's piece: a bridge over it on m2, right or left.
        for (upper, lower, way) in [
            ((-150, 150), (850, 1150), "bridged_right"),
            ((850, 1150), (-150, 150), "bridged_left"),
        ] {
            // Routed, so that the solve keeps the sites' metal off it, as
            // it keeps no metal off a shape drawn before the routing that
            // no object holds, which the proof alone judges.
            let mut m = direct_site(pdk, upper, lower);
            pin(&mut m, "h0", "h", "m1", (350, 2000, 650, 2600));
            pin(&mut m, "h1", "h", "m1", (350, -2600, 650, -2000));
            wire(&mut m, "h", "m1", ("h0", "h1"), Direction::DOWN);
            let bridged = oracle(&format!("direct blocked {way}/{pdk}"), &m).expect("a drawing");
            assert_eq!(chose(&bridged, "s"), way, "{pdk}");
        }
    }
}

/// Two sites, `s1` and `s2`, of `family`, of pins `u<k>` and `l<k>` of
/// `g<k>`, each the other's image under `c` by `transform`; the on-track
/// ones on tracks between the columns `c<k>` and `d<k>`, so that under
/// MIRROR_Y they are the four rows of `mirror_y(columns = {c1: c2, d1:
/// d2})`.
fn mirrored(pdk: &str, family: &str, transform: Transform) -> lowering::Request {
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
    pin(&mut m, "u1", "g1", "m1", window(u1));
    pin(&mut m, "l1", "g1", "m1", window(l1));
    let swaps = constructions::swaps_rows(transform);
    let (u2, l2) = if swaps {
        (image(l1), image(u1))
    } else {
        (image(u1), image(l1))
    };
    pin(&mut m, "u2", "g2", "m1", window(u2));
    pin(&mut m, "l2", "g2", "m1", window(l2));
    let pair = |a: &str, b: &str| graph::Pair {
        first: a.into(),
        second: b.into(),
        ..Default::default()
    };
    let (pu, pl) = if swaps { ("l2", "u2") } else { ("u2", "l2") };
    let mut pairs = vec![pair("u1", pu), pair("l1", pl)];
    let (mut s1, mut s2) = if family == ON_TRACK {
        let (c1, d1) = ((-4000, 3000), (-1000, 3000));
        anchor(&mut m, "c1", "g1", c1);
        anchor(&mut m, "d1", "g1", d1);
        let (c2, d2) = (image(c1), image(d1));
        anchor(&mut m, "c2", "g2", c2);
        anchor(&mut m, "d2", "g2", d2);
        let (left2, right2) = if c2.0 < d2.0 {
            ("c2", "d2")
        } else {
            ("d2", "c2")
        };
        wire(&mut m, "t1", "m2", ("c1", "d1"), Direction::RIGHT);
        wire(&mut m, "t2", "m2", (left2, right2), Direction::RIGHT);
        pairs.extend([pair("c1", "c2"), pair("d1", "d2")]);
        (
            on_track("s1", "g1", "u1", "l1", ("c1", "d1")),
            on_track("s2", "g2", "u2", "l2", (left2, right2)),
        )
    } else {
        (
            direct("s1", "g1", "u1", "l1"),
            direct("s2", "g2", "u2", "l2"),
        )
    };
    the_graph(&mut m)
        .correspondences
        .push(graph::Correspondence {
            name: "c".into(),
            pairs,
            about: MessageField::some(pair("u1", pu)),
            transform: transform.into(),
            ..Default::default()
        });
    paired(&mut s1, &mut s2, "c", transform);
    the_graph(&mut m).sites.extend([s1, s2]);
    m
}

#[test]
fn mirrored_sites_choose_each_others_images_under_every_transform() {
    for pdk in PDKS {
        for family in [ON_TRACK, DIRECT] {
            for transform in constructions::TRANSFORMS {
                let m = mirrored(pdk, family, transform);
                let label = format!("{family} {transform:?}/{pdk}");
                let drawn = oracle(&label, &m).expect("a drawing");
                let (a1, a2) = (chose(&drawn, "s1"), chose(&drawn, "s2"));
                let f = constructions::family(family).expect("the family");
                let image = constructions::mapped(f, transform, a1).expect("a map");
                assert_eq!(image.to, a2, "{label}");
            }
        }
    }
}

#[test]
fn interacting_sites_are_chosen_together() {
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
            let site = on_track(name, "g", u, l, ("c", "d"));
            the_graph(&mut m).sites.push(site);
        }
        oracle(&format!("one track/{pdk}"), &m).expect("a drawing");
        // Two direct sites of two nets side by side, their jogs' pieces in
        // one channel.
        let mut m = empty(pdk);
        pin(&mut m, "u1", "g1", "m1", (-1150, 2000, -850, 2600));
        pin(&mut m, "l1", "g1", "m1", (-500, -2600, -200, -2000));
        pin(&mut m, "u2", "g2", "m1", (200, 2000, 500, 2600));
        pin(&mut m, "l2", "g2", "m1", (850, -2600, 1150, -2000));
        for (name, of, u, l) in [("s1", "g1", "u1", "l1"), ("s2", "g2", "u2", "l2")] {
            let site = direct(name, of, u, l);
            the_graph(&mut m).sites.push(site);
        }
        oracle(&format!("adjacent direct/{pdk}"), &m).expect("a drawing");
    }
}

#[test]
fn a_cramped_neighbour_moves_a_two_x_via_to_the_free_join_in_either_mirror() {
    // PR #320's refused case: two cuts across x at both joins, with native
    // accesses on both joins and another net's routed escape + via beside the
    // lower join (so the wide two_x via is blocked at the lower join's lane
    // and must move to the upper join), checked in both x-mirrors and also
    // with the neighbour beside the upper join (moving the keeper to lower).
    for pdk in PDKS {
        let family = constructions::family(ON_TRACK).expect("the family");
        let half = tech::Tech::new(request_testing::descriptor(pdk))
            .expect("tech")
            .width("m1")
            .expect("m1 width")
            / 2;
        let off = 350_i64;
        // Neighbour x offset from the cramped join's centre: wide enough for
        // the reaching escape (min width) + m1 space, too tight for a two_x
        // m1 pad + m1 space.
        let cramp = if pdk == "gf180mcuD" { 540_i64 } else { 420_i64 };
        for (cramp_lower, expected_base) in [(true, "reach_upper"), (false, "reach_lower")] {
            for mirror in [false, true] {
                let sign = if mirror { -1 } else { 1 };
                let (ux, lx) = if cramp_lower {
                    (0, sign * off)
                } else {
                    (sign * off, 0)
                };
                let mut m = empty(pdk);
                pin(&mut m, "u", "g", "m1", (ux - half, 2000, ux + half, 2600));
                pin(&mut m, "l", "g", "m1", (lx - half, -2600, lx + half, -2000));
                before(&mut m, "m1", "g", (ux - half, 2000, ux + half, 2600));
                before(&mut m, "m1", "g", (lx - half, -2600, lx + half, -2000));
                anchor(&mut m, "tl", "g", (-2000, 0));
                anchor(&mut m, "tr", "g", (2000, 0));
                wire(&mut m, "t", "m2", ("tl", "tr"), Direction::RIGHT);

                // Routed neighbour `h` whose m1 escape crosses the channel
                // right beside the cramped join's x, blocking a wide two_x
                // via there while leaving the narrow reaching escape clear.
                let hx = sign * off + sign * cramp;
                let (hy_pin, hy_via, hd) = if cramp_lower {
                    ((-2600, -2000), 1200, Direction::UP)
                } else {
                    ((2000, 2600), -1200, Direction::DOWN)
                };
                pin(
                    &mut m,
                    "hp",
                    "h",
                    "m1",
                    (hx - half, hy_pin.0, hx + half, hy_pin.1),
                );
                before(
                    &mut m,
                    "m1",
                    "h",
                    (hx - half, hy_pin.0, hx + half, hy_pin.1),
                );
                anchor(&mut m, "htl", "h", (-2000, hy_via));
                anchor(&mut m, "htr", "h", (2000, hy_via));
                wire(&mut m, "ht", "m2", ("htl", "htr"), Direction::RIGHT);
                let mut hv = request_testing::via("hv", "m1", "m2", None, Some(("htl", "htr")));
                if let Some(graph::__buffa::oneof::node::Kind::Via(v)) = &mut hv.kind {
                    v.on.get_or_insert_default().layer = "m2".into();
                }
                the_graph(&mut m).nodes.push(hv);
                wire(&mut m, "he", "m1", ("hp", "hv"), hd);

                let mut b = Bindings::new(
                    "s",
                    "g",
                    &[
                        ("upper_pin", "u"),
                        ("lower_pin", "l"),
                        ("track_left", "tl"),
                        ("track_right", "tr"),
                        ("escape", "m1"),
                        ("wire", "m2"),
                    ],
                );
                b.accesses.insert("upper_pin".into(), Access::default());
                b.accesses.insert("lower_pin".into(), Access::default());
                the_graph(&mut m)
                    .sites
                    .push(constructions::site(family, &b).expect("a site"));
                two_cuts(&mut m, "s.upper_via", CutsAxis::X);
                two_cuts(&mut m, "s.lower_via", CutsAxis::X);

                let expected = if mirror {
                    format!("{expected_base}_right")
                } else {
                    format!("{expected_base}_left")
                };
                let label = format!("cramped lower={cramp_lower} mirror={mirror}/{pdk}");
                let drawn = oracle(&label, &m).expect("a drawing");
                assert_eq!(chose(&drawn, "s"), expected, "{label}");
            }
        }
    }
}

#[test]
fn conflicting_and_one_sided_cuts_bind_the_via_that_serves_the_join() {
    for pdk in PDKS {
        let mut m = one_site(pdk, (-150, 150), (1050, 1350));
        two_cuts(&mut m, "s.upper_via", CutsAxis::X);
        two_cuts(&mut m, "s.lower_via", CutsAxis::Y);
        let drawn = oracle(&format!("conflicting/{pdk}"), &m).expect("a drawing");
        assert_eq!(chose(&drawn, "s"), "two_vias", "{pdk}");
        for offset in [0, 250] {
            let mut m = one_site(pdk, (-150, 150), (offset - 150, offset + 150));
            two_cuts(&mut m, "s.upper_via", CutsAxis::X);
            oracle(&format!("one-sided {offset}/{pdk}"), &m).expect("a drawing");
        }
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
    before(m, "diff", "", at);
    before(m, "poly", g, (x0, y0 - 100, x1, y1 + 100));
    before(m, "diff", s, (x0 - 200, y0, x0, y1));
    before(m, "diff", d, (x1, y0, x1 + 200, y1));
}

#[test]
fn a_reachs_cover_is_kept_off_matched_gates_with_its_group() {
    // Matched gates under `SameMetal::EQUAL`, both crossed identically by the
    // m2 track:
    // 1. Positive control: tight offset (fixed m1-width pins 280 nm apart, so
    //    neither `aligned` nor `two_vias` fits) with `M1` clear of the site
    //    draws a `reach_*` alternative with its `turn`-owned `CopperGroup`
    //    cover while `SameMetal::EQUAL` holds.
    // 2. Negative control: moving `M1` onto that same tight-offset reach's
    //    piece and cover makes the site infeasible (clean conflict matching
    //    plain enumeration), proving `SameMetal::EQUAL` keeps the reach and
    //    its cover off `M1`.
    let build = |pdk: &str, m1_x: (i64, i64)| {
        let half = tech::Tech::new(request_testing::descriptor(pdk))
            .expect("tech")
            .width("m1")
            .expect("m1 width")
            / 2;
        let mut m = empty(pdk);
        pin(&mut m, "u", "g", "m1", (-half, 2000, half, 2600));
        pin(
            &mut m,
            "l",
            "g",
            "m1",
            (280 - half, -2600, 280 + half, -2000),
        );
        anchor(&mut m, "tl", "g", (-3000, 0));
        anchor(&mut m, "tr", "g", (4500, 0));
        wire(&mut m, "t", "m2", ("tl", "tr"), Direction::RIGHT);
        let site = on_track("s", "g", "u", "l", ("tl", "tr"));
        the_graph(&mut m).sites.push(site);
        gate(
            &mut m,
            "M1",
            ("d1", "mg", "sm"),
            (m1_x.0, -300, m1_x.1, 300),
        );
        gate(&mut m, "M2", ("d2", "mg", "sm"), (3000, -300, 3300, 300));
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
            name: "kept".into(),
            members: vec!["M1".into(), "M2".into()],
            coverage: graph::same_metal::Coverage::EQUAL.into(),
            ..Default::default()
        });
        m
    };
    for pdk in PDKS {
        // Positive control: M1 sits clear of the site, so reach draws its cover.
        let clear = build(pdk, (-1800, -1500));
        let drawn = oracle(&format!("keep-off covers clear/{pdk}"), &clear)
            .expect("reach draws with cover under SameMetal::EQUAL");
        let chosen = chose(&drawn, "s");
        assert!(
            chosen.starts_with("reach_"),
            "{pdk}: expected reach, got {chosen}"
        );
        assert!(
            drawn
                .shapes
                .iter()
                .any(|(owner, _)| owner == &format!("s.{chosen}.turn")),
            "{pdk}: expected reach cover owned by turn"
        );

        // Negative control: M1 sits right under the reach and its cover.
        let blocked = build(pdk, (0, 300));
        assert!(
            oracle(&format!("keep-off covers blocked/{pdk}"), &blocked).is_none(),
            "{pdk}: reach and its cover must be kept off M1"
        );
    }
}

#[test]
fn a_site_that_no_choice_draws_fails_cleanly() {
    // The two joins' vias ordered left to right while the upper pin stands
    // far right of the lower one: two vias can't keep the order and a
    // shared via collapses its two slots, so no choice draws.
    for pdk in PDKS {
        let mut m = one_site(pdk, (1050, 1350), (-150, 150));
        the_graph(&mut m).orders.push(graph::SpatialOrder {
            name: "joins".into(),
            direction: graph::spatial_order::Direction::LEFT_TO_RIGHT.into(),
            items: vec!["s.upper_via".into(), "s.lower_via".into()],
            ..Default::default()
        });
        assert!(oracle(&format!("no choice/{pdk}"), &m).is_none(), "{pdk}");
    }
}
