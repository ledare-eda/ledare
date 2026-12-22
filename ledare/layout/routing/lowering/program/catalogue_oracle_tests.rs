// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The construction catalogue's joint-enumeration oracle
//! (proposals/done/lowering_construction_choices.md, §5, layer 2): small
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
use constructions::{
    Access, Bindings, DIRECT, FEET_ON_TRACK, ON_TRACK, RAIL_END, STEPPED_VIA_STACK,
};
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
use statements_rust_proto::ledare::ordered::Relation;
use statements_rust_proto::ledare::two_cuts::Axis as CutsAxis;
use statements_rust_proto::ledare::{Ordered, Statement, TwoCuts};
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
    if std::env::var_os("ORACLE_SEEN").is_some() {
        eprintln!("{label}: the choices:\n{}", seen.join("\n"));
    }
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

/// Of `pdk`, the capacitor units' bottom plates' metal, the metal of the
/// wire above it that takes their feet, and half a foot's window across, a
/// via's pad between the two.
fn plates(pdk: &str) -> (&'static str, &'static str, i64) {
    if pdk == "sky130A" {
        ("m3", "m4", 170)
    } else {
        ("m4", "m5", 200)
    }
}

/// A row's bound, `row.<name>`, a netless object from `y0` to `y1` across
/// the whole request.
fn bound(m: &mut lowering::Request, name: &str, (y0, y1): (i64, i64)) {
    bound_across(m, name, (-9000, 9000), (y0, y1));
}

/// A row's bound, `row.<name>`, a netless object from `x0` to `x1` and from
/// `y0` to `y1`.
fn bound_across(m: &mut lowering::Request, name: &str, (x0, x1): (i64, i64), (y0, y1): (i64, i64)) {
    m.objects
        .get_or_insert_default()
        .objects
        .push(request_testing::object(
            &format!("row.{name}"),
            request_testing::rect(x0, y0, x1, y1),
        ));
}

/// A foot `name` of `of` on `pdk`'s plates' metal at x, its window `y` to
/// `y` + 400 where `up`, the bound's edge, else `y` - 400 to `y`.
fn foot(m: &mut lowering::Request, pdk: &str, name: &str, of: &str, x: i64, y: i64, up: bool) {
    let (plate, _, hw) = plates(pdk);
    let (y0, y1) = if up { (y, y + 400) } else { (y - 400, y) };
    pin(m, name, of, plate, (x - hw, y0, x + hw, y1));
}

/// A column's via `via` of `of`, from `pdk`'s plates' metal up to the
/// wire's, at a pin of the wire's metal about `(x, y)`.
fn feet_anchor(m: &mut lowering::Request, pdk: &str, via: &str, of: &str, (x, y): (i64, i64)) {
    let (plate, wire, _) = plates(pdk);
    let at = format!("{via}.pin");
    pin(m, &at, of, wire, (x - 400, y - 400, x + 400, y + 400));
    the_graph(m)
        .nodes
        .push(request_testing::via(via, plate, wire, Some(&at), None));
}

/// The feet's family instantiated as the site `name` of `of`, the feet
/// `upper` and `lower` across the track from `left` to `right`, on `pdk`'s
/// plates' metal and the wire's, every intent allowed; and the orders that
/// the expansion writes of its slots (stick/expansion/feet.rs): each foot's
/// via beyond its own row's bound, the `upper` row's or the `lower` one's,
/// on every layer, and beyond the other's on the plates' metal.
fn feet_site(
    m: &mut lowering::Request,
    pdk: &str,
    (name, of): (&str, &str),
    (upper, lower): (&str, &str),
    (left, right): (&str, &str),
    (upper_row, lower_row): (&str, &str),
) -> graph::Site {
    let (plate, wire, _) = plates(pdk);
    let family = constructions::family(FEET_ON_TRACK).expect("the family");
    let b = Bindings::new(
        name,
        of,
        &[
            ("upper_pin", upper),
            ("lower_pin", lower),
            ("track_left", left),
            ("track_right", right),
            ("plate", plate),
            ("wire", wire),
        ],
    );
    let (u, l) = (format!("{name}.upper_via"), format!("{name}.lower_via"));
    let (ur, lr) = (format!("row.{upper_row}"), format!("row.{lower_row}"));
    for (k, items, layers) in [
        ("u", [ur.clone(), u.clone()], Vec::new()),
        ("l", [l.clone(), lr.clone()], Vec::new()),
        ("xu", [ur, l], vec![plate.to_string()]),
        ("xl", [u, lr], vec![plate.to_string()]),
    ] {
        the_graph(m).orders.push(graph::SpatialOrder {
            name: format!("{name}.{k}"),
            direction: graph::spatial_order::Direction::TOP_TO_BOTTOM.into(),
            items: items.to_vec(),
            layers,
            ..Default::default()
        });
    }
    constructions::site(family, &b).expect("a site")
}

