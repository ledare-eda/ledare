// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Graph validation: what `checked` gives of a request or the words of its
//! refusal, numeric refusals among them.

use lowering_rust_proto::ledare::lowering;

use crate::testing::request_testing::graph::pin::NativeArea;
use crate::testing::request_testing::graph::segment::Direction::{DOWN, LEFT, RIGHT, UP};
use crate::testing::request_testing::{
    boundary, first, junction, object, pin, rail_rows, rect, segment, via,
};
use crate::testing::{Edit, cell_continued, checked_text, graph, objects, request_testing};

use super::*;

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
