//! The graph's checks against its request as proofs.py's `checked` gives
//! them, each answer the Python's from a scratch run of the same edits of
//! the hand-written request on sky130A: what it gives of the request as
//! written, of a boundary, a reaching junction held and a rail continued,
//! on and as wide as it is tall; and each of its refusals, the first that
//! it meets, the objects' own spaces, the names, the nodes, what the vias
//! reach, the rails' continuations, a rail past 64 bits among them, the
//! segments, the boundaries and the reaching junctions, and the nets; and
//! whether the relations prove two points and two footprints apart, by the
//! differences and by a solve's metric (`proven`, `separated`).

use lowering_rust_proto::ledare::lowering;

#[path = "request_testing.rs"]
mod request_testing;

use request_testing::graph::boundary::Side;
use request_testing::graph::pin::NativeArea;
use request_testing::graph::segment::Direction::{LEFT, RIGHT, UP};
use request_testing::{
    boundary, first, junction, object, pin, rail_rows, rect, request, segment, via,
};

use super::*;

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

/// What `checked` gives of `m`, as the scratch run writes the Python's.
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
        format!("continued {}", pairs(c.continued.iter())),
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
    ]
}

/// The Python's answers, case by case.
const EXPECTED: &[(&str, &str)] = &[
    (
        "base",
        "nodes pa pb v u\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200)\nlayers pa=m1; pb=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb\nlandings \ncontinued \nboundaries \nreaching \nnets pa=x pb=x u=x v=x\nwidths w=0\nnames pa pb v u w row.upper R1.a",
    ),
    (
        "object off its layers",
        "refused: R1.a: a space of its own is on a layer that it stands for, in nonnegative nm (positive only on metals), not 230 on m2",
    ),
    (
        "object space on no metal",
        "refused: keep: a space of its own is on a layer that it stands for, in nonnegative nm (positive only on metals), not 10 on diff",
    ),
    (
        "object space of 0 on a layer",
        "nodes pa pb v u\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200)\nlayers pa=m1; pb=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb\nlandings \ncontinued \nboundaries \nreaching \nnets pa=x pb=x u=x v=x\nwidths w=0\nnames pa pb v u w row.upper R1.a keep",
    ),
    (
        "object space of 0 on no layer",
        "refused: keep: a space of its own is on a layer that it stands for, in nonnegative nm (positive only on metals), not 0 on nothing",
    ),
    (
        "object space below 0",
        "refused: R1.a: a space of its own is on a layer that it stands for, in nonnegative nm (positive only on metals), not -1 on m1",
    ),
    (
        "object named as a segment",
        "refused: graph objects need unique, nonempty names without a $ prefix",
    ),
    (
        "object named with a $",
        "refused: graph objects need unique, nonempty names without a $ prefix",
    ),
    (
        "object space and unknown terminal",
        "refused: R1.a: a space of its own is on a layer that it stands for, in nonnegative nm (positive only on metals), not -1 on m1",
    ),
    ("unknown terminal", "refused: pb: unknown terminal nope"),
    (
        "via upside down",
        "refused: v: via needs ordered, distinct metal layers",
    ),
    (
        "via off the metals",
        "refused: v: via needs ordered, distinct metal layers",
    ),
    ("via at a via", "refused: v: at must name a pin or junction"),
    (
        "via at nothing",
        "refused: v: at must name a pin or junction",
    ),
    (
        "landing at a pin",
        "refused: L: a landing stands on a track between two of its vias, at no pin or junction",
    ),
    (
        "landing on a pin",
        "refused: L: a landing stands on a track between two of its vias, at no pin or junction",
    ),
    (
        "via short of its pin",
        "refused: v: via does not reach the layer of pa",
    ),
    (
        "landing off its track",
        "refused: L: lands on a track of m3, which v doesn't reach",
    ),
    (
        "junction off the metals",
        "refused: j: routing endpoints must be on metal",
    ),
    (
        "segment under its least width",
        "refused: w: 0.1 um wide, under m2's least width, 0.14 um",
    ),
    (
        "segment of no endpoint on its layer",
        "refused: w2: v is not an endpoint on m3; declare a Via for a layer change",
    ),
    (
        "boundary against its segment",
        "refused: e: a boundary ends one segment, which runs right to it, at the cell's right edge",
    ),
    (
        "boundary of two segments",
        "refused: e: a boundary ends one segment, which runs right to it, at the cell's right edge",
    ),
    (
        "boundary passes",
        "nodes pa pb v u e\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200)\nlayers e=m1; pa=m1; pb=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb e=e\nlandings \ncontinued \nboundaries e\nreaching \nnets e=x pa=x pb=x u=x v=x\nwidths w=0 b1=0\nnames pa pb v u e w b1 row.upper R1.a",
    ),
    (
        "boundary at a segment's start",
        "nodes pa pb v u e\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200)\nlayers e=m1; pa=m1; pb=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb e=e\nlandings \ncontinued \nboundaries e\nreaching \nnets e=x pa=x pb=x u=x v=x\nwidths w=0 b1=0\nnames pa pb v u e w b1 row.upper R1.a",
    ),
    (
        "boundaries at segments' starts",
        "nodes pa pb v u e1 e2 e3\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200)\nlayers e1=m1; e2=m1; e3=m1; pa=m1; pb=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb e1=e1 e2=e2 e3=e3\nlandings \ncontinued \nboundaries e1 e2 e3\nreaching \nnets e1=x e2=x e3=x pa=x pb=x u=x v=x\nwidths w=0 b1=0 b2=0 b3=0\nnames pa pb v u e1 e2 e3 w b1 b2 b3 row.upper R1.a",
    ),
    (
        "reaching junction of two segments",
        "refused: j: a reaching junction ends one segment",
    ),
    (
        "reaching junction alone",
        "refused: j: a reaching junction needs a counterpart in a correspondence, which holds it",
    ),
    (
        "reaching junction held",
        "nodes pa pb v u j k\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200)\nlayers j=m2; k=m2; pa=m1; pb=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb j=j k=k\nlandings \ncontinued \nboundaries \nreaching j k\nnets j=x k=x pa=x pb=x u=x v=x\nwidths w=0 r1=0 r2=0\nnames pa pb v u j k w r1 r2 row.upper R1.a",
    ),
    (
        "two nets",
        "refused: ['pa', 'pb', 'u', 'v']: graph component needs terminals on exactly one named net, got ['x', 'y']",
    ),
    (
        "no net",
        "refused: ['j']: graph component needs terminals on exactly one named net, got []",
    ),
    (
        "a net of no name",
        "refused: ['pa', 'pb', 'u', 'v']: graph component needs terminals on exactly one named net, got ['']",
    ),
    (
        "rail continued",
        "nodes pa pb v u r e\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200); r=m1 vss (-1000, -170, 1000, 170)\nlayers e=m1; pa=m1; pb=m1; r=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb r=r e=e\nlandings \ncontinued c=tap.rail\nboundaries e\nreaching \nnets e=vss r=vss pa=x pb=x u=x v=x\nwidths w=0 c=340\nnames pa pb v u r e w c row.upper R1.a",
    ),
    (
        "rail continued on",
        "nodes pa pb v u r e j\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200); r=m1 vss (-1000, -170, 1000, 170)\nlayers e=m1; j=m1; pa=m1; pb=m1; r=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb r=r e=e j=j\nlandings \ncontinued c1=tap.rail c2=tap.rail\nboundaries e\nreaching \nnets e=vss j=vss r=vss pa=x pb=x u=x v=x\nwidths w=0 c1=340 c2=340\nnames pa pb v u r e j w c1 c2 row.upper R1.a",
    ),
    (
        "no rail continued",
        "refused: c: continues pa, which is no tap row's rail: only a rail is continued, on to the cell's edge",
    ),
    (
        "rail continued across",
        "refused: c: continues tap.rail up, across it: a rail is continued along it, left or right",
    ),
    (
        "rail continued on another layer",
        "refused: c: continues tap.rail, a rail on m1, on m2: a rail is continued on its own layer",
    ),
    (
        "rail continued from no pin",
        "refused: w: continues a rail, but its start, v, is no terminal's pin, nor the end of a segment that continues one",
    ),
    (
        "rail continued back",
        "refused: c2: continues tap.rail left, from the end of a segment that continues it right: a rail is continued along it, one way",
    ),
    (
        "rail continued on, on another layer",
        "refused: c2: continues tap.rail, a rail on m1, on m2: a rail is continued on its own layer",
    ),
    (
        "rail continued twice",
        "refused: r: starts two segments that continue a rail; a rail is continued one way from each point",
    ),
    (
        "rail continued twice from two points",
        "refused: j: starts two segments that continue a rail; a rail is continued one way from each point",
    ),
    (
        "rail continued narrower",
        "refused: c: continues tap.rail, which is 0.34 um across it, but is 0.3 um wide",
    ),
    (
        "rail continued as wide",
        "nodes pa pb v u r e\nterminals pa=m1 x (-1200, -800, -800, 1200); pb=m1 x (800, -800, 1200, 1200); r=m1 vss (-1000, -170, 1000, 170)\nlayers e=m1; pa=m1; pb=m1; r=m1; u=m1,m2; v=m1,m2\nalias pa=pa pb=pb v=pa u=pb r=r e=e\nlandings \ncontinued c=tap.rail\nboundaries e\nreaching \nnets e=vss r=vss pa=x pb=x u=x v=x\nwidths w=0 c=340\nnames pa pb v u r e w c row.upper R1.a",
    ),
    (
        "rail an odd number of steps tall",
        "refused: c: continues tap.rail, which is 0.345 um across it, an odd number of grid steps, which a wire centred on its points can't be",
    ),
    (
        "rail past 64 bits",
        "refused: c: continues tap.rail, which is 1.84467e+16 um across it, past the 64 bits of a wire's width",
    ),
    (
        "rail past 64 bits and narrower",
        "refused: c: continues tap.rail, which is 1.84467e+16 um across it, but is 0.3 um wide",
    ),
];