/// One site of facing feet `s` of `vss`: `u`, the foot of a row above the
/// channel at x = `ux`, and `l`, of a row below it at `lx`, across the track
/// on the wire's metal at y = 0 from a column at x = -5000 to a junction.
fn feet_one(pdk: &str, ux: i64, lx: i64) -> lowering::Request {
    let mut m = empty(pdk);
    let (_, wire, _) = plates(pdk);
    bound(&mut m, "upper", (2000, 8000));
    bound(&mut m, "lower", (-8000, -2000));
    foot(&mut m, pdk, "u", "vss", ux, 2000, true);
    foot(&mut m, pdk, "l", "vss", lx, -2000, false);
    feet_anchor(&mut m, pdk, "c", "vss", (-5000, 0));
    junction(&mut m, "t.end", wire);
    wire_on(&mut m, "t", wire, ("c", "t.end"));
    let site = feet_site(
        &mut m,
        pdk,
        ("s", "vss"),
        ("u", "l"),
        ("c", "t.end"),
        ("upper", "lower"),
    );
    the_graph(&mut m).sites.push(site);
    m
}

/// A track `name` on `layer` from `ends.0` right to `ends.1`.
fn wire_on(m: &mut lowering::Request, name: &str, layer: &str, ends: (&str, &str)) {
    wire(m, name, layer, ends, Direction::RIGHT);
}

#[test]
fn a_feet_site_draws_its_best_construction_at_each_offset() {
    // Aligned feet share one via; feet apart take a via each or reach one,
    // as the objective ranks them; each the oracle's best.
    for pdk in PDKS {
        for (offset, wanted) in [(0, Some("aligned")), (600, None), (1500, None)] {
            let m = feet_one(pdk, offset, 0);
            let label = format!("feet {offset}/{pdk}");
            let drawn = oracle(&label, &m).expect("a drawing");
            match wanted {
                Some(a) => assert_eq!(chose(&drawn, "s"), a, "{label}"),
                None => assert_ne!(chose(&drawn, "s"), "aligned", "{label}"),
            }
        }
    }
}

#[test]
fn two_feet_sites_on_one_track_are_chosen_together() {
    // Two pairs of facing feet along one track, near enough that each
    // pair's stubs and vias stand by the other's.
    for pdk in PDKS {
        let mut m = empty(pdk);
        let (_, wire, _) = plates(pdk);
        bound(&mut m, "upper", (2000, 8000));
        bound(&mut m, "lower", (-8000, -2000));
        foot(&mut m, pdk, "u1", "vss", -1600, 2000, true);
        foot(&mut m, pdk, "l1", "vss", -1000, -2000, false);
        foot(&mut m, pdk, "u2", "vss", 1000, 2000, true);
        foot(&mut m, pdk, "l2", "vss", 1600, -2000, false);
        feet_anchor(&mut m, pdk, "c", "vss", (-5000, 0));
        feet_anchor(&mut m, pdk, "d", "vss", (5000, 0));
        wire_on(&mut m, "t", wire, ("c", "d"));
        for (name, u, l) in [("s1", "u1", "l1"), ("s2", "u2", "l2")] {
            let site = feet_site(
                &mut m,
                pdk,
                (name, "vss"),
                (u, l),
                ("c", "d"),
                ("upper", "lower"),
            );
            the_graph(&mut m).sites.push(site);
        }
        oracle(&format!("two feet sites/{pdk}"), &m).expect("a drawing");
    }
}

