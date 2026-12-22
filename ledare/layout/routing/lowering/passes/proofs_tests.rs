// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Graph validation and clearance proofs, including numeric refusals.
//! Physical cases derive native conductor membership, gap coverage, plate
//! enclosure, corner and neck limits, and ordered public lack diagnostics.

use lowering_rust_proto::ledare::lowering;

#[path = "../testing/request_testing.rs"]
pub(super) mod request_testing;

use request_testing::graph::boundary::Side;
use request_testing::graph::pin::NativeArea;
use request_testing::graph::segment::Direction::{DOWN, LEFT, RIGHT, UP};
use request_testing::{
    boundary, first, junction, object, pin, rail_rows, rect, request, segment, via, with_cells,
};

use super::*;
use graph_order::UNHELD;

fn shape_text(s: &Shape) -> String {
    let r = &s.rect;
    format!(
        "{} {} ({}, {}, {}, {})",
        s.layer, s.net, r.x0, r.y0, r.x1, r.y1
    )
}

fn pairs<'a, V: std::fmt::Display + 'a>(items: impl Iterator<Item = (&'a String, V)>) -> String {
    items
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn keys<V>(map: &Ordered<String, V>) -> String {
    map.iter()
        .map(|(k, _)| k.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// What `checked` gives of `m`, as a text that the cases compare: a
/// refusal's words, or what it checked, each mapping in its order.
fn checked_text(m: &lowering::Request) -> String {
    let req = request(m);
    let tech = Tech::new(req.rules.clone()).expect("rules");
    let objects = req.objects.clone().unwrap_or_default();
    let c = match checked(&req, &req.graph, &req.pins, &objects, &tech) {
        Ok(c) => c,
        Err(Error::Layout(text)) => return format!("refused: {text}"),
        Err(Error::Rules(error)) => return format!("rules: {error}"),
    };
    let mut layers: Vec<(&String, &BTreeSet<String>)> = c.layers.iter().collect();
    layers.sort();
    [
        format!("nodes {}", keys(&c.nodes)),
        format!(
            "terminals {}",
            c.terminals
                .iter()
                .map(|(n, t)| format!("{n}={}", shape_text(t)))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        format!(
            "layers {}",
            layers
                .iter()
                .map(|(n, ls)| format!("{n}={}", ls.iter().cloned().collect::<Vec<_>>().join(",")))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        format!("alias {}", pairs(c.alias.iter())),
        format!("landings {}", keys(&c.landings)),
        format!(
            "continued {}",
            pairs(c.continued.iter().map(|(s, v)| (s, v.join(","))))
        ),
        format!("boundaries {}", keys(&c.boundaries)),
        format!("reaching {}", keys(&c.reaching)),
        format!("nets {}", pairs(c.nets.iter())),
        format!(
            "widths {}",
            pairs(c.graph.segments.iter().map(|s| (&s.name, s.width)))
        ),
        format!("names {}", c.names.join(" ")),
    ]
    .join("\n")
}

type Edit = fn(&mut lowering::Request);

fn objects(m: &mut lowering::Request) -> &mut Vec<placed_rust_proto::ledare::rows::Object> {
    &mut m.objects.get_or_insert_default().objects
}

fn graph(m: &mut lowering::Request) -> &mut request_testing::graph::Graph {
    m.graph.get_or_insert_default()
}

fn via_of(m: &mut lowering::Request, i: usize) -> &mut request_testing::graph::Via {
    match &mut graph(m).nodes[i].kind {
        Some(Kind::Via(v)) => v,
        _ => panic!("a via"),
    }
}

fn keep(m: &mut lowering::Request, layer: &str, nm: i64) {
    let mut o = object("keep", rect(0, 0, 10, 10));
    o.spaces.push(placed_rust_proto::ledare::rows::Space {
        layer: layer.into(),
        nm,
        ..Default::default()
    });
    objects(m).push(o);
}

/// A tap row's rail, its pin `r`, a boundary `e` at the cell's right edge,
/// `more` nodes and `segments`.
fn continued(
    m: &mut lowering::Request,
    segments: Vec<request_testing::graph::Segment>,
    more: Vec<request_testing::graph::Node>,
) {
    rail_rows(m, -170, 170);
    let g = graph(m);
    g.nodes.push(pin("r", "tap.rail", NativeArea::OFF));
    g.nodes.push(boundary("e", "m1", Side::RIGHT));
    g.nodes.extend(more);
    g.segments.extend(segments);
}

/// The row of cells (testdata/cells.txtpb) as the native rows, a pin `r`
/// of the pin `source` and a boundary `e` at the cell's `side`, and a
/// segment `c` on m1 from `r` to `e`, `way`, marked to continue a rail.
fn cell_continued(
    m: &mut lowering::Request,
    source: &str,
    side: Side,
    way: request_testing::graph::segment::Direction,
) {
    with_cells(m);
    let g = graph(m);
    g.nodes.push(pin("r", source, NativeArea::OFF));
    g.nodes.push(boundary("e", "m1", side));
    g.segments.push(segment("c", "m1", "r", "e", way, 0, true));
}

/// The row of cells' contact `name` reshaped to `rect`, its metal, region
/// and pins alike.
fn reshaped(m: &mut lowering::Request, name: &str, rect: (i64, i64, i64, i64)) {
    let set = |r: &mut cell_rust_proto::ledare::Rect| {
        (r.x0, r.y0, r.x1, r.y1) = rect;
    };
    let rows = m
        .placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default();
    for c in rows.rows.iter_mut().flat_map(|r| r.contacts.iter_mut()) {
        if c.name == name {
            set(c.shape.get_or_insert_default().rect.get_or_insert_default());
            set(c.region.get_or_insert_default());
        }
    }
    for p in rows.pins.iter_mut().chain(m.pins.iter_mut()) {
        if p.name == name {
            set(p.shape.get_or_insert_default().rect.get_or_insert_default());
        }
    }
}

/// The rail's rows, pin and row stretched from `y0` to `y1`.
fn rail_at(m: &mut lowering::Request, y0: i64, y1: i64) {
    let rows = m
        .placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default();
    let row = &mut rows.rows[0];
    let envelope = row.envelope.get_or_insert_default();
    (envelope.y0, envelope.y1) = (y0.min(envelope.y0), y1.max(envelope.y1));
    let rail = row.rail.get_or_insert_default();
    for r in [
        rail.shape
            .get_or_insert_default()
            .rect
            .get_or_insert_default(),
        rail.region.get_or_insert_default(),
    ] {
        (r.y0, r.y1) = (y0, y1);
    }
    let pin = m.pins.last_mut().expect("the rail's pin");
    let r = pin
        .shape
        .get_or_insert_default()
        .rect
        .get_or_insert_default();
    (r.y0, r.y1) = (y0, y1);
}

/// An export of `net` on `segment`, its whole run.
fn export(net: &str, segment: &str) -> request_testing::graph::Export {
    request_testing::graph::Export {
        net: net.into(),
        segment: segment.into(),
        run: true,
        ..Default::default()
    }
}

/// A column on m2 from the cell's bottom edge, e2, to its top, e1, `t`,
/// which reaches no terminal, and an export of `t` on each of `nets`.
fn exported(m: &mut lowering::Request, nets: &[&str]) {
    let g = graph(m);
    g.nodes.push(boundary("e1", "m2", Side::TOP));
    g.nodes.push(boundary("e2", "m2", Side::BOTTOM));
    g.segments
        .push(segment("t", "m2", "e2", "e1", UP, 0, false));
    g.exports.extend(nets.iter().map(|net| export(net, "t")));
}

fn cases() -> Vec<(&'static str, Edit)> {
    vec![
        ("base", |_| {}),
        ("object off its layers", |m| {
            objects(m)[1].spaces[0].layer = "m2".into()
        }),
        ("object space on no metal", |m| keep(m, "diff", 10)),
        ("object space of 0 on a layer", |m| keep(m, "diff", 0)),
        ("object space of 0 on no layer", |m| keep(m, "nothing", 0)),
        ("object space below 0", |m| objects(m)[1].spaces[0].nm = -1),
        ("object named as a segment", |m| {
            objects(m)[1].name = "w".into()
        }),
        ("object named with a $", |m| {
            objects(m)[1].name = "$R1".into()
        }),
        ("segment named with a $", |m| {
            graph(m).segments[0].name = "$w".into()
        }),
        ("object space and unknown terminal", |m| {
            objects(m)[1].spaces[0].nm = -1;
            if let Some(Kind::Pin(p)) = &mut graph(m).nodes[1].kind {
                p.source = "nope".into();
            }
        }),
        ("unknown terminal", |m| {
            if let Some(Kind::Pin(p)) = &mut graph(m).nodes[1].kind {
                p.source = "nope".into();
            }
        }),
        ("via upside down", |m| {
            let v = via_of(m, 2);
            (v.bottom, v.top) = ("m2".into(), "m1".into());
        }),
        ("via off the metals", |m| {
            via_of(m, 2).bottom = "poly".into()
        }),
        ("via at a via", |m| via_of(m, 2).at = Some("u".into())),
        ("via at nothing", |m| via_of(m, 2).at = Some("w".into())),
        ("landing at a pin", |m| {
            graph(m)
                .nodes
                .push(via("L", "m2", "m3", Some("pa"), Some(("v", "u"))))
        }),
        ("landing on a pin", |m| {
            graph(m)
                .nodes
                .push(via("L", "m2", "m3", None, Some(("v", "pa"))))
        }),
        ("via short of its pin", |m| {
            let v = via_of(m, 2);
            (v.bottom, v.top) = ("m2".into(), "m3".into());
        }),
        ("landing off its track", |m| {
            graph(m)
                .nodes
                .push(via("L", "m3", "m4", None, Some(("v", "u"))))
        }),
        ("junction off the metals", |m| {
            graph(m).nodes.push(junction("j", "poly", false))
        }),
        ("segment under its least width", |m| {
            graph(m).segments[0].width = 100
        }),
        ("segment of no endpoint on its layer", |m| {
            graph(m)
                .segments
                .push(segment("w2", "m3", "v", "u", RIGHT, 0, false))
        }),
        ("boundary against its segment", |m| {
            let g = graph(m);
            g.nodes.push(boundary("e", "m1", Side::RIGHT));
            g.segments
                .push(segment("b1", "m1", "pa", "e", LEFT, 0, false));
        }),
        ("boundary of two segments", |m| {
            let g = graph(m);
            g.nodes.push(boundary("e", "m1", Side::RIGHT));
            g.segments
                .push(segment("b1", "m1", "pa", "e", RIGHT, 0, false));
            g.segments
                .push(segment("b2", "m1", "pb", "e", LEFT, 0, false));
        }),
        ("boundary passes", |m| {
            let g = graph(m);
            g.nodes.push(boundary("e", "m1", Side::LEFT));
            g.segments
                .push(segment("b1", "m1", "pa", "e", LEFT, 0, false));
        }),
        ("boundary at a segment's start", |m| {
            let g = graph(m);
            g.nodes.push(boundary("e", "m1", Side::LEFT));
            g.segments
                .push(segment("b1", "m1", "e", "pa", RIGHT, 0, false));
        }),
        ("boundaries at segments' starts", |m| {
            use request_testing::graph::segment::Direction::DOWN;
            let g = graph(m);
            g.nodes.push(boundary("e1", "m1", Side::RIGHT));
            g.nodes.push(boundary("e2", "m1", Side::TOP));
            g.nodes.push(boundary("e3", "m1", Side::BOTTOM));
            g.segments
                .push(segment("b1", "m1", "e1", "pa", LEFT, 0, false));
            g.segments
                .push(segment("b2", "m1", "e2", "pb", DOWN, 0, false));
            g.segments
                .push(segment("b3", "m1", "e3", "pa", UP, 0, false));
        }),
        ("reaching junction of two segments", |m| {
            let g = graph(m);
            g.nodes.push(junction("j", "m2", true));
            g.segments.push(segment("r1", "m2", "v", "j", UP, 0, false));
            g.segments.push(segment("r2", "m2", "u", "j", UP, 0, false));
        }),
        ("reaching junction alone", |m| {
            let g = graph(m);
            g.nodes.push(junction("j", "m2", true));
            g.segments.push(segment("r1", "m2", "v", "j", UP, 0, false));
        }),
        ("reaching junction held", |m| {
            use request_testing::graph::{Correspondence, Pair, correspondence};
            let g = graph(m);
            g.nodes.push(junction("j", "m2", true));
            g.nodes.push(junction("k", "m2", true));
            g.segments.push(segment("r1", "m2", "v", "j", UP, 0, false));
            g.segments.push(segment("r2", "m2", "u", "k", UP, 0, false));
            let pair = |first: &str, second: &str| Pair {
                first: first.into(),
                second: second.into(),
                ..Default::default()
            };
            g.correspondences.push(Correspondence {
                name: "c".into(),
                pairs: vec![pair("j", "k")],
                about: buffa::MessageField::some(pair("pa", "pb")),
                transform: buffa::EnumValue::from(correspondence::Transform::MIRROR_X),
                ..Default::default()
            });
        }),
        ("two nets", |m| {
            m.pins[1].shape.get_or_insert_default().net = "y".into()
        }),
        ("no net", |m| {
            graph(m).nodes.push(junction("j", "m2", false))
        }),
        ("an export's net", |m| exported(m, &["z"])),
        ("exports of two nets", |m| exported(m, &["z", "y"])),
        ("an export of another net on terminals", |m| {
            graph(m).exports.push(export("z", "w"))
        }),
        ("a net of no name", |m| {
            m.pins[0].shape.get_or_insert_default().net = String::new();
            m.pins[1].shape.get_or_insert_default().net = String::new();
        }),
        ("rail continued", |m| {
            continued(
                m,
                vec![segment("c", "m1", "r", "e", RIGHT, 0, true)],
                vec![],
            )
        }),
        ("rail continued on", |m| {
            continued(
                m,
                vec![
                    segment("c1", "m1", "r", "j", RIGHT, 0, true),
                    segment("c2", "m1", "j", "e", RIGHT, 0, true),
                ],
                vec![junction("j", "m1", false)],
            )
        }),
        ("no rail continued", |m| {
            continued(
                m,
                vec![segment("c", "m1", "pa", "e", RIGHT, 0, true)],
                vec![],
            )
        }),
        ("rail continued across", |m| {
            continued(m, vec![segment("c", "m1", "r", "e", UP, 0, true)], vec![])
        }),
        ("rail continued on another layer", |m| {
            continued(
                m,
                vec![segment("c", "m2", "r", "e", RIGHT, 0, true)],
                vec![],
            )
        }),
        ("rail continued from no pin", |m| {
            graph(m).segments[0].continues = true
        }),
        ("rail continued back", |m| {
            continued(
                m,
                vec![
                    segment("c1", "m1", "r", "j", RIGHT, 0, true),
                    segment("c2", "m1", "j", "e", LEFT, 0, true),
                ],
                vec![junction("j", "m1", false)],
            )
        }),
        ("rail continued on, on another layer", |m| {
            continued(
                m,
                vec![
                    segment("c1", "m1", "r", "j", RIGHT, 0, true),
                    segment("c2", "m2", "j", "e", RIGHT, 0, true),
                ],
                vec![junction("j", "m1", false)],
            )
        }),
        ("rail continued twice", |m| {
            continued(
                m,
                vec![
                    segment("c1", "m1", "r", "j", RIGHT, 0, true),
                    segment("c3", "m1", "r", "k", RIGHT, 0, true),
                ],
                vec![junction("j", "m1", false), junction("k", "m1", false)],
            )
        }),
        ("rail continued twice from two points", |m| {
            continued(
                m,
                vec![
                    segment("c1", "m1", "r", "j", RIGHT, 0, true),
                    segment("c3", "m1", "r", "k", RIGHT, 0, true),
                    segment("c2", "m1", "j", "e", RIGHT, 0, true),
                    segment("c4", "m1", "j", "n", RIGHT, 0, true),
                ],
                vec![
                    junction("j", "m1", false),
                    junction("k", "m1", false),
                    junction("n", "m1", false),
                ],
            )
        }),
        ("rail continued narrower", |m| {
            continued(
                m,
                vec![segment("c", "m1", "r", "e", RIGHT, 300, true)],
                vec![],
            )
        }),
        ("rail continued as wide", |m| {
            continued(
                m,
                vec![segment("c", "m1", "r", "e", RIGHT, 340, true)],
                vec![],
            )
        }),
        ("rail an odd number of steps tall", |m| {
            continued(
                m,
                vec![segment("c", "m1", "r", "e", RIGHT, 0, true)],
                vec![],
            );
            rail_at(m, -170, 175);
        }),
        ("rail past 64 bits", |m| {
            continued(
                m,
                vec![segment("c", "m1", "r", "e", RIGHT, 0, true)],
                vec![],
            );
            rail_at(m, i64::MIN, i64::MAX - 5);
        }),
        ("rail past 64 bits and narrower", |m| {
            continued(
                m,
                vec![segment("c", "m1", "r", "e", RIGHT, 300, true)],
                vec![],
            );
            rail_at(m, i64::MIN, i64::MAX - 5);
        }),
        ("a cell's rail continued", |m| {
            cell_continued(m, "cells.X1.vss", Side::LEFT, LEFT)
        }),
        ("a cell's rail continued, turned", |m| {
            cell_continued(m, "cells.X2.vss", Side::TOP, UP)
        }),
        ("a cell's rail continued, turned, down", |m| {
            cell_continued(m, "cells.X2.vss", Side::BOTTOM, DOWN)
        }),
        ("a cell's turned rail continued across", |m| {
            cell_continued(m, "cells.X2.vss", Side::RIGHT, RIGHT)
        }),
        ("a cell's rail continued across", |m| {
            cell_continued(m, "cells.X1.vss", Side::TOP, UP)
        }),
        ("a cell's terminal continued", |m| {
            cell_continued(m, "cells.X1.a", Side::LEFT, LEFT)
        }),
        ("a cell's turned rail continued narrower", |m| {
            cell_continued(m, "cells.X2.vss", Side::TOP, UP);
            graph(m).segments.last_mut().expect("c").width = 300;
        }),
        ("a cell's square rail turned, continued up", |m| {
            cell_continued(m, "cells.X2.vss", Side::TOP, UP);
            reshaped(m, "cells.X2.vss", (4660, 0, 5000, 340));
        }),
        ("a cell's tall rail as drawn, continued left", |m| {
            cell_continued(m, "cells.X1.vss", Side::LEFT, LEFT);
            reshaped(m, "cells.X1.vss", (-5000, 0, -4000, 1400));
        }),
        ("a cell's rail too short", |m| {
            cell_continued(m, "cells.X1.vss", Side::LEFT, LEFT);
            reshaped(m, "cells.X1.vss", (-5000, 0, -4900, 340));
        }),
        ("a rail's pin of other metal", |m| {
            cell_continued(m, "cells.X2.vss", Side::TOP, UP);
            for p in &mut m.pins {
                if p.name == "cells.X2.vss" {
                    let shape = p.shape.get_or_insert_default();
                    shape.net = "vdd".into();
                    shape.rect.get_or_insert_default().y1 = 3000;
                }
            }
        }),
    ]
}

/// Graph fields and first refusals, derived case by case below.
// For every successful case below, derive the common fields from
// first("sky130A") in testdata/drawing.txtpb: graph nodes pa,pb,v,u;
// pa/pb copy their source rectangles on m1 (net x), v/u span m1,m2;
// via at pa/pb aliases v=pa,u=pb; pins alias themselves. w joins v,u,
// so all four are one component whose only named net is x. There are
// no landings, continuations, boundaries or reaching junctions until
// that case adds one. Width 0 means unspecified. Names are nodes,
// then segments, then objects row.upper,R1.a, in insertion order;
// layer sets and component names/nets are sorted. Additional endpoints
// inherit their connected terminal's net and self-alias; boundaries
// and reaching junctions appear only in their own ordered mappings.
// Each case below gives the rule deciding its delta or its first
// refusal; these assertions also hold the exact diagnostic wording.
const EXPECTED: &[(&str, &str)] = &[
    // The common graph above; both m1 terminal rectangles are copied verbatim.
    (
        "base",
        "nodes pa pb v u\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200)\nlayers pa=m1; pb=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb\nlandings \ncontinued \nboundaries \nreaching \nnets pa=x pb=x u=x v=x\nwidths w=0\nnames pa pb v u w row.upper R1.a",
    ),
    // R1.a stands for m1 only, so its 230 nm m2 space is invalid.
    (
        "object off its layers",
        "refused: R1.a: a space of its own is on a layer that it stands for, in nonnegative nm (positive only on metals and cuts), not 230 on m2",
    ),
    // keep stands for all layers, but a positive 10 nm space on nonmetal diff is
    // forbidden.
    (
        "object space on no metal",
        "refused: keep: a space of its own is on a layer that it stands for, in nonnegative nm (positive only on metals and cuts), not 10 on diff",
    ),
    // Zero space on diff is allowed; keep only appends to names, adds no endpoint
    // or net.
    (
        "object space of 0 on a layer",
        "nodes pa pb v u\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200)\nlayers pa=m1; pb=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb\nlandings \ncontinued \nboundaries \nreaching \nnets pa=x pb=x u=x v=x\nwidths w=0\nnames pa pb v u w row.upper R1.a keep",
    ),
    // Zero is allowed only on an existing layer: nothing does not exist.
    (
        "object space of 0 on no layer",
        "refused: keep: a space of its own is on a layer that it stands for, in nonnegative nm (positive only on metals and cuts), not 0 on nothing",
    ),
    // A space must be nonnegative: -1 on m1 fails.
    (
        "object space below 0",
        "refused: R1.a: a space of its own is on a layer that it stands for, in nonnegative nm (positive only on metals and cuts), not -1 on m1",
    ),
    // R1.a renamed w duplicates the existing segment name.
    (
        "object named as a segment",
        "refused: graph objects need unique, nonempty names without a $ prefix",
    ),
    // $ is reserved for lowering variables, forbidden on object names.
    (
        "object named with a $",
        "refused: graph objects need unique, nonempty names without a $ prefix",
    ),
    // And on a segment's, which the conversion takes.
    (
        "segment named with a $",
        "refused: graph objects need unique, nonempty names without a $ prefix",
    ),
    // Object validation precedes pins: -1 on R1.a fails before pb source nope is
    // read.
    (
        "object space and unknown terminal",
        "refused: R1.a: a space of its own is on a layer that it stands for, in nonnegative nm (positive only on metals and cuts), not -1 on m1",
    ),
    // pb now sources nope, absent from the supplied pin map.
    ("unknown terminal", "refused: pb: unknown terminal nope"),
    // Metal order m2->m1 is decreasing; a via must increase.
    (
        "via upside down",
        "refused: v: via needs ordered, distinct metal layers",
    ),
    // poly is not a metal endpoint for a via.
    (
        "via off the metals",
        "refused: v: via needs ordered, distinct metal layers",
    ),
    // at=u names a via; at admits only pins or junctions.
    ("via at a via", "refused: v: at must name a pin or junction"),
    // at=w names a segment, not a pin or junction.
    (
        "via at nothing",
        "refused: v: at must name a pin or junction",
    ),
    // A landing cannot also attach by at=pa.
    (
        "landing at a pin",
        "refused: L: a landing stands on a track between two of its vias, at no pin or junction",
    ),
    // A track endpoint pa is a pin; both must be vias.
    (
        "landing on a pin",
        "refused: L: a landing stands on a track between two of its vias, at no pin or junction",
    ),
    // v now starts at m2, so its m2..m3 stack omits pa layer m1.
    (
        "via short of its pin",
        "refused: v: via does not reach the layer of pa",
    ),
    // L needs m3 along its track, but v ends at m2.
    (
        "landing off its track",
        "refused: L: lands on a track of m3, which v doesn't reach",
    ),
    // j is on poly, which is outside routing metals.
    (
        "junction off the metals",
        "refused: j: routing endpoints must be on metal",
    ),
    // w=100 nm < SKY130 m2.min_width=140 (met2.1); divide by 1000 for 0.1 vs 0.14
    // um.
    (
        "segment under its least width",
        "refused: w: 0.1 um wide, under m2's least width, 0.14 um",
    ),
    // w2 asks m3 from v, whose stack stops at m2; a layer change requires a via.
    (
        "segment of no endpoint on its layer",
        "refused: w2: v is not an endpoint on m3; declare a Via for a layer change",
    ),
    // e is RIGHT but pa->e is LEFT; direction must point outward at e.
    (
        "boundary against its segment",
        "refused: e: a boundary ends one segment, which runs right to it, at the cell's right edge",
    ),
    // e has degree two, whereas a boundary ends exactly one segment.
    (
        "boundary of two segments",
        "refused: e: a boundary ends one segment, which runs right to it, at the cell's right edge",
    ),
    // A LEFT boundary ending a LEFT segment passes. Append e, b1; e is on m1, net
    // x.
    (
        "boundary passes",
        "nodes pa pb v u e\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200)\nlayers e=m1; pa=m1; pb=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb e=e\nlandings \ncontinued \nboundaries e\nreaching \nnets e=x pa=x pb=x u=x v=x\nwidths w=0 b1=0\nnames pa pb v u e w b1 row.upper R1.a",
    ),
    // A RIGHT segment starts at LEFT e, so its outward direction at e is LEFT:
    // same successful fields.
    (
        "boundary at a segment's start",
        "nodes pa pb v u e\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200)\nlayers e=m1; pa=m1; pb=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb e=e\nlandings \ncontinued \nboundaries e\nreaching \nnets e=x pa=x pb=x u=x v=x\nwidths w=0 b1=0\nnames pa pb v u e w b1 row.upper R1.a",
    ),
    // LEFT from RIGHT e1, DOWN from TOP e2, UP from BOTTOM e3 all point outward at
    // their start; append e1,e2,e3 and b1,b2,b3 in that order.
    (
        "boundaries at segments' starts",
        "nodes pa pb v u e1 e2 e3\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200)\nlayers e1=m1; e2=m1; e3=m1; pa=m1; pb=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb e1=e1 e2=e2 e3=e3\nlandings \ncontinued \nboundaries e1 e2 e3\nreaching \nnets e1=x e2=x e3=x pa=x pb=x u=x v=x\nwidths w=0 b1=0 b2=0 b3=0\nnames pa pb v u e1 e2 e3 w b1 b2 b3 row.upper R1.a",
    ),
    // j has degree two, forbidden for a reaching endpoint.
    (
        "reaching junction of two segments",
        "refused: j: a reaching junction ends one segment",
    ),
    // j has degree one but no correspondence to hold its free end.
    (
        "reaching junction alone",
        "refused: j: a reaching junction needs a counterpart in a correspondence, which holds it",
    ),
    // j,k each end one m2 run, joined to v/u, and are paired by mirror_x about
    // pa,pb; both inherit net x and appear in reaching, in node order.
    (
        "reaching junction held",
        "nodes pa pb v u j k\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200)\nlayers j=m2; k=m2; pa=m1; pb=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb j=j k=k\nlandings \ncontinued \nboundaries \nreaching j k\nnets j=x k=x pa=x pb=x u=x v=x\nwidths w=0 r1=0 r2=0\nnames pa pb v u j k w r1 r2 row.upper R1.a",
    ),
    // The w component contains pa net x and pb net y, so its named net set is
    // {x,y}, not a singleton.
    (
        "two nets",
        "refused: ['pa', 'pb', 'u', 'v']: graph component needs terminals on exactly one named net, or none and exports on one, got ['x', 'y']",
    ),
    // Isolated j has no terminal, hence the empty net set, and is refused.
    (
        "no net",
        "refused: ['j']: graph component needs terminals on exactly one named net, or none and exports on one, got []",
    ),
    // e1 and e2 reach no terminal; t's export names their net, z, as a
    // column's that a cell passes through from edge to edge, its pin. The
    // component sorts first.
    (
        "an export's net",
        "nodes pa pb v u e1 e2\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200)\nlayers e1=m2; e2=m2; pa=m1; pb=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb e1=e1 e2=e2\nlandings \ncontinued \nboundaries e1 e2\nreaching \nnets e1=z e2=z pa=x pb=x u=x v=x\nwidths w=0 t=0\nnames pa pb v u e1 e2 w t row.upper R1.a",
    ),
    // Two exports of t on z and y: no one net.
    (
        "exports of two nets",
        "refused: ['e1', 'e2']: graph component needs terminals on exactly one named net, or none and exports on one, got ['y', 'z']",
    ),
    // The terminals' net, x, is the component's; the export's z is the
    // exports' check's to refuse (`realization::check_exports`).
    (
        "an export of another net on terminals",
        "nodes pa pb v u\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200)\nlayers pa=m1; pb=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb\nlandings \ncontinued \nboundaries \nreaching \nnets pa=x pb=x u=x v=x\nwidths w=0\nnames pa pb v u w row.upper R1.a",
    ),
    // Both terminals now have empty names: singleton {empty string} is still no
    // named net.
    (
        "a net of no name",
        "refused: ['pa', 'pb', 'u', 'v']: graph component needs terminals on exactly one named net, or none and exports on one, got ['']",
    ),
    // r copies tap.rail [-1000,1000] x [-170,170], net vss. c continues that rail
    // to e; width=170-(-170)=340. New component e,r sorts before pa,pb,u,v.
    (
        "rail continued",
        "nodes pa pb v u r e\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200); r=m1 vss (-1000, -170, 1000, 170)\nlayers e=m1; pa=m1; pb=m1; r=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb r=r e=e\nlandings \ncontinued c=tap.rail\nboundaries e\nreaching \nnets e=vss r=vss pa=x pb=x u=x v=x\nwidths w=0 c=340\nnames pa pb v u r e w c row.upper R1.a",
    ),
    // c1 r->j and c2 j->e continue the same rail, so both widths=340; append
    // j,c1,c2; e,j,r share vss.
    (
        "rail continued on",
        "nodes pa pb v u r e j\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200); r=m1 vss (-1000, -170, 1000, 170)\nlayers e=m1; j=m1; pa=m1; pb=m1; r=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb r=r e=e j=j\nlandings \ncontinued c1=tap.rail c2=tap.rail\nboundaries e\nreaching \nnets e=vss j=vss r=vss pa=x pb=x u=x v=x\nwidths w=0 c1=340 c2=340\nnames pa pb v u r e j w c1 c2 row.upper R1.a",
    ),
    // pa is not a native tap rail, so c cannot continue it.
    (
        "no rail continued",
        "refused: c: continues pa, which is no rail, a tap row's or a cell's pin that spans the cell: only a rail is continued, on to the cell's edge",
    ),
    // UP is across the horizontal tap rail; only LEFT/RIGHT continue it.
    (
        "rail continued across",
        "refused: c: continues tap.rail up, across it: a rail is continued along it, left or right",
    ),
    // tap.rail is m1, while c asks m2.
    (
        "rail continued on another layer",
        "refused: c: continues tap.rail, a rail on m1, on m2: a rail is continued on its own layer",
    ),
    // w begins at v, a via, and has no preceding continued segment to supply a
    // rail.
    (
        "rail continued from no pin",
        "refused: w: continues a rail, but its start, v, is no terminal's pin, nor the end of a segment that continues one",
    ),
    // c1 goes RIGHT and c2 reverses LEFT: continuation must keep its direction.
    (
        "rail continued back",
        "refused: c2: continues tap.rail left, from the end of a segment that continues it right: a rail is continued along it, one way",
    ),
    // c2 switches to m2 after c1 continued an m1 rail.
    (
        "rail continued on, on another layer",
        "refused: c2: continues tap.rail, a rail on m1, on m2: a rail is continued on its own layer",
    ),
    // Both c1 and c3 leave r with continues; continuation has at most one
    // successor.
    (
        "rail continued twice",
        "refused: r: starts two segments that continue a rail; a rail is continued one way from each point",
    ),
    // j also has c2 and c4 leaving it. The sorted offending name j precedes r;
    // reporting the first insertion r would differ.
    (
        "rail continued twice from two points",
        "refused: j: starts two segments that continue a rail; a rail is continued one way from each point",
    ),
    // c=300 < rail height 340, so refuse 0.3 vs 0.34 um.
    (
        "rail continued narrower",
        "refused: c: continues tap.rail, which is 0.34 um across it, but is 0.3 um wide",
    ),
    // c=340 exactly equals the rail height, so copy the same successful
    // continuation as width 0.
    (
        "rail continued as wide",
        "nodes pa pb v u r e\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200); r=m1 vss (-1000, -170, 1000, 170)\nlayers e=m1; pa=m1; pb=m1; r=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb r=r e=e\nlandings \ncontinued c=tap.rail\nboundaries e\nreaching \nnets e=vss r=vss pa=x pb=x u=x v=x\nwidths w=0 c=340\nnames pa pb v u r e w c row.upper R1.a",
    ),
    // Height=175-(-170)=345=69*5, odd: centred edges cannot both lie on grid.
    (
        "rail an odd number of steps tall",
        "refused: c: continues tap.rail, which is 0.345 um across it, an odd number of grid steps, which a wire centred on its points can't be",
    ),
    // Height=(2^63-6)-(-2^63)=2^64-6=18446744073709551610 nm; /1000 rounded to six
    // significant digits is 1.84467e16 um; it exceeds i64 width.
    (
        "rail past 64 bits",
        "refused: c: continues tap.rail, which is 1.84467e+16 um across it, past the 64 bits of a wire's width",
    ),
    // The same height compared to stated 300 nm fails the narrower check before
    // conversion to i64; this pins refusal order.
    (
        "rail past 64 bits and narrower",
        "refused: c: continues tap.rail, which is 1.84467e+16 um across it, but is 0.3 um wide",
    ),
    // r is X1's vss pin, a rail along its cell's bottom, -5000 to -1000
    // across and 0 to 340 up (testdata/cells.txtpb); c continues it left,
    // as wide as it is tall, 340. The row of cells' objects follow the
    // request's own among the names.
    (
        "a cell's rail continued",
        "nodes pa pb v u r e\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200); r=m1 vss (-5000, 0, -1000, 340)\nlayers e=m1; pa=m1; pb=m1; r=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb r=r e=e\nlandings \ncontinued c=cells.X1.vss\nboundaries e\nreaching \nnets e=vss r=vss pa=x pb=x u=x v=x\nwidths w=0 c=340\nnames pa pb v u r e w c row.upper R1.a native.cells.X1.a native.cells.X1.vss native.cells.X2.a native.cells.X2.vss row.cells metal.cells.X1.0 metal.cells.X2.0",
    ),
    // r is X2's vss pin, turned a quarter, upright along its cell's right
    // edge, 4660 to 5000 across and 0 to 4000 up; c continues it up, as
    // wide as it is wide, 340, not as its height, 4000.
    (
        "a cell's rail continued, turned",
        "nodes pa pb v u r e\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200); r=m1 vss (4660, 0, 5000, 4000)\nlayers e=m1; pa=m1; pb=m1; r=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb r=r e=e\nlandings \ncontinued c=cells.X2.vss\nboundaries e\nreaching \nnets e=vss r=vss pa=x pb=x u=x v=x\nwidths w=0 c=340\nnames pa pb v u r e w c row.upper R1.a native.cells.X1.a native.cells.X1.vss native.cells.X2.a native.cells.X2.vss row.cells metal.cells.X1.0 metal.cells.X2.0",
    ),
    // The same, down to the cell's bottom edge.
    (
        "a cell's rail continued, turned, down",
        "nodes pa pb v u r e\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200); r=m1 vss (4660, 0, 5000, 4000)\nlayers e=m1; pa=m1; pb=m1; r=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb r=r e=e\nlandings \ncontinued c=cells.X2.vss\nboundaries e\nreaching \nnets e=vss r=vss pa=x pb=x u=x v=x\nwidths w=0 c=340\nnames pa pb v u r e w c row.upper R1.a native.cells.X1.a native.cells.X1.vss native.cells.X2.a native.cells.X2.vss row.cells metal.cells.X1.0 metal.cells.X2.0",
    ),
    // RIGHT is across X2's upright rail; only UP/DOWN continue it.
    (
        "a cell's turned rail continued across",
        "refused: c: continues cells.X2.vss right, across it: a rail is continued along it, up or down",
    ),
    // UP is across X1's rail, which lies across.
    (
        "a cell's rail continued across",
        "refused: c: continues cells.X1.vss up, across it: a rail is continued along it, left or right",
    ),
    // X1's a pin is a terminal, no rail.
    (
        "a cell's terminal continued",
        "refused: c: continues cells.X1.a, which is no rail, a tap row's or a cell's pin that spans the cell: only a rail is continued, on to the cell's edge",
    ),
    // c=300 < X2's rail's width, 340.
    (
        "a cell's turned rail continued narrower",
        "refused: c: continues cells.X2.vss, which is 0.34 um across it, but is 0.3 um wide",
    ), // X2's rail pin square, 340 nm each way, but turned a quarter, as its contact says
    // (`upright`), so continued up, not refused as lying across.
    (
        "a cell's square rail turned, continued up",
        "nodes pa pb v u r e\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200); r=m1 vss (4660, 0, 5000, 340)\nlayers e=m1; pa=m1; pb=m1; r=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb r=r e=e\nlandings \ncontinued c=cells.X2.vss\nboundaries e\nreaching \nnets e=vss r=vss pa=x pb=x u=x v=x\nwidths w=0 c=340\nnames pa pb v u r e w c row.upper R1.a native.cells.X1.a native.cells.X1.vss native.cells.X2.a native.cells.X2.vss row.cells metal.cells.X1.0 metal.cells.X2.0",
    ),
    // X1's rail pin 1000 nm long and 1400 across, as drawn, which its
    // contact says lies across: continued left, 1400 wide.
    (
        "a cell's tall rail as drawn, continued left",
        "nodes pa pb v u r e\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200); r=m1 vss (-5000, 0, -4000, 1400)\nlayers e=m1; pa=m1; pb=m1; r=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb r=r e=e\nlandings \ncontinued c=cells.X1.vss\nboundaries e\nreaching \nnets e=vss r=vss pa=x pb=x u=x v=x\nwidths w=0 c=1400\nnames pa pb v u r e w c row.upper R1.a native.cells.X1.a native.cells.X1.vss native.cells.X2.a native.cells.X2.vss row.cells metal.cells.X1.0 metal.cells.X2.0",
    ),
    // X1's rail pin 100 nm long, under half its 340 across.
    (
        "a cell's rail too short",
        "refused: c: continues cells.X1.vss, which is 0.1 um long, under half as far as it is across, 0.34 um: a wire as wide would start past its other end",
    ),
    // X2's vss pin as the request gives it, of vdd and 3000 tall, isn't the
    // rail's metal: refused before anything reads it as the rail.
    (
        "a rail's pin of other metal",
        "refused: r: a pin of cells.X2.vss, a rail of vss on m1 at (4.66, 0)-(5, 4) um, but its pin is of vdd on m1 at (4.66, 0)-(5, 3) um: a rail's pin is the rail's metal",
    ),
];

#[test]
fn the_graph_checks_connectivity_terminals_objects_and_correspondences() {
    let cases = cases();
    assert_eq!(cases.len(), EXPECTED.len());
    for ((name, edit), (expected_name, expected)) in cases.into_iter().zip(EXPECTED) {
        assert_eq!(name, *expected_name);
        let mut m = first("sky130A");
        edit(&mut m);
        assert_eq!(checked_text(&m), *expected, "{name}");
    }
}

#[test]
fn lengths_past_64_bits_format_as_um_with_six_significant_digits() {
    // Convert nm to um, round to six significant decimal digits, and
    // use scientific notation for decimal exponent >=6 or <-4, stripping
    // trailing zeros. None of these is near a decimal halfway point, so
    // the correctly rounded binary64 division cannot change the shown
    // six digits. Each large row below spells out its decimal rounding;
    // retaining six places after the point instead of six significant
    // digits would disagree, as would formatting the nm before dividing.
    for (nm, written) in [
        (0, "0"),
        (1, "0.001"),
        (-1, "-0.001"),
        (140, "0.14"),
        (345, "0.345"),
        // 999999/1000 = 999.999, already six significant digits.
        (999999, "999.999"),
        // 1000000/1000 = 1000; strip insignificant fractional zeros.
        (1000000, "1000"),
        // 123456.789 -> 123457 (seventh digit 7 rounds upward).
        (123456789, "123457"),
        // (2^53+1)/1000 = 9.007199254740993e12 -> 9.00720e12.
        (9007199254740993, "9.0072e+12"),
        // (2^63-1)/1000 = 9.223372036854775807e15 -> 9.22337e15.
        (9223372036854775807, "9.22337e+15"),
        // -2^63/1000 has the same first seven digits, with a minus sign.
        (-9223372036854775808, "-9.22337e+15"),
        // (2^64-6)/1000 = 1.8446744073709551610e16 -> 1.84467e16.
        (18446744073709551610, "1.84467e+16"),
        // Adding 5 nm changes no digit among those first six.
        (18446744073709551615, "1.84467e+16"),
        // Negation preserves magnitude and adds the minus sign.
        (-18446744073709551615, "-1.84467e+16"),
        // (2^100+7)/1000 = 1.267650600228229401496703205383e27 -> 1.26765e27.
        (1267650600228229401496703205383, "1.26765e+27"),
    ] {
        assert_eq!(um(nm), written, "{nm}");
    }
}

// ---------------------------------------------------------------------------
// The proofs of two shapes apart, `proven` and `separated`, each answer
// recorded: by the differences, and by the metric of a solve whose
// reflection the differences can't see through.

/// The cases' relations: b at least 100 past a, a between 0 and 400, and
/// c its mirror image about 500.
fn proof_constraints() -> Constraints<metric::Native> {
    let mut cs = Constraints::new(5, &[], metric::Native);
    cs.add("a", "b", 100, "r", &[], "").expect("added");
    cs.add("$zero", "a", 0, "a above 0", &[], "")
        .expect("added");
    cs.add("a", "$zero", -400, "a below 400", &[], "")
        .expect("added");
    cs.reflected(
        "a",
        "c",
        1000,
        "mirror",
        &["a".to_string(), "c".to_string()],
        &[],
        "",
    )
    .expect("a reflection on the grid");
    cs
}

fn py_bool(b: bool) -> &'static str {
    if b { "True" } else { "False" }
}

#[test]
fn two_points_are_proven_apart_by_the_differences_or_the_metric() {
    let mut cs = proof_constraints();
    let cases = [
        (Expr::new("b", 0), Expr::new("a", 0), 100),
        (Expr::new("b", 0), Expr::new("a", 0), 101),
        (Expr::new("b", 10), Expr::new("a", 5), 95),
        (Expr::new("c", 0), Expr::new("a", 0), 150),
        (Expr::new("c", 0), Expr::new("a", 0), 200),
        (Expr::new("c", 0), Expr::new("a", 0), 201),
        (Expr::new("a", 0), Expr::new("c", 0), -1000),
        (Expr::new("q", 0), Expr::new("a", 0), 0),
    ];
    let answers = |cs: &mut Constraints<metric::Native>,
                   cases: &[(Expr, Expr, i128)],
                   metric: bool| {
        let found: Vec<&str> = cases
            .iter()
            .map(|(low, high, gap)| py_bool(proven(cs, low, high, *gap, metric).expect("a proof")))
            .collect();
        found.join(" ")
    };
    let mut lines = vec![format!("differences {}", answers(&mut cs, &cases, false))];
    cs.solve().expect("a point");
    // The metric holds no variable that no relation names.
    let known = &cases[..cases.len() - 1];
    lines.push(format!("metric {}", answers(&mut cs, known, true)));
    lines.push(format!("no metric {}", answers(&mut cs, known, false)));
    assert_eq!(lines.join("\n"), PROVEN);
}

#[test]
fn a_proof_that_a_minimums_point_refutes_asks_no_solve() {
    // `proof_constraints` with b held 100 past a: c - a = 1000 - 2a and
    // c - b = 900 - 2a, a within 0 and 400, which no path of differences
    // bounds from below.
    let mut cs = proof_constraints();
    cs.add("b", "a", -100, "b at most 100 past a", &[], "")
        .expect("added");
    cs.solve().expect("a point");
    let solves = |cs: &Constraints<metric::Native>| cs.metric.as_ref().expect("a metric").solves;
    let first = solves(&cs);
    // c 200 past a: the metric's least, 200, at a = 400 alone, (a, b, c) =
    // (400, 500, 600), a solve.
    let (a, b, c) = (Expr::new("a", 0), Expr::new("b", 0), Expr::new("c", 0));
    assert!(proven(&mut cs, &c, &a, 200, true).expect("a proof"));
    assert_eq!(solves(&cs), first + 1);
    // c 150 past b: 100 there, so not proven, without a solve.
    assert!(!proven(&mut cs, &c, &b, 150, true).expect("a proof"));
    assert_eq!(solves(&cs), first + 1);
}

#[test]
fn two_footprints_are_separated_on_a_side_that_a_proof_holds() {
    let mut cs = proof_constraints();
    cs.solve().expect("a point");
    let footprint =
        |owner: &str, net: &str, x: (&str, i128, i128), y: (&str, i128, i128)| Footprint {
            owner: owner.into(),
            layer: "m1".into(),
            net: net.into(),
            x0: Expr::new(x.0, x.1),
            y0: Expr::new(y.0, y.1),
            x1: Expr::new(x.0, x.2),
            y1: Expr::new(y.0, y.2),
            joins: BTreeSet::new(),
            of: Vec::new(),
        };
    let fa = footprint("fa", "x", ("a", -10, 10), ("$zero", 0, 100));
    let fc = footprint("fc", "y", ("c", -10, 10), ("$zero", 0, 100));
    let fb = footprint("fb", "y", ("$zero", 0, 50), ("b", -10, 10));
    let (left, right) = (
        geometry::Rect::new(0, 0, 20, 100),
        geometry::Rect::new(600, 0, 620, 100),
    );
    let tiny = geometry::Rect::new(0, 0, 1, 1);
    let cases = [
        (&fa, &fc, 100, None),
        (&fa, &fc, 180, None),
        (&fa, &fc, 181, None),
        (&fc, &fa, 150, None),
        (&fa, &fc, 150, Some((&left, &right))),
        (&fa, &fc, 150, Some((&right, &left))),
        (&fa, &fb, 10, None),
        (&fb, &fa, 30, None),
        (&fa, &fb, 10, Some((&tiny, &tiny))),
    ];
    let lines: Vec<String> = cases
        .iter()
        .map(|&(a, b, space, at)| {
            let found = separated(&mut cs, a, b, space, at).expect("a proof");
            format!(
                "{} {} {space} {}: {}",
                a.owner,
                b.owner,
                py_bool(at.is_some()),
                py_bool(found)
            )
        })
        .collect();
    assert_eq!(lines.join("\n"), SEPARATED);
}

/// What `proven` gives on these cases, recorded: the differences prove
/// what b's 100 past a gives, the metric what c's reflection gives too.
const PROVEN: &str = r#"differences True False True False False False False False
metric True False True True True False True
no metric True False True False False False False"#;

/// What `separated` gives on these cases, recorded.
const SEPARATED: &str = r#"fa fc 100 False: True
fa fc 180 False: True
fa fc 181 False: False
fc fa 150 False: True
fa fc 150 True: True
fa fc 150 True: False
fa fb 10 False: False
fb fa 30 False: False
fa fb 10 True: False"#;

// ---------------------------------------------------------------------------
/// The rules of `pdk`, "sky130A" or "gf180mcuD".
fn tech(pdk: &str) -> Tech {
    Tech::new(request_testing::descriptor(pdk)).expect("the rules")
}

#[test]
fn the_proofs_widths_past_64_bits_are_refused() {
    // Two nets' shapes on m2, the first 2^63 nm high and as wide, or a nm
    // less, and of one conductor: a width past the 64 bits in which the
    // rules take it is refused before they take it.
    let tech = tech("sky130A");
    let coordinates: placing::Coordinates = [("$zero".to_string(), 0)].into();
    let at = |f: &Footprint| f.shape(&coordinates);
    for (size, refused) in [
        (i128::from(i64::MAX), false),
        (i128::from(i64::MAX) + 1, true),
    ] {
        let edge = |v: i128| i64::try_from(v).expect("an edge");
        let corner = edge(i128::from(i64::MIN) + size);
        let big = fixed_box(
            "big",
            "m2",
            "x",
            (i64::MIN, i64::MIN, corner, corner),
            &["j"],
        );
        let x = edge(i128::from(i64::MIN) + size + 100);
        let near = (x, 0, x + 500, 500);
        let said = refused.then(|| {
            format!(
                "the proof of big and small: big's m2 {}: {size} nm wide, past the 64 bits in \
                 which the rules take a width",
                at(&big).expect("a shape").rect
            )
        });
        let refusal = |found: Result<Vec<Lacked>, Failed>| match found {
            Ok(_) => None,
            Err(Failed::Layout(text)) => Some(text),
            Err(error) => panic!("not a refusal: {error:?}"),
        };
        let mut c = Constraints::new(tech.grid(), &[], metric::Native);
        let other = fixed_box("small", "m2", "y", near, &["j"]);
        let found = check_separation(&tech, &mut c, &big, &other, &at, &Separation::default());
        assert_eq!(refusal(found), said, "separation {size}");
        let same = fixed_box("small", "m2", "x", near, &["j"]);
        let both = [big.clone(), same.clone()];
        let metal = Metal::new(&both, &[], &at);
        assert_eq!(
            refusal(unfilled(&tech, &big, &same, &at, &metal)),
            said,
            "unfilled {size}"
        );
    }
}

#[test]
fn an_unfilled_gap_keeps_its_common_extent_past_64_bits() {
    // Two shapes of one conductor on sky130A's m1, 2^62 + 500 nm long
    // either side of the origin and 100 nm apart, along x and along y,
    // whose common extent passes 64 bits: the gap unfilled, its extent
    // over the least width.
    let tech = tech("sky130A");
    let coordinates: placing::Coordinates = [("$zero".to_string(), 0)].into();
    let at = |f: &Footprint| f.shape(&coordinates);
    let h: i64 = (1 << 62) / 5 * 5 + 500;
    for (a, b) in [
        ((0, -h, 140, h), (240, -h, 380, h)),
        ((-h, 0, h, 140), (-h, 240, h, 380)),
    ] {
        let a = fixed_box("a", "m1", "x", a, &["j"]);
        let b = fixed_box("b", "m1", "x", b, &["j"]);
        let both = [a.clone(), b.clone()];
        let metal = Metal::new(&both, &[], &at);
        let found = unfilled(&tech, &a, &b, &at, &metal).expect("a lack");
        // a/b own no fills and have no recorded object names: the lack
        // names a,m1,b,m1, with empty name lists. Both are net x on m1.
        // Edge gap=240-140=100 < m1.min_space=140; each rectangle's
        // narrow side is 140, below the wide-metal threshold 3000.
        // No metal covers the strip. Neither has `of`, so fill=False.
        // Common extent=2h=9_223_372_036_854_776_800 >= min_width=140:
        // across=None means "not too narrow", not a truncated i64 width.
        // Narrowing 2h to i64 would make it negative and report Some.
        assert_eq!(
            lacked_text(&found),
            ["a m1 b m1 [] [] | unfilled a x b x m1 100 140 False None 140"]
        );
    }
}

#[test]
fn the_corners_of_a_layout_past_32_bits_are_refused() {
    // A shape on sky130A's m1, 140 nm wide and apart, at each end of the
    // 32 bits in which the decks take a coordinate less its 140 nm, and a
    // nm past it, along x and along y; and its least width at the end of
    // the 32 bits in which they take a distance, and past it.
    let top: i64 = (1 << 31) - 1;
    let bottom: i64 = -(1 << 31);
    let coordinates: placing::Coordinates = [("$zero".to_string(), 0)].into();
    let at = |f: &Footprint| f.shape(&coordinates);
    let tech = tech("sky130A");
    let refused = |r: (i64, i64, i64, i64), reach: i64| {
        format!(
            "m1 (x): {}, with the rules' {reach} nm around it, past the 32 bits in which the \
             decks take a coordinate",
            Rect::new(r.0, r.1, r.2, r.3)
        )
    };
    for (r, past) in [
        ((top - 640, 0, top - 140, 500), false),
        ((top - 639, 0, top - 139, 500), true),
        ((bottom + 140, 0, bottom + 640, 500), false),
        ((bottom + 139, 0, bottom + 639, 500), true),
        ((0, top - 640, 500, top - 140), false),
        ((0, top - 639, 500, top - 139), true),
        ((0, bottom + 140, 500, bottom + 640), false),
        ((0, bottom + 139, 500, bottom + 639), true),
    ] {
        let a = fixed_box("a", "m1", "x", r, &["j"]);
        let found = match corners(&tech, &[a], &[], &at) {
            Ok(_) => None,
            Err(Failed::Layout(text)) => Some(text),
            Err(error) => panic!("{error:?}"),
        };
        assert_eq!(found, past.then(|| refused(r, 140)), "{r:?}");
    }
    for (width, said) in [
        ((1_i64 << 32) - 1, refused((0, 0, 500, 500), (1 << 32) - 1)),
        (
            1 << 32,
            format!(
                "m1 (x): its least width, {} nm, past the 32 bits in which the decks take a \
                 distance",
                1_i64 << 32
            ),
        ),
    ] {
        let mut descriptor = request_testing::descriptor("sky130A");
        for layer in &mut descriptor.layout.get_or_insert_default().layers {
            if layer.name == "m1" {
                layer.min_width_nm = width;
            }
        }
        let wide = Tech::new(descriptor).expect("the rules");
        let a = fixed_box("a", "m1", "x", (0, 0, 500, 500), &["j"]);
        let found = match corners(&wide, &[a], &[], &at) {
            Ok(_) => None,
            Err(Failed::Layout(text)) => Some(text),
            Err(error) => panic!("{error:?}"),
        };
        assert_eq!(found, Some(said), "{width}");
    }
}

/// What the proof lacks, as a text that the cases compare: each lack and
/// what it says of its pair, a line each.
fn lacked_text(found: &[Lacked]) -> Vec<String> {
    let flag = |b: bool| if b { "True" } else { "False" };
    found
        .iter()
        .map(|(lack, lacking)| {
            let head = format!(
                "{} {} {} {} [{}] [{}]",
                lack.first,
                lack.first_layer,
                lack.second,
                lack.second_layer,
                lack.first_fill,
                lack.second_fill
            );
            let tail = match lacking {
                Lacking::Corner(c) => format!(
                    "corner {} {} {} {} {} {} {}",
                    c.first,
                    c.second,
                    c.layer,
                    c.net,
                    c.distance,
                    match c.kind {
                        CornerKind::Width => "width",
                        CornerKind::Space => "space",
                    },
                    c.figure
                ),
                Lacking::Unfilled(u) => format!(
                    "unfilled {} {} {} {} {} {} {} {} {} {}",
                    u.first,
                    u.first_net,
                    u.second,
                    u.second_net,
                    u.layer,
                    u.gap,
                    u.space,
                    flag(u.fill),
                    u.across.map_or("None".to_string(), |a| a.to_string()),
                    u.least
                ),
                Lacking::Unseparated(u) => format!(
                    "unseparated {} {} {} {} {} {} [{}] {} [{}] {}",
                    u.first,
                    u.first_layer,
                    u.first_net,
                    u.second,
                    u.second_layer,
                    u.second_net,
                    match u.by {
                        By::None => "",
                        By::TopPlate => "top_plate",
                        By::BottomPlate => "bottom_plate",
                        By::Spacing => "spacing",
                        By::Array => "array",
                    },
                    u.gap,
                    u.statement,
                    flag(u.one_net)
                ),
            };
            format!("{head} | {tail}")
        })
        .collect()
}

/// A footprint fixed at `r`, with its explicit conductor joints.
fn fixed_box(
    owner: &str,
    layer: &str,
    net: &str,
    r: (i64, i64, i64, i64),
    joins: &[&str],
) -> Footprint {
    Footprint {
        owner: owner.into(),
        layer: layer.into(),
        net: net.into(),
        x0: Expr::new("$zero", r.0.into()),
        y0: Expr::new("$zero", r.1.into()),
        x1: Expr::new("$zero", r.2.into()),
        y1: Expr::new("$zero", r.3.into()),
        joins: joins.iter().map(|j| j.to_string()).collect(),
        of: Vec::new(),
    }
}

#[test]
fn a_fills_lack_names_its_objects() {
    // A fill between two vias' pads that the proof lacks apart from a
    // third via's, of another net: one lack for each of the fill's objects
    // against it, marked a fill's; and a native end's fill from a run's
    // pad, which it lacks apart from another net's native rail: the lack
    // names the fill's pad's via. On gf180mcuD; recorded answers.
    let tech = tech("gf180mcuD");
    let boxed = |owner: &str, net: &str, r: (i64, i64, i64, i64), of: &[&str]| {
        let (x, y) = (format!("{owner}.x"), format!("{owner}.y"));
        Footprint {
            owner: owner.into(),
            layer: "m2".into(),
            net: net.into(),
            x0: Expr::new(&x, r.0.into()),
            y0: Expr::new(&y, r.1.into()),
            x1: Expr::new(&x, r.2.into()),
            y1: Expr::new(&y, r.3.into()),
            joins: BTreeSet::new(),
            of: of.iter().map(|o| o.to_string()).collect(),
        }
    };
    let rail = placing::fixed("rail", &Shape::new("m2", Rect::new(300, 0, 800, 500), "m"));
    let cases = [
        (
            "fill",
            boxed(
                "$pad_join:via.a:via.b:0",
                "n",
                (0, 0, 200, 500),
                &["via.a", "via.b"],
            ),
            boxed("via.c", "m", (300, 0, 800, 500), &[]),
        ),
        (
            "native fill",
            boxed("$native_end:run.p:via.p", "n", (0, 0, 200, 500), &["via.p"]),
            rail,
        ),
    ];
    let mut found = Vec::new();
    for (name, a, b) in cases {
        let mut coordinates = placing::Coordinates::new();
        for f in [&a, &b] {
            for e in [&f.x0, &f.y0, &f.x1, &f.y1] {
                coordinates.insert(e.variable.clone(), 0);
            }
        }
        let at = |f: &Footprint| f.shape(&coordinates);
        let mut c = Constraints::new(tech.grid(), &[], metric::Native);
        let lacks =
            check_separation(&tech, &mut c, &a, &b, &at, &Separation::default()).expect("a proof");
        found.push((name, lacked_text(&lacks).join("\n")));
    }
    let expected: Vec<(&str, String)> = [
    ("fill", "via.a m2 via.c m2 [$pad_join:via.a:via.b:0] [] | unseparated $pad_join:via.a:via.b:0 m2 n via.c m2 m [] 0 [] False\nvia.b m2 via.c m2 [$pad_join:via.a:via.b:0] [] | unseparated $pad_join:via.a:via.b:0 m2 n via.c m2 m [] 0 [] False"),
    ("native fill", "via.p m2 rail m2 [$native_end:run.p:via.p] [] | unseparated $native_end:run.p:via.p m2 n rail m2 m [] 0 [] False"),
    ]
    .iter()
    .map(|(n, t): &(&str, &str)| (*n, t.to_string()))
    .collect();
    assert_eq!(found, expected);
}

#[test]
fn drawn_single_cuts_are_checked_against_targets_and_statements() {
    // A hand-made drawing on sky130A: via v's one cut joining a's m1 and
    // m2, via w's two joining b's, as the single-cut pass's targets count v
    // or not, a statement names it, the solve chose two cuts at v, the
    // targets count w, which draws none by one cut, or a statement keeps
    // single cuts on v's net a.
    let mut m = request_testing::first("sky130A");
    m.placed.get_or_insert_default().shapes.clear();
    let req = request(&m);
    let tech = Tech::new(req.rules.clone()).expect("the rules");
    let first_cut = tech.stack("m1", "m2").expect("a stack")[0];
    let cut = tech.pdk().layout.cuts[first_cut].name.clone();
    let mut nodes: Ordered<String, Node> = Ordered::new();
    for name in ["v", "w"] {
        nodes.insert(
            name.into(),
            request_testing::via(name, "m1", "m2", None, None),
        );
    }
    let drawn_shape = |layer: &str, r: (i64, i64, i64, i64), net: &str| {
        Shape::new(layer, Rect::new(r.0, r.1, r.2, r.3), net)
    };
    let shapes: Vec<(String, Shape)> = vec![
        ("v".into(), drawn_shape("m1", (0, 0, 400, 400), "a")),
        ("v".into(), drawn_shape("m2", (0, 0, 400, 400), "a")),
        ("v".into(), drawn_shape(&cut, (100, 100, 250, 250), "a")),
        ("w".into(), drawn_shape("m1", (1000, 0, 1400, 400), "b")),
        ("w".into(), drawn_shape("m2", (1000, 0, 1400, 400), "b")),
        ("w".into(), drawn_shape(&cut, (1100, 100, 1250, 250), "b")),
        ("w".into(), drawn_shape(&cut, (1100, 260, 1250, 390), "b")),
    ];
    let set =
        |items: &[&str]| -> BTreeSet<String> { items.iter().map(|s| s.to_string()).collect() };
    let targets = |items: &[&str]| -> Ordered<String, BTreeSet<String>> {
        let mut found = Ordered::new();
        for v in items {
            found.insert(v.to_string(), set(&[cut.as_str()]));
        }
        found
    };
    type Case<'a> = (
        &'a str,
        Ordered<String, BTreeSet<String>>,
        BTreeSet<String>,
        Vec<(String, Way)>,
    );
    let cases: Vec<Case<'_>> = vec![
        ("counted", targets(&["v"]), set(&[]), vec![]),
        ("not given", targets(&[]), set(&[]), vec![]),
        ("stated", targets(&[]), set(&["v"]), vec![]),
        (
            "two chosen",
            targets(&["v"]),
            set(&[]),
            vec![("v".into(), Way::X)],
        ),
        ("counted none", targets(&["w"]), set(&[]), vec![]),
        ("a stated net", targets(&[]), set(&[]), vec![]),
    ];
    let mut found = Vec::new();
    for (name, targets, stated, chosen) in cases {
        let drawn = Drawn {
            points: Vec::new(),
            shapes: shapes.clone(),
            constraints: 0,
            runs: Vec::new(),
            access_bounds: Vec::new(),
            orders: Vec::new(),
            pins: Vec::new(),
            to_edges: Vec::new(),
            meeting: Vec::new(),
            kept: Vec::new(),
            cuts_kept: Vec::new(),
            vias_found: BTreeSet::new(),
            named_cuts: Vec::new(),
            single_vias: Vec::new(),
            orders_found: Vec::new(),
            end_rooms: Vec::new(),
            discovery: Default::default(),
            objective: Default::default(),
            decided: None,
            decided_points: Vec::new(),
            work: Default::default(),
            // Each via chosen its room of its own, as its report gives it.
            choices: results::Choices {
                rooms: chosen
                    .into_iter()
                    .map(|(via, way)| results::RoomTaken {
                        choice: via.clone(),
                        vias: vec![results::RoomVia {
                            via: via.clone(),
                            net: "a".into(),
                            cuts: set(&[cut.as_str()]),
                        }],
                        way,
                        mode: results::RoomMode::Auto,
                        free: via,
                        stated: false,
                    })
                    .collect(),
                ..Default::default()
            },
        };
        let mut on = req.clone();
        if name == "a stated net" {
            on.stated = vec![statements::Stated::SingleCuts(statements::SingleCuts {
                nets: vec!["a".into()],
                why: "a trade-off".into(),
                at: Vec::new(),
            })];
        }
        let said = match check_single_cuts(&on, &tech, &drawn, &nodes, &targets, &stated) {
            Ok(()) => "ok".to_string(),
            Err(text) => format!("fault: {text}"),
        };
        found.push((name, said));
    }
    // On each metal, v's lone via1 is contained in [0,400]^2, while
    // w's two are in [1000,1400] x [0,400]. Thus the only connection by
    // ONE cut is v/via1. The circuit name pair prefixes every fault.
    // counted: targets={v:via1}, matching the drawing. not given: v is
    // absent from both targets and stated, so name it as unaccounted for.
    // stated: v is exempt. two chosen: Way::X counts zero single cuts at
    // v, but the drawing has via1, hence the counted-none mismatch.
    // counted none: w draws two, contributes no mismatch, but leaves v
    // unaccounted for, exactly as not given. a stated net: net a removes
    // v from the single-cut comparison entirely. Ignoring chosen axes or
    // treating every target as a drawn single would miss these differences.
    let expected: Vec<(&str, String)> = [
    ("counted", "ok"),
    ("not given", "fault: pair: the connections by one cut that the lowering drew aren't those that its solve counted, a fault of the lowering: v (via1), which the single-cut pass didn't give"),
    ("stated", "ok"),
    ("two chosen", "fault: pair: the connections by one cut that the lowering drew aren't those that its solve counted, a fault of the lowering: v: the solve counted none by one cut, the drawing makes via1"),
    ("counted none", "fault: pair: the connections by one cut that the lowering drew aren't those that its solve counted, a fault of the lowering: v (via1), which the single-cut pass didn't give"),
    ("a stated net", "ok"),
    ]
    .iter()
    .map(|(n, t): &(&str, &str)| (*n, t.to_string()))
    .collect();
    assert_eq!(found, expected);
}

/// Physical inputs to the proof. Native membership is computed from the
/// original routing, before fills: a fill must not propagate a second hop.
struct Physical {
    tech: Tech,
    graph: Graph,
    terminals: Ordered<String, Shape>,
    base: Vec<Shape>,
    objects: Ordered<String, Object>,
    places: Places,
    clustered: Clusters,
    sources: Ordered<String, String>,
    continued: Continued,
    held: HeldRails,
    rail_sides: RailSides,
}

impl Physical {
    fn new(pdk: &str) -> Self {
        Self {
            tech: tech(pdk),
            graph: Graph::default(),
            terminals: Ordered::new(),
            base: Vec::new(),
            objects: Ordered::new(),
            places: Places::default(),
            clustered: Clusters::default(),
            sources: Ordered::new(),
            continued: Ordered::new(),
            held: Ordered::new(),
            rail_sides: Ordered::new(),
        }
    }

    /// The pieces of merged metal that the pins' terminals are of, with the
    /// shapes drawn before the routing (`pin_pieces`).
    fn pieces(&self) -> Ordered<String, usize> {
        pin_pieces(&self.terminals, &self.base, &[]).0
    }

    fn continued_runs(&self) -> ContinuedRuns {
        let mut out = ContinuedRuns::new();
        for (name, rails) in self.continued.iter() {
            out.insert(name.clone(), rails.clone());
        }
        out
    }

    fn pin(&mut self, name: &str, rect: Rect, net: &str) {
        self.graph.nodes.push(pin(name, name, NativeArea::OFF));
        self.terminals
            .insert(name.into(), Shape::new("m1", rect, net));
    }

    fn proof(&self, original: &[Footprint], fills: &[Footprint]) -> Vec<Lacked> {
        self.proof_with_rooms(original, fills, &[])
    }

    /// `proof`, with `rooms`, the rooms of the end pads that G13 draws.
    fn proof_with_rooms(
        &self,
        original: &[Footprint],
        fills: &[Footprint],
        rooms: &[Footprint],
    ) -> Vec<Lacked> {
        let joints = native_joints(
            &self.tech,
            &self.graph,
            &self.terminals,
            original,
            &self.base,
            &BTreeSet::new(),
        )
        .expect("native conductors");
        let all: Vec<Footprint> = original.iter().chain(fills).cloned().collect();
        let coordinates = [("$zero".into(), 0)].into();
        let at = |f: &Footprint| f.shape(&coordinates);
        let pieces = self.pieces();
        let continued_runs = self.continued_runs();
        let one = |a: &Footprint, b: &Footprint| {
            one_conductor(
                a,
                b,
                &continued_runs,
                &self.sources,
                &self.held,
                &pieces,
                &self.rail_sides,
            )
        };
        let mut cs = Constraints::new(self.tech.grid(), &[], metric::Native);
        lacks(
            &self.tech,
            &mut cs,
            &all,
            rooms,
            &self.base,
            &joints,
            &[],
            &self.objects,
            &Ordered::new(),
            &self.places,
            &Asked::default(),
            &self.clustered,
            &at,
            &one,
        )
        .expect("physical proof")
        .0
    }
}

fn metal(owner: &str, r: (i64, i64, i64, i64), joins: &[&str]) -> Footprint {
    fixed_box(owner, "m1", "n", r, joins)
}

fn named_lack(first: &str, layer: &str, second: &str) -> Lack {
    Lack {
        first: first.into(),
        first_layer: layer.into(),
        second: second.into(),
        second_layer: layer.into(),
        first_fill: String::new(),
        second_fill: String::new(),
        ruled_out: false,
        unseparated: false,
    }
}

/// The pairs that the proof lacks, as `named_lack` names them: each marked
/// a separation exactly where its lacking is one (`Lack.unseparated`,
/// which `lacked` sets for every caller), then without the mark.
fn names(found: &[Lacked]) -> Vec<Lack> {
    found
        .iter()
        .map(|(lack, lacking)| {
            assert_eq!(
                lack.unseparated,
                matches!(lacking, Lacking::Unseparated(_)),
                "{lack:?} of {lacking:?}"
            );
            Lack {
                unseparated: false,
                ..lack.clone()
            }
        })
        .collect()
}

#[test]
fn native_identity_follows_touching_metal_and_only_one_routing_hop() {
    let mut scene = Physical::new("gf180mcuD");
    scene.pin("a", Rect::new(100, 100, 300, 300), "n");
    scene.base = vec![
        Shape::new("m1", Rect::new(0, 0, 1000, 400), "n"),
        Shape::new("m1", Rect::new(1000, 0, 1400, 2000), "n"),
    ];
    let gap = scene.tech.space("m1", None).unwrap() - scene.tech.grid();
    let run = metal("run", (100, 100, 1400, 400), &["a", "w"]);
    let pad = metal("w", (600 - gap, 800, 1000 - gap, 1200), &["w"]);
    let fill = metal("fill", (1000 - gap, 800, 1000, 1200), &["w"]);
    // B touches A on x=1000: the run's end w joins B through pin a.
    // The explicit strip covers the pad's entire facing gap to B.
    assert!(scene.proof(&[run.clone(), pad], &[fill]).is_empty());
    // Propagation stops after the run. A pad at a second end x still
    // needs ordinary space from B, despite sharing its net.
    let second = metal("x", (600 - gap, 800, 1000 - gap, 1200), &["x"]);
    let on = fixed_box("on", "m2", "n", (100, 100, 1400, 400), &["w", "x"]);
    let found = scene.proof(&[run, on, second], &[]);
    assert_eq!(names(&found), vec![named_lack("x", "m1", UNHELD)]);
    assert!(matches!(&found[0].1, Lacking::Unseparated(u) if u.one_net));
}

/// Pin a's terminal on A, n's m1 from (0, 0) to (1000, 400); B, n's m1
/// touching A's right edge at x = 1000; another net's m1 touching A's top
/// edge at y = 400; and n's m2 over the whole of A.
fn pin_piece_and_its_neighbours() -> Physical {
    let mut scene = Physical::new("gf180mcuD");
    scene.pin("a", Rect::new(100, 100, 300, 300), "n");
    let a = Rect::new(0, 0, 1000, 400);
    scene.base = vec![
        Shape::new("m1", a, "n"),
        Shape::new("m1", Rect::new(1000, 0, 1400, 2000), "n"),
        Shape::new("m1", Rect::new(0, 400, 1000, 800), "other"),
        Shape::new("m2", a, "n"),
    ];
    scene
}

#[test]
fn a_pins_native_piece_takes_no_metal_of_another_net_or_layer() {
    let scene = pin_piece_and_its_neighbours();
    let joints = native_joints(
        &scene.tech,
        &scene.graph,
        &scene.terminals,
        &[],
        &scene.base,
        &BTreeSet::new(),
    )
    .expect("native conductors");
    // A piece is the shapes of one net on one layer that touch, joined in
    // turn. Pin a's terminal, n's on m1, lies on A, so A's piece joins a;
    // B touches A, of its net and layer, so it is of that piece. The other
    // net's m1 touches A too, but of another net it is a piece of its own,
    // which holds no pin; n's m2 lies over A, but on m2, where no pin's
    // terminal is, it is a piece of its own too.
    let pin_a = BTreeSet::from(["a".to_string()]);
    assert_eq!(
        joints,
        vec![pin_a.clone(), pin_a, BTreeSet::new(), BTreeSet::new()]
    );
}

#[test]
fn metal_over_a_pins_piece_on_another_layer_is_held_apart_from_the_pins_via() {
    let scene = pin_piece_and_its_neighbours();
    // v's m2 pad at pin a, joining a, touching n's m2 over A at x = 1000.
    // That m2 joins no pin (the test above), so the two share no joint and
    // the proof holds them m2's space apart, as two routed shapes of one
    // net: touching, they lack it. Were n's m2 of A's piece through A
    // below it, it would join a, the two would be one conductor, and
    // touching, they would leave no gap to fill and lack nothing. The
    // merged m2, (0, 0) to (1400, 400), has no corner to lack.
    let pad = fixed_box("v", "m2", "n", (1000, 0, 1400, 400), &["a"]);
    let found = scene.proof(&[pad], &[]);
    assert_eq!(names(&found), vec![named_lack("v", "m2", UNHELD)]);
    assert!(matches!(&found[0].1, Lacking::Unseparated(u) if u.one_net));
}

#[test]
fn an_access_landing_can_join_another_native_piece_only_on_its_layer_and_net() {
    use graph_rust_proto::ledare::routing::{NativeAccess, native_access};
    let mut scene = Physical::new("gf180mcuD");
    scene.pin("p", Rect::new(100, 100, 300, 300), "n");
    scene.graph.nodes.push(via("land", "m1", "m2", None, None));
    scene.graph.accesses.push(NativeAccess {
        name: "escape".into(),
        pin: "p".into(),
        landing: "land".into(),
        side: native_access::Side::UP.into(),
        ..Default::default()
    });
    let gap = scene.tech.space("m1", None).unwrap() - scene.tech.grid();
    let landing = metal("land", (1600 - gap, 0, 2000 - gap, 400), &["land"]);
    let bridge = metal("fill", (2000 - gap, 0, 2000, 400), &["land"]);
    for (layer, net, legal) in [
        ("m1", "n", true),
        ("m1", "other", false),
        ("m2", "n", false),
    ] {
        scene.base = vec![
            Shape::new("m1", Rect::new(0, 0, 1000, 400), "n"),
            Shape::new(layer, Rect::new(2000, 0, 2400, 400), net),
        ];
        let mut routed = landing.clone();
        routed.layer = layer.into();
        let mut fill = bridge.clone();
        fill.layer = layer.into();
        let found = scene.proof(&[routed], &[fill]);
        // The escape authorizes a join to all native n/m1 pieces, not to
        // another net or to metal above that layer, even at the same place.
        assert_eq!(
            names(&found),
            if legal {
                vec![]
            } else {
                vec![
                    named_lack("land", layer, UNHELD),
                    named_lack("fill", layer, UNHELD),
                ]
            }
        );
    }
}

#[test]
fn an_access_landing_joins_every_piece_of_its_pins_net_on_its_layer_and_no_other() {
    use graph_rust_proto::ledare::routing::{NativeAccess, native_access};
    // The escape lands pin p, n's on m1, at land. Four shapes are drawn
    // before the routing, apart from each other, so each is a piece of its
    // own: 0, n's m1 holding p; 1, n's m1 holding no pin; 2, other's m1;
    // and 3, n's m2. The landing joins the pieces of p's net on p's layer,
    // 0 and 1, so that the escape's pad there is one conductor with them.
    // Piece 0 also joins p, whose terminal lies on it. Piece 2 is of
    // another net and piece 3 on another layer, so neither joins anything.
    // Landings keyed by layer alone would join piece 2 too; keyed by net
    // alone, piece 3; joining only the pin's own piece would leave out
    // piece 1.
    let mut scene = Physical::new("gf180mcuD");
    scene.pin("p", Rect::new(100, 100, 300, 300), "n");
    scene.graph.nodes.push(via("land", "m1", "m2", None, None));
    scene.graph.accesses.push(NativeAccess {
        name: "escape".into(),
        pin: "p".into(),
        landing: "land".into(),
        side: native_access::Side::UP.into(),
        ..Default::default()
    });
    scene.base = vec![
        Shape::new("m1", Rect::new(0, 0, 1000, 400), "n"),
        Shape::new("m1", Rect::new(3000, 0, 4000, 400), "n"),
        Shape::new("m1", Rect::new(0, 2000, 1000, 2400), "other"),
        Shape::new("m2", Rect::new(3000, 2000, 4000, 2400), "n"),
    ];
    let joints = native_joints(
        &scene.tech,
        &scene.graph,
        &scene.terminals,
        &[],
        &scene.base,
        &BTreeSet::new(),
    )
    .expect("native conductors");
    let joined =
        |names: &[&str]| -> BTreeSet<String> { names.iter().map(|n| n.to_string()).collect() };
    assert_eq!(
        joints,
        vec![
            joined(&["land", "p"]),
            joined(&["land"]),
            joined(&[]),
            joined(&[]),
        ]
    );
}

#[test]
fn a_sites_access_landing_joins_no_piece_of_another_pin_alone() {
    use graph_rust_proto::ledare::routing::{NativeAccess, native_access};
    // Two rows' straps of n facing each other, pieces 0 and 1, holding the
    // pins p and q, each with an access to a landing of its own, and
    // piece 2, n's m1 holding no pin. Of a plain graph, each landing joins
    // every piece of n on m1 (the test above). Of a site's own access
    // (`narrowed`), its landing joins its own pin's piece and a piece of
    // no pin, but not the strap that holds another pin, q's, which the
    // site's escape from p is joined to by nothing but the net: the decide
    // pass keeps its pad apart from that strap.
    let mut scene = Physical::new("gf180mcuD");
    scene.pin("p", Rect::new(100, 100, 300, 300), "n");
    scene.pin("q", Rect::new(100, 3100, 300, 3300), "n");
    for (access, pin, landing, side) in [
        ("from_p", "p", "lp", native_access::Side::UP),
        ("from_q", "q", "lq", native_access::Side::DOWN),
    ] {
        scene.graph.nodes.push(via(landing, "m1", "m2", None, None));
        scene.graph.accesses.push(NativeAccess {
            name: access.into(),
            pin: pin.into(),
            landing: landing.into(),
            side: side.into(),
            ..Default::default()
        });
    }
    scene.base = vec![
        Shape::new("m1", Rect::new(0, 0, 1000, 400), "n"),
        Shape::new("m1", Rect::new(0, 3000, 1000, 3400), "n"),
        Shape::new("m1", Rect::new(3000, 1500, 4000, 1900), "n"),
    ];
    let joined =
        |names: &[&str]| -> BTreeSet<String> { names.iter().map(|n| n.to_string()).collect() };
    let joints = |narrowed: &[&str]| {
        native_joints(
            &scene.tech,
            &scene.graph,
            &scene.terminals,
            &[],
            &scene.base,
            &joined(narrowed),
        )
        .expect("native conductors")
    };
    assert_eq!(
        joints(&[]),
        vec![
            joined(&["lp", "lq", "p"]),
            joined(&["lp", "lq", "q"]),
            joined(&["lp", "lq"]),
        ]
    );
    assert_eq!(
        joints(&["from_p"]),
        vec![
            joined(&["lp", "lq", "p"]),
            joined(&["lq", "q"]),
            joined(&["lp", "lq"]),
        ]
    );
    assert_eq!(
        joints(&["from_p", "from_q"]),
        vec![
            joined(&["lp", "p"]),
            joined(&["lq", "q"]),
            joined(&["lp", "lq"]),
        ]
    );
}

#[test]
fn separate_same_net_metal_keeps_space_even_when_a_strip_covers_the_gap() {
    let mut scene = Physical::new("gf180mcuD");
    scene
        .base
        .push(Shape::new("m1", Rect::new(1000, 0, 1400, 1000), "n"));
    let space = scene.tech.space("m1", None).unwrap();
    for gap in [space, space - scene.tech.grid()] {
        let pad = metal("pad", (600 - gap, 200, 1000 - gap, 600), &["w"]);
        let found = scene.proof(std::slice::from_ref(&pad), &[]);
        // No native pin joins this piece: clearance is space, with the
        // boundary accepted and one grid step under it lacking a proof.
        assert_eq!(
            names(&found),
            optional_lack(gap != space, named_lack("pad", "m1", UNHELD))
        );
        if gap < space {
            let cover = metal("cover", (1000 - gap, 200, 1000, 600), &["w"]);
            let found = scene.proof(&[pad], &[cover]);
            assert_eq!(
                names(&found),
                vec![
                    named_lack("pad", "m1", UNHELD),
                    named_lack("cover", "m1", UNHELD),
                ]
            );
            assert!(
                found
                    .iter()
                    .all(|(_, why)| matches!(why, Lacking::Unseparated(u) if u.one_net))
            );
        }
    }
}

#[test]
fn a_joined_gap_needs_actual_coverage_at_and_below_the_minimum_fill_width() {
    let mut scene = Physical::new("gf180mcuD");
    scene.pin("c", Rect::new(1100, 100, 1300, 300), "n");
    scene
        .base
        .push(Shape::new("m1", Rect::new(1000, 0, 1400, 2000), "n"));
    let (space, width, grid) = (
        scene.tech.space("m1", None).unwrap(),
        scene.tech.width("m1").unwrap(),
        scene.tech.grid(),
    );
    for across in [width - grid, width] {
        let gap = space - grid;
        let pad = metal("pad", (600 - gap, 2000 - across, 1000 - gap, 2400), &["c"]);
        let found = scene.proof(std::slice::from_ref(&pad), &[]);
        assert_eq!(names(&found), vec![named_lack("pad", "m1", UNHELD)]);
        // Facing extent = 2000-(2000-across). Even at the least width,
        // an absent strip is not coverage. A narrower strip records why
        // realization cannot fill it legally.
        assert_eq!(
            found[0].1,
            Lacking::Unfilled(Unfilled {
                first: "pad".into(),
                first_net: "n".into(),
                second: UNHELD.into(),
                second_net: "n".into(),
                layer: "m1".into(),
                gap,
                space,
                fill: false,
                across: (across < width).then_some(across),
                least: width,
            })
        );
        // A broad same-net rectangle covers the entire strip, including
        // both ends. Coverage of the union is sufficient at either extent.
        let cover = metal("over", (0, 0, 1400, 2400), &["c"]);
        assert!(scene.proof(&[pad], &[cover]).is_empty());
    }
}

#[test]
fn an_unfilled_gap_at_a_fill_names_each_of_its_objects_in_order() {
    let scene = Physical::new("sky130A");
    let mut fill = fixed_box("fill", "m2", "n", (0, 0, 500, 500), &["j"]);
    fill.of = vec!["p".into(), "q".into()];
    let b = fixed_box("b", "m2", "n", (600, 0, 1100, 500), &["j"]);
    let found = scene.proof(&[fill, b], &[]);
    // The gap is 600-500=100 < m2 space; its common 500 nm extent
    // exceeds the least width. No metal covers it. The fill's p and q
    // each get the same unfilled reason, marked with its fill's name.
    let expected: Vec<_> = ["p", "q"]
        .into_iter()
        .map(|owner| {
            (
                Lack {
                    first_fill: "fill".into(),
                    ..named_lack(owner, "m2", "b")
                },
                Lacking::Unfilled(Unfilled {
                    first: "fill".into(),
                    first_net: "n".into(),
                    second: "b".into(),
                    second_net: "n".into(),
                    layer: "m2".into(),
                    gap: 100,
                    space: scene.tech.space("m2", None).unwrap(),
                    fill: true,
                    across: None,
                    least: scene.tech.width("m2").unwrap(),
                }),
            )
        })
        .collect();
    assert_eq!(found, expected);
}

#[test]
fn a_gap_beside_a_fill_reports_its_objects_before_the_next_gap() {
    let scene = Physical::new("gf180mcuD");
    let width = scene.tech.width("m1").unwrap();
    let gap = scene.tech.space("m1", None).unwrap() - scene.tech.grid();
    let mut fill = metal("fill.uv", (1000, 0, 1000 + gap, 1000), &["j"]);
    fill.of = vec!["u".into(), "v".into()];
    let original = vec![
        metal("u", (0, 0, 1000, 1000), &["j"]),
        metal("v", (1000 + gap, 0, 2000 + gap, 1000), &["j"]),
        fill,
        metal("uw", (1000 - width, -gap, 1000, 0), &["j"]),
        metal("vw", (1000 + gap, -gap, 1000 + gap + width, 0), &["j"]),
        metal(
            "w",
            (1000 - width, -gap - 400, 1000 + gap + width, -gap),
            &["j"],
        ),
    ];
    let found = scene.proof(&original, &[]);
    // The u-v strip and both downward strips are filled. The remaining
    // hole faces fill.uv and w, then uw and vw; fills aren't filled again.
    assert_eq!(
        names(&found),
        vec![
            Lack {
                first_fill: "fill.uv".into(),
                ..named_lack("u", "m1", "w")
            },
            Lack {
                first_fill: "fill.uv".into(),
                ..named_lack("v", "m1", "w")
            },
            named_lack("uw", "m1", "vw"),
        ]
    );
    assert!(matches!(&found[0].1, Lacking::Unfilled(u) if u.fill && u.gap == gap));
}

#[test]
fn a_native_fill_does_not_propagate_conductor_identity_to_a_second_hop() {
    let mut scene = Physical::new("gf180mcuD");
    scene.pin("a", Rect::new(3600, 0, 3900, 400), "n");
    scene.pin("c", Rect::new(-800, -2000, -300, -1500), "n");
    let (width, gap) = (
        scene.tech.width("m1").unwrap(),
        scene.tech.space("m1", None).unwrap() - scene.tech.grid(),
    );
    scene.base = vec![Shape::new("m1", Rect::new(0, 0, 4000, 400), "n")];
    let original = vec![
        metal(
            "f",
            (3600, 200, 3600 + width, 400 + gap + width),
            &["a", "n"],
        ),
        metal(
            "g",
            (-gap - width, 400 + gap, 3600 + width, 400 + gap + width),
            &["n", "m"],
        ),
        metal(
            "h",
            (-gap - width, -2000, -gap, 400 + gap + width),
            &["m", "c"],
        ),
    ];
    let mut fill = metal("fill.g", (0, 400, 3600 + width, 400 + gap), &["n", "m"]);
    fill.of = vec!["g".into()];
    let found = scene.proof(&original, &[fill]);
    // f adds n to the piece through a. g shares n; h shares only m, so
    // it remains separate from native metal, despite touching g's fill.
    assert_eq!(
        names(&found),
        vec![
            Lack {
                second_fill: "fill.g".into(),
                ..named_lack("h", "m1", "g")
            },
            named_lack("h", "m1", UNHELD),
        ]
    );
    assert!(matches!(&found[0].1, Lacking::Unfilled(u)
        if u.gap == gap && u.across == Some(gap) && u.fill));
    assert!(matches!(&found[1].1, Lacking::Unseparated(u) if u.one_net));
}

#[test]
fn diagonal_gaps_and_necks_are_checked_on_the_merged_metal() {
    let scene = Physical::new("gf180mcuD");
    let (width, space) = (
        scene.tech.width("m1").unwrap(),
        scene.tech.space("m1", None).unwrap(),
    );
    // The 3-4-5 boundary passes exactly at space; one grid step below fails.
    let (x, y) = (3 * space / 5, 4 * space / 5);
    assert_eq!(x * x + y * y, space * space);
    for (dx, dy, lacking) in [
        (x, y, false),
        (x - scene.tech.grid(), y - scene.tech.grid(), true),
    ] {
        let found = scene.proof(
            &joined_pair((1000 + dx, 1000 + dy, 2000 + dx, 2000 + dy)),
            &[],
        );
        assert_eq!(
            names(&found),
            optional_lack(lacking, named_lack("u", "m1", "v"))
        );
        if lacking {
            assert!(
                matches!(&found[0].1, Lacking::Corner(c) if c.kind == CornerKind::Space && c.figure == space)
            );
        }
    }
    let (ox, oy) = (width / 2, width / 4);
    for (x, y, cover, lacking) in [
        (ox, oy, false, true),
        (ox, oy, true, false),
        (width, width, false, false),
    ] {
        let mut original = joined_pair((1000 - x, 1000 - y, 2000 - x, 2000 - y));
        if cover {
            original.push(metal(
                "cover",
                (1000 - x - width, 1000 - y, 1000 - x, 1000 + width),
                &["j"],
            ));
        }
        let found = scene.proof(&original, &[]);
        // Concave corners across the junction are sqrt(x²+y²) apart,
        // below width for (width/2,width/4), above it for (width,width).
        assert_eq!(
            names(&found),
            optional_lack(lacking, named_lack("u", "m1", "v"))
        );
        if lacking {
            assert!(
                matches!(&found[0].1, Lacking::Corner(c) if c.kind == CornerKind::Width && c.figure == width)
            );
        }
    }
    // Moving a concave corner by a small square changes the union's neck.
    // Its corners remain sqrt((ox-grid)²+(oy+grid)²) < width apart.
    let grid = scene.tech.grid();
    let x = 1000 - ox + grid;
    let y = 1000 + grid;
    let mut merged = joined_pair((1000 - ox, 1000 - oy, 2000 - ox, 2000 - oy));
    merged.push(metal("w", (x - width, y - width, x, y), &["j"]));
    let found = scene.proof(&merged, &[]);
    assert_eq!(names(&found), vec![named_lack("v", "m1", "u")]);
    assert!(matches!(&found[0].1, Lacking::Corner(c) if c.kind == CornerKind::Width));
    // A point contact has zero exterior space and zero interior width;
    // these are two distinct ordered diagnostics for the same owners.
    let found = scene.proof(&joined_pair((1000, 1000, 2000, 2000)), &[]);
    assert_eq!(names(&found), vec![named_lack("u", "m1", "v"); 2]);
    assert_eq!(
        found
            .iter()
            .map(|(_, why)| match why {
                Lacking::Corner(c) => (c.kind, c.distance, c.figure),
                _ => panic!("a corner"),
            })
            .collect::<Vec<_>>(),
        vec![(CornerKind::Space, 0, space), (CornerKind::Width, 0, width)]
    );
}

#[test]
fn a_diagonal_gap_that_the_nets_metal_covers_is_no_lack() {
    let scene = Physical::new("gf180mcuD");
    let (width, space, grid) = (
        scene.tech.width("m1").unwrap(),
        scene.tech.space("m1", None).unwrap(),
        scene.tech.grid(),
    );
    // v's lower left corner a grid step inside the 3-4-5 boundary from u's
    // upper right, (1000, 1000): sqrt(dx² + dy²) < space, a diagonal gap
    // that the merged metal leaves, so the proof lacks u and v.
    let (dx, dy) = (3 * space / 5 - grid, 4 * space / 5 - grid);
    assert!(dx * dx + dy * dy < space * space);
    let pair = joined_pair((1000 + dx, 1000 + dy, 2000 + dx, 2000 + dy));
    assert_eq!(
        names(&scene.proof(&pair, &[])),
        vec![named_lack("u", "m1", "v")]
    );
    // w, of their conductor, from m1's width inside u's corner to m1's
    // width past v's, holds both corners inside it, so the merged metal
    // has no gap between them. Where w meets u, the two concave corners,
    // (1000 - width, 1000) and (1000, 1000 - width), stand width·√2 apart,
    // as do the two where it meets v: no neck under the width. No lack,
    // whether w is routed or a fill.
    let cover = metal(
        "w",
        (
            1000 - width,
            1000 - width,
            1000 + dx + width,
            1000 + dy + width,
        ),
        &["j"],
    );
    let routed: Vec<Footprint> = pair.iter().cloned().chain([cover.clone()]).collect();
    assert_eq!(names(&scene.proof(&routed, &[])), vec![]);
    assert_eq!(names(&scene.proof(&pair, &[cover])), vec![]);
}

#[test]
fn old_cuts_never_authorize_a_join_and_keep_the_selected_array_clearance() {
    let mut scene = Physical::new("gf180mcuD");
    let cut = scene
        .tech
        .pdk()
        .layout
        .cuts
        .iter()
        .find(|c| c.name == "via1")
        .unwrap();
    let (size, space) = (cut.size_nm, cut.space_nm);
    scene.base = vec![Shape::new("via1", Rect::new(0, 0, size, size), "n")];
    // Even a purported pin on the old cut cannot merge it with a routed
    // cut: only conductors carry native joints. Test overlap, just under
    // ordinary cut space, its boundary, then the stronger array boundary.
    scene.graph.nodes.push(pin("p", "p", NativeArea::OFF));
    scene.terminals.insert("p".into(), scene.base[0].clone());
    for (array, same_net) in [(false, true), (true, true), (true, false)] {
        scene.base[0].net = if same_net { "n" } else { "other" }.into();
        let required = if array {
            space + 2 * scene.tech.grid()
        } else {
            space
        };
        if array {
            scene
                .clustered
                .gaps
                .insert("via1".into(), (required, required.into()));
            scene.clustered.before.insert(
                ("v".into(), "via1".into()),
                results::Before {
                    holders: BTreeSet::from([UNHELD.into()]),
                    crowded: false,
                },
            );
        }
        for gap in [-size, required - scene.tech.grid(), required] {
            let f = fixed_box(
                "v",
                "via1",
                "n",
                (size + gap, 0, 2 * size + gap, size),
                &["p"],
            );
            let found = scene.proof(&[f], &[]);
            assert_eq!(
                names(&found),
                optional_lack(gap < required, named_lack("v", "via1", UNHELD))
            );
            if gap < required {
                assert!(matches!(&found[0].1, Lacking::Unseparated(u)
                    if u.one_net == same_net && u.by == if array { By::Array } else { By::None }
                    && u.gap == if array { required } else { 0 }));
            }
        }
    }
}

#[test]
fn an_end_pads_room_keeps_the_grown_plates_space_from_its_own_net() {
    // A gf180mcuD unit, 5 um square, its bottom plate of net b enclosing
    // its top plate by 0.6 um and a leg 0.46 um long below it, whose foot
    // stands where the decks' plate ends, 1.06 um past the top plate. A
    // via's m4 pad of net b stands 1.275 um below the foot, past the
    // capacitor's 1.2 um; the room of the end pads that G13 draws at its
    // cuts reaches nearer, as G13's reading of two cuts side by side did
    // (commit 41121506a's turned units). The proof holds the room as it holds the pad,
    // the plate's own net too: 1.14 um short of it, 1.2 um not.
    let mut scene = Physical::new("gf180mcuD");
    scene.base = vec![
        Shape::new("capm", Rect::new(0, 0, 5000, 5000), "t"),
        Shape::new("m4", Rect::new(-600, -600, 5600, 5600), "b"),
        Shape::new("m4", Rect::new(2360, -1060, 2640, -600), "b"),
    ];
    let foot = -1060;
    let pad = fixed_box(
        "v",
        "m4",
        "b",
        (2050, foot - 1275 - 280, 2950, foot - 1275),
        &[],
    );
    assert_eq!(
        names(&scene.proof(std::slice::from_ref(&pad), &[])),
        Vec::<Lack>::new()
    );
    for (gap, short) in [(1140, true), (1200, false)] {
        let room = fixed_box(
            "v",
            "m4",
            "b",
            (2035, foot - gap - 550, 2965, foot - gap),
            &[],
        );
        let found = scene.proof_with_rooms(std::slice::from_ref(&pad), &[], &[room]);
        assert_eq!(
            names(&found),
            optional_lack(short, named_lack("v", "m4", UNHELD)),
            "a room {gap} nm below the foot"
        );
        if short {
            assert!(matches!(&found[0].1, Lacking::Unseparated(u)
                if u.by == By::BottomPlate && u.gap == 1200));
        }
    }
}

#[test]
fn plate_obstacles_require_enclosure_and_a_bottom_plate_keeps_its_space_from_every_net() {
    let mut scene = Physical::new("sky130A");
    scene.base = vec![Shape::new("capm", Rect::new(0, 0, 2000, 2000), "c")];
    for (layer, r, legal) in [
        ("poly", (500, 500, 1500, 1500), false),
        ("m1", (-500, -500, 2500, 2500), true),
    ] {
        let found = scene.proof(&[fixed_box("route", layer, "n", r, &[])], &[]);
        // The top plate projects onto the route's layer. Straddling the
        // projection is forbidden; enclosing all four edges is permitted.
        assert_eq!(
            names(&found),
            optional_lack(!legal, named_lack("route", layer, UNHELD))
        );
        if !legal {
            assert!(
                matches!(&found[0].1, Lacking::Unseparated(u) if u.by == By::TopPlate && !u.one_net)
            );
        }
    }
    // The bottom plate's m3, 2.99 um square, under sky130A's HugeM (3 um,
    // inclusive), so that no wide metal's space asks more than the plate's.
    scene
        .base
        .push(Shape::new("m3", Rect::new(-495, -495, 2495, 2495), "n"));
    for net in ["n", "other"] {
        for gap in [1200 - scene.tech.grid(), 1200] {
            let f = fixed_box("route", "m3", net, (2495 + gap, 0, 2995 + gap, 500), &[]);
            let found = scene.proof(&[f], &[]);
            // A bottom plate's 1200 nm holds every net's m3 that doesn't
            // touch it, its own net's too, as sky130A's capm.2b_a holds
            // every met3 polygon that doesn't interact with the plate.
            assert_eq!(
                names(&found),
                optional_lack(gap != 1200, named_lack("route", "m3", UNHELD)),
                "{net} at {gap}"
            );
            if gap < 1200 {
                assert!(matches!(&found[0].1, Lacking::Unseparated(u)
                if u.by == By::BottomPlate
                    && u.statement == if net == "n" { "whatever the net" } else { "" }));
            }
        }
    }
    // GF's top metal has different width and space. At a point contact
    // both checks report their own rule, rather than copying one figure.
    let gf = Physical::new("gf180mcuD");
    let found = gf.proof(
        &[
            fixed_box("u", "m5", "n", (0, 0, 1000, 1000), &["j"]),
            fixed_box("v", "m5", "n", (1000, 1000, 2000, 2000), &["j"]),
        ],
        &[],
    );
    assert_eq!(
        found
            .iter()
            .map(|(_, why)| match why {
                Lacking::Corner(c) => (c.kind, c.figure),
                _ => panic!("a corner"),
            })
            .collect::<Vec<_>>(),
        vec![(CornerKind::Space, 460), (CornerKind::Width, 440)]
    );
}

#[test]
fn the_report_names_the_smallest_containing_holder_then_its_native_order_or_name() {
    let mut scene = Physical::new("gf180mcuD");
    scene.base = vec![Shape::new("m1", Rect::new(0, 0, 400, 400), "other")];
    for (name, r) in [
        ("large", Rect::new(-100, -100, 500, 500)),
        ("z", Rect::new(0, 0, 400, 400)),
        ("a", Rect::new(0, 0, 400, 400)),
        ("tiny", Rect::new(0, 0, 100, 100)),
    ] {
        scene.objects.insert(name.into(), Object::of(r));
    }
    let f = metal("route", (0, 0, 400, 400), &[]);
    // tiny cannot contain the shape. a and z tie at 400² < 600², so
    // their names decide unless native places give z the earlier role.
    assert_eq!(
        names(&scene.proof(std::slice::from_ref(&f), &[])),
        vec![named_lack("route", "m1", "a")]
    );
    scene
        .places
        .native
        .insert("z".into(), (0, 2, (0, 0, 400, 400), 0));
    scene
        .places
        .native
        .insert("a".into(), (0, 3, (0, 0, 400, 400), 0));
    assert_eq!(
        names(&scene.proof(&[f], &[])),
        vec![named_lack("route", "m1", "z")]
    );
    // Once the smaller containing candidates are absent, the larger
    // container wins; the tiny non-container still cannot hold the shape.
    let large = scene.objects.get("large").unwrap().clone();
    let tiny = scene.objects.get("tiny").unwrap().clone();
    scene.objects = Ordered::new();
    scene.objects.insert("large".into(), large);
    scene.objects.insert("tiny".into(), tiny);
    assert_eq!(
        names(&scene.proof(&[metal("route", (0, 0, 400, 400), &[])], &[])),
        vec![named_lack("route", "m1", "large")]
    );
    // Without a containing object, an overlapping old shape remains a
    // public lack against existing geometry; completion cannot invent one.
    scene.objects = Ordered::new();
    assert_eq!(
        names(&scene.proof(&[metal("route", (0, 0, 400, 400), &[])], &[])),
        vec![named_lack("route", "m1", UNHELD)]
    );
}

#[test]
fn only_facing_layers_contribute_ordered_lacks_including_contact_and_tap() {
    let mut scene = Physical::new("gf180mcuD");
    let footprints: Vec<_> = [
        ("rail", "m1"),
        ("top", "m2"),
        ("cut", "contact"),
        ("tap", "tap"),
        ("wire", "m1"),
    ]
    .into_iter()
    .map(|(owner, layer)| fixed_box(owner, layer, owner, (0, 0, 400, 400), &[]))
    .collect();
    let found = scene.proof(&footprints, &[]);
    // m1 faces m1; CO.8 spaces a contact from a tap. m2 faces neither
    // m1 nor the contact/tap. List order is the input pair order.
    assert_eq!(
        names(&found),
        vec![
            named_lack("rail", "m1", "wire"),
            Lack {
                second_layer: "tap".into(),
                ..named_lack("cut", "contact", "tap")
            }
        ]
    );
    // Pair the three routed metals against native shapes too: nwell faces none,
    // m1 faces each routed m1, and m2 faces only the routed m2. Native
    // shapes are unnamed here, so their reported owner is UNHELD.
    scene.base = ["m1", "nwell", "m2"]
        .into_iter()
        .map(|layer| Shape::new(layer, Rect::new(0, 0, 400, 400), "native"))
        .collect();
    let mut expected = vec![named_lack("rail", "m1", "wire")];
    expected.extend([
        named_lack("rail", "m1", UNHELD),
        named_lack("top", "m2", UNHELD),
        named_lack("wire", "m1", UNHELD),
    ]);
    let found = scene.proof(
        &[
            footprints[0].clone(),
            footprints[1].clone(),
            footprints[4].clone(),
        ],
        &[],
    );
    assert_eq!(names(&found), expected);
    assert!(
        found[1..]
            .iter()
            .all(|(_, why)| matches!(why, Lacking::Unseparated(u) if !u.one_net))
    );
}

/// Feasible points with a deliberately false optimality claim: maximize
/// the requested expression but label that feasible value its minimum.
#[derive(Clone)]
struct Overclaim;

impl metric::Solver for Overclaim {
    fn minimize(
        &mut self,
        rows: &cpsat::Rows<'_>,
        objective: &cpsat::Objective<'_>,
        hint: &[i64],
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solution, cpsat::Fault> {
        let costs: Vec<_> = objective.costs.iter().map(|c| -c).collect();
        let mut answer = cpsat::minimize(
            rows,
            &cpsat::Objective {
                columns: objective.columns,
                costs: &costs,
            },
            hint,
            budget,
            limits,
        )?;
        answer.objective = -answer.objective;
        Ok(answer)
    }
    fn solve(
        &mut self,
        rows: &cpsat::Rows<'_>,
        levels: &cpsat::Levels<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solved, cpsat::Fault> {
        cpsat::solve(rows, levels, budget, limits)
    }
    fn narrow(
        &mut self,
        rows: &cpsat::Rows<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Conflict, cpsat::Fault> {
        cpsat::narrow(rows, budget, limits)
    }
}

#[test]
fn an_overclaiming_solver_cannot_prove_clearance_missing_at_the_chosen_point() {
    let t = tech("gf180mcuD");
    let a = placing::at(
        "a",
        "a",
        &Shape::new("m2", Rect::new(0, 0, 500, 500), "a"),
        BTreeSet::new(),
    );
    let b = placing::at(
        "b",
        "b",
        &Shape::new("m2", Rect::new(0, 0, 500, 500), "b"),
        BTreeSet::new(),
    );
    let mut cs = Constraints::new(t.grid(), &[], Overclaim);
    for v in ["a.x", "a.y", "b.x", "b.y"] {
        cs.add("$zero", v, 0, "lower box edge", &[], "").unwrap();
        cs.add(v, "$zero", -10000, "upper box edge", &[], "")
            .unwrap();
    }
    cs.summed(
        &[("a.x".into(), 1), ("b.x".into(), 1)],
        10000,
        "box sum",
        &[],
    )
    .unwrap();
    cs.solve().unwrap();
    // The real minimum of b.x-a.x is -10000. This solver returns +10000,
    // a feasible point but a false lower bound, large enough for clearance.
    assert_eq!(cs.bound("a.x", "b.x").unwrap(), Some(10000));
    for (x, legal) in [(0, false), (5000, true)] {
        let coordinates = [
            ("a.x".into(), (10000 - x) / 2),
            ("a.y".into(), 0),
            ("b.x".into(), (10000 + x) / 2),
            ("b.y".into(), 0),
        ]
        .into();
        let found = check_separation(
            &t,
            &mut cs,
            &a,
            &b,
            &|f| f.shape(&coordinates),
            &Separation::default(),
        )
        .unwrap();
        // At x=0 rectangles coincide; no claimed bound can prove them
        // apart there. x=5000 is the separated control for the same solver.
        assert_eq!(
            names(&found),
            optional_lack(!legal, named_lack("a", "m2", "b"))
        );
    }
}

#[test]
fn a_rail_holds_a_vias_pad_only_on_the_rails_layer() {
    let mut m = first("gf180mcuD");
    rail_rows(&mut m, -200, 200);
    let req = request(&m);
    let mut scene = Physical::new("gf180mcuD");
    scene.graph.nodes = vec![
        pin("r", "tap.rail", NativeArea::OFF),
        via("v", "m1", "m2", Some("r"), None),
    ];
    scene.terminals.insert(
        "r".into(),
        Shape::new("m1", Rect::new(-1000, -200, 1000, 200), "n"),
    );
    scene.sources.insert("r".into(), "tap.rail".into());
    for layer in ["m1", "m2"] {
        let footprints = [
            fixed_box("v", layer, "n", (0, 0, 400, 400), &["v"]),
            fixed_box("wire", layer, "n", (0, 0, 400, 400), &["r"]),
        ];
        scene.held = held(
            &req,
            &scene.graph,
            &scene.terminals,
            &scene.sources,
            &footprints,
            &Ordered::new(),
        );
        // The m1 pad is held by the rail, as is wire through r. The m2
        // rectangles overlap too, but the rail supplies no join on m2.
        assert_eq!(
            names(&scene.proof(&footprints, &[])),
            optional_lack(layer != "m1", named_lack("v", "m2", "wire"))
        );
    }
    // A held m1 pad cannot authorize a join to another shape's m2 pad.
    // These layers do not physically face, so a separation lack alone
    // cannot distinguish this negative identity control.
    let a = metal("v", (0, 0, 400, 400), &["v"]);
    let b = fixed_box("wire", "m2", "n", (0, 0, 400, 400), &["r"]);
    assert!(!one_conductor(
        &a,
        &b,
        &scene.continued_runs(),
        &scene.sources,
        &scene.held,
        &scene.pieces(),
        &scene.rail_sides,
    ));
}

#[test]
fn two_shapes_that_each_meet_a_pin_of_one_piece_are_one_conductor() {
    // A cell's terminal on m3, two pins of it, as two columns that stand
    // on one cell's pin each meet their own: two m3 shapes of its net that
    // meet them are one conductor, the terminal's metal joining them; not
    // one of another net, nor one on m4, nor two that meet pins of two
    // terminals apart, but of two that metal drawn before the routing joins
    // into one piece (`pin_pieces`), as an object is of its piece's pins.
    use request_testing::{request_pin, shape};
    let mut m = first("sky130A");
    let rows = m
        .placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default();
    let terminal = |name: &str, x0: i64| placed_rust_proto::ledare::rows::Contact {
        name: name.into(),
        shape: buffa::MessageField::some(shape("m3", "n", rect(x0, 0, x0 + 400, 700))),
        region: buffa::MessageField::some(rect(x0, 0, x0 + 400, 700)),
        kind: buffa::EnumValue::from(placed_rust_proto::ledare::rows::contact::Kind::TERMINAL),
        ..Default::default()
    };
    *rows = placed_rust_proto::ledare::rows::Rows {
        rows: vec![placed_rust_proto::ledare::rows::Row {
            name: "cells".into(),
            envelope: buffa::MessageField::some(rect(0, 0, 2400, 700)),
            contacts: vec![terminal("cells.X.l", 0), terminal("cells.X.r", 2000)],
            ..Default::default()
        }],
        ..Default::default()
    };
    m.pins.push(request_pin(
        "cells.X.l",
        shape("m3", "n", rect(0, 0, 400, 700)),
    ));
    m.pins.push(request_pin(
        "cells.X.r",
        shape("m3", "n", rect(2000, 0, 2400, 700)),
    ));
    let req = request(&m);
    let mut scene = Physical::new("sky130A");
    for (name, source, x0) in [
        ("up", "cells.X.l", 0),
        ("down", "cells.X.l", 0),
        ("far", "cells.X.r", 2000),
    ] {
        scene.graph.nodes.push(pin(name, source, NativeArea::OFF));
        scene.terminals.insert(
            name.into(),
            Shape::new("m3", Rect::new(x0, 0, x0 + 400, 700), "n"),
        );
        scene.sources.insert(name.into(), source.into());
    }
    let above = fixed_box("above", "m3", "n", (50, 500, 350, 900), &["up"]);
    let below = fixed_box("below", "m3", "n", (50, -200, 350, 200), &["down"]);
    let other = fixed_box("other", "m3", "p", (50, -200, 350, 200), &["down"]);
    let higher = fixed_box("higher", "m4", "n", (50, -200, 350, 200), &["down"]);
    let beyond = fixed_box("beyond", "m3", "n", (2050, -200, 2350, 200), &["far"]);
    scene.held = held(
        &req,
        &scene.graph,
        &scene.terminals,
        &scene.sources,
        &[],
        &Ordered::new(),
    );
    let pieces = scene.pieces();
    let continued_runs = scene.continued_runs();
    let one = |a: &Footprint, b: &Footprint| {
        one_conductor(
            a,
            b,
            &continued_runs,
            &scene.sources,
            &scene.held,
            &pieces,
            &scene.rail_sides,
        )
    };
    assert!(one(&above, &below));
    assert!(!one(&above, &other));
    assert!(!one(&above, &higher));
    assert!(!one(&above, &beyond));
    // A bar of n on m3 drawn before the routing from one terminal's metal
    // to the other's: one piece, so one conductor.
    scene
        .base
        .push(Shape::new("m3", Rect::new(400, 300, 2000, 600), "n"));
    let pieces = scene.pieces();
    assert!(one_conductor(
        &above,
        &beyond,
        &continued_runs,
        &scene.sources,
        &scene.held,
        &pieces,
        &scene.rail_sides,
    ));
}

#[test]
fn a_rail_continuation_holds_its_end_pad_through_the_half_width_boundary() {
    let mut m = first("sky130A");
    rail_rows(&mut m, -170, 170);
    let req = request(&m);
    let mut scene = Physical::new("sky130A");
    scene.pin("r", Rect::new(-1000, -170, 1000, 170), "n");
    scene.graph.nodes.extend([
        via("end", "m1", "m2", None, None),
        via("direct", "m1", "m2", Some("r"), None),
    ]);
    scene
        .graph
        .segments
        .push(segment("c", "m1", "r", "end", RIGHT, 340, true));
    scene.sources.insert("r".into(), "tap.rail".into());
    scene.continued.insert("c".into(), vec!["tap.rail".into()]);
    // A 340 nm continuation covers a centered end pad through half=170,
    // including equality. A larger pad adds metal beyond the rail; a via
    // directly on the rail pin is held independently of the continuation.
    for half in [100, 170, 200] {
        for (owner, layer, is_held) in [
            ("end", "m1", half <= 340 / 2),
            ("direct", "m1", true),
            ("end", "m2", false),
        ] {
            let pad = fixed_box(owner, layer, "n", (-half, -half, half, half), &[]);
            let wire = fixed_box("wire", layer, "n", (-half, -half, half, half), &["r"]);
            scene.held = held(
                &req,
                &scene.graph,
                &scene.terminals,
                &scene.sources,
                &[pad.clone(), wire.clone()],
                &scene.continued,
            );
            for pair in [[pad.clone(), wire.clone()], [wire, pad]] {
                assert_eq!(
                    names(&scene.proof(&pair, &[])),
                    optional_lack(!is_held, named_lack(&pair[0].owner, layer, &pair[1].owner)),
                    "{owner} {layer}, half={half}"
                );
            }
        }
    }
}

#[test]
fn conductor_identity_needs_an_owner_joint_or_the_matching_continuation_source() {
    let mut scene = Physical::new("gf180mcuD");
    scene.sources.insert("r".into(), "rail".into());
    scene.sources.insert("p".into(), "other".into());
    scene.continued.insert("c".into(), vec!["rail".into()]);
    for (a, b, joined) in [
        (
            metal("same", (0, 0, 400, 400), &[]),
            metal("same", (0, 0, 400, 400), &[]),
            true,
        ),
        (
            metal("a", (0, 0, 400, 400), &["j"]),
            metal("b", (0, 0, 400, 400), &["j"]),
            true,
        ),
        (
            metal("c", (0, 0, 400, 400), &[]),
            metal("wire", (0, 0, 400, 400), &["r"]),
            true,
        ),
        (
            metal("c", (0, 0, 400, 400), &[]),
            metal("wire", (0, 0, 400, 400), &["p"]),
            false,
        ),
        (
            metal("e", (0, 0, 400, 400), &[]),
            metal("wire", (0, 0, 400, 400), &["r"]),
            false,
        ),
        (
            metal("a", (0, 0, 400, 400), &[]),
            metal("b", (0, 0, 400, 400), &[]),
            false,
        ),
        // One owner also joins its shapes across facing layers, even
        // with distinct net labels; contact/tap has a real spacing rule.
        (
            fixed_box("same", "contact", "a", (0, 0, 400, 400), &[]),
            fixed_box("same", "tap", "b", (0, 0, 400, 400), &[]),
            true,
        ),
    ] {
        for pair in [[a.clone(), b.clone()], [b, a]] {
            let found = scene.proof(&pair, &[]);
            // Coincident rectangles have no gap to fill, and cannot be
            // separated. Only an explicit conductor identity permits them.
            assert_eq!(
                names(&found),
                optional_lack(!joined, named_lack(&pair[0].owner, "m1", &pair[1].owner))
            );
            if !joined {
                assert!(matches!(&found[0].1, Lacking::Unseparated(u) if u.one_net));
            }
        }
    }
    let space = scene.tech.space("m2", None).unwrap();
    for gap in [space - scene.tech.grid(), space] {
        let a = fixed_box("a", "m2", "a", (0, 0, 400, 400), &[]);
        let b = fixed_box("b", "m2", "b", (400 + gap, 0, 800 + gap, 400), &[]);
        let found = scene.proof(&[a, b], &[]);
        assert_eq!(
            names(&found),
            optional_lack(gap < space, named_lack("a", "m2", "b"))
        );
        if gap < space {
            assert!(matches!(&found[0].1, Lacking::Unseparated(u) if !u.one_net));
        }
    }
}

#[test]
fn a_native_point_contact_reports_space_and_width_against_its_holder() {
    for (pdk, layer) in [("sky130A", "m1"), ("gf180mcuD", "m5")] {
        let mut scene = Physical::new(pdk);
        scene.graph.nodes.push(pin("p", "p", NativeArea::OFF));
        scene.terminals.insert(
            "p".into(),
            Shape::new(layer, Rect::new(1100, 1100, 1300, 1300), "n"),
        );
        let native = Rect::new(1000, 1000, 2000, 2000);
        scene.base.push(Shape::new(layer, native, "n"));
        scene.objects.insert("native".into(), Object::of(native));
        let route = fixed_box("route", layer, "n", (0, 0, 1000, 1000), &["p"]);
        let found = scene.proof(&[route], &[]);
        // The union meets only at (1000,1000): exterior space and interior
        // width are both zero. Native membership avoids a separate spacing
        // lack; both corner diagnostics must name the native holder.
        let expected: Vec<_> = [
            (CornerKind::Space, scene.tech.space(layer, None).unwrap()),
            (CornerKind::Width, scene.tech.width(layer).unwrap()),
        ]
        .into_iter()
        .map(|(kind, figure)| {
            (
                named_lack("route", layer, "native"),
                Lacking::Corner(Corner {
                    first: "route".into(),
                    second: "native".into(),
                    layer: layer.into(),
                    net: "n".into(),
                    distance: 0,
                    kind,
                    figure,
                }),
            )
        })
        .collect();
        assert_eq!(found, expected, "{pdk} {layer}");
    }
}

fn optional_lack(lacking: bool, lack: Lack) -> Vec<Lack> {
    std::iter::once(lack).filter(|_| lacking).collect()
}

/// Two pads on one conductor; the lower square fixes the geometric origin.
fn joined_pair(r: (i64, i64, i64, i64)) -> Vec<Footprint> {
    vec![
        metal("u", (0, 0, 1000, 1000), &["j"]),
        metal("v", r, &["j"]),
    ]
}

/// A within of `item` in `object`, named `c`, labelled `label`.
fn within(item: &str, object: &str, label: &str) -> request_testing::graph::Within {
    request_testing::graph::Within {
        name: "c".into(),
        item: item.into(),
        object: object.into(),
        end: request_testing::graph::within::End::NEITHER.into(),
        label: label.into(),
        ..Default::default()
    }
}

#[test]
fn a_within_holds_a_via_or_a_segment_of_the_graph_within_an_object_of_the_placement() {
    // The hand-written first request's graph: pins pa and pb, vias v and
    // u at them and the segment w between them; its objects row.upper and
    // R1.a. A within holds an item's own shapes, which a via's pads and a
    // segment's wire are, within an object, whose box the rows place.
    let with = |withins: Vec<request_testing::graph::Within>, edit: Edit| {
        let mut m = first("sky130A");
        edit(&mut m);
        graph(&mut m).withins = withins;
        checked_text(&m)
    };
    let mut second = within("w", "R1.a", "");
    second.name = "d".into();
    let taken = with(vec![within("v", "row.upper", ""), second], |_| {});
    assert_eq!(taken, checked_text(&first("sky130A")));
    // A pin's shapes are what lands on it; an object's name and one of
    // nothing name no item of the graph. A check against every name, or
    // every node's, would take one of them. Unlabelled, the refusal
    // names the within `within <name>`.
    for item in ["pa", "row.upper", "nothing"] {
        assert_eq!(
            with(vec![within(item, "row.upper", "")], |_| {}),
            format!(
                "refused: within c: {item} is no via or segment of the graph, which a within holds"
            )
        );
    }
    // A boundary has no shape of its own: one that ends a segment at the
    // cell's left edge, which the ends' check takes.
    let edge: Edit = |m| {
        let g = graph(m);
        g.nodes.push(boundary("e", "m1", Side::LEFT));
        g.segments
            .push(segment("b1", "m1", "pa", "e", LEFT, 0, false));
    };
    assert_eq!(
        with(vec![within("e", "row.upper", "")], edge),
        "refused: within c: e is no via or segment of the graph, which a within holds"
    );
    // The object is the placement's: a node's name, or none, is refused,
    // by the within's label where it has one.
    for object in ["v", "R2"] {
        assert_eq!(
            with(vec![within("v", object, "v in its band")], |_| {}),
            format!("refused: v in its band: {object} is no object of the placement")
        );
    }
    // Of a within's item and object, the item first; of two withins, the
    // first in the graph's order.
    // A within's name, which its rows name as their source, is refused
    // empty, before its item, which here is no via or segment either; a
    // `$` in it is no matter, as it is no variable of the solve's.
    let mut nameless = within("pa", "row.upper", "");
    nameless.name = String::new();
    assert_eq!(
        with(vec![nameless], |_| {}),
        "refused: within '': withins need nonempty names, which their rows name as their source"
    );
    let mut dollar = within("v", "row.upper", "");
    dollar.name = "$c".into();
    assert_eq!(with(vec![dollar], |_| {}), checked_text(&first("sky130A")));
    let mut second = within("pa", "R3", "");
    second.name = "d".into();
    assert_eq!(
        with(vec![within("w", "R2", ""), second], |_| {}),
        "refused: within c: R2 is no object of the placement"
    );
    assert_eq!(
        with(vec![within("pa", "R2", "")], |_| {}),
        "refused: within c: pa is no via or segment of the graph, which a within holds"
    );
    // After the boundaries' check, and before the nets'. A boundary that
    // its segment runs away from is refused first; pins of two nets in one
    // component after a within of a pin.
    let backwards: Edit = |m| {
        let g = graph(m);
        g.nodes.push(boundary("e", "m1", Side::RIGHT));
        g.segments
            .push(segment("b1", "m1", "pa", "e", LEFT, 0, false));
    };
    assert_eq!(
        with(vec![within("pa", "row.upper", "")], backwards),
        "refused: e: a boundary ends one segment, which runs right to it, at the cell's right edge"
    );
    let two_nets: Edit = |m| {
        m.pins[1].shape.get_or_insert_default().net = "y".into();
    };
    let nets = with(vec![], two_nets);
    assert!(
        nets.ends_with("graph component needs terminals on exactly one named net, or none and exports on one, got ['x', 'y']"),
        "{nets}"
    );
    assert_eq!(
        with(vec![within("pa", "row.upper", "")], two_nets),
        "refused: within c: pa is no via or segment of the graph, which a within holds"
    );
}

#[test]
fn a_within_by_its_points_is_refused_at_an_end_or_on_layers() {
    // The hand-written first request's graph, as above. A within by its
    // points of the via v or the segment w is taken, as one of their
    // shapes is: it holds their points, and the passes state them.
    let with = |w: request_testing::graph::Within| {
        let mut m = first("sky130A");
        graph(&mut m).withins = vec![w];
        checked_text(&m)
    };
    let points = |item: &str, label: &str| request_testing::graph::Within {
        points: true,
        ..within(item, "row.upper", label)
    };
    for item in ["v", "w"] {
        assert_eq!(with(points(item, "")), checked_text(&first("sky130A")));
    }
    // At an end, LEFT or RIGHT, which no client asks: a point flush with
    // the edge would put half its item past it. On layers: a point has
    // none, and the within holds no shape whose layer they would choose.
    // Each refusal names the within by its label, else by its name; a
    // check that refused one end alone, or no layers, would take one.
    for (end, side) in [
        (request_testing::graph::within::End::LEFT, "left"),
        (request_testing::graph::within::End::RIGHT, "right"),
    ] {
        let mut at_end = points("v", "v in its band");
        at_end.end = end.into();
        assert_eq!(
            with(at_end),
            format!(
                "refused: v in its band: a within by its points takes no end, {side}, as a \
                 point flush with row.upper's {side} edge would put half of v past it"
            )
        );
    }
    let mut on_layers = points("w", "");
    on_layers.layers = vec!["m1".into(), "m2".into()];
    assert_eq!(
        with(on_layers.clone()),
        "refused: within c: a within by its points names no layers, m1, m2, as it holds no \
         shape whose layer they would choose"
    );
    // After the empty name, which comes first of a within's refusals;
    // before its item's and its object's, and of both an end and layers,
    // the end. A pin, pa, is no item, and R2 no object.
    let mut nameless = on_layers.clone();
    nameless.name = String::new();
    assert_eq!(
        with(nameless),
        "refused: within '': withins need nonempty names, which their rows name as their source"
    );
    let mut of_a_pin = points("pa", "");
    of_a_pin.object = "R2".into();
    of_a_pin.layers = vec!["m1".into()];
    of_a_pin.end = request_testing::graph::within::End::RIGHT.into();
    assert_eq!(
        with(of_a_pin.clone()),
        "refused: within c: a within by its points takes no end, right, as a point flush with \
         R2's right edge would put half of pa past it"
    );
    of_a_pin.end = request_testing::graph::within::End::NEITHER.into();
    assert_eq!(
        with(of_a_pin),
        "refused: within c: a within by its points names no layers, m1, as it holds no shape \
         whose layer they would choose"
    );
    // Without `points`, an end and layers are a within of the item's
    // shapes, which the reading takes.
    let mut shapes = on_layers;
    shapes.points = false;
    shapes.end = request_testing::graph::within::End::LEFT.into();
    assert_eq!(with(shapes), checked_text(&first("sky130A")));
}

#[test]
fn a_within_holds_a_junction_by_its_point_alone() {
    // The hand-written first request's graph, its segment w split at a
    // junction j on w's layer, which the reading takes unheld. A junction
    // has a point, which a within by its points holds as a via's; its
    // shapes are those of the vias and the wires' ends that stand at it,
    // so a within of its shapes is refused. A check that took a junction
    // either way, or refused it either way, would fail one of the two.
    let split = |withins: Vec<request_testing::graph::Within>| {
        let mut m = first("sky130A");
        let g = graph(&mut m);
        let w = g
            .segments
            .iter_mut()
            .find(|s| s.name == "w")
            .expect("the segment w");
        let mut rest = w.clone();
        let layer = w.layer.clone();
        w.end = "j".into();
        rest.name = "w2".into();
        rest.start = "j".into();
        g.segments.push(rest);
        g.nodes.push(junction("j", &layer, false));
        g.withins = withins;
        checked_text(&m)
    };
    let unheld = split(vec![]);
    assert!(!unheld.starts_with("refused"), "{unheld}");
    let points = |item: &str| request_testing::graph::Within {
        points: true,
        ..within(item, "row.upper", "")
    };
    assert_eq!(split(vec![points("j")]), unheld);
    assert_eq!(
        split(vec![within("j", "row.upper", "j in its band")]),
        "refused: j in its band: j is a junction, which only a within by its points holds, as \
         its shapes are those of the vias and the wires' ends that stand at it"
    );
    // By its points, a pin, pa, and a name of nothing are refused as
    // without them, in words that name the junction among what a within by
    // its points holds.
    for item in ["pa", "nothing"] {
        assert_eq!(
            split(vec![points(item)]),
            format!(
                "refused: within c: {item} is no via, junction or segment of the graph, which a \
                 within by its points holds"
            )
        );
    }
}

/// A distance of `first` and `second` at most `most` nm apart, named `d`,
/// labelled `label`.
fn distance(first: &str, second: &str, most: i64, label: &str) -> request_testing::graph::Distance {
    request_testing::graph::Distance {
        name: "d".into(),
        first: first.into(),
        second: second.into(),
        most,
        label: label.into(),
        ..Default::default()
    }
}

#[test]
fn a_distance_holds_two_vias_junctions_pins_or_vertical_segments_by_their_points() {
    // The hand-written first request's graph, its segment w, which runs
    // right, split at a junction j: pins pa and pb, vias v and u at them.
    // A distance of two vias, of a via and a junction, or of a pin and a
    // via or a junction, either way round, at 0 nm or more, is taken, and
    // checks as the graph without it does: its rows are the assembly's.
    let with = |distances: Vec<request_testing::graph::Distance>| {
        let mut m = first("sky130A");
        let g = graph(&mut m);
        let w = g
            .segments
            .iter_mut()
            .find(|s| s.name == "w")
            .expect("the segment w");
        let mut rest = w.clone();
        let layer = w.layer.clone();
        w.end = "j".into();
        rest.name = "w2".into();
        rest.start = "j".into();
        g.segments.push(rest);
        g.nodes.push(junction("j", &layer, false));
        g.distances = distances;
        checked_text(&m)
    };
    let unheld = with(vec![]);
    assert!(!unheld.starts_with("refused"), "{unheld}");
    assert_eq!(with(vec![distance("v", "u", 0, "")]), unheld);
    assert_eq!(with(vec![distance("j", "v", 340, "")]), unheld);
    assert_eq!(with(vec![distance("pa", "u", 340, "")]), unheld);
    assert_eq!(with(vec![distance("j", "pb", 0, "")]), unheld);
    // A horizontal segment's two points span x, so that no one x stands
    // for it, and a name of nothing names no item, nor does an object's,
    // row.upper. Each is refused, the first item before the second, by the
    // distance's label where it has one, else by its name. A check that
    // took every segment, or every name, would take one of them.
    assert_eq!(
        with(vec![distance("v", "w", 340, "")]),
        "refused: distance d: w is a horizontal segment, whose two points span x, where a \
         distance holds a vertical one by its x"
    );
    for item in ["row.upper", "nothing"] {
        assert_eq!(
            with(vec![distance(item, "w", 340, "most_gap(a, b, 340)")]),
            format!(
                "refused: most_gap(a, b, 340): {item} is no via, junction, pin or vertical \
                 segment of the graph, which a distance holds by its point"
            )
        );
    }
    // A pin is taken as the first item, so that the second's refusal is
    // the one named.
    assert_eq!(
        with(vec![distance("pa", "w", 340, "")]),
        "refused: distance d: w is a horizontal segment, whose two points span x, where a \
         distance holds a vertical one by its x"
    );
    // Under 0 nm no two points meet it; an item at a distance from itself
    // states nothing. Each comes before the items' kinds, the distance
    // under 0 first; an empty name, its rows' source, before everything.
    assert_eq!(
        with(vec![distance("pa", "pa", -5, "")]),
        "refused: distance d: at most -5 nm apart, under 0, which no two points meet"
    );
    assert_eq!(
        with(vec![distance("pa", "pa", 0, "")]),
        "refused: distance d: holds pa at a distance from itself, which states nothing"
    );
    let mut nameless = distance("pa", "pa", -5, "");
    nameless.name = String::new();
    assert_eq!(
        with(vec![nameless]),
        "refused: distance '': distances need nonempty names, which their rows name as their \
         source"
    );
    // Of two distances, the first in the graph's order; after the withins.
    let mut second = distance("v", "nothing", 0, "");
    second.name = "e".into();
    assert_eq!(
        with(vec![distance("v", "w", 0, ""), second]),
        "refused: distance d: w is a horizontal segment, whose two points span x, where a \
         distance holds a vertical one by its x"
    );
    let mut m = first("sky130A");
    let g = graph(&mut m);
    g.withins = vec![within("pa", "row.upper", "")];
    g.distances = vec![distance("pa", "pa", -5, "")];
    assert_eq!(
        checked_text(&m),
        "refused: within c: pa is no via or segment of the graph, which a within holds"
    );
}

/// `distance`'s, across y (`Distance.across_y`).
fn across_y(first: &str, second: &str, most: i64, label: &str) -> request_testing::graph::Distance {
    request_testing::graph::Distance {
        across_y: true,
        ..distance(first, second, most, label)
    }
}

#[test]
fn a_distance_across_y_holds_two_vias_junctions_pins_or_horizontal_segments_by_their_points() {
    // The first request's graph as above, w split at j, both of its pieces
    // running right. Across y, a distance of two vias, of a via and a
    // junction, or of a pin and a via or a junction, is taken as across x,
    // and so is a horizontal segment, whose two ends share a y, of either
    // piece, against a via or the other piece: each checks as the graph
    // without it does.
    let with = |distances: Vec<request_testing::graph::Distance>| {
        let mut m = first("sky130A");
        let g = graph(&mut m);
        let w = g
            .segments
            .iter_mut()
            .find(|s| s.name == "w")
            .expect("the segment w");
        let mut rest = w.clone();
        let layer = w.layer.clone();
        w.end = "j".into();
        rest.name = "w2".into();
        rest.start = "j".into();
        g.segments.push(rest);
        g.nodes.push(junction("j", &layer, false));
        g.distances = distances;
        checked_text(&m)
    };
    let unheld = with(vec![]);
    assert!(!unheld.starts_with("refused"), "{unheld}");
    for (first, second, most) in [
        ("v", "u", 0),
        ("j", "v", 340),
        ("pa", "u", 340),
        ("j", "pb", 0),
        ("v", "w", 340),
        ("w", "w2", 0),
        ("pa", "w2", 340),
    ] {
        assert_eq!(
            with(vec![across_y(first, second, most, "")]),
            unheld,
            "{first} and {second}"
        );
    }
    // Unset, the same distance of a horizontal segment is across x, which
    // refuses it: a message that leaves the field out reads as before.
    assert_eq!(
        with(vec![distance("v", "w", 340, "")]),
        "refused: distance d: w is a horizontal segment, whose two points span x, where a \
         distance holds a vertical one by its x"
    );
    // A name of nothing, or an object's, names no item across y either,
    // refused by the label where it has one, in the words of its axis.
    for item in ["row.upper", "nothing"] {
        assert_eq!(
            with(vec![across_y(item, "w", 340, "most_gap(a, b, 340)")]),
            format!(
                "refused: most_gap(a, b, 340): {item} is no via, junction, pin or horizontal \
                 segment of the graph, which a distance across y holds by its point"
            )
        );
    }
    // Under 0 nm, one item twice and an empty name are refused as across
    // x, before the items' kinds.
    assert_eq!(
        with(vec![across_y("pa", "pa", -5, "")]),
        "refused: distance d: at most -5 nm apart, under 0, which no two points meet"
    );
    assert_eq!(
        with(vec![across_y("w", "w", 0, "")]),
        "refused: distance d: holds w at a distance from itself, which states nothing"
    );
    let mut nameless = across_y("pa", "w", 0, "");
    nameless.name = String::new();
    assert_eq!(
        with(vec![nameless]),
        "refused: distance '': distances need nonempty names, which their rows name as their \
         source"
    );
}

#[test]
fn a_distance_across_y_refuses_a_vertical_segment_and_a_boundary() {
    // X2's upright rail continued up to the boundary e at the cell's top,
    // by the vertical segment c from the pin r. Across y, c's two points
    // span y, so that no one y stands for it: refused, either way round,
    // where the pin is taken; across x, c is taken. The boundary is refused
    // on both axes. A check that read every segment as across x would take
    // c; one that read every segment as across y would refuse it across x.
    let mut m = first("sky130A");
    cell_continued(&mut m, "cells.X2.vss", Side::TOP, UP);
    let unheld = checked_text(&m);
    assert!(!unheld.starts_with("refused"), "{unheld}");
    for (first, second) in [("r", "c"), ("c", "r")] {
        let mut held = m.clone();
        graph(&mut held).distances = vec![across_y(first, second, 340, "")];
        assert_eq!(
            checked_text(&held),
            "refused: distance d: c is a vertical segment, whose two points span y, where a \
             distance across y holds a horizontal one by its y",
            "{first} and {second}"
        );
        graph(&mut held).distances = vec![distance(first, second, 340, "")];
        assert_eq!(checked_text(&held), unheld, "{first} and {second}");
    }
    for (first, second) in [("r", "e"), ("e", "r")] {
        let mut held = m.clone();
        graph(&mut held).distances = vec![across_y(first, second, 340, "")];
        assert_eq!(
            checked_text(&held),
            "refused: distance d: e is no via, junction, pin or horizontal segment of the \
             graph, which a distance across y holds by its point",
            "{first} and {second}"
        );
    }
    // X1's rail continued left, by a horizontal c: taken across y.
    let mut m = first("sky130A");
    cell_continued(&mut m, "cells.X1.vss", Side::LEFT, LEFT);
    let unheld = checked_text(&m);
    graph(&mut m).distances = vec![across_y("r", "c", 340, "")];
    assert_eq!(checked_text(&m), unheld);
}

#[test]
fn a_distance_refuses_a_boundary_and_takes_a_pin() {
    // A cell's rail continued from its pin r to the boundary e at the
    // cell's left edge. A boundary's point stands at the cell's edge,
    // which no client holds by its point: refused, either way round, where
    // the pin beside it is taken. A check that took every node would take
    // it.
    let mut m = first("sky130A");
    cell_continued(&mut m, "cells.X1.vss", Side::LEFT, LEFT);
    let unheld = checked_text(&m);
    assert!(!unheld.starts_with("refused"), "{unheld}");
    for (first, second) in [("r", "e"), ("e", "r")] {
        let mut held = m.clone();
        graph(&mut held).distances = vec![distance(first, second, 340, "")];
        assert_eq!(
            checked_text(&held),
            "refused: distance d: e is no via, junction, pin or vertical segment of the \
             graph, which a distance holds by its point",
            "{first} and {second}"
        );
    }
}

#[test]
fn an_objects_own_space_may_be_on_a_cut_that_it_stands_for() {
    // A row of cells' bound keeps a via's cut the space that a cell's
    // shape on another layer asks of it (rows/instances.rs's
    // `bound_spaces`), as a MIM top plate asks via3 0.4 um on sky130A: a
    // space of its own on a cut is accepted as on a metal; on a cut that
    // the object doesn't stand for, refused as on a metal.
    let mut m = first("sky130A");
    keep(&mut m, "via3", 400);
    let text = checked_text(&m);
    assert!(!text.starts_with("refused"), "{text}");
    let mut m = first("sky130A");
    let mut o = object("keep", rect(0, 0, 10, 10));
    o.layers = vec!["m3".into(), "via2".into()];
    o.spaces.push(placed_rust_proto::ledare::rows::Space {
        layer: "via3".into(),
        nm: 400,
        ..Default::default()
    });
    objects(&mut m).push(o);
    assert_eq!(
        checked_text(&m),
        "refused: keep: a space of its own is on a layer that it stands for, in nonnegative nm \
         (positive only on metals and cuts), not 400 on via3"
    );
}

/// `m`'s graph emptied, with the row of MIM cells (testdata/mim_cells.txtpb)
/// as its rows, and `nodes` and `segments` as its own.
fn on_mim_cells(
    m: &mut lowering::Request,
    nodes: Vec<request_testing::graph::Node>,
    segments: Vec<request_testing::graph::Segment>,
) {
    request_testing::with_mim_cells(m);
    let g = graph(m);
    g.nodes = nodes;
    g.segments = segments;
    g.orders.clear();
    g.exports.clear();
    g.correspondences.clear();
    g.accesses.clear();
    g.spacings.clear();
    g.widths.clear();
    g.same_metals.clear();
    g.withins.clear();
}

#[test]
fn a_via_is_refused_where_it_draws_a_cut_that_its_pins_contact_refuses() {
    // The row of MIM cells (testdata/mim_cells.txtpb): X1's pin b on its
    // bottom plate's m4 refuses via3 (MIMTM.10), on its metal and on the
    // routing's m4 joined to it; t, the m5 over its top plate, refuses
    // via4. A via at b from m3 up, at a junction of m4 that a wire of m4
    // from b reaches, as a wire taking the plate on beside the cell, or a
    // stack from m2 to m5 there, which draws via3 under its m4 pad, is
    // refused, at the route's source, in the words of the via, the pin
    // and the contact's why; a via at b up to m5, which draws via4 alone,
    // and a stack from m3 to m5 at a junction of m5 that a wire from that
    // via reaches, its m4 pad on no metal of m4 joined to b, are not, nor a
    // via from m4 at t's m5 up to nothing, as none stands there: a via down
    // from t to m4 draws via4 and is refused.
    use request_testing::graph::segment::Direction;
    let b = || pin("pb", "caps.X1.b", NativeArea::OFF);
    let t = || pin("pt", "caps.X1.t", NativeArea::OFF);
    let seg = |name: &str, layer: &str, from: &str, to: &str, way: Direction| {
        segment(name, layer, from, to, way, 0, false)
    };
    let text = |nodes: Vec<request_testing::graph::Node>,
                segments: Vec<request_testing::graph::Segment>| {
        let mut m = first("gf180mcuD");
        on_mim_cells(&mut m, nodes, segments);
        checked_text(&m)
    };
    let bottom = "its metal is of X1's MIM capacitor's bottom plate, on m4, which gf180mcuD's \
                  decks reach from above alone: no via3 on it (MIMTM.10)";
    assert_eq!(
        text(vec![b(), via("v", "m3", "m4", Some("pb"), None)], vec![]),
        format!(
            "refused: v: draws via3, joined on m4 to pb, a pin of caps.X1.b, on whose metal no \
             via draws via3: {bottom}"
        )
    );
    for (bottom_layer, top_layer) in [("m3", "m4"), ("m2", "m5")] {
        assert_eq!(
            text(
                vec![
                    b(),
                    junction("j", "m4", false),
                    via("v", bottom_layer, top_layer, Some("j"), None),
                ],
                vec![seg("w", "m4", "pb", "j", RIGHT)],
            ),
            format!(
                "refused: v: draws via3, joined on m4 to pb, a pin of caps.X1.b, on whose metal \
                 no via draws via3: {bottom}"
            )
        );
    }
    for (nodes, segments) in [
        (vec![b(), via("v", "m4", "m5", Some("pb"), None)], vec![]),
        (
            vec![
                b(),
                via("up", "m4", "m5", Some("pb"), None),
                junction("j", "m5", false),
                via("v", "m3", "m5", Some("j"), None),
            ],
            vec![seg("w", "m5", "up", "j", RIGHT)],
        ),
    ] {
        let found = text(nodes, segments);
        assert!(!found.starts_with("refused"), "{found}");
    }
    assert_eq!(
        text(vec![t(), via("v", "m4", "m5", Some("pt"), None)], vec![]),
        "refused: v: draws via4, joined on m5 to pt, a pin of caps.X1.t, on whose metal no via \
         draws via4: X1's capm stands 0 um from its metal, where capm asks 0.4 um of via4 \
         (rows/seams.rs)"
    );
    // A contact that refuses what is no cut of the rules is refused first.
    let mut m = first("gf180mcuD");
    on_mim_cells(&mut m, vec![b()], vec![]);
    let rows = m
        .placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default();
    rows.rows[0].contacts[1].no_cuts[0].cut = "via9".into();
    assert_eq!(
        checked_text(&m),
        "refused: contact 'caps.X1.b': refuses 'via9' at its pin, which is no cut of gf180mcuD's"
    );
}

#[test]
fn an_objects_joints_are_its_own_pieces_pins_and_their_accesses_landings() {
    // A pin p on m3 of x, its metal 0 to 400, an access from it whose
    // landing is L, and m3 of x drawn before 2000 to 2400, which touches
    // nothing of p's. An object of x on m3 at p's metal joins p and L; one
    // at the other m3, of x on m3 too but of another piece, joins neither,
    // where every piece of the net on the layer has the landing of an access
    // from a pin of it among its joints (`native_joints`): the proof takes a
    // route as one conductor with an object only where it joins its piece.
    // An object of x at 1000 to 1400, which touches nothing of p's, joins
    // p and L through a bar of x drawn before, 300 to 1100, that overlaps
    // both; one at 1500 to 1900, which a bar of y, 1300 to 1600, touches
    // and joins to that object, joins neither: another net's metal joins no
    // piece of x.
    use request_testing::graph::NativeAccess;
    let graph = request_testing::graph::Graph {
        nodes: vec![
            pin("p", "P", NativeArea::OFF),
            via("L", "m3", "m4", None, None),
        ],
        accesses: vec![NativeAccess {
            name: "access".into(),
            pin: "p".into(),
            landing: "L".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let at = |x0: i64| Rect::new(x0, 0, x0 + 400, 400);
    let mut terminals = Ordered::new();
    terminals.insert("p".to_string(), Shape::new("m3", at(0), "x"));
    let base = [
        Shape::new("m3", at(0), "x"),
        Shape::new("m3", at(2000), "x"),
        Shape::new("m3", Rect::new(300, 100, 1100, 300), "x"),
        Shape::new("m3", Rect::new(1300, 100, 1600, 300), "y"),
    ];
    let mut objects = Ordered::new();
    for (name, x0) in [
        ("near", 0),
        ("far", 2000),
        ("bridged", 1000),
        ("beyond", 1500),
    ] {
        let mut o = Object::of(at(x0));
        o.layers = vec!["m3".into()];
        o.net = "x".into();
        o.spaces.insert("m3".to_string(), 500);
        objects.insert(name.to_string(), o);
    }
    let found = object_joints(&graph, &terminals, &base, &objects);
    let joints = |name: &str| -> Vec<&str> {
        found
            .get(name)
            .expect("its joints")
            .iter()
            .map(String::as_str)
            .collect()
    };
    assert_eq!(joints("near"), ["L", "p"]);
    assert_eq!(joints("bridged"), ["L", "p"]);
    for name in ["far", "beyond"] {
        assert!(joints(name).is_empty(), "{name}: {:?}", joints(name));
    }
}

#[test]
fn one_conductor_zero_alloc_paths_cover_joins_continued_held_and_pieces() {
    let mut continued: ContinuedRuns = Ordered::new();
    continued.insert("cont_wire".to_string(), vec!["rail_src".to_string()]);
    let mut sources = Ordered::new();
    sources.insert("pin_rail".to_string(), "rail_src".to_string());
    sources.insert("pin_other".to_string(), "other_src".to_string());
    sources.insert("p1".to_string(), "cell.p1".to_string());
    sources.insert("p2".to_string(), "cell.p2".to_string());
    sources.insert("p3".to_string(), "cell.p3".to_string());
    let mut held: HeldRails = Ordered::new();
    held.insert(
        "held_via".to_string(),
        vec![("rail_src".to_string(), "m1".to_string())],
    );
    held.insert(
        "p1".to_string(),
        vec![("cell.p1".to_string(), "m2".to_string())],
    );
    held.insert(
        "p2".to_string(),
        vec![("cell.p2".to_string(), "m2".to_string())],
    );
    held.insert(
        "p3".to_string(),
        vec![("cell.p3".to_string(), "m2".to_string())],
    );
    let mut pieces: Ordered<String, usize> = Ordered::new();
    pieces.insert("p1".to_string(), 0);
    pieces.insert("p2".to_string(), 0);
    pieces.insert("p3".to_string(), 1);
    let rail_sides = RailSides::new();
    let check = |a: &Footprint, b: &Footprint| {
        one_conductor(a, b, &continued, &sources, &held, &pieces, &rail_sides)
    };
    // Shared join with asymmetric join-set sizes.
    let small_j = fixed_box("a", "m1", "n", (0, 0, 100, 100), &["j2"]);
    let big_j = fixed_box("b", "m1", "n", (0, 0, 100, 100), &["j0", "j1", "j2", "j3"]);
    assert!(check(&small_j, &big_j));
    assert!(check(&big_j, &small_j));
    // Continued wire joined to rail pin in both directions, rejected for wrong source.
    let cont = fixed_box("cont_wire", "m1", "n", (0, 0, 100, 100), &[]);
    let on_rail = fixed_box("seg", "m1", "n", (0, 0, 100, 100), &["pin_rail"]);
    let off_rail = fixed_box("seg", "m1", "n", (0, 0, 100, 100), &["pin_other"]);
    assert!(check(&cont, &on_rail));
    assert!(check(&on_rail, &cont));
    assert!(!check(&cont, &off_rail));
    // Held via matches on m1, not on m2.
    let hv_m1 = fixed_box("held_via", "m1", "n", (0, 0, 100, 100), &[]);
    let hv_m2 = fixed_box("held_via", "m2", "n", (0, 0, 100, 100), &[]);
    let on_rail_m2 = fixed_box("seg", "m2", "n", (0, 0, 100, 100), &["pin_rail"]);
    assert!(check(&hv_m1, &on_rail));
    assert!(check(&on_rail, &hv_m1));
    assert!(!check(&hv_m2, &on_rail_m2));
    // Piece connectivity on m2 (same piece joins, different piece or layer does not).
    let p1 = fixed_box("u", "m2", "n", (0, 0, 100, 100), &["p1"]);
    let p2 = fixed_box("v", "m2", "n", (500, 0, 600, 100), &["p2"]);
    let p3 = fixed_box("w", "m2", "n", (900, 0, 1000, 100), &["p3"]);
    let p1_m3 = fixed_box("u", "m3", "n", (0, 0, 100, 100), &["p1"]);
    let p2_m3 = fixed_box("v", "m3", "n", (500, 0, 600, 100), &["p2"]);
    assert!(check(&p1, &p2));
    assert!(check(&p2, &p1));
    assert!(!check(&p1, &p3));
    assert!(!check(&p1_m3, &p2_m3));
    // Different nets never join distinct owners.
    let net_a = fixed_box("u", "m2", "n1", (0, 0, 100, 100), &["p1"]);
    let net_b = fixed_box("v", "m2", "n2", (500, 0, 600, 100), &["p2"]);
    assert!(!check(&net_a, &net_b));
}

#[test]
fn separated_with_point_filters_directions_without_false_positives() {
    let mut c = Constraints::new(5, &[], metric::Native);
    let a = fixed_box("a", "m1", "x", (0, 0, 100, 100), &[]);
    let b_overlap = fixed_box("b", "m1", "y", (50, 50, 150, 150), &[]);
    let b_right = fixed_box("b", "m1", "y", (200, 0, 300, 100), &[]);
    let b_diag = fixed_box("b", "m1", "y", (200, 200, 300, 300), &[]);
    let r_a = Rect::new(0, 0, 100, 100);
    let r_overlap = Rect::new(50, 50, 150, 150);
    let r_right = Rect::new(200, 0, 300, 100);
    let r_diag = Rect::new(200, 200, 300, 300);
    // Overlapping boxes are unseparated with or without `at`.
    assert!(!separated(&mut c, &a, &b_overlap, 100, None).unwrap());
    assert!(!separated(&mut c, &a, &b_overlap, 100, Some((&r_a, &r_overlap))).unwrap());
    // Separated along x (and diagonally) holds both with and without `at`.
    assert!(separated(&mut c, &a, &b_right, 100, None).unwrap());
    assert!(separated(&mut c, &a, &b_right, 100, Some((&r_a, &r_right))).unwrap());
    assert!(separated(&mut c, &a, &b_diag, 100, Some((&r_a, &r_diag))).unwrap());
    // When `at` reports overlapping rectangles, `separated` checks 0 directions
    // even if footprints would otherwise be separated.
    assert!(!separated(&mut c, &a, &b_right, 100, Some((&r_a, &r_overlap))).unwrap());
}

#[test]
fn check_separation_clears_bottom_plate_statement_when_array_wins() {
    let tech = tech("sky130A");
    let a = fixed_box("va", "m1", "n", (0, 0, 100, 100), &[]);
    let b = fixed_box("vb", "m1", "n", (50, 0, 150, 100), &[]);
    let coordinates: HashMap<String, i128> = HashMap::from([("$zero".into(), 0)]);
    let at = |f: &Footprint| f.shape(&coordinates);
    let mut clustered = Clusters::default();
    clustered
        .pairs
        .insert(("m1".into(), BTreeSet::from(["va".into(), "vb".into()])));
    clustered.gaps.insert("m1".into(), (500, 500));

    // layer_space (140) < plate (300) < array (500): By::Array wins and must
    // NOT inherit the bottom plate's "whatever the net" statement.
    let mut c = Constraints::new(tech.grid(), &[], metric::Native);
    let lacks = check_separation(
        &tech,
        &mut c,
        &a,
        &b,
        &at,
        &Separation {
            clustered: Some(&clustered),
            plate: 300,
            ..Separation::default()
        },
    )
    .unwrap();
    assert_eq!(lacks.len(), 1);
    match &lacks[0].1 {
        Lacking::Unseparated(u) => {
            assert_eq!(u.by, By::Array);
            assert_eq!(u.gap, 500);
            assert_eq!(u.statement, "");
        }
        other => panic!("expected Unseparated, got {other:?}"),
    }

    // When plate (600) > array (500), By::BottomPlate wins and keeps the
    // same-net "whatever the net" statement.
    let lacks = check_separation(
        &tech,
        &mut c,
        &a,
        &b,
        &at,
        &Separation {
            clustered: Some(&clustered),
            plate: 600,
            ..Separation::default()
        },
    )
    .unwrap();
    assert_eq!(lacks.len(), 1);
    match &lacks[0].1 {
        Lacking::Unseparated(u) => {
            assert_eq!(u.by, By::BottomPlate);
            assert_eq!(u.gap, 600);
            assert_eq!(u.statement, "whatever the net");
        }
        other => panic!("expected Unseparated, got {other:?}"),
    }
}

#[test]
fn one_conductor_handles_large_disjoint_and_matching_join_sets() {
    let continued = Ordered::new();
    let mut sources = Ordered::new();
    let mut held = Ordered::new();
    let mut pieces: Ordered<String, usize> = Ordered::new();
    let mut joins_a: Vec<String> = Vec::new();
    let mut joins_b: Vec<String> = Vec::new();
    for i in 0..20_usize {
        let ja = format!("ja_{i}");
        let jb = format!("jb_{i}");
        sources.insert(ja.clone(), format!("src_{i}"));
        sources.insert(jb.clone(), format!("src_b_{i}"));
        held.insert(ja.clone(), vec![(format!("src_{i}"), "m2".to_string())]);
        held.insert(jb.clone(), vec![(format!("src_b_{i}"), "m2".to_string())]);
        pieces.insert(ja.clone(), i);
        pieces.insert(jb.clone(), 100 + i);
        joins_a.push(ja);
        joins_b.push(jb);
    }
    let refs_a: Vec<&str> = joins_a.iter().map(String::as_str).collect();
    let refs_b: Vec<&str> = joins_b.iter().map(String::as_str).collect();
    let fa = fixed_box("u", "m2", "n", (0, 0, 100, 100), &refs_a);
    let fb = fixed_box("v", "m2", "n", (500, 0, 600, 100), &refs_b);
    let rail_sides = RailSides::new();
    let check = |a: &Footprint, b: &Footprint| {
        one_conductor(a, b, &continued, &sources, &held, &pieces, &rail_sides)
    };
    // 20 disjoint eligible joins on both sides (> 8 threshold -> HashSet path).
    assert!(!check(&fa, &fb));
    assert!(!check(&fb, &fa));

    // Share one piece across the two large join sets.
    pieces.insert("jb_19".to_string(), 7);
    let check = |a: &Footprint, b: &Footprint| {
        one_conductor(a, b, &continued, &sources, &held, &pieces, &rail_sides)
    };
    assert!(check(&fa, &fb));
    assert!(check(&fb, &fa));

    // Wrong layer does not match even with a shared piece id.
    let fa_m3 = fixed_box("u", "m3", "n", (0, 0, 100, 100), &refs_a);
    let fb_m3 = fixed_box("v", "m3", "n", (500, 0, 600, 100), &refs_b);
    assert!(!check(&fa_m3, &fb_m3));

    // Asymmetric small (<= 8) vs large (> 8) join sets.
    let small_match = fixed_box("s", "m2", "n", (0, 0, 100, 100), &["ja_0", "ja_7", "ja_1"]);
    let small_disjoint = fixed_box("s", "m2", "n", (0, 0, 100, 100), &["ja_0", "ja_1", "ja_2"]);
    assert!(check(&small_match, &fb));
    assert!(check(&fb, &small_match));
    assert!(!check(&small_disjoint, &fb));

    // Large balanced interleaved join sets (exercises `BTreeSet::intersection`
    // linear merge in `shares_join`, including different-net pairs).
    let even_joins: Vec<String> = (0..64).map(|i| format!("j_{:03}", 2 * i)).collect();
    let odd_joins: Vec<String> = (0..64).map(|i| format!("j_{:03}", 2 * i + 1)).collect();
    let even_refs: Vec<&str> = even_joins.iter().map(String::as_str).collect();
    let odd_refs: Vec<&str> = odd_joins.iter().map(String::as_str).collect();
    let f_even = fixed_box("e", "m1", "net_a", (0, 0, 100, 100), &even_refs);
    let f_odd = fixed_box("o", "m1", "net_b", (200, 0, 300, 100), &odd_refs);
    assert!(!check(&f_even, &f_odd));
    let mut odd_with_match = odd_joins.clone();
    odd_with_match.push("j_064".to_string());
    let odd_match_refs: Vec<&str> = odd_with_match.iter().map(String::as_str).collect();
    let f_odd_match = fixed_box("o", "m1", "net_b", (200, 0, 300, 100), &odd_match_refs);
    assert!(check(&f_even, &f_odd_match));
    assert!(check(&f_odd_match, &f_even));

    // Large imbalanced (9:1) join sets: both disjoint ranges and interleaved
    // disjoint sets go through `BTreeSet::intersection` (> 2 joins).
    let small_9_1: Vec<String> = (0..16).map(|i| format!("r_{:04}", i * 9)).collect();
    let large_interleaved: Vec<String> = (0..144).map(|i| format!("r_{:04}", i * 9 + 1)).collect();
    let large_disjoint_range: Vec<String> = (0..144).map(|i| format!("z_{:04}", i)).collect();
    let s_refs: Vec<&str> = small_9_1.iter().map(String::as_str).collect();
    let li_refs: Vec<&str> = large_interleaved.iter().map(String::as_str).collect();
    let ld_refs: Vec<&str> = large_disjoint_range.iter().map(String::as_str).collect();
    let fs = fixed_box("s", "m1", "net_a", (0, 0, 100, 100), &s_refs);
    let fli = fixed_box("li", "m1", "net_b", (200, 0, 300, 100), &li_refs);
    let fld = fixed_box("ld", "m1", "net_b", (200, 0, 300, 100), &ld_refs);
    assert!(!check(&fs, &fli));
    assert!(!check(&fs, &fld));
    let mut large_match = large_interleaved.clone();
    large_match.push("r_0063".to_string());
    let lm_refs: Vec<&str> = large_match.iter().map(String::as_str).collect();
    let flm = fixed_box("lm", "m1", "net_b", (200, 0, 300, 100), &lm_refs);
    assert!(check(&fs, &flm));
}

#[test]
fn opposing_perpendicular_runs_on_a_rail_are_one_conductor_and_same_side_are_not() {
    // A horizontal tap rail on m1, 360 nm tall (-180 to 180) on gf180mcuD
    // (where m1 width is 230/240 nm and space is 230 nm, so two straps
    // cannot separate in y inside the rail). Two vertical runs entering from
    // opposite sides (above vs below) stay on opposite sides outside the
    // rail, with the rail's metal joining them and covering any gap between
    // their ends within it: one_conductor is true (for aligned 0 nm,
    // partially overlapping 100 nm, and horizontally facing 300 nm offsets,
    // and for a taller rail leaving a vertical gap inside the rail). Two
    // same-side straps face each other across air outside the rail and MUST
    // stay separated (one_conductor is false). A pass-through run, a
    // parallel run, another layer, another rail of the same net, and another
    // net are also false; a run bridging two rails opposes straps on the
    // opposite side of each.
    use request_testing::graph::segment::Direction::{DOWN, LEFT, UP};
    let mut m = first("gf180mcuD");
    rail_rows(&mut m, -180, 180);
    // Add a second tap row of the same net so cross-rail and bridging runs
    // can be tested against two distinct rails.
    let rail2 = request_testing::shape("m1", "vss", rect(-1000, 2000, 1000, 2360));
    let native_rows = m
        .placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default();
    native_rows.rows.push(placed_rust_proto::ledare::rows::Row {
        name: "tap2".into(),
        envelope: buffa::MessageField::some(rect(-1000, 2000, 1000, 2360)),
        rail: buffa::MessageField::some(placed_rust_proto::ledare::rows::Contact {
            name: "tap2.rail".into(),
            shape: buffa::MessageField::some(rail2.clone()),
            region: buffa::MessageField::some(rect(-1000, 2000, 1000, 2360)),
            kind: buffa::EnumValue::from(placed_rust_proto::ledare::rows::contact::Kind::RAIL),
            ..Default::default()
        }),
        ..Default::default()
    });
    native_rows.least.push(0);
    native_rows
        .stated
        .push(placed_rust_proto::ledare::rows::Gap {
            gap: Some(placed_rust_proto::ledare::rows::__buffa::oneof::gap::Gap::Nm(0)),
            ..Default::default()
        });
    let req = request(&m);
    let rail_rect = Rect::new(-1000, -180, 1000, 180);
    let rail2_rect = Rect::new(-1000, 2000, 1000, 2360);
    let mut scene = Physical::new("gf180mcuD");
    scene.base.push(Shape::new("m1", rail_rect, "vss"));
    scene.base.push(Shape::new("m1", rail2_rect, "vss"));

    let rail_pins = [
        ("r_top1", "tap.rail", rail_rect),
        ("r_top2", "tap.rail", rail_rect),
        ("r_bot1", "tap.rail", rail_rect),
        ("r_bot2", "tap.rail", rail_rect),
        ("r_via", "tap.rail", rail_rect),
        ("r_mid", "tap.rail", rail_rect),
        ("r_par", "tap.rail", rail_rect),
        ("r_in1", "tap.rail", rail_rect),
        ("r_in2", "tap.rail", rail_rect),
        ("r_br1", "tap.rail", rail_rect),
        ("r_br2", "tap2.rail", rail2_rect),
        ("r2_top", "tap2.rail", rail2_rect),
        ("r2_bot", "tap2.rail", rail2_rect),
    ];
    for (p, src, r) in rail_pins {
        scene.graph.nodes.push(pin(p, src, NativeArea::OFF));
        scene.terminals.insert(p.into(), Shape::new("m1", r, "vss"));
        scene.sources.insert(p.into(), src.into());
    }
    scene.graph.nodes.extend([
        via("v_rail", "m1", "m2", Some("r_via"), None),
        junction("j_top", "m1", false),
        junction("j_bot", "m1", false),
        junction("j_mid", "m1", false),
        junction("j_out", "m1", false),
        junction("j_m2", "m2", false),
    ]);

    // Canonicalized runs (each turned UP/RIGHT as `straight_runs::chained`
    // gives them) plus raw DOWN/LEFT single segments to exercise both paths.
    let runs: Vec<Vec<request_testing::graph::Segment>> = vec![
        // Entering tap.rail from above (DOWN authored as c -> r_top1)
        vec![segment("s_top1", "m1", "j_top", "r_top1", DOWN, 240, false)],
        // Entering tap.rail from above (UP from r_top2 -> j_top)
        vec![segment("s_top2", "m1", "r_top2", "j_top", UP, 240, false)],
        // Entering tap.rail from below (UP authored as j_bot -> r_bot1)
        vec![segment("s_bot1", "m1", "j_bot", "r_bot1", UP, 240, false)],
        // Entering tap.rail from below (DOWN from r_bot2 -> j_bot)
        vec![segment("s_bot2", "m1", "r_bot2", "j_bot", DOWN, 240, false)],
        // Entering tap.rail from above through a via at r_via (multi-segment)
        vec![
            segment("s_via", "m1", "v_rail", "j_mid", UP, 240, false),
            segment("s_via_hi", "m1", "j_mid", "j_top", UP, 240, false),
        ],
        // On m2 at v_rail (wrong layer for tap.rail)
        vec![segment("s_m2", "m2", "v_rail", "j_m2", UP, 280, false)],
        // Passing THROUGH r_mid on tap.rail (interior point only)
        vec![
            segment("s_thru", "m1", "j_bot", "r_mid", UP, 240, false),
            segment("s_thru_hi", "m1", "r_mid", "j_top", UP, 240, false),
        ],
        // Parallel (horizontal, non-continuing) run from r_par
        vec![segment("s_par", "m1", "r_par", "j_out", RIGHT, 240, false)],
        // Parallel (horizontal, non-continuing) run going LEFT from r_par
        vec![segment("s_par_l", "m1", "r_par", "j_out", LEFT, 240, false)],
        // Vertical run with BOTH ends on tap.rail
        vec![segment("s_in", "m1", "r_in1", "r_in2", UP, 240, false)],
        // Vertical run bridging tap.rail (low) -> tap2.rail (high)
        vec![segment("s_bridge", "m1", "r_br1", "r_br2", UP, 240, false)],
        // Straps on tap2.rail from above and below
        vec![segment("s2_top", "m1", "r2_top", "j_top", UP, 240, false)],
        vec![segment("s2_bot", "m1", "j_bot", "r2_bot", UP, 240, false)],
    ];
    scene.rail_sides = rail_sides(
        &req,
        &scene.graph,
        &runs,
        &scene.terminals,
        &scene.sources,
        &scene.tech,
    );
    scene.held = held(
        &req,
        &scene.graph,
        &scene.terminals,
        &scene.sources,
        &[],
        &scene.continued,
    );

    let fp = |owner: &str, layer: &str, net: &str, r: (i64, i64, i64, i64), joins: &[&str]| {
        fixed_box(owner, layer, net, r, joins)
    };
    let top1 = fp("s_top1", "m1", "vss", (0, -60, 240, 800), &["r_top1"]);
    let top2 = fp("s_top2", "m1", "vss", (100, -60, 340, 800), &["r_top2"]);
    let bot1_aligned = fp("s_bot1", "m1", "vss", (0, -800, 240, 60), &["r_bot1"]);
    let bot1_off100 = fp("s_bot1", "m1", "vss", (100, -800, 340, 60), &["r_bot1"]);
    let bot1_off300 = fp("s_bot1", "m1", "vss", (300, -800, 540, 60), &["r_bot1"]);
    let bot2 = fp("s_bot2", "m1", "vss", (100, -800, 340, 60), &["r_bot2"]);
    let via_top = fp("s_via", "m1", "vss", (0, -60, 240, 800), &["r_via"]);
    let m2_top = fp("s_m2", "m2", "vss", (0, -60, 280, 800), &["r_via"]);
    let m2_bot = fp("s_bot1", "m2", "vss", (0, -800, 280, 60), &["r_bot1"]);
    let thru = fp("s_thru", "m1", "vss", (0, -800, 240, 800), &["r_mid"]);
    let par = fp("s_par", "m1", "vss", (0, -120, 1400, 120), &["r_par"]);
    let par_l = fp("s_par_l", "m1", "vss", (-1400, -120, 0, 120), &["r_par"]);
    let inside = fp(
        "s_in",
        "m1",
        "vss",
        (0, -180, 240, 180),
        &["r_in1", "r_in2"],
    );
    let bridge = fp(
        "s_bridge",
        "m1",
        "vss",
        (0, -60, 240, 2240),
        &["r_br1", "r_br2"],
    );
    let r2_top = fp("s2_top", "m1", "vss", (0, 2120, 240, 2800), &["r2_top"]);
    let r2_bot = fp("s2_bot", "m1", "vss", (0, 1400, 240, 2240), &["r2_bot"]);
    let other_net = fp("s_bot1", "m1", "vdd", (0, -800, 240, 60), &["r_bot1"]);

    let pieces = scene.pieces();
    let continued_runs = scene.continued_runs();
    let is_one = |a: &Footprint, b: &Footprint| {
        one_conductor(
            a,
            b,
            &continued_runs,
            &scene.sources,
            &scene.held,
            &pieces,
            &scene.rail_sides,
        )
    };
    // Opposite sides of tap.rail (all authoring directions, via-at-rail end).
    assert!(is_one(&top1, &bot1_aligned));
    assert!(is_one(&bot1_aligned, &top1));
    assert!(is_one(&top2, &bot2));
    assert!(is_one(&via_top, &bot1_aligned));
    // Both ends inside tap.rail: one conductor with either side.
    assert!(is_one(&inside, &top1));
    assert!(is_one(&inside, &bot1_aligned));
    // Bridging run opposes straps on the far side of each rail, not the same side.
    assert!(is_one(&bridge, &bot1_aligned));
    assert!(is_one(&bridge, &r2_top));
    assert!(!is_one(&bridge, &top1));
    assert!(!is_one(&bridge, &r2_bot));
    // Same-side straps on tap.rail MUST NOT be one_conductor!
    assert!(!is_one(&top1, &top2));
    assert!(!is_one(&bot1_aligned, &bot2));
    // Pass-through, parallel non-continuing, wrong layer, other rail, other net.
    assert!(!is_one(&thru, &top1));
    assert!(!is_one(&thru, &bot1_aligned));
    assert!(!is_one(&par, &top1));
    assert!(!is_one(&par, &bot1_aligned));
    assert!(!is_one(&par_l, &top1));
    assert!(!is_one(&m2_top, &m2_bot));
    assert!(!is_one(&top1, &r2_bot));
    assert!(!is_one(&top1, &other_net));

    // Full separation + unfilled + corners proof on the real rail geometry:
    // aligned (0 nm), partially overlapping (100 nm), and horizontally facing
    // (300 nm -> 60 nm gap covered by the rail) all pass with zero lacks.
    for bot in [&bot1_aligned, &bot1_off100, &bot1_off300] {
        assert_eq!(
            names(&scene.proof(&[top1.clone(), bot.clone()], &[])),
            vec![]
        );
    }
    // Opposing straps that leave a 20 nm vertical gap inside a 500 nm rail:
    // covered by the rail's metal, so zero lacks (no Unfilled lack).
    let mut tall = Physical::new("gf180mcuD");
    tall.base
        .push(Shape::new("m1", Rect::new(-1000, -250, 1000, 250), "vss"));
    tall.graph = scene.graph.clone();
    tall.terminals = scene.terminals.clone();
    tall.sources = scene.sources.clone();
    tall.rail_sides = scene.rail_sides.clone();
    let top_gap = fp("s_top1", "m1", "vss", (0, 10, 240, 800), &["r_top1"]);
    let bot_gap = fp("s_bot1", "m1", "vss", (0, -800, 240, -10), &["r_bot1"]);
    assert_eq!(names(&tall.proof(&[top_gap, bot_gap], &[])), vec![]);

    // Regression: two same-side straps on the rail within min_space MUST lack
    // separation in `proofs::lacks`.
    assert_eq!(
        names(&scene.proof(&[top1, top2], &[])),
        vec![named_lack("s_top1", "m1", "s_top2")]
    );
}

#[test]
fn opposing_horizontal_runs_on_an_upright_rail_are_one_conductor_and_same_side_are_not() {
    // A row of cells' upright rail pin on m3 (upright = true, 400 nm wide by
    // 2000 nm tall on sky130A, where m3 min_space is 300 nm and wide_space is
    // 400 nm, so 400 nm >= max(300, 400) while 400 < 2*300 + 300 = 900).
    // Opposing horizontal runs (from left vs from right) are one conductor
    // with zero lacks (aligned and offset in y); same-side horizontal runs
    // and vertical (parallel) runs are not.
    use request_testing::graph::segment::Direction::{DOWN, LEFT, UP};
    use request_testing::{request_pin, shape};
    let mut m = first("sky130A");
    let rail_rect = Rect::new(-200, -1000, 200, 1000);
    let rail_msg = shape("m3", "vss", rect(-200, -1000, 200, 1000));
    *m.placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default() = placed_rust_proto::ledare::rows::Rows {
        rows: vec![placed_rust_proto::ledare::rows::Row {
            name: "cells".into(),
            envelope: buffa::MessageField::some(rect(-200, -1000, 200, 1000)),
            contacts: vec![placed_rust_proto::ledare::rows::Contact {
                name: "cells.X.vss".into(),
                shape: buffa::MessageField::some(rail_msg.clone()),
                region: buffa::MessageField::some(rect(-200, -1000, 200, 1000)),
                kind: buffa::EnumValue::from(placed_rust_proto::ledare::rows::contact::Kind::RAIL),
                upright: true,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    m.pins.push(request_pin("cells.X.vss", rail_msg));
    let req = request(&m);
    let mut scene = Physical::new("sky130A");
    scene.base.push(Shape::new("m3", rail_rect, "vss"));
    for p in ["p_l1", "p_l2", "p_r1", "p_r2", "p_v1", "p_v2"] {
        scene
            .graph
            .nodes
            .push(pin(p, "cells.X.vss", NativeArea::OFF));
        scene
            .terminals
            .insert(p.into(), Shape::new("m3", rail_rect, "vss"));
        scene.sources.insert(p.into(), "cells.X.vss".into());
    }
    scene.graph.nodes.extend([
        junction("j_l", "m3", false),
        junction("j_r", "m3", false),
        junction("j_u", "m3", false),
    ]);
    let runs = vec![
        vec![segment("left1", "m3", "j_l", "p_l1", RIGHT, 300, false)],
        vec![segment("left2", "m3", "p_l2", "j_l", LEFT, 300, false)],
        vec![segment("right1", "m3", "j_r", "p_r1", LEFT, 300, false)],
        vec![segment("right2", "m3", "p_r2", "j_r", RIGHT, 300, false)],
        // Vertical runs are parallel to the upright rail: must not match.
        vec![segment("vert_u", "m3", "p_v1", "j_u", UP, 300, false)],
        vec![segment("vert_d", "m3", "j_u", "p_v2", DOWN, 300, false)],
    ];
    scene.rail_sides = rail_sides(
        &req,
        &scene.graph,
        &runs,
        &scene.terminals,
        &scene.sources,
        &scene.tech,
    );
    let fp = |owner: &str, r: (i64, i64, i64, i64), p: &str| fixed_box(owner, "m3", "vss", r, &[p]);
    let left1 = fp("left1", (-900, 0, 120, 300), "p_l1");
    let left2 = fp("left2", (-900, 100, 120, 400), "p_l2");
    let right1_aligned = fp("right1", (-120, 0, 900, 300), "p_r1");
    let right1_off100 = fp("right1", (-120, 100, 900, 400), "p_r1");
    let right2 = fp("right2", (-120, 0, 900, 300), "p_r2");
    let vert_u = fp("vert_u", (-150, -150, 150, 1500), "p_v1");
    let vert_d = fp("vert_d", (-150, -150, 150, 1500), "p_v2");
    let pieces = scene.pieces();
    let continued_runs = scene.continued_runs();
    let is_one = |a: &Footprint, b: &Footprint| {
        one_conductor(
            a,
            b,
            &continued_runs,
            &scene.sources,
            &scene.held,
            &pieces,
            &scene.rail_sides,
        )
    };
    assert!(is_one(&left1, &right1_aligned));
    assert!(is_one(&left2, &right2));
    assert!(!is_one(&left1, &left2));
    assert!(!is_one(&right1_aligned, &right2));
    assert!(!is_one(&vert_u, &left1));
    assert!(!is_one(&vert_u, &vert_d));
    assert_eq!(
        names(&scene.proof(&[left1.clone(), right1_aligned], &[])),
        vec![]
    );
    assert_eq!(
        names(&scene.proof(&[left1.clone(), right1_off100], &[])),
        vec![]
    );
    assert_eq!(
        names(&scene.proof(&[left1, left2], &[])),
        vec![named_lack("left1", "m3", "left2")]
    );
}

#[test]
fn thin_and_off_grid_rails_do_not_exempt_opposing_runs() {
    // A rail thinner than max(min_space_nm, wide_space_nm) (such as a 230 nm
    // sky130A m1 cell rail where m1.3a wide_space is 280 nm, or a 360 nm
    // sky130A m3 rail where m3.3c wide_space is 400 nm) can expose opposing
    // exterior corners to an attached-edge wide-metal DRC violation, and an
    // off-grid rail can snap an endcap past a rail edge. Neither qualifies
    // for `rail_sides`.
    use request_testing::graph::segment::Direction::{LEFT, UP};
    use request_testing::{request_pin, shape};

    let check_case = |layer: &str,
                      upright: bool,
                      rail_r: Rect,
                      upper_box: (i64, i64, i64, i64),
                      lower_box: (i64, i64, i64, i64),
                      expect_exempt: bool| {
        let mut m = first("sky130A");
        let rail_msg = shape(
            layer,
            "vss",
            rect(rail_r.x0, rail_r.y0, rail_r.x1, rail_r.y1),
        );
        *m.placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default() = placed_rust_proto::ledare::rows::Rows {
            rows: vec![placed_rust_proto::ledare::rows::Row {
                name: "cells".into(),
                envelope: buffa::MessageField::some(rect(
                    rail_r.x0, rail_r.y0, rail_r.x1, rail_r.y1,
                )),
                contacts: vec![placed_rust_proto::ledare::rows::Contact {
                    name: "cells.X.vss".into(),
                    shape: buffa::MessageField::some(rail_msg.clone()),
                    region: buffa::MessageField::some(rect(
                        rail_r.x0, rail_r.y0, rail_r.x1, rail_r.y1,
                    )),
                    kind: buffa::EnumValue::from(
                        placed_rust_proto::ledare::rows::contact::Kind::RAIL,
                    ),
                    upright,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        m.pins.push(request_pin("cells.X.vss", rail_msg));
        let req = request(&m);
        let mut scene = Physical::new("sky130A");
        scene.base.push(Shape::new(layer, rail_r, "vss"));
        for p in ["p_a", "p_b"] {
            scene
                .graph
                .nodes
                .push(pin(p, "cells.X.vss", NativeArea::OFF));
            scene
                .terminals
                .insert(p.into(), Shape::new(layer, rail_r, "vss"));
            scene.sources.insert(p.into(), "cells.X.vss".into());
        }
        scene
            .graph
            .nodes
            .extend([junction("j_a", layer, false), junction("j_b", layer, false)]);
        let (dir_a, dir_b) = if upright { (LEFT, RIGHT) } else { (DOWN, UP) };
        let runs = vec![
            vec![segment("s_a", layer, "j_a", "p_a", dir_a, 140, false)],
            vec![segment("s_b", layer, "j_b", "p_b", dir_b, 140, false)],
        ];
        scene.rail_sides = rail_sides(
            &req,
            &scene.graph,
            &runs,
            &scene.terminals,
            &scene.sources,
            &scene.tech,
        );
        let fa = fixed_box("s_a", layer, "vss", upper_box, &["p_a"]);
        let fb = fixed_box("s_b", layer, "vss", lower_box, &["p_b"]);
        let pieces = scene.pieces();
        let continued_runs = scene.continued_runs();
        let exempt = one_conductor(
            &fa,
            &fb,
            &continued_runs,
            &scene.sources,
            &scene.held,
            &pieces,
            &scene.rail_sides,
        );
        assert_eq!(exempt, expect_exempt, "layer={layer} rail={rail_r:?}");
        let lacks = names(&scene.proof(&[fa, fb], &[]));
        if expect_exempt {
            assert!(lacks.is_empty(), "layer={layer} rail={rail_r:?}: {lacks:?}");
        } else {
            assert_eq!(
                lacks,
                vec![named_lack("s_a", layer, "s_b")],
                "layer={layer} rail={rail_r:?}"
            );
        }
    };

    // Counterexample: 230 nm sky130A m1 cell rail (< 280 nm m1.3a wide space)
    // with upper strap (0, 10, 220, 880) and lower strap (355, -800, 495, 140):
    // must NOT be exempted.
    check_case(
        "m1",
        false,
        Rect::new(0, 0, 1000, 230),
        (0, 10, 220, 880),
        (355, -800, 495, 140),
        false,
    );
    // Boundary: 280 nm sky130A m1 cell rail (== 280 nm wide space): exempted.
    check_case(
        "m1",
        false,
        Rect::new(0, 0, 1000, 280),
        (0, 10, 220, 880),
        (355, -800, 495, 140),
        true,
    );
    // Thin upright sky130A m3 rail: 360 nm < 400 nm m3.3c wide space: NOT exempted.
    check_case(
        "m3",
        true,
        Rect::new(-180, -1000, 180, 1000),
        (-120, 0, 900, 300),
        (-900, 100, 120, 400),
        false,
    );
    // Off-grid 360 nm sky130A m1 rail (y0 = -178, y1 = 182 on 5 nm grid): NOT exempted.
    check_case(
        "m1",
        false,
        Rect::new(0, -178, 1000, 182),
        (0, -60, 220, 880),
        (355, -800, 495, 60),
        false,
    );
}

/// A landing `L`, from `bottom` to `top`, on the track between `on`, its
/// layer `layer` (empty for its bottom).
fn landing_on(
    bottom: &str,
    top: &str,
    on: (&str, &str),
    layer: &str,
) -> request_testing::graph::Node {
    let mut node = via("L", bottom, top, None, Some(on));
    if let Some(Kind::Via(v)) = &mut node.kind {
        v.on.get_or_insert_default().layer = layer.into();
    }
    node
}

/// The common graph's m2 wire `w` from v to u, from the junction `j` left of
/// v, w0, on past u to the boundary `e` at the cell's right edge, w2.
fn long_track(m: &mut lowering::Request) {
    let g = graph(m);
    g.nodes.push(junction("j", "m2", false));
    g.nodes.push(boundary("e", "m2", Side::RIGHT));
    g.segments
        .push(segment("w0", "m2", "j", "v", RIGHT, 0, false));
    g.segments
        .push(segment("w2", "m2", "u", "e", RIGHT, 0, false));
}

#[test]
fn a_landing_names_its_track_s_layer_and_ends_at_vias_junctions_or_boundaries() {
    let checked = |edit: &dyn Fn(&mut lowering::Request)| {
        let mut m = first("sky130A");
        edit(&mut m);
        checked_text(&m)
    };
    // From m1 to m2 on the m2 track between v and u, its top; or between
    // j and e, a junction and a boundary, as the run joins them.
    for (on, layer) in [
        (("v", "u"), "m2"),
        (("j", "e"), "m2"),
        (("e", "j"), "m2"),
        (("j", "u"), "m2"),
    ] {
        let found = checked(&|m: &mut lowering::Request| {
            long_track(m);
            graph(m).nodes.push(landing_on("m1", "m2", on, layer));
        });
        assert!(found.contains("\nlandings L\n"), "{on:?} {layer}: {found}");
        assert!(
            found
                .lines()
                .any(|l| l.starts_with("nets ") && l.split(' ').any(|p| p == "L=x")),
            "{on:?}: {found}"
        );
    }
    // From m2 to m3 on the same track, its bottom, named or not.
    for layer in ["", "m2"] {
        let found = checked(&|m: &mut lowering::Request| {
            long_track(m);
            graph(m)
                .nodes
                .push(landing_on("m2", "m3", ("j", "e"), layer));
        });
        assert!(found.contains("\nlandings L\n"), "{layer}: {found}");
    }
    for (edit, refused) in [
        (
            Box::new(|m: &mut lowering::Request| {
                graph(m)
                    .nodes
                    .push(landing_on("m1", "m2", ("v", "u"), "m3"))
            }) as Box<dyn Fn(&mut lowering::Request)>,
            "refused: L: lands on a track of m3, which is neither its bottom, m1, nor its top, m2",
        ),
        (
            Box::new(|m: &mut lowering::Request| {
                graph(m)
                    .nodes
                    .push(landing_on("m1", "m2", ("v", "u"), "m1"))
            }),
            // Named its bottom, as an empty name reads: the track's ends
            // reach m1 too, so the reading reaches the run's finding.
            "",
        ),
        (
            Box::new(|m: &mut lowering::Request| {
                long_track(m);
                graph(m)
                    .nodes
                    .push(landing_on("m1", "m2", ("j", "j"), "m2"))
            }),
            // A track of no run is one via's alone.
            "refused: L: a landing stands on a track between two of its vias, at no pin or junction",
        ),
        (
            Box::new(|m: &mut lowering::Request| {
                long_track(m);
                graph(m)
                    .nodes
                    .push(landing_on("m1", "m2", ("j", "pa"), "m2"))
            }),
            "refused: L: a landing stands on a track between two of its vias, at no pin or junction",
        ),
        (
            Box::new(|m: &mut lowering::Request| {
                long_track(m);
                graph(m)
                    .nodes
                    .push(landing_on("m2", "m3", ("j", "e"), "m3"))
            }),
            "refused: L: lands on a track of m3, which j doesn't reach",
        ),
    ] {
        let found = checked(&*edit);
        if refused.is_empty() {
            assert!(!found.starts_with("refused"), "{found}");
        } else {
            assert_eq!(found, refused);
        }
    }
}

/// A copper group of graph.proto's.
fn copper(
    name: &str,
    net: &str,
    layer: &str,
    members: &[&str],
) -> request_testing::graph::CopperGroup {
    request_testing::graph::CopperGroup {
        name: name.into(),
        net: net.into(),
        layer: layer.into(),
        members: members.iter().map(|m| m.to_string()).collect(),
        ..Default::default()
    }
}

/// A cover owned by `owner`, each edge a member's and its side.
fn cover(
    owner: &str,
    edges: [(&str, request_testing::graph::cover_edge::Side); 4],
) -> request_testing::graph::CoverRect {
    let edge = |(member, side): (&str, request_testing::graph::cover_edge::Side)| {
        buffa::MessageField::some(request_testing::graph::CoverEdge {
            member: member.into(),
            side: side.into(),
            ..Default::default()
        })
    };
    request_testing::graph::CoverRect {
        owner: owner.into(),
        left: edge(edges[0]),
        bottom: edge(edges[1]),
        right: edge(edges[2]),
        top: edge(edges[3]),
        ..Default::default()
    }
}

#[test]
fn a_copper_group_is_refused_where_it_does_not_hold_together_as_stated() {
    use request_testing::graph::CopperGroup;
    use request_testing::graph::cover_edge::Side::{BOTTOM, LEFT, RIGHT as R, TOP};
    let checked = |groups: Vec<CopperGroup>| {
        let mut m = first("sky130A");
        graph(&mut m).copper_groups = groups;
        checked_text(&m)
    };
    let fine = cover("v", [("w", LEFT), ("v", BOTTOM), ("u", R), ("w", TOP)]);
    // The wire w on m2 and the vias at its ends, with a cover between
    // them, and a waived run: held as stated, nothing else read of it.
    let held = CopperGroup {
        covers: vec![fine.clone()],
        area_waived: vec!["w".into()],
        ..copper("g", "x", "m2", &["w", "v", "u"])
    };
    let base = checked(vec![]);
    assert_eq!(checked(vec![held.clone()]), base);
    let cases: Vec<(Vec<CopperGroup>, &str)> = vec![
        (
            vec![copper("", "x", "m2", &["w"])],
            "refused: copper group '': copper groups need unique, nonempty names without a $ prefix",
        ),
        (
            vec![copper("$g", "x", "m2", &["w"])],
            "refused: copper group '$g': copper groups need unique, nonempty names without a $ prefix",
        ),
        (
            vec![
                copper("g", "x", "m2", &["w"]),
                copper("g", "x", "m1", &["v"]),
            ],
            "refused: copper group 'g': copper groups need unique, nonempty names without a $ prefix",
        ),
        (
            vec![copper("g", "x", "poly", &["w"])],
            "refused: copper group g: its layer, 'poly', is no metal",
        ),
        (
            vec![copper("g", "", "m2", &["w"])],
            "refused: copper group g: names no net",
        ),
        (
            vec![copper("g", "x", "m2", &[])],
            "refused: copper group g: has no members",
        ),
        (
            vec![copper("g", "x", "m2", &["w", "w"])],
            "refused: copper group g: names w among its members twice",
        ),
        (
            vec![copper("g", "x", "m2", &["nope"])],
            "refused: copper group g: its member 'nope' is no segment or via of the graph",
        ),
        (
            vec![copper("g", "x", "m2", &["pa"])],
            "refused: copper group g: its member pa is a pin, where a member is a segment or a via",
        ),
        (
            vec![copper("g", "x", "m1", &["w"])],
            "refused: copper group g: its member w is a segment of m2, not of m1",
        ),
        (
            vec![copper("g", "x", "m3", &["v"])],
            "refused: copper group g: its member v is a via that doesn't reach m3",
        ),
        (
            vec![CopperGroup {
                area_waived: vec!["v".into()],
                ..copper("g", "x", "m2", &["w", "v"])
            }],
            "refused: copper group g: waives the area of 'v', which is none of its member segments",
        ),
        (
            vec![CopperGroup {
                area_waived: vec!["w".into(), "w".into()],
                ..copper("g", "x", "m2", &["w", "v"])
            }],
            "refused: copper group g: waives the area of w twice",
        ),
        (
            vec![CopperGroup {
                covers: vec![cover("nope", fine_edges())],
                ..copper("g", "x", "m2", &["w", "v", "u"])
            }],
            "refused: copper group g: its cover 0 is owned by 'nope', which is no node of the graph",
        ),
        (
            vec![CopperGroup {
                covers: vec![cover("pa", fine_edges())],
                ..copper("g", "x", "m2", &["w", "v", "u"])
            }],
            "refused: copper group g: its cover 0 is owned by pa, which doesn't reach m2",
        ),
        (
            vec![CopperGroup {
                covers: vec![request_testing::graph::CoverRect {
                    top: buffa::MessageField::none(),
                    ..fine.clone()
                }],
                ..copper("g", "x", "m2", &["w", "v", "u"])
            }],
            "refused: copper group g: its cover 0 has no top edge",
        ),
        (
            vec![CopperGroup {
                covers: vec![cover(
                    "v",
                    [("w", LEFT), ("pa", BOTTOM), ("u", R), ("w", TOP)],
                )],
                ..copper("g", "x", "m2", &["w", "v", "u"])
            }],
            "refused: copper group g: its cover 0's bottom edge is of 'pa', which is none of its members",
        ),
        (
            vec![CopperGroup {
                covers: vec![cover(
                    "v",
                    [("w", TOP), ("v", BOTTOM), ("u", R), ("w", TOP)],
                )],
                ..copper("g", "x", "m2", &["w", "v", "u"])
            }],
            "refused: copper group g: its cover 0's left edge takes w's edge across the other axis, where a left or right edge takes a left or right one and a bottom or top edge a bottom or top one",
        ),
        // Of another net than its members', checked once the nets are.
        (
            vec![copper("g", "vss", "m2", &["w"])],
            "refused: copper group g: w is on x, not on the group's net, vss",
        ),
    ];
    for (groups, refused) in cases {
        assert_eq!(checked(groups), refused);
    }
}

fn fine_edges() -> [(&'static str, request_testing::graph::cover_edge::Side); 4] {
    use request_testing::graph::cover_edge::Side::{BOTTOM, LEFT, RIGHT as R, TOP};
    [("w", LEFT), ("v", BOTTOM), ("u", R), ("w", TOP)]
}

#[test]
fn pending_sites_supply_nets_for_netless_base_components_alone() {
    use request_testing::graph::node::Kind as NodeKind;
    use request_testing::graph::segment::Direction as SegDir;
    use request_testing::graph::{Alternative, Junction, Landing, Node, Segment, Site, Via};

    let run_nodes = || {
        vec![
            Node {
                kind: Some(NodeKind::Junction(Box::new(Junction {
                    name: "jl".into(),
                    layer: "m2".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(NodeKind::Junction(Box::new(Junction {
                    name: "jr".into(),
                    layer: "m2".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ]
    };
    let run_seg = || Segment {
        name: "run".into(),
        layer: "m2".into(),
        start: "jl".into(),
        end: "jr".into(),
        direction: SegDir::RIGHT.into(),
        ..Default::default()
    };
    let alt_on_pin = |name: &str, pin: &str| Alternative {
        name: name.into(),
        nodes: vec![Node {
            kind: Some(NodeKind::Via(Box::new(Via {
                name: format!("s.{name}.v"),
                bottom: "m1".into(),
                top: "m2".into(),
                on: buffa::MessageField::some(Landing {
                    first: "jl".into(),
                    second: "jr".into(),
                    layer: "m2".into(),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        segments: vec![Segment {
            name: format!("s.{name}.e"),
            layer: "m1".into(),
            start: pin.into(),
            end: format!("s.{name}.v"),
            direction: SegDir::UP.into(),
            ..Default::default()
        }],
        ..Default::default()
    };

    // A netless free-end run `['jl', 'jr']` takes net `x` from the pending
    // site's `Via.on` connecting it to pin `pa` (on net `x`), while an
    // unrelated netless orphan is still refused.
    let mut m = first("sky130A");
    graph(&mut m).nodes.extend(run_nodes());
    graph(&mut m).segments.push(run_seg());
    graph(&mut m).sites.push(Site {
        name: "s".into(),
        alternatives: vec![alt_on_pin("a", "pa")],
        ..Default::default()
    });
    let r = request(&m);
    let checked = super::checked(
        &r,
        &r.graph,
        &r.pins,
        r.objects.as_ref().expect("objects"),
        &tech("sky130A"),
    )
    .expect("pending site supplies net x");
    assert_eq!(checked.nets.get("jl").map(String::as_str), Some("x"));
    assert_eq!(checked.nets.get("jr").map(String::as_str), Some("x"));

    // A genuinely disconnected junction alongside a pending site still fails.
    let mut orphan = m.clone();
    graph(&mut orphan).nodes.push(Node {
        kind: Some(NodeKind::Junction(Box::new(Junction {
            name: "orphan".into(),
            layer: "m2".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    let r = request(&orphan);
    let err = super::checked(
        &r,
        &r.graph,
        &r.pins,
        r.objects.as_ref().expect("objects"),
        &tech("sky130A"),
    )
    .unwrap_err();
    assert_eq!(
        format!("{err:?}"),
        "Layout(\"['orphan']: graph component needs terminals on exactly one named net, or none and exports on one, got []\")"
    );

    // Two alternatives disagreeing on the net of a netless base component
    // refuse with both nets reported.
    let mut disagree = first("sky130A");
    disagree.pins[1].shape.get_or_insert_default().net = "y".into();
    graph(&mut disagree).segments.clear();
    graph(&mut disagree)
        .nodes
        .retain(|n| matches!(&n.kind, Some(NodeKind::Pin(_))));
    graph(&mut disagree).nodes.extend(run_nodes());
    graph(&mut disagree).segments.push(run_seg());
    graph(&mut disagree).sites.push(Site {
        name: "s".into(),
        alternatives: vec![alt_on_pin("a", "pa"), alt_on_pin("b", "pb")],
        ..Default::default()
    });
    let r = request(&disagree);
    let err = super::checked(
        &r,
        &r.graph,
        &r.pins,
        r.objects.as_ref().expect("objects"),
        &tech("sky130A"),
    )
    .unwrap_err();
    assert_eq!(
        format!("{err:?}"),
        "Layout(\"['jl', 'jr']: graph component needs terminals on exactly one named net, or none and exports on one, got ['x', 'y']\")"
    );
}

#[test]
fn opposing_rail_continuations_share_run_identity_and_via_holding() {
    // Two equal-width aligned rails (`tap.left`, `tap.right`) continued into a
    // shared via `v` chain into one straight run `[c_left, c_right]`:
    // `continued_runs` records both rail sources under the run's owner `c_left`,
    // `holding`/`held` record both rails covering `v`, and `one_conductor`
    // treats both the merged run and `v`'s covered pad as one conductor with
    // straps on either rail (while keeping the two rails' straps separate).
    use request_testing::graph::segment::Direction::LEFT;
    use request_testing::{request_pin, shape};
    let mut m = first("gf180mcuD");
    let rail_l = rect(-2000, -180, -1000, 180);
    let rail_r = rect(1000, -180, 2000, 180);
    *m.placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default() = placed_rust_proto::ledare::rows::Rows {
        rows: vec![
            placed_rust_proto::ledare::rows::Row {
                name: "left".into(),
                envelope: buffa::MessageField::some(rail_l.clone()),
                contacts: vec![placed_rust_proto::ledare::rows::Contact {
                    name: "tap.left".into(),
                    shape: buffa::MessageField::some(shape("m1", "vss", rail_l.clone())),
                    region: buffa::MessageField::some(rail_l.clone()),
                    kind: buffa::EnumValue::from(
                        placed_rust_proto::ledare::rows::contact::Kind::RAIL,
                    ),
                    ..Default::default()
                }],
                ..Default::default()
            },
            placed_rust_proto::ledare::rows::Row {
                name: "right".into(),
                envelope: buffa::MessageField::some(rail_r.clone()),
                contacts: vec![placed_rust_proto::ledare::rows::Contact {
                    name: "tap.right".into(),
                    shape: buffa::MessageField::some(shape("m1", "vss", rail_r.clone())),
                    region: buffa::MessageField::some(rail_r.clone()),
                    kind: buffa::EnumValue::from(
                        placed_rust_proto::ledare::rows::contact::Kind::RAIL,
                    ),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        least: vec![0],
        ..Default::default()
    };
    m.pins
        .push(request_pin("tap.left", shape("m1", "vss", rail_l.clone())));
    m.pins
        .push(request_pin("tap.right", shape("m1", "vss", rail_r.clone())));
    let req = request(&m);

    let mut graph = Graph {
        nodes: vec![
            pin("rl", "tap.left", NativeArea::OFF),
            pin("rr", "tap.right", NativeArea::OFF),
            via("v", "m1", "m2", None, None),
        ],
        segments: vec![
            segment("c_left", "m1", "rl", "v", RIGHT, 360, true),
            segment("c_right", "m1", "rr", "v", LEFT, 360, true),
        ],
        ..Default::default()
    };
    let mut terminals = Ordered::new();
    terminals.insert(
        "rl".into(),
        Shape::new("m1", Rect::new(-2000, -180, -1000, 180), "vss"),
    );
    terminals.insert(
        "rr".into(),
        Shape::new("m1", Rect::new(1000, -180, 2000, 180), "vss"),
    );
    let mut sources = Ordered::new();
    sources.insert("rl".into(), "tap.left".into());
    sources.insert("rr".into(), "tap.right".into());
    sources.insert("sl".into(), "tap.left".into());
    sources.insert("sr".into(), "tap.right".into());

    let mut continued = Ordered::new();
    continued.insert("c_left".into(), vec!["tap.left".into()]);
    continued.insert("c_right".into(), vec!["tap.right".into()]);

    let runs = vec![vec![
        segment("c_left", "m1", "rl", "v", RIGHT, 360, true),
        segment("c_right", "m1", "v", "rr", RIGHT, 360, true),
    ]];
    let run_map = continued_runs(&runs, &continued);
    assert_eq!(
        run_map.get("c_left"),
        Some(&vec!["tap.left".to_string(), "tap.right".to_string()])
    );

    let run_fp = fixed_box(
        "c_left",
        "m1",
        "vss",
        (-1180, -180, 1180, 180),
        &["rl", "v", "rr"],
    );
    let via_pad = fixed_box("v", "m1", "vss", (-130, -130, 130, 130), &["v"]);
    let strap_l = fixed_box("strap_l", "m1", "vss", (-1600, 0, -1360, 600), &["sl"]);
    let strap_r = fixed_box("strap_r", "m1", "vss", (1360, 0, 1600, 600), &["sr"]);
    let held_map = held(
        &req,
        &graph,
        &terminals,
        &sources,
        &[
            run_fp.clone(),
            via_pad.clone(),
            strap_l.clone(),
            strap_r.clone(),
        ],
        &continued,
    );
    assert_eq!(
        held_map.get("v"),
        Some(&vec![
            ("tap.left".to_string(), "m1".to_string()),
            ("tap.right".to_string(), "m1".to_string()),
        ])
    );

    let pieces = Ordered::new();
    let rail_sides = RailSides::new();
    let check = |a: &Footprint, b: &Footprint| {
        one_conductor(a, b, &run_map, &sources, &held_map, &pieces, &rail_sides)
    };
    assert!(check(&run_fp, &strap_l));
    assert!(check(&run_fp, &strap_r));
    assert!(check(&via_pad, &strap_l));
    assert!(check(&via_pad, &strap_r));
    assert!(!check(&strap_l, &strap_r));

    // A third continuing segment leaving `v`, where two continuations already meet,
    // is refused cleanly rather than silently picking one rail.
    graph.nodes.push(via("v2", "m1", "m2", None, None));
    graph
        .segments
        .push(segment("c_extra", "m1", "v", "v2", RIGHT, 360, true));
    let mut nodes_map = Ordered::new();
    let mut alias_map = Ordered::new();
    for n in &graph.nodes {
        nodes_map.insert(name(n).to_string(), n.clone());
        alias_map.insert(name(n).to_string(), name(n).to_string());
    }
    let mut terminals_mut = terminals.clone();
    let err = super::continuing(
        &req,
        &graph,
        &nodes_map,
        &mut terminals_mut,
        &alias_map,
        &tech("gf180mcuD"),
    )
    .unwrap_err();
    assert!(
        format!("{err:?}").contains("where 2 rail continuations already meet"),
        "{err:?}"
    );

    // Asymmetric chain lengths (`rl -> v` in 1 hop vs `rr -> a -> b -> v` in 3 hops),
    // with `c_extra` listed before the multi-hop chain and tested in both directions,
    // must still reject `c_extra` at the meeting point regardless of traversal order.
    for extra_dir in [RIGHT, LEFT] {
        let asym = Graph {
            nodes: vec![
                pin("rl", "tap.left", NativeArea::OFF),
                pin("rr", "tap.right", NativeArea::OFF),
                via("a", "m1", "m2", None, None),
                via("b", "m1", "m2", None, None),
                via("v", "m1", "m2", None, None),
                via("v2", "m1", "m2", None, None),
            ],
            segments: vec![
                segment("c_left", "m1", "rl", "v", RIGHT, 360, true),
                segment("c_extra", "m1", "v", "v2", extra_dir, 360, true),
                segment("c_r1", "m1", "rr", "a", LEFT, 360, true),
                segment("c_r2", "m1", "a", "b", LEFT, 360, true),
                segment("c_r3", "m1", "b", "v", LEFT, 360, true),
            ],
            ..Default::default()
        };
        let mut asym_nodes = Ordered::new();
        let mut asym_alias = Ordered::new();
        for n in &asym.nodes {
            asym_nodes.insert(name(n).to_string(), n.clone());
            asym_alias.insert(name(n).to_string(), name(n).to_string());
        }
        let mut asym_terms = terminals.clone();
        let err = super::continuing(
            &req,
            &asym,
            &asym_nodes,
            &mut asym_terms,
            &asym_alias,
            &tech("gf180mcuD"),
        )
        .unwrap_err();
        assert!(
            format!("{err:?}").contains("where 2 rail continuations already meet"),
            "dir={extra_dir:?}: {err:?}"
        );
    }
}

#[test]
fn explicit_pin_continuations_trace_before_straight_runs_and_anchor_both_ends() {
    use buffa::{EnumValue, MessageField};
    use circuit_rust_proto::ledare::port;
    use physical_interface_rust_proto::ledare::{
        Axis, CanonicalRegion, MatingEnd, RegionSlab, YInterval,
    };
    use placed_rust_proto::ledare::rows::{
        Contact as ProtoContact, Row as ProtoRow, Rows as ProtoRows,
        contact::Kind as ProtoContactKind,
    };
    use request_testing::{request_pin, shape as proto_shape};

    let make_checked_contact = |name: &str,
                                device: &str,
                                layer: &str,
                                net: &str,
                                strip: Rect,
                                upright: bool,
                                ends: &[port::Edge]|
     -> ProtoContact {
        let r = rect(strip.x0, strip.y0, strip.x1, strip.y1);
        ProtoContact {
            name: name.to_string(),
            device: device.to_string(),
            terminal: net.to_string(),
            shape: MessageField::some(proto_shape(layer, net, r.clone())),
            region: MessageField::some(r.clone()),
            kind: EnumValue::from(ProtoContactKind::TERMINAL),
            checked_site: true,
            site_region: MessageField::some(CanonicalRegion {
                slabs: vec![RegionSlab {
                    x0: strip.x0,
                    x1: strip.x1,
                    y_intervals: vec![YInterval {
                        y0: strip.y0,
                        y1: strip.y1,
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            site_designated_rect: if ends.is_empty() {
                MessageField::none()
            } else {
                MessageField::some(r)
            },
            site_designated_orientation: EnumValue::from(if ends.is_empty() {
                Axis::AXIS_UNSPECIFIED
            } else if upright {
                Axis::AXIS_VERTICAL
            } else {
                Axis::AXIS_HORIZONTAL
            }),
            site_mating_ends: ends
                .iter()
                .map(|&side| MatingEnd {
                    side: EnumValue::from(side),
                    continuable: true,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    };
    let cont_pin = |name: &str, source: &str| -> Node {
        Node {
            kind: Some(Kind::Pin(Box::new(request_testing::graph::Pin {
                name: name.to_string(),
                source: source.to_string(),
                native_area: EnumValue::from(NativeArea::OFF),
                continues: true,
                ..Default::default()
            }))),
            ..Default::default()
        }
    };
    let build_req = |contacts: Vec<ProtoContact>, graph: Graph| -> Request {
        let mut m = first("sky130A");
        m.pins.clear();
        for c in &contacts {
            m.pins
                .push(request_pin(&c.name, c.shape.as_option().unwrap().clone()));
        }
        *m.placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default() = ProtoRows {
            rows: vec![ProtoRow {
                name: "r0".into(),
                envelope: MessageField::some(rect(0, 0, 4000, 2000)),
                contacts,
                ..Default::default()
            }],
            ..Default::default()
        };
        m.graph = MessageField::some(graph);
        request(&m)
    };

    let tech_sky = tech("sky130A");

    // 1. Straddling m2 path: X4 offers continuable m2 strip (width 1000, depth 600 -> inset 100!).
    //    Path passes via `v_x1` at m1 pin `x1_p`, continues to ordinary m2 pin `x6_p` and STOPS there
    //    (segment after `x6_p` stays un-continued at width 0!). A side branch on m3 from `v_x1`
    //    neither inherits the constraint nor breaks the straight m2 path.
    let req_straddle = build_req(
        vec![
            make_checked_contact(
                "r0.X4.vss",
                "X4",
                "m2",
                "vss",
                Rect::new(0, 0, 600, 1000),
                false,
                &[port::Edge::RIGHT],
            ),
            make_checked_contact(
                "r0.X1.vss",
                "X1",
                "m1",
                "vss",
                Rect::new(1000, 0, 1400, 400),
                false,
                &[],
            ),
            make_checked_contact(
                "r0.X6.vss",
                "X6",
                "m2",
                "vss",
                Rect::new(2000, 0, 2400, 1000),
                false,
                &[],
            ),
            make_checked_contact(
                "r0.X2.vss",
                "X2",
                "m1",
                "vss",
                Rect::new(3000, 0, 3400, 400),
                false,
                &[],
            ),
        ],
        Graph {
            nodes: vec![
                cont_pin("x4_r", "r0.X4.vss"),
                pin("x1_p", "r0.X1.vss", NativeArea::OFF),
                via("v_x1", "m1", "m2", Some("x1_p"), None),
                junction("j_branch", "m2", false),
                pin("x6_p", "r0.X6.vss", NativeArea::OFF),
                pin("x2_p", "r0.X2.vss", NativeArea::OFF),
                via("v_x2", "m1", "m2", Some("x2_p"), None),
                via("v_branch", "m2", "m3", Some("j_branch"), None),
                boundary("top_m3", "m3", Side::TOP),
            ],
            segments: vec![
                segment("s1", "m2", "x4_r", "v_x1", RIGHT, 0, false),
                segment("s2a", "m2", "v_x1", "j_branch", RIGHT, 0, false),
                segment("s2", "m2", "j_branch", "x6_p", RIGHT, 0, false),
                segment("s3", "m2", "x6_p", "v_x2", RIGHT, 0, false),
                segment("branch_m3", "m3", "v_branch", "top_m3", UP, 0, false),
            ],
            ..Default::default()
        },
    );
    let res = checked(
        &req_straddle,
        &req_straddle.graph,
        &req_straddle.pins,
        &Ordered::new(),
        &tech_sky,
    )
    .expect("straddling explicit continuation must check cleanly");
    assert_eq!(
        res.continued.get("s1"),
        Some(&vec!["r0.X4.vss".to_string()])
    );
    assert_eq!(
        res.continued.get("s2a"),
        Some(&vec!["r0.X4.vss".to_string()])
    );
    assert_eq!(
        res.continued.get("s2"),
        Some(&vec!["r0.X4.vss".to_string()])
    );
    assert!(
        res.continued.get("s3").is_none(),
        "continuation must stop at ordinary m2 pin x6_p"
    );
    assert!(
        res.continued.get("branch_m3").is_none(),
        "side branch on m3 must not inherit constraint"
    );
    let seg_w = |n: &str| {
        res.graph
            .segments
            .iter()
            .find(|s| s.name == n)
            .unwrap()
            .width
    };
    assert_eq!(seg_w("s1"), 1000);
    assert_eq!(seg_w("s2"), 1000);
    assert_eq!(seg_w("s3"), 0);
    assert_eq!(seg_w("branch_m3"), 0);
    // Depth 600, width 1000 -> inset = min(500, 600 - 500) = 100!
    assert_eq!(res.continuation_anchors.len(), 1);
    assert_eq!(res.continuation_anchors[0].depth, 600);
    assert_eq!(res.continuation_anchors[0].width, 1000);

    // 2. Both endpoints pointing into an intermediate via `v_mid`: BOTH origins are kept
    //    on BOTH pieces, reversed order yields identical origins, and unequal widths produce
    //    the exact same conflict regardless of segment order.
    let run_meeting_via = |w_left: i64, w_right: i64, reversed: bool| {
        let segs = if !reversed {
            vec![
                segment("from_x1", "m1", "x1_r", "v_mid", RIGHT, 0, false),
                segment("from_x2", "m1", "x2_l", "v_mid", LEFT, 0, false),
            ]
        } else {
            vec![
                segment("from_x2", "m1", "v_mid", "x2_l", RIGHT, 0, false),
                segment("from_x1", "m1", "v_mid", "x1_r", LEFT, 0, false),
            ]
        };
        let req = build_req(
            vec![
                make_checked_contact(
                    "r0.X1.vss",
                    "X1",
                    "m1",
                    "vss",
                    Rect::new(0, 0, 1000, w_left),
                    false,
                    &[port::Edge::LEFT, port::Edge::RIGHT],
                ),
                make_checked_contact(
                    "r0.X2.vss",
                    "X2",
                    "m1",
                    "vss",
                    Rect::new(2000, 0, 3000, w_right),
                    false,
                    &[port::Edge::LEFT, port::Edge::RIGHT],
                ),
            ],
            Graph {
                nodes: vec![
                    cont_pin("x1_r", "r0.X1.vss"),
                    cont_pin("x2_l", "r0.X2.vss"),
                    via("v_mid", "m1", "m2", None, None),
                ],
                segments: segs,
                ..Default::default()
            },
        );
        checked(&req, &req.graph, &req.pins, &Ordered::new(), &tech_sky)
    };
    let ok_fwd = run_meeting_via(500, 500, false).expect("matching strips meeting at via");
    let ok_rev = run_meeting_via(500, 500, true).expect("reversed matching strips meeting at via");
    for ok in [&ok_fwd, &ok_rev] {
        for seg_name in ["from_x1", "from_x2"] {
            let mut origins = ok.continued.get(seg_name).cloned().unwrap_or_default();
            origins.sort();
            assert_eq!(
                origins,
                vec!["r0.X1.vss".to_string(), "r0.X2.vss".to_string()]
            );
        }
        assert_eq!(ok.continuation_anchors.len(), 2);
    }
    let err_a = format!(
        "{:?}",
        run_meeting_via(500, 600, false).expect_err("unequal widths must fail")
    );
    let err_b = format!(
        "{:?}",
        run_meeting_via(500, 600, true).expect_err("reversed unequal widths must fail")
    );
    fn body(s: &str) -> &str {
        s.split_once(": ").map_or(s, |(_, rest)| rest)
    }
    assert_eq!(
        body(&err_a),
        body(&err_b),
        "width conflict must be order-independent"
    );
    assert!(
        err_a.contains("X1.vss")
            && err_a.contains("x1_r")
            && err_a.contains("X2.vss")
            && err_a.contains("x2_l"),
        "{err_a}"
    );
    assert!(err_a.contains("x1_r") && err_a.contains("x2_l"), "{err_a}");

    // 3. Stopping at a via placed AT an ordinary m2 pin (alias check on m2):
    let req_via_m2 = build_req(
        vec![
            make_checked_contact(
                "r0.X4.vss",
                "X4",
                "m2",
                "vss",
                Rect::new(0, 0, 1000, 500),
                false,
                &[port::Edge::RIGHT],
            ),
            make_checked_contact(
                "r0.X6.vss",
                "X6",
                "m2",
                "vss",
                Rect::new(1500, 0, 2000, 500),
                false,
                &[],
            ),
        ],
        Graph {
            nodes: vec![
                cont_pin("x4_r", "r0.X4.vss"),
                pin("x6_p", "r0.X6.vss", NativeArea::OFF),
                via("v_x6", "m2", "m3", Some("x6_p"), None),
                boundary("east", "m2", Side::RIGHT),
            ],
            segments: vec![
                segment("before_via", "m2", "x4_r", "v_x6", RIGHT, 0, false),
                segment("after_via", "m2", "v_x6", "east", RIGHT, 0, false),
            ],
            ..Default::default()
        },
    );
    let res_via_m2 = checked(
        &req_via_m2,
        &req_via_m2.graph,
        &req_via_m2.pins,
        &Ordered::new(),
        &tech_sky,
    )
    .expect("via at ordinary m2 pin check");
    assert!(res_via_m2.continued.contains_key("before_via"));
    assert!(
        !res_via_m2.continued.contains_key("after_via"),
        "via placed at ordinary m2 pin must stop m2 continuation trace"
    );

    // 4. Reject unoffered end (LEFT when only RIGHT is offered), duplicate requests on
    //    the same (source, end), and competing collinear successors.
    let one_end_contact = || {
        vec![make_checked_contact(
            "r0.X1.vss",
            "X1",
            "m1",
            "vss",
            Rect::new(0, 0, 1000, 500),
            false,
            &[port::Edge::RIGHT],
        )]
    };
    let req_wrong_end = build_req(
        one_end_contact(),
        Graph {
            nodes: vec![
                cont_pin("p_l", "r0.X1.vss"),
                boundary("west", "m1", Side::LEFT),
            ],
            segments: vec![segment("s_l", "m1", "p_l", "west", LEFT, 0, false)],
            ..Default::default()
        },
    );
    let err = checked(
        &req_wrong_end,
        &req_wrong_end.graph,
        &req_wrong_end.pins,
        &Ordered::new(),
        &tech_sky,
    )
    .expect_err("unoffered left end must fail");
    assert!(format!("{err:?}").contains("left"), "{err:?}");

    let req_dup = build_req(
        one_end_contact(),
        Graph {
            nodes: vec![
                cont_pin("p_r1", "r0.X1.vss"),
                cont_pin("p_r2", "r0.X1.vss"),
                boundary("e1", "m1", Side::RIGHT),
                boundary("e2", "m1", Side::RIGHT),
            ],
            segments: vec![
                segment("s1", "m1", "p_r1", "e1", RIGHT, 0, false),
                segment("s2", "m1", "p_r2", "e2", RIGHT, 0, false),
            ],
            ..Default::default()
        },
    );
    let err = checked(
        &req_dup,
        &req_dup.graph,
        &req_dup.pins,
        &Ordered::new(),
        &tech_sky,
    )
    .expect_err("duplicate request on same end must fail");
    assert!(
        format!("{err:?}").contains("both request a continuation"),
        "{err:?}"
    );

    let req_compete = build_req(
        one_end_contact(),
        Graph {
            nodes: vec![
                cont_pin("p_r", "r0.X1.vss"),
                junction("j", "m1", false),
                boundary("e1", "m1", Side::RIGHT),
                boundary("e2", "m1", Side::RIGHT),
            ],
            segments: vec![
                segment("s0", "m1", "p_r", "j", RIGHT, 0, false),
                segment("s1", "m1", "j", "e1", RIGHT, 0, false),
                segment("s2", "m1", "j", "e2", RIGHT, 0, false),
            ],
            ..Default::default()
        },
    );
    let err = checked(
        &req_compete,
        &req_compete.graph,
        &req_compete.pins,
        &Ordered::new(),
        &tech_sky,
    )
    .expect_err("competing collinear successors must fail");
    assert!(format!("{err:?}").contains("competing"), "{err:?}");
}

#[test]
fn mixed_pin_and_segment_continuation_syntax_enforces_width_conflicts_and_duplicate_ends() {
    use buffa::{EnumValue, MessageField};
    use placed_rust_proto::ledare::rows::{
        Contact as ProtoContact, Row as ProtoRow, Rows as ProtoRows,
        contact::Kind as ProtoContactKind,
    };
    use request_testing::{request_pin, shape as proto_shape};

    let make_tap_row =
        |row_name: &str, x0: i64, x1: i64, height: i64| -> (ProtoRow, ProtoContact) {
            let r = rect(x0, 0, x1, height);
            let contact = ProtoContact {
                name: format!("{row_name}.rail"),
                shape: MessageField::some(proto_shape("m1", "vss", r.clone())),
                region: MessageField::some(r.clone()),
                kind: EnumValue::from(ProtoContactKind::RAIL),
                ..Default::default()
            };
            let row = ProtoRow {
                name: row_name.into(),
                envelope: MessageField::some(r),
                rail: MessageField::some(contact.clone()),
                ..Default::default()
            };
            (row, contact)
        };
    let cont_pin = |name: &str, source: &str, continues: bool| -> Node {
        Node {
            kind: Some(Kind::Pin(Box::new(request_testing::graph::Pin {
                name: name.into(),
                source: source.into(),
                native_area: EnumValue::from(NativeArea::OFF),
                continues,
                ..Default::default()
            }))),
            ..Default::default()
        }
    };
    let build_req = |rows: Vec<(ProtoRow, ProtoContact)>, graph: Graph| -> Request {
        let mut m = first("sky130A");
        m.pins.clear();
        let mut proto_rows = Vec::new();
        for (row, contact) in rows {
            m.pins.push(request_pin(
                &contact.name,
                contact.shape.as_option().unwrap().clone(),
            ));
            proto_rows.push(row);
        }
        let gaps_n = proto_rows.len().saturating_sub(1);
        *m.placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default() = ProtoRows {
            rows: proto_rows,
            least: vec![0; gaps_n],
            stated: vec![
                placed_rust_proto::ledare::rows::Gap {
                    gap: Some(placed_rust_proto::ledare::rows::gap::Gap::AtLeast(0)),
                    ..Default::default()
                };
                gaps_n
            ],
            ..Default::default()
        };
        m.graph = MessageField::some(graph);
        request(&m)
    };

    let tech_sky = tech("sky130A");

    // 1. Mixed-syntax opposing bridge between a 320 nm rail and a 600 nm rail
    //    must reject the width conflict whether the bridge is one segment or two
    //    segments meeting at a junction, and regardless of which side uses
    //    `Pin.continues` vs legacy `Segment.continues`.
    for (left_explicit, split_at_junc) in
        [(true, false), (false, false), (true, true), (false, true)]
    {
        let (nodes, segs) = if split_at_junc {
            (
                vec![
                    cont_pin("p_l", "left_tap.rail", left_explicit),
                    cont_pin("p_r", "right_tap.rail", !left_explicit),
                    junction("j_mid", "m1", false),
                ],
                vec![
                    segment("s_l", "m1", "p_l", "j_mid", RIGHT, 0, !left_explicit),
                    segment("s_r", "m1", "p_r", "j_mid", LEFT, 0, left_explicit),
                ],
            )
        } else if left_explicit {
            (
                vec![
                    cont_pin("p_l", "left_tap.rail", true),
                    cont_pin("p_r", "right_tap.rail", false),
                ],
                vec![segment("bridge", "m1", "p_r", "p_l", LEFT, 0, true)],
            )
        } else {
            (
                vec![
                    cont_pin("p_l", "left_tap.rail", false),
                    cont_pin("p_r", "right_tap.rail", true),
                ],
                vec![segment("bridge", "m1", "p_l", "p_r", RIGHT, 0, true)],
            )
        };
        let req = build_req(
            vec![
                make_tap_row("left_tap", 0, 1000, 320),
                make_tap_row("right_tap", 2000, 3000, 600),
            ],
            Graph {
                nodes,
                segments: segs,
                ..Default::default()
            },
        );
        let err = format!(
            "{:?}",
            checked(&req, &req.graph, &req.pins, &Ordered::new(), &tech_sky).expect_err(
                &format!(
                    "mixed-syntax width mismatch (left_explicit={left_explicit}, split={split_at_junc}) must fail"
                )
            )
        );
        assert!(
            err.contains("left_tap.rail")
                && err.contains("right_tap.rail")
                && err.contains("0.32")
                && err.contains("0.6"),
            "left_explicit={left_explicit} split={split_at_junc}: {err}"
        );
    }

    // 2. Matching 340 nm widths under mixed syntax succeed, recording BOTH rail
    //    origins on the bridge and linking opposing `meets_pin` anchors.
    let req_match = build_req(
        vec![
            make_tap_row("left_tap", 0, 1000, 340),
            make_tap_row("right_tap", 2000, 3000, 340),
        ],
        Graph {
            nodes: vec![
                cont_pin("p_l", "left_tap.rail", true),
                cont_pin("p_r", "right_tap.rail", false),
            ],
            segments: vec![segment("bridge", "m1", "p_r", "p_l", LEFT, 0, true)],
            ..Default::default()
        },
    );
    let ok = checked(
        &req_match,
        &req_match.graph,
        &req_match.pins,
        &Ordered::new(),
        &tech_sky,
    )
    .expect("matching mixed-syntax bridge must succeed");
    let mut origins = ok.continued.get("bridge").cloned().unwrap_or_default();
    origins.sort();
    assert_eq!(
        origins,
        vec!["left_tap.rail".to_string(), "right_tap.rail".to_string()]
    );
    assert_eq!(ok.continuation_anchors.len(), 2);
    assert!(
        ok.continuation_anchors
            .iter()
            .any(|a| a.pin == "p_l" && a.meets_pin.as_ref().map(|(p, _)| p.as_str()) == Some("p_r"))
            && ok.continuation_anchors.iter().any(|a| {
                a.pin == "p_r" && a.meets_pin.as_ref().map(|(p, _)| p.as_str()) == Some("p_l")
            }),
        "opposing mixed-syntax anchors must link meets_pin: {:?}",
        ok.continuation_anchors
    );

    // 3. Mixed-syntax duplicate requests on the SAME rail end (one via
    //    `Pin.continues` and one via legacy `Segment.continues`) must be refused
    //    in both declaration orders.
    for explicit_first in [true, false] {
        let (nodes, segs) = if explicit_first {
            (
                vec![
                    cont_pin("p_exp", "tap.rail", true),
                    cont_pin("p_leg", "tap.rail", false),
                    boundary("e1", "m1", Side::RIGHT),
                    boundary("e2", "m1", Side::RIGHT),
                ],
                vec![
                    segment("s_exp", "m1", "p_exp", "e1", RIGHT, 0, false),
                    segment("s_leg", "m1", "p_leg", "e2", RIGHT, 0, true),
                ],
            )
        } else {
            (
                vec![
                    cont_pin("p_leg", "tap.rail", false),
                    cont_pin("p_exp", "tap.rail", true),
                    boundary("e1", "m1", Side::RIGHT),
                    boundary("e2", "m1", Side::RIGHT),
                ],
                vec![
                    segment("s_leg", "m1", "p_leg", "e1", RIGHT, 0, true),
                    segment("s_exp", "m1", "p_exp", "e2", RIGHT, 0, false),
                ],
            )
        };
        let req_dup = build_req(
            vec![make_tap_row("tap", 0, 1000, 340)],
            Graph {
                nodes,
                segments: segs,
                ..Default::default()
            },
        );
        let err = format!(
            "{:?}",
            checked(
                &req_dup,
                &req_dup.graph,
                &req_dup.pins,
                &Ordered::new(),
                &tech_sky,
            )
            .expect_err("mixed-syntax duplicate end request must fail")
        );
        assert!(
            err.contains("both request a continuation") && err.contains("right"),
            "explicit_first={explicit_first}: {err}"
        );
    }
}