#[test]
fn the_graph_is_checked_against_its_request_as_the_python_checks_it() {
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
fn a_length_in_um_is_pythons_past_64_bits() {
    // Python's `f"{nm / 1000:g}"` of ints, each from a scratch run.
    for (nm, written) in [
        (0, "0"),
        (1, "0.001"),
        (-1, "-0.001"),
        (140, "0.14"),
        (345, "0.345"),
        (999999, "999.999"),
        (1000000, "1000"),
        (123456789, "123457"),
        (9007199254740993, "9.0072e+12"),
        (9223372036854775807, "9.22337e+15"),
        (-9223372036854775808, "-9.22337e+15"),
        (18446744073709551610, "1.84467e+16"),
        (18446744073709551615, "1.84467e+16"),
        (-18446744073709551615, "-1.84467e+16"),
        (1267650600228229401496703205383, "1.26765e+27"),
    ] {
        assert_eq!(um(nm), written, "{nm}");
    }
}

// ---------------------------------------------------------------------------
// The proofs of two shapes apart, `proven` and `separated`, each answer the
// Python's (scratch/vias/probe.py): by the differences, and by the metric
// of a solve whose reflection the differences can't see through.

/// The probe's relations: b at least 100 past a, a between 0 and 400, and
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
                   cases: &[(Expr, Expr, i64)],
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

/// What the Python's `proven` gives on these cases (scratch/vias/probe.py).
const PROVEN: &str = r#"differences True False True False False False False False
metric True False True True True False True
no metric True False True False False False False"#;

/// What the Python's `separated` gives on these cases (scratch/vias/probe.py).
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
// What a rail holds, what the proof takes as one conductor, and the pairs
// of shapes that it holds apart, each the Python's (scratch/step7a/
// probe.py's `proofs_cases`): of the reading's request with a via at the
// rail's pin and one that a wire continuing the rail ends at, its pads
// within the wire's half width or not; of footprints of one owner, joined,
// of other nets, through a rail's continuation and a pad that a rail
// holds; and on sky130A, of one list of footprints and of two.

use python_format::repr;

fn held_text(found: &Ordered<String, (String, String)>) -> String {
    let each: Vec<String> = found
        .iter()
        .map(|(v, (s, l))| format!("({}, ({}, {}))", repr(v), repr(s), repr(l)))
        .collect();
    format!("[{}]", each.join(", "))
}

fn footprint(owner: &str, layer: &str, net: &str, joins: &[&str], half: i64) -> Footprint {
    placing::at(
        owner,
        owner,
        &Shape::new(layer, geometry::Rect::new(-half, -half, half, half), net),
        joins.iter().map(|j| j.to_string()).collect(),
    )
}

#[test]
fn what_a_rail_holds_is_the_pythons() {
    let mut m = request_testing::rich("sky130A");
    let g = m.graph.get_or_insert_default();
    g.orders.clear();
    g.nodes.push(via("hw", "m1", "m2", Some("r"), None));
    g.nodes.push(via("hx", "m1", "m2", None, None));
    g.segments
        .push(segment("cx", "m1", "hx", "k", RIGHT, 340, false));
    let req = request(&m);
    let mut terminals: Ordered<String, Shape> = Ordered::new();
    terminals.insert(
        "r".into(),
        req.pins.get("tap.rail").expect("the rail's pin").clone(),
    );
    let (first_pin, shape) = req.pins.iter().next().expect("a pin");
    let _ = first_pin;
    terminals.insert("pa".into(), shape.clone());
    let mut sources: Ordered<String, String> = Ordered::new();
    for n in &req.graph.nodes {
        if let Some(graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind::Pin(p)) = &n.kind
        {
            sources.insert(p.name.clone(), p.source.clone());
        }
    }
    let mut continued: Ordered<String, String> = Ordered::new();
    continued.insert("c".into(), "tap.rail".into());
    continued.insert("cx".into(), "tap.rail".into());
    let (found, covered) = holding(&req, &req.graph, &terminals, &sources, &continued);
    let covered: Vec<String> = covered
        .iter()
        .map(|(v, (s, l, h))| format!("({}, ({}, {}, {h}))", repr(v), repr(s), repr(l)))
        .collect();
    let mut lines = vec![format!(
        "holding {} [{}]",
        held_text(&found),
        covered.join(", ")
    )];
    for half in [100, 170, 200] {
        let pads = [
            footprint("hx", "m1", "vss", &[], half),
            footprint("hw", "m1", "vss", &[], half),
        ];
        let found = held(&req, &req.graph, &terminals, &sources, &pads, &continued);
        lines.push(format!("held {half} {}", held_text(&found)));
    }
    // One conductor.
    let mut held_by: Ordered<String, (String, String)> = Ordered::new();
    held_by.insert("w".into(), ("tap.rail".into(), "m1".into()));
    let mut continued: Ordered<String, String> = Ordered::new();
    continued.insert("c".into(), "tap.rail".into());
    let mut sources: Ordered<String, String> = Ordered::new();
    sources.insert("r".into(), "tap.rail".into());
    sources.insert("p".into(), "other".into());
    let f = |owner: &str, layer: &str, net: &str, joins: &[&str]| {
        footprint(owner, layer, net, joins, 5)
    };
    for (a, b) in [
        (f("a", "m1", "x", &[]), f("a", "m2", "y", &[])),
        (f("a", "m1", "x", &["n"]), f("b", "m1", "x", &["n"])),
        (f("a", "m1", "x", &[]), f("b", "m1", "y", &[])),
        (f("c", "m1", "vss", &[]), f("d", "m1", "vss", &["r"])),
        (f("d", "m1", "vss", &["r"]), f("c", "m1", "vss", &[])),
        (f("c", "m1", "vss", &[]), f("d", "m1", "vss", &["p"])),
        (f("w", "m1", "vss", &[]), f("d", "m1", "vss", &["r"])),
        (f("w", "m2", "vss", &[]), f("d", "m2", "vss", &["r"])),
        (f("w", "m1", "vss", &[]), f("d", "m2", "vss", &["r"])),
        (f("e", "m1", "vss", &[]), f("d", "m1", "vss", &["r"])),
    ] {
        let one = one_conductor(&a, &b, &continued, &sources, &held_by);
        lines.push(format!(
            "one {} {} {} {} {}",
            a.owner,
            a.layer,
            b.owner,
            b.layer,
            if one { "True" } else { "False" }
        ));
    }
    // The pairs that face.
    let tech = Tech::new(request_testing::descriptor("sky130A")).expect("the rules");
    let first: Vec<Footprint> = [
        ("a", "m1"),
        ("b", "m2"),
        ("c", "m1"),
        ("d", "via"),
        ("e", "li1"),
    ]
    .iter()
    .map(|(o, l)| f(o, l, "x", &[]))
    .collect();
    let second: Vec<Footprint> = [("p", "m1"), ("q", "nwell"), ("s", "m2")]
        .iter()
        .map(|(o, l)| f(o, l, "y", &[]))
        .collect();
    let pairs_text = |found: Vec<(usize, usize)>| -> String {
        let each: Vec<String> = found.iter().map(|(i, j)| format!("({i}, {j})")).collect();
        format!("[{}]", each.join(", "))
    };
    lines.push(format!(
        "facing {}",
        pairs_text(facing(&tech, &first, None).expect("pairs"))
    ));
    lines.push(format!(
        "facing2 {}",
        pairs_text(facing(&tech, &first, Some(&second)).expect("pairs"))
    ));
    assert_eq!(lines.join("\n"), EXPECTED_HELD);
}

// The Python's answers (scratch/step7a/probe.py's `proofs_cases`).
const EXPECTED_HELD: &str = r#"holding [('hw', ('tap.rail', 'm1'))] [('hx', ('tap.rail', 'm1', 170))]
held 100 [('hw', ('tap.rail', 'm1')), ('hx', ('tap.rail', 'm1'))]
held 170 [('hw', ('tap.rail', 'm1')), ('hx', ('tap.rail', 'm1'))]
held 200 [('hw', ('tap.rail', 'm1'))]
one a m1 a m2 True
one a m1 b m1 True
one a m1 b m1 False
one c m1 d m1 True
one d m1 c m1 True
one c m1 d m1 False
one w m1 d m1 True
one w m2 d m2 False
one w m1 d m2 False
one e m1 d m1 False
facing [(0, 2)]
facing2 [(0, 0), (1, 2), (2, 0)]"#;