/// Two sites of facing feet, `s1` of `vss1` and `s2` of `vss2`, each
/// the other's image under `transform` by the correspondence `c`: `s1`'s
/// upper foot in the row `a` above the channel at y = 3000 and its lower
/// one 600 nm right of it in the row `b` below it, which stands about
/// y = 0, and `s2`'s their images, in a row `c` below the image of the
/// channel where the transform swaps the rows.
fn feet_mirrored(pdk: &str, transform: Transform) -> lowering::Request {
    let mut m = empty(pdk);
    let (_, wire, _) = plates(pdk);
    let image = |(x, y): (i64, i64)| match transform {
        Transform::MIRROR_X => (-x, y),
        Transform::MIRROR_Y => (x, -y),
        _ => (-x, -y),
    };
    bound(&mut m, "a", (5000, 9000));
    bound(&mut m, "b", (-1000, 1000));
    bound(&mut m, "c", (-9000, -5000));
    let swaps = constructions::swaps_rows(transform);
    // Each foot by its point at its bound's edge and whether it leaves up
    // from it (a lower row's), its window beyond.
    let (u1, l1) = ((-2000, 5000), (-1400, 1000));
    foot(&mut m, pdk, "u1", "vss1", u1.0, u1.1, true);
    foot(&mut m, pdk, "l1", "vss1", l1.0, l1.1, false);
    let (u2, l2) = if swaps {
        (image(l1), image(u1))
    } else {
        (image(u1), image(l1))
    };
    foot(&mut m, pdk, "u2", "vss2", u2.0, u2.1, true);
    foot(&mut m, pdk, "l2", "vss2", l2.0, l2.1, false);
    let (c1, d1) = ((-4000, 3000), (-500, 3000));
    feet_anchor(&mut m, pdk, "c1", "vss1", c1);
    feet_anchor(&mut m, pdk, "d1", "vss1", d1);
    let (c2, d2) = (image(c1), image(d1));
    feet_anchor(&mut m, pdk, "c2", "vss2", c2);
    feet_anchor(&mut m, pdk, "d2", "vss2", d2);
    let (left2, right2) = if c2.0 < d2.0 {
        ("c2", "d2")
    } else {
        ("d2", "c2")
    };
    wire_on(&mut m, "t1", wire, ("c1", "d1"));
    wire_on(&mut m, "t2", wire, (left2, right2));
    let pair = |a: &str, b: &str| graph::Pair {
        first: a.into(),
        second: b.into(),
        ..Default::default()
    };
    let (pu, pl) = if swaps { ("l2", "u2") } else { ("u2", "l2") };
    let pairs = vec![
        pair("u1", pu),
        pair("l1", pl),
        pair("c1", "c2"),
        pair("d1", "d2"),
    ];
    let rows2 = if swaps { ("b", "c") } else { ("a", "b") };
    let mut s1 = feet_site(
        &mut m,
        pdk,
        ("s1", "vss1"),
        ("u1", "l1"),
        ("c1", "d1"),
        ("a", "b"),
    );
    let mut s2 = feet_site(
        &mut m,
        pdk,
        ("s2", "vss2"),
        ("u2", "l2"),
        (left2, right2),
        rows2,
    );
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
fn mirrored_feet_sites_choose_each_others_images_under_every_transform() {
    for pdk in PDKS {
        for transform in constructions::TRANSFORMS {
            let m = feet_mirrored(pdk, transform);
            let label = format!("feet {transform:?}/{pdk}");
            let drawn = oracle(&label, &m).expect("a drawing");
            let (a1, a2) = (chose(&drawn, "s1"), chose(&drawn, "s2"));
            let f = constructions::family(FEET_ON_TRACK).expect("the family");
            let image = constructions::mapped(f, transform, a1).expect("a map");
            assert_eq!(image.to, a2, "{label}");
        }
    }
}

#[test]
fn feet_whose_cuts_differ_take_a_via_each_or_fail_cleanly() {
    for pdk in PDKS {
        // 1500 nm apart, two vias fit: the slots' cuts two ways leave a via
        // each, which draws.
        let mut m = feet_one(pdk, 1500, 0);
        two_cuts(&mut m, "s.upper_via", CutsAxis::X);
        two_cuts(&mut m, "s.lower_via", CutsAxis::Y);
        let drawn = oracle(&format!("feet conflicting/{pdk}"), &m).expect("a drawing");
        assert_eq!(chose(&drawn, "s"), "two_vias", "{pdk}");
        // Aligned, no room for two: no choice draws, and the joint solve
        // fails cleanly.
        let mut m = feet_one(pdk, 0, 0);
        two_cuts(&mut m, "s.upper_via", CutsAxis::X);
        two_cuts(&mut m, "s.lower_via", CutsAxis::Y);
        assert!(
            oracle(&format!("feet conflicting aligned/{pdk}"), &m).is_none(),
            "{pdk}"
        );
    }
}

/// The metals of a stepped via stack from `bottom`, two up: its middle one
/// and its top, a track's.
fn stack_layers(bottom: &str) -> (&'static str, &'static str, &'static str) {
    match bottom {
        "m1" => ("m1", "m2", "m3"),
        _ => ("m2", "m3", "m4"),
    }
}

/// A track's end `via` of `of`, from `layer` up one metal to a pin there
/// about `(x, y)`, which holds it.
fn track_end(m: &mut lowering::Request, via: &str, of: &str, layer: &str, (x, y): (i64, i64)) {
    // sky130A's m5 lands a via by a pad 1.6 um across.
    let (above, half) = match layer {
        "m3" => ("m4", 400),
        _ => ("m5", 1000),
    };
    let at = format!("{via}.pin");
    pin(m, &at, of, above, (x - half, y - half, x + half, y + half));
    the_graph(m)
        .nodes
        .push(request_testing::via(via, layer, above, Some(&at), None));
}

/// The stepped via stack instantiated as the site `name` of `of`, its pin
/// `pin` above the track from `left` to `right`, or below it where `below`,
/// from `bottom` two metals up, every intent allowed, the pin given an
/// access where `access`.
fn stack_site(
    name: &str,
    of: &str,
    pin: &str,
    (left, right): (&str, &str),
    bottom: &str,
    below: bool,
    access: bool,
) -> graph::Site {
    let (b, mid, top) = stack_layers(bottom);
    let family = constructions::family(STEPPED_VIA_STACK).expect("the family");
    let mut bindings = Bindings::new(
        name,
        of,
        &[
            ("pin", pin),
            ("track_left", left),
            ("track_right", right),
            ("bottom", b),
            ("mid", mid),
            ("top", top),
        ],
    );
    bindings.pin_below = below;
    if access {
        bindings.accesses.insert(
            "pin".into(),
            Access {
                envelope: vec![left.into()],
                own_vias: true,
            },
        );
    }
    constructions::site(family, &bindings).expect("a site")
}

/// One stepped via stack `s` of `g`: its pin `p` on `bottom`, its window
/// `x0` to `x1` and 2000 to 2600, above a track `t` on the metal two up at
/// y = 0 between the ends `c` and `d` at the x's `ends` (a junction free to
/// stand anywhere where `None`).
fn stack_one(
    pdk: &str,
    bottom: &str,
    (x0, x1): (i64, i64),
    ends: (i64, Option<i64>),
) -> lowering::Request {
    let mut m = empty(pdk);
    let (_, _, top) = stack_layers(bottom);
    pin(&mut m, "p", "g", bottom, (x0, 2000, x1, 2600));
    track_end(&mut m, "c", "g", top, (ends.0, 0));
    match ends.1 {
        Some(x) => track_end(&mut m, "d", "g", top, (x, 0)),
        None => junction(&mut m, "d", top),
    }
    wire(&mut m, "t", top, ("c", "d"), Direction::RIGHT);
    let site = stack_site("s", "g", "p", ("c", "d"), bottom, false, false);
    the_graph(&mut m).sites.push(site);
    m
}

/// Another net's routed wire on `layer` across the channel at y = 1000,
/// from x0 to x1, between the pin and the track.
fn across(m: &mut lowering::Request, layer: &str, (x0, x1): (i64, i64)) {
    pin(m, "w0", "other", layer, (x0 - 200, 850, x0 + 200, 1150));
    pin(m, "w1", "other", layer, (x1 - 200, 850, x1 + 200, 1150));
    wire(m, "w", layer, ("w0", "w1"), Direction::RIGHT);
}

#[test]
fn a_stepped_via_stack_stacks_where_clear_and_steps_where_crowded() {
    for pdk in PDKS {
        for bottom in ["m1", "m2"] {
            let (_, mid, _) = stack_layers(bottom);
            // Clear: whichever the objective ranks first, as the oracle
            // holds. A step may win on the lengths where nothing crowds the
            // stacked via (a step along a track whose end is free shortens
            // the track; the lifted via's two pads on the middle metal may
            // stand within a smaller box than the stacked one's, which holds
            // both cuts' enclosures), so a writer opens a site only where
            // something crowds the stack.
            for end in [None, Some(3000)] {
                let m = stack_one(pdk, bottom, (-150, 150), (-3000, end));
                oracle(&format!("stack clear {end:?} {bottom}/{pdk}"), &m).expect("a drawing");
            }
            // Another net's wire on the bottom metal between the pin and
            // the track: the lower via above it, the step down over it.
            let mut m = stack_one(pdk, bottom, (-150, 150), (-3000, None));
            across(&mut m, bottom, (-2500, 2500));
            let label = format!("stack crossed {bottom}/{pdk}");
            let drawn = oracle(&label, &m).expect("a drawing");
            assert_eq!(chose(&drawn, "s"), "lifted_down", "{label}");
            assert!(
                drawn
                    .shapes
                    .iter()
                    .any(|(owner, shape)| owner == "s.lifted_down.step" && shape.layer == mid),
                "{label}: the step on {mid}"
            );
            // The track's run ends short of the pin, its ends held: both
            // vias on the track, the step along it to the run, left or right.
            for (ends, way) in [
                ((-5500, -1500), "step_left_down"),
                ((1500, 5500), "step_right_down"),
            ] {
                let m = stack_one(pdk, bottom, (-150, 150), (ends.0, Some(ends.1)));
                let label = format!("stack short {way} {bottom}/{pdk}");
                let drawn = oracle(&label, &m).expect("a drawing");
                assert_eq!(chose(&drawn, "s"), way, "{label}");
            }
        }
    }
}

#[test]
fn a_stepped_via_stacks_vias_take_their_own_cuts() {
    for pdk in PDKS {
        // Two cuts along x below and along y above: no one via is both, so
        // two vias, each with its own cuts.
        let mut m = stack_one(pdk, "m1", (-150, 150), (-3000, None));
        two_cuts(&mut m, "s.low_via", CutsAxis::X);
        two_cuts(&mut m, "s.high_via", CutsAxis::Y);
        let label = format!("stack cuts apart/{pdk}");
        let drawn = oracle(&label, &m).expect("a drawing");
        let chosen = chose(&drawn, "s");
        assert_ne!(chosen, "stacked_down", "{label}");
        // Each via's two cuts as its own statement asks, the lower one's
        // side by side along x, the upper one's along y.
        let cuts = |via: &str| -> Vec<(i64, i64)> {
            let owner = format!("s.{chosen}.{via}");
            drawn
                .shapes
                .iter()
                .filter(|(o, shape)| *o == owner && !shape.layer.starts_with('m'))
                .map(|(_, shape)| {
                    let r = &shape.rect;
                    ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2)
                })
                .collect()
        };
        let (low, high) = (cuts("v_low"), cuts("v_high"));
        assert_eq!(low.len(), 2, "{label}: {low:?}");
        assert_eq!(high.len(), 2, "{label}: {high:?}");
        assert!(
            low[0].1 == low[1].1 && low[0].0 != low[1].0,
            "{label}: {low:?}"
        );
        assert!(
            high[0].0 == high[1].0 && high[0].1 != high[1].1,
            "{label}: {high:?}"
        );
        // End pads released at the lower via alone: no one via is both
        // released and not, so two.
        let mut m = stack_one(pdk, "m1", (-150, 150), (-3000, None));
        m.stated.push(Statement {
            kind: Some(StatementKind::NoEndPads(Box::new(
                cell_rust_proto::ledare::RelaxationStatement {
                    at: vec!["s.low_via".into()],
                    why: "the test's".into(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        });
        let label = format!("stack released below/{pdk}");
        let drawn = oracle(&label, &m).expect("a drawing");
        assert_ne!(chose(&drawn, "s"), "stacked_down", "{label}");
        // Alike: the stacked via stays offered, which the objective ranks
        // against the steps (its two cuts along x on the track make a line
        // end more than a step's).
        let mut m = stack_one(pdk, "m1", (-150, 150), (-3000, None));
        two_cuts(&mut m, "s.low_via", CutsAxis::X);
        two_cuts(&mut m, "s.high_via", CutsAxis::X);
        let label = format!("stack cuts alike/{pdk}");
        oracle(&label, &m).expect("a drawing");
    }
}

#[test]
fn a_stepped_via_stack_with_an_access_steps_over_a_crossing() {
    for pdk in PDKS {
        let mut m = empty(pdk);
        pin(&mut m, "p", "g", "m1", (-150, 2000, 150, 2600));
        before(&mut m, "m1", "g", (-150, 2000, 150, 2600));
        track_end(&mut m, "c", "g", "m3", (-3000, 0));
        junction(&mut m, "d", "m3");
        wire(&mut m, "t", "m3", ("c", "d"), Direction::RIGHT);
        across(&mut m, "m1", (-2500, 2500));
        let site = stack_site("s", "g", "p", ("c", "d"), "m1", false, true);
        the_graph(&mut m).sites.push(site);
        let label = format!("stack access crossed/{pdk}");
        let drawn = oracle(&label, &m).expect("a drawing");
        assert_eq!(chose(&drawn, "s"), "lifted_down", "{label}");
    }
}

/// Two stepped via stacks, `s1` of `g1` and `s2` of `g2`, each the other's
/// image under `c` by `transform`, each crossed on m1 by another net's wire
/// between its pin and its track: `s1`'s pin above its track at x = -2000,
/// `s2`'s the image.
fn stacks_mirrored(pdk: &str, transform: Transform) -> lowering::Request {
    let mut m = empty(pdk);
    let image = |(x, y): (i64, i64)| match transform {
        Transform::MIRROR_X => (-x, y),
        Transform::MIRROR_Y => (x, -y),
        _ => (-x, -y),
    };
    let window = |(x, y): (i64, i64), h: i64| (x - 150, y - h, x + 150, y + h);
    let (p1, c1, d1, w0, w1) = (
        (-2000, 4300),
        (-4000, 2000),
        (-500, 2000),
        (-4500, 3000),
        (-200, 3000),
    );
    pin(&mut m, "p1", "g1", "m1", window(p1, 300));
    pin(&mut m, "p2", "g2", "m1", window(image(p1), 300));
    track_end(&mut m, "c1", "g1", "m3", c1);
    track_end(&mut m, "d1", "g1", "m3", d1);
    let (c2, d2) = (image(c1), image(d1));
    track_end(&mut m, "c2", "g2", "m3", c2);
    track_end(&mut m, "d2", "g2", "m3", d2);
    let (left2, right2) = if c2.0 < d2.0 {
        ("c2", "d2")
    } else {
        ("d2", "c2")
    };
    wire(&mut m, "t1", "m3", ("c1", "d1"), Direction::RIGHT);
    wire(&mut m, "t2", "m3", (left2, right2), Direction::RIGHT);
    // The crossings, of one other net, each the other's image.
    pin(&mut m, "x0", "other", "m1", window(w0, 150));
    pin(&mut m, "x1", "other", "m1", window(w1, 150));
    let (v0, v1) = (image(w0), image(w1));
    let (v0, v1) = if v0.0 < v1.0 { (v0, v1) } else { (v1, v0) };
    pin(&mut m, "y0", "other", "m1", window(v0, 150));
    pin(&mut m, "y1", "other", "m1", window(v1, 150));
    wire(&mut m, "x", "m1", ("x0", "x1"), Direction::RIGHT);
    wire(&mut m, "y", "m1", ("y0", "y1"), Direction::RIGHT);
    let pair = |a: &str, b: &str| graph::Pair {
        first: a.into(),
        second: b.into(),
        ..Default::default()
    };
    let below = constructions::swaps_rows(transform);
    let mut s1 = stack_site("s1", "g1", "p1", ("c1", "d1"), "m1", false, false);
    let mut s2 = stack_site("s2", "g2", "p2", (left2, right2), "m1", below, false);
    the_graph(&mut m)
        .correspondences
        .push(graph::Correspondence {
            name: "c".into(),
            pairs: vec![pair("p1", "p2"), pair("c1", "c2"), pair("d1", "d2")],
            about: MessageField::some(pair("p1", "p2")),
            transform: transform.into(),
            ..Default::default()
        });
    paired(&mut s1, &mut s2, "c", transform);
    the_graph(&mut m).sites.extend([s1, s2]);
    m
}

#[test]
fn mirrored_stepped_via_stacks_choose_each_others_images_under_every_transform() {
    for pdk in PDKS {
        for transform in constructions::TRANSFORMS {
            let m = stacks_mirrored(pdk, transform);
            let label = format!("stacks {transform:?}/{pdk}");
            let drawn = oracle(&label, &m).expect("a drawing");
            let (a1, a2) = (chose(&drawn, "s1"), chose(&drawn, "s2"));
            assert_eq!(a1, "lifted_down", "{label}");
            let f = constructions::family(STEPPED_VIA_STACK).expect("the family");
            let image = constructions::mapped(f, transform, a1).expect("a map");
            assert_eq!(image.to, a2, "{label}");
        }
    }
}

#[test]
fn a_stepped_via_stack_that_no_choice_draws_fails_cleanly() {
    // Crossed on m1 between the pin and the track, whose run ends short of
    // the pin: the stacked and the lifted vias can't land, the steps' lower
    // via stands past the crossing.
    for pdk in PDKS {
        let mut m = stack_one(pdk, "m1", (-150, 150), (-3000, Some(-1500)));
        across(&mut m, "m1", (-2500, 2500));
        assert!(oracle(&format!("stack none/{pdk}"), &m).is_none(), "{pdk}");
    }
}

/// A row of `n` pairs of facing feet along one track, each pair's upper
/// foot `offsets[k % offsets.len()]` nm right of its lower one, the pairs
/// 4 um apart, every pair a site of `facing_feet_on_track`; and, where
/// `mirrored`, the pairs left of the axis the images of those right of it
/// under a `mirror_x`, each pair's sites the other's images ([`n`] even).
/// The track runs from a column left of the pairs to one right of them.
fn feet_row(pdk: &str, n: usize, offsets: &[i64], mirrored: bool) -> lowering::Request {
    let mut m = empty(pdk);
    let (_, wire, _) = plates(pdk);
    let pitch = 4000;
    let half = i64::try_from(n).expect("few pairs") * pitch / 2;
    bound_across(&mut m, "upper", (-half - 3000, half + 3000), (2000, 8000));
    bound_across(&mut m, "lower", (-half - 3000, half + 3000), (-8000, -2000));
    // Each pair's middle across, left to right, and its offset.
    let mut places: Vec<(i64, i64)> = (0..n)
        .map(|k| {
            let k64 = i64::try_from(k).expect("few pairs");
            (-half + pitch / 2 + k64 * pitch, offsets[k % offsets.len()])
        })
        .collect();
    if mirrored {
        // The left half's offsets the images of the right half's.
        let right: Vec<(i64, i64)> = places[n / 2..].to_vec();
        for (k, (x, o)) in right.iter().enumerate() {
            places[n / 2 - 1 - k] = (-x, -o);
        }
    }
    feet_anchor(&mut m, pdk, "c", "vss", (-half - 1500, 0));
    feet_anchor(&mut m, pdk, "d", "vss", (half + 1500, 0));
    wire_on(&mut m, "t", wire, ("c", "d"));
    let mut sites = Vec::new();
    for (k, &(x, o)) in places.iter().enumerate() {
        let (u, l) = (format!("u{k}"), format!("l{k}"));
        foot(&mut m, pdk, &u, "vss", x + o / 2, 2000, true);
        foot(&mut m, pdk, &l, "vss", x - o / 2, -2000, false);
        let site = feet_site(
            &mut m,
            pdk,
            (&format!("s{k}"), "vss"),
            (&u, &l),
            ("c", "d"),
            ("upper", "lower"),
        );
        sites.push(site);
    }
    if mirrored {
        let pair = |a: &str, b: &str| graph::Pair {
            first: a.into(),
            second: b.into(),
            ..Default::default()
        };
        let mut pairs = vec![pair("c", "d")];
        for k in 0..n / 2 {
            let j = n - 1 - k;
            pairs.push(pair(&format!("u{k}"), &format!("u{j}")));
            pairs.push(pair(&format!("l{k}"), &format!("l{j}")));
        }
        the_graph(&mut m)
            .correspondences
            .push(graph::Correspondence {
                name: "c".into(),
                pairs,
                about: MessageField::some(pair(&format!("u{}", n / 2 - 1), &format!("u{}", n / 2))),
                transform: Transform::MIRROR_X.into(),
                ..Default::default()
            });
        for k in 0..n / 2 {
            let j = n - 1 - k;
            let (head, tail) = sites.split_at_mut(j);
            paired(&mut head[k], &mut tail[0], "c", Transform::MIRROR_X);
        }
    }
    the_graph(&mut m).sites.extend(sites);
    m
}

/// The branching benchmark of the feet's family (proposals/done/lowering_
/// construction_choices.md, "Step 5, family 3"): rows of 1 to 16 pairs of
/// facing feet on one track, each pair a site, lowered jointly, on both
/// PDKs, printing each one's wall time, its CP-SAT work in all and the most
/// of one native call against the build's 50.0 units a solve, and what it
/// drew. Run under `-c opt` by hand:
/// `bazel run -c opt //ledare/layout/routing/lowering/program:catalogue_oracle_unit_test --
/// --ignored --nocapture feet_branching`.
#[test]
#[ignore = "a benchmark, run by hand under -c opt"]
fn feet_branching_benchmark() {
    use trace_rust_proto::ledare::routing::__buffa::oneof::event::Kind as EventKind;
    println!("| PDK | regime | N | sites | wall ms | CP-SAT units | most of a call | status |");
    println!("| -- | -- | --: | --: | --: | --: | --: | -- |");
    for pdk in PDKS {
        for (regime, offsets, mirrored) in [
            ("all-offset", &[900_i64][..], false),
            ("all-offset mirror_x", &[900][..], true),
            ("mixed", &[600, 2000][..], false),
        ] {
            for n in [1_usize, 2, 4, 8, 12, 16] {
                if mirrored && n % 2 == 1 {
                    continue;
                }
                let m = feet_row(pdk, n, offsets, mirrored);
                let request = request_testing::request(&m);
                let mut events: Vec<trace_rust_proto::ledare::routing::Event> = Vec::new();
                let start = std::time::Instant::now();
                let found = first(&request, Limits::DEFAULT, &mut events);
                let wall = start.elapsed().as_millis();
                let most = events
                    .iter()
                    .filter_map(|e| match &e.kind {
                        Some(EventKind::Native(call)) => Some(f64::from_bits(call.work)),
                        _ => None,
                    })
                    .fold(0.0_f64, f64::max);
                let limited = events.iter().any(|e| {
                    matches!(&e.kind, Some(EventKind::Native(call)) if call.outcome == "WORK_LIMIT")
                });
                let (units, status) = match &found {
                    Ok(Lowered::Drawn(drawn)) => {
                        let mut chosen: BTreeMap<&str, usize> = BTreeMap::new();
                        for (_, a) in &drawn.choices.sites {
                            *chosen.entry(a.as_str()).or_default() += 1;
                        }
                        (drawn.work.units, format!("drawn {chosen:?}"))
                    }
                    Ok(other) => (0.0, format!("{other:?}").chars().take(60).collect()),
                    Err(Stopped::Failed(failure)) => (
                        0.0,
                        format!("failed: {failure:?}").chars().take(80).collect(),
                    ),
                };
                let status = if limited {
                    format!("{status}, a call at its work limit")
                } else {
                    status
                };
                println!(
                    "| {pdk} | {regime} | {n} | {n} | {wall} | {units:.3} | {most:.3} | {status} |"
                );
            }
        }
    }
}

/// A strap on m3 from a column's via `c`, at x = -4000, to its landing `L`
/// on a tap row's rail of vss, from -1000 to 1000 across, and a column `v`
/// on m2 beyond the rail's left end, at -2500, up from its station `v@g` to
/// `vt`, a via up to an m3 pin: the catalogue's rail's end's family
/// instantiated as the site `s`, `v` on the rail's metal taken on from its
/// end's pin `e`, or on the strap by a via up from m2.
fn rail_end_site(pdk: &str) -> lowering::Request {
    rail_end_up_to(pdk, |m| anchor(m, "vt", "vss", (-2500, 3000)))
}

/// [`rail_end_site`], its column `v` up to `vt` as `top` makes it.
fn rail_end_up_to(pdk: &str, top: impl FnOnce(&mut lowering::Request)) -> lowering::Request {
    let mut m = empty(pdk);
    net(&mut m, "vss");
    request_testing::rail_rows(&mut m, -170, 170);
    anchor(&mut m, "c", "vss", (-4000, 0));
    top(&mut m);
    let end = request_testing::pin("e", "tap.rail", graph::pin::NativeArea::OFF);
    let g = the_graph(&mut m);
    g.nodes.extend([
        request_testing::pin("r", "tap.rail", graph::pin::NativeArea::OFF),
        request_testing::via("L", "m1", "m3", Some("r"), None),
        request_testing::junction("v@g", "m2", false),
    ]);
    wire(&mut m, "v", "m2", ("v@g", "vt"), Direction::UP);
    let family = constructions::family(RAIL_END).expect("the family");
    let mut b = Bindings::new(
        "v@g",
        "vss",
        &[
            ("strap_left", "c"),
            ("strap_right", "L"),
            ("rail_end", "e"),
            ("station", "v@g"),
            ("rail", "m1"),
            ("column", "m2"),
            ("strap", "m3"),
        ],
    );
    b.left_out = ["separate_right", "on_strap", "on_strap_from_above"]
        .map(String::from)
        .into();
    b.own_nodes.insert("rail_end".into(), end);
    let site = constructions::chained(family, "s", &[("v".into(), b)]).expect("a site");
    the_graph(&mut m).sites.push(site);
    m
}

#[test]
fn a_rails_end_site_draws_its_column_on_the_rails_metal_or_on_the_strap() {
    for pdk in PDKS {
        // Nothing between: either draws, and the joint solve takes the best.
        let m = rail_end_site(pdk);
        let drawn = oracle(&format!("rail end/{pdk}"), &m).expect("a drawing");
        assert!(
            ["separate_left", "on_strap_from_below"].contains(&chose(&drawn, "s")),
            "{pdk}"
        );
        // Another net's m1 wire up between the rail's end and the column,
        // which the rail's metal taken on would cross: the column on the
        // strap.
        let mut m = rail_end_site(pdk);
        pin(&mut m, "w0", "other", "m1", (-1950, -2400, -1550, -2000));
        pin(&mut m, "w1", "other", "m1", (-1950, 2000, -1550, 2400));
        wire(&mut m, "w", "m1", ("w0", "w1"), Direction::UP);
        let drawn = oracle(&format!("rail end crossed/{pdk}"), &m).expect("a drawing");
        assert_eq!(chose(&drawn, "s"), "on_strap_from_below", "{pdk}");
    }
}

/// [`rail_end_site`], its column `v` up to `vt`, a pin of m2 as wide as the
/// column, and a bound `row.b` from 800 to 2000 high, its right edge at
/// `x`, which the layout states left of `v` on m2: an order of two base
/// items, which `v`'s station's via, of whichever alternative, widens on
/// m2, by the via's pad as it stands at the station.
fn rail_end_bounded(pdk: &str, x: i64) -> lowering::Request {
    let half = if pdk == "sky130A" { 70 } else { 140 };
    let mut m = rail_end_up_to(pdk, |m| {
        pin(
            m,
            "vt",
            "vss",
            "m2",
            (-2500 - half, 2600, -2500 + half, 3000),
        );
    });
    bound_across(&mut m, "b", (-9000, x), (800, 2000));
    m.stated.push(Statement {
        kind: Some(StatementKind::Ordered(Box::new(Ordered {
            first: "row.b".into(),
            second: "v".into(),
            relation: Relation::LEFT_OF.into(),
            layers: vec!["m2".into()],
            ..Default::default()
        }))),
        ..Default::default()
    });
    m
}

#[test]
fn a_stated_order_of_base_items_holds_as_the_alternative_draws_it() {
    // The bound's right edge, and the alternative that the joint solve
    // takes, none where neither draws: as the station's via's pad widens
    // the column toward the bound, the via up to the strap stops holding
    // the order first on sky130A, and the rail's metal taken on first on
    // gf180mcuD, where it also ends a line.
    let cases: [(&str, i64, Option<&str>); 6] = [
        ("sky130A", -2900, Some("on_strap_from_below")),
        ("sky130A", -2810, Some("separate_left")),
        ("sky130A", -2780, None),
        ("gf180mcuD", -3300, Some("separate_left")),
        ("gf180mcuD", -3200, Some("on_strap_from_below")),
        ("gf180mcuD", -3100, None),
    ];
    for (pdk, x, expected) in cases {
        let m = rail_end_bounded(pdk, x);
        let drawn = oracle(&format!("rail end bounded at {x}/{pdk}"), &m);
        assert_eq!(
            drawn.as_ref().map(|d| chose(d, "s")),
            expected,
            "{pdk} at {x}"
        );
    }
}
