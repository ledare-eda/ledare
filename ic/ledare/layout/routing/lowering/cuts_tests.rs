//! The first vias above a matched device's metal as cuts.py's
//! `matched_vias` gives them, each answer the Python's
//! (scratch/assembly/probe.py): none of the hand-written first request,
//! whose pins stand on no matched metal; a via at a pin on a matched
//! resistor's head, and at a pin of the rows' matched contact, each the
//! figure of its first cut's pad above and a square within the pin, and a
//! via that the routing joins to the contact on its metal, its pads below
//! and above by the figure, on gf180mcuD; none on sky130A, which gives no
//! figure.

use lowering_rust_proto::ledare::lowering;

#[path = "request_testing.rs"]
mod request_testing;

use request_testing::graph::pin::NativeArea;
use request_testing::graph::segment::Direction::RIGHT;

use super::*;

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

fn matched_rows(m: &mut lowering::Request) {
    let rows = request_testing::rows();
    let native = m
        .placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default();
    native.rows[0]
        .contacts
        .push(rows.rows[0].contacts[0].clone());
    m.pins.push(rows.pins[0].clone());
    let g = m.graph.get_or_insert_default();
    g.nodes.extend([
        request_testing::pin("m", "upper.a.sd.0", NativeArea::OFF),
        request_testing::via("mv", "m1", "m3", Some("m"), None),
        request_testing::junction("mj", "m3", false),
    ]);
    g.segments.push(request_testing::segment(
        "ms", "m3", "mv", "mj", RIGHT, 0, false,
    ));
}

/// The rows' matched contact's pin and a via that a segment on its metal
/// joins to it, its bottom the contact's layer.
fn matched_joined(m: &mut lowering::Request) {
    matched_rows(m);
    let g = m.graph.get_or_insert_default();
    g.nodes
        .push(request_testing::via("jv", "m1", "m2", None, None));
    g.segments.push(request_testing::segment(
        "js", "m1", "m", "jv", RIGHT, 0, false,
    ));
}

/// What the probe's `matched_cases` wrote.
const EXPECTED: &str = "\
-- drawing sky130A
-- drawing gf180mcuD
-- matched heads sky130A
-- matched heads gf180mcuD
around v: via1: m2=120
within pa: (-250, -250, 250, 250)
-- matched rows sky130A
-- matched rows gf180mcuD
around mv: via1: m2=120
within m: (-250, -250, 250, 250)
-- matched joined sky130A
-- matched joined gf180mcuD
around mv: via1: m2=120
around jv: via1: m1=120, m2=120
within m: (-250, -250, 250, 250)";

/// An edit of the hand-written first request.
type Edit = fn(&mut lowering::Request);

#[test]
fn the_matched_vias_are_the_pythons() {
    let mut lines = Vec::new();
    let edits: [(&str, Edit); 4] = [
        ("drawing", |_| {}),
        ("matched heads", matched_heads),
        ("matched rows", matched_rows),
        ("matched joined", matched_joined),
    ];
    for (name, edit) in edits {
        for pdk in ["sky130A", "gf180mcuD"] {
            let mut m = first(pdk);
            edit(&mut m);
            let req = request_testing::request(&m);
            let tech = Tech::new(req.rules.clone()).expect("its rules");
            let mut nodes = Ordered::new();
            for n in &req.graph.nodes {
                let name = match &n.kind {
                    Some(Kind::Pin(p)) => p.name.clone(),
                    Some(Kind::Via(v)) => v.name.clone(),
                    Some(Kind::Junction(j)) => j.name.clone(),
                    Some(Kind::Boundary(b)) => b.name.clone(),
                    None => continue,
                };
                nodes.insert(name, n.clone());
            }
            let (around, within) =
                matched_vias(&req, &req.graph, &nodes, &req.pins, &tech).expect("the figures");
            lines.push(format!("-- {name} {pdk}"));
            for (v, by_cut) in around.iter() {
                for (cut, figures) in by_cut {
                    let each: Vec<String> =
                        figures.iter().map(|(l, k)| format!("{l}={k}")).collect();
                    lines.push(format!("around {v}: {cut}: {}", each.join(", ")));
                }
            }
            for (p, squares) in within.iter() {
                let each: Vec<String> = squares
                    .iter()
                    .map(|r| format!("({}, {}, {}, {})", r.x0, r.y0, r.x1, r.y1))
                    .collect();
                lines.push(format!("within {p}: {}", each.join(", ")));
            }
        }
    }
    assert_eq!(lines.join("\n"), EXPECTED);
}
