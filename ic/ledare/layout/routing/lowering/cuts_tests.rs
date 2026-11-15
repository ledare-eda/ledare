//! The first vias above a matched device's metal as cuts.py's
//! `matched_vias` gives them, each answer the Python's
//! (scratch/assembly/probe.py): none of the hand-written first request,
//! whose pins stand on no matched metal; a via at a pin on a matched
//! resistor's head, and at a pin of the rows' matched contact, each the
//! figure of its first cut's pad above and a square within the pin, and a
//! via that the routing joins to the contact on its metal, its pads below
//! and above by the figure, on gf180mcuD; none on sky130A, which gives no
//! figure. And `contact_cuts` on the cases of `CONTACT_CASES`, each written
//! as lines of words that the Python's probe reads too, its answer the text
//! that the Python gives of it (scratch/step8/cuts_cases.py): a via's cuts
//! along a track, a column, an array and a row, at a point, of a stack's
//! first cut, a via without a one cut of its own, a landing on native metal
//! or not, vias that share their shapes along x, along y and diagonally,
//! that clash, of two nets and of two cut layers, cuts drawn before and
//! another via's near or far, refusals of what stands off the grid and of
//! a pitch that isn't positive, a figure of a matched device's that snaps
//! to none, the shields that the cuts keep or lose, and a matched device's
//! first cut, where the port stops (8b), as the probe stops the Python.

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

/// The cases of `text`, each its name and its lines of words, a line's
/// words after a `#` left out.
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

/// What the Python gave of each case of `text`, by its name.
fn answers(text: &str) -> Vec<(String, Vec<String>)> {
    let mut found: Vec<(String, Vec<String>)> = Vec::new();
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("== ") {
            found.push((name.to_string(), Vec::new()));
        } else {
            found
                .last_mut()
                .expect("a case's name first")
                .1
                .push(line.to_string());
        }
    }
    found
}

fn number(word: &str) -> i64 {
    word.parse().expect("a number")
}

fn expr_text(e: &Expr) -> String {
    format!("{}+{}", e.variable, e.offset)
}

/// What `contact_cuts` gives of the case of `lines`, as the probe writes
/// the Python's (scratch/step8/cuts_cases.py): each footprint, or the
/// refusal; "not yet" where the port stops.
fn contact_lines(lines: &[Vec<String>]) -> Vec<String> {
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
            other => panic!("unknown line {other}"),
        }
    }
    let tech = Tech::new(descriptor).expect("its rules");
    let graph = Graph {
        nodes,
        accesses,
        ..Default::default()
    };
    match contact_cuts(
        &tech,
        &graph,
        &nets,
        &footprints,
        &base,
        &coordinates,
        &around,
        &shields,
    ) {
        Ok(out) => out
            .iter()
            .map(|f| {
                format!(
                    "{} {} {} {} {} {} {}",
                    f.owner,
                    f.layer,
                    if f.net.is_empty() { "-" } else { &f.net },
                    expr_text(&f.x0),
                    expr_text(&f.y0),
                    expr_text(&f.x1),
                    expr_text(&f.y1)
                )
            })
            .collect(),
        Err(Error::Layout(text)) => vec![format!("refused: {text}")],
        Err(Error::NotYet) => vec!["not yet".to_string()],
        Err(Error::Rules(error)) => vec![format!("rules: {error}")],
    }
}

#[test]
fn each_contact_case_is_the_pythons() {
    let found: Vec<(String, Vec<String>)> = cases(CONTACT_CASES)
        .into_iter()
        .map(|(name, lines)| {
            let answer = contact_lines(&lines);
            (name, answer)
        })
        .collect();
    let expected = answers(CONTACT_EXPECTED);
    let names = |all: &[(String, Vec<String>)]| -> Vec<String> {
        all.iter().map(|(n, _)| n.clone()).collect()
    };
    assert_eq!(names(&found), names(&expected));
    for ((name, got), (_, want)) in found.iter().zip(&expected) {
        assert_eq!(got, want, "{name}");
    }
}

// The cases, as scratch/step8/cuts_cases.txt writes them.
const CONTACT_CASES: &str = r#"# contact_cuts' unit cases (cuts_cases.py). On sky130A unless a case says
# otherwise: via2, 200 nm, 200 apart, enclosed by m2 by 40 on its sides and
# 85 at its ends and by m3 by 65; via1, 150 nm, 170 apart, by m1 and m2 by
# 55 and 85; a 5 nm grid.

== one fits
via v m2 m3 a
fp v via2 a 0 0 200 200
fp v m2 a -85 -40 285 240
fp v m3 a -65 -65 265 265

== two along a track
via v m2 m3 a
fp v via2 a 0 0 200 200
fp v m2 a -85 -40 285 240
fp v m3 a -65 -65 265 265
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265

== two along a column
via v m2 m3 a
fp v via2 a 0 0 200 200
fp v m2 a -85 -40 285 240
fp v m3 a -65 -65 265 265
fp w m2 a -65 -1000 265 1000
fp w m3 a -65 -1000 265 1000

== an array on gf180mcuD
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 1000 1260 1260
fp v m1 a 0 0 3000 3000
fp v m2 a 0 0 3000 3000

== a row on gf180mcuD
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -60 3000 320

== at a point
via v m2 m3 a
point v 1000 2000
fp v via2 a -100 -100 100 100 v
fp v m2 a -1000 -140 1000 140 v
fp v m3 a -1000 -165 1000 165 v
fp x m2 b -1000 500 1000 780 v

== a via of two cuts on its layer
via v m2 m3 a
fp v via2 a 0 0 200 200
fp v via2 a 400 0 600 200
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265

== a via of no cut on its first layer
via v m2 m4 a
fp v via3 a 0 0 200 200
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265
fp w m4 a -1000 -65 1000 265

== a stack's first cut
via v m1 m3 a
fp v via1 a 0 0 150 150
fp v via2 a 0 0 200 200
fp w m1 a -1000 -55 1000 205
fp w m2 a -1000 -55 1000 255
fp w m3 a -1000 -65 1000 265

== another net's metal
via v m2 m3 a
fp v via2 a 0 0 200 200
fp v m2 a -85 -40 285 240
fp v m3 a -65 -65 265 265
fp w m2 b -1000 -40 1000 240
fp w m3 b -1000 -65 1000 265

== native metal below and above
via v m2 m3 a
fp v via2 a 0 0 200 200
base m2 a -1000 -40 1000 240
base m3 a -1000 -65 1000 265

== a landing on no native metal
via v m2 m3 a
access v
fp v via2 a 0 0 200 200
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265

== a landing on another net's native metal
via v m2 m3 a
access v
fp v via2 a 0 0 200 200
base m2 b -1000 -40 1000 240
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265

== a landing on native metal of its net
via v m2 m3 a
access v
fp v via2 a 0 0 200 200
base m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265

== a landing on native metal that it misses
via v m2 m3 a
access v
fp v via2 a 0 0 200 200
base m2 a 200 -40 1000 240
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265

== two vias that share a track
via u m2 m3 a
via v m2 m3 a
fp u via2 a -600 0 -400 200
fp v via2 a 400 0 600 200
fp w m2 a -2000 -40 2000 240
fp w m3 a -2000 -65 2000 265

== two vias that share a column
via u m2 m3 a
via v m2 m3 a
fp u via2 a 0 -600 200 -400
fp v via2 a 0 400 200 600
fp w m2 a -65 -2000 265 2000
fp w m3 a -65 -2000 265 2000

== two vias that share a square diagonally
via u m2 m3 a
via v m2 m3 a
fp u via2 a -600 -600 -400 -400
fp v via2 a 400 400 600 600
fp w m2 a -2000 -2000 2000 2000
fp w m3 a -2000 -2000 2000 2000

== two vias that share a square nearer across
via u m2 m3 a
via v m2 m3 a
fp u via2 a -300 -700 -100 -500
fp v via2 a 100 500 300 700
fp w m2 a -2000 -2000 2000 2000
fp w m3 a -2000 -2000 2000 2000

== the halfway line off the grid
via u m2 m3 a
via v m2 m3 a
fp u via2 a -605 0 -405 200
fp v via2 a 400 0 600 200
fp w m2 a -2000 -40 2000 240
fp w m3 a -2000 -65 2000 265

== three vias on a track
via u m2 m3 a
via v m2 m3 a
via x m2 m3 a
fp u via2 a -1200 0 -1000 200
fp v via2 a 0 0 200 200
fp x via2 a 1000 0 1200 200
fp w m2 a -3000 -40 3000 240
fp w m3 a -3000 -65 3000 265

== two vias of two nets
via u m2 m3 a
via v m2 m3 b
fp u via2 a -600 0 -400 200
fp v via2 b 400 0 600 200
fp w m2 a -2000 -40 0 240
fp w m3 a -2000 -65 0 265
fp x m2 b 100 -40 2000 240
fp x m3 b 100 -65 2000 265

== two vias that share only their shape below
via u m2 m3 a
via v m2 m3 a
fp u via2 a -600 0 -400 200
fp v via2 a 400 0 600 200
fp w m2 a -2000 -40 2000 240
fp w m3 a -2000 -65 0 265
fp x m3 a 100 -65 2000 265

== two vias that clash
via u m2 m3 a
via v m2 m3 b
fp u via2 a -500 0 -300 200
fp v via2 b 300 0 500 200
fp w m2 a -2000 -40 50 240
fp w m3 a -2000 -65 50 265
fp x m2 b -50 -40 2000 240
fp x m3 b -50 -65 2000 265

== two vias of two cut layers near
via u m2 m3 a
via v m1 m2 b
fp u via2 a -500 0 -300 200
fp v via1 b 300 0 450 150
fp w m2 a -2000 -40 50 240
fp w m3 a -2000 -65 50 265
fp x m1 b -50 -55 2000 205
fp x m2 b -50 -55 2000 205

== a cut drawn before
via v m2 m3 a
fp v via2 a 0 0 200 200
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265
base via2 b 400 0 600 200

== a cut drawn before far off
via v m2 m3 a
fp v via2 a 0 0 200 200
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265
base via2 b 400 5000 600 5200

== another via's cut near
via v m2 m3 a
via u m2 m3 a
fp v via2 a 0 0 200 200
fp u via2 a 0 600 200 800
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265
fp y m2 a -65 560 265 840
fp y m3 a -65 535 265 865

== a shape off the grid
via v m2 m3 a
fp v via2 a 0 0 200 200
base m2 a -1003 -40 1000 240
fp w m3 a -1000 -65 1000 265

== a matched figure that snaps to none
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -60 3000 320
around v via1 m1 -3
around v via1 m2 -4

== a matched figure of another cut
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -60 3000 320
around v via2 m2 60

== two vias at one place
via u m2 m3 a
via v m2 m3 a
fp u via2 a 0 0 200 200
fp v via2 a 0 0 200 200
fp w m2 a -2000 -40 2000 240
fp w m3 a -2000 -65 2000 265

== a cut off the grid
cut via2 size_nm 203
via v m2 m3 a
fp v via2 a 0 0 200 200
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265

== a cut drawn before off the grid
via v m2 m3 a
fp v via2 a 0 0 200 200
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265
base via2 b 401 0 601 200

== a pad as its wire and a wire beside
via v m2 m3 a
fp v via2 a 0 0 200 200
fp v m2 a -1000 -40 1000 240
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265
fp x m3 a -1000 500 1000 830

== shields that the cuts keep
via v m2 m3 a
fp v via2 a 0 0 200 200
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265
base m3 s 3000 0 3300 5000
base m3 g 2600 0 2900 5000
base m3 g 3400 0 3700 5000
shield s g

# A pad of m3 no taller than a via's pads there alone, 750 nm, holds two
# cuts of via2 one above the other, which make it a column of o's under s's
# column on m4.
== a via whose cuts the shields lose
via v m2 m3 o
fp v via2 o 50 1000 250 1200
fp v m2 o 10 915 290 1685
fp v m3 o -15 935 315 1665
base m4 s 0 0 300 5000
base m4 g -400 0 -100 5000
base m4 g 400 0 700 5000
shield s g

== two vias of which the shields lose one
via v m2 m3 o
via u m2 m3 o
fp v via2 o 50 1000 250 1200
fp v m2 o 10 915 290 1685
fp v m3 o -15 935 315 1665
fp u via2 o 2050 1000 2250 1200
fp u m2 o 2010 915 2290 1685
fp u m3 o 1985 935 2315 1665
base m4 s 0 0 300 5000
base m4 g -400 0 -100 5000
base m4 g 400 0 700 5000
shield s g

== two vias that the shields lose both of
via v m2 m3 o
via u m2 m3 o
fp v via2 o 50 1000 250 1200
fp v m2 o 10 915 290 1685
fp v m3 o -15 935 315 1665
fp u via2 o 50 3000 250 3200
fp u m2 o 10 2915 290 3685
fp u m3 o -15 2935 315 3665
base m4 s 0 0 300 5000
base m4 g -400 0 -100 5000
base m4 g 400 0 700 5000
shield s g

== a via whose cuts the shields shrink
via v m2 m3 o
fp v via2 o 50 1000 250 1200
fp v m2 o 10 915 290 1705
fp v m2 o -35 960 735 1240
fp v m3 o -15 935 315 1685
fp v m3 o -15 935 715 1265
base m4 s 0 0 300 5000
base m4 g -400 0 -100 5000
base m4 g 400 0 700 5000
shield s g

== a column that the shields' check finds before
via v m2 m3 o
fp v via2 o 50 1000 250 1200
fp v m2 o 10 915 290 2085
fp v m3 o -15 935 315 2065
base m4 s 0 0 300 5000
base m4 g -400 0 -100 5000
base m4 g 400 0 700 5000
shield s g

# At a pitch below 0: refused where it leaves nothing of the shapes that the
# cut lands on grown by it, 330 nm tall here, where Rect raised a bare
# ValueError, and where cut_room would place cuts; and the via's one cut
# kept where no range holds a cut, whatever the pitch.
== a narrow contact at a pitch below 0
cut via2 space_nm -1000
via v m2 m3 a
fp v via2 a 0 0 200 200
fp v m2 a -85 -40 285 240
fp v m3 a -65 -65 265 265

== a contact at a pitch below 0 that its shapes just hold
cut via2 space_nm -360
via v m2 m3 a
fp v via2 a 0 0 200 200
fp v m2 a -85 -40 285 240
fp v m3 a -65 -65 265 265

== a contact at a pitch below 0 that its shapes just don't hold
cut via2 space_nm -365
via v m2 m3 a
fp v via2 a 0 0 200 200
fp v m2 a -85 -40 285 240
fp v m3 a -65 -65 265 265

== a wide contact at a pitch below 0
cut via2 space_nm -1000
via v m2 m3 a
fp v via2 a 0 0 200 200
fp w m2 a -1000 -1000 1000 1000
fp w m3 a -1000 -1000 1000 1000

== a contact at a pitch below 0 with no room
cut via2 space_nm -360
via v m2 m3 a
fp v via2 a 0 0 200 200
fp w m2 a -1000 -40 1000 240
fp v m3 a 0 0 200 200
fp w m3 a 0 -1000 200 1000

# v's and u's cuts make columns of t on m3, each a problem of t's shield of
# its own, both under s's column on m4, one problem of s's: without v, s's
# names u's span alone, one problem fewer but not a subset of those added,
# and so without u, so neither is needed, and every via loses its furthest
# cuts, w's too, which adds none and keeps two of three.
== vias that the shields need none of
via v m2 m3 t
via u m2 m3 t
via w m2 m3 o
fp v via2 t 50 1000 250 1200
fp v m2 t 10 915 290 1685
fp v m3 t -15 935 315 1665
fp u via2 t 50 3000 250 3200
fp u m2 t 10 2915 290 3685
fp u m3 t -15 2935 315 3665
fp w via2 o 4100 1000 4300 1200
fp w m2 o 4000 960 5300 1240
fp w m3 o 4000 935 5300 1265
base m4 s 0 0 300 5000
base m4 g -400 0 -100 5000
base m4 g 400 0 700 5000
shield s g
shield t g

== another net's native metal
via v m2 m3 a
fp v via2 a 0 0 200 200
fp v m2 a -85 -40 285 240
fp v m3 a -65 -65 265 265
base m2 b -1000 -40 1000 240
base m3 b -1000 -65 1000 265

# With via2 1 um apart, a cut drawn before 300 nm past the shapes' end, more
# than a cut's size but within its size and the space, keeps the cuts 1 um
# from it.
== a cut drawn before past the shapes
cut via2 space_nm 1000
via v m2 m3 a
fp v via2 a 0 0 200 200
fp w m2 a -3000 -40 3000 240
fp w m3 a -3000 -65 3000 265
base via2 b 3300 0 3500 200

# A matched device's first cut, as `_on_line` would put its cuts on its one
# cut's line, where the port stops (8b): its figure below alone, which the
# figure of the conductor above doesn't stand for, and both.
== a matched figure below alone
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -60 3000 320
around v via1 m1 60
around v via1 m2 -3

== a matched via
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -60 3000 320
around v via1 m2 60

# A cut drawn before beyond the shapes grown by a size and the space, which
# the via's cuts leave out: it would break the symmetry of the shapes about
# the one cut, which cut_room keeps in the fill.
== a cut drawn before that would break a symmetry
via v m2 m3 a
fp v via2 a -100 -100 100 100
fp w m2 a -775 -370 775 370
fp w m3 a -810 -405 810 405
base via2 b -2405 1210 -2205 1410

# Two nets' shapes on the same rectangles, a short that contact_cuts doesn't
# judge: their vias share no shape, as a shape is its net's, so each fills
# the whole track, and their cuts clash.
== two vias of two nets on the same rectangles
via u m2 m3 a
via v m2 m3 b
fp u via2 a -600 0 -400 200
fp v via2 b 400 0 600 200
fp w m2 a -2000 -40 2000 240
fp w m3 a -2000 -65 2000 265
fp x m2 b -2000 -40 2000 240
fp x m3 b -2000 -65 2000 265

# The line halfway between u's and v's cuts, less half the space, off the
# grid, rounded away from the line to it: v's cuts from x = 0.1 um, which
# its track's end makes the slack of their array two grid steps.
== the halfway line off the grid at a track's end
via u m2 m3 a
via v m2 m3 a
fp u via2 a -605 0 -405 200
fp v via2 a 400 0 600 200
fp w m2 a -2000 -40 1995 240
fp w m3 a -2000 -65 1995 265
"#;

// The Python's answers (scratch/step8/cuts_cases.py).
const CONTACT_EXPECTED: &str = r#"== one fits
v via2 a $zero+0 $zero+0 $zero+200 $zero+200
v m2 a $zero+-85 $zero+-40 $zero+285 $zero+240
v m3 a $zero+-65 $zero+-65 $zero+265 $zero+265
== two along a track
v via2 a $zero+-900 $zero+0 $zero+-700 $zero+200
v via2 a $zero+-500 $zero+0 $zero+-300 $zero+200
v via2 a $zero+-100 $zero+0 $zero+100 $zero+200
v via2 a $zero+300 $zero+0 $zero+500 $zero+200
v via2 a $zero+700 $zero+0 $zero+900 $zero+200
v m2 a $zero+-85 $zero+-40 $zero+285 $zero+240
v m3 a $zero+-65 $zero+-65 $zero+265 $zero+265
w m2 a $zero+-1000 $zero+-40 $zero+1000 $zero+240
w m3 a $zero+-1000 $zero+-65 $zero+1000 $zero+265
== two along a column
v via2 a $zero+0 $zero+-900 $zero+200 $zero+-700
v via2 a $zero+0 $zero+-500 $zero+200 $zero+-300
v via2 a $zero+0 $zero+-100 $zero+200 $zero+100
v via2 a $zero+0 $zero+300 $zero+200 $zero+500
v via2 a $zero+0 $zero+700 $zero+200 $zero+900
v m2 a $zero+-85 $zero+-40 $zero+285 $zero+240
v m3 a $zero+-65 $zero+-65 $zero+265 $zero+265
w m2 a $zero+-65 $zero+-1000 $zero+265 $zero+1000
w m3 a $zero+-65 $zero+-1000 $zero+265 $zero+1000
== an array on gf180mcuD
v via1 a $zero+130 $zero+130 $zero+390 $zero+390
v via1 a $zero+130 $zero+750 $zero+390 $zero+1010
v via1 a $zero+130 $zero+1370 $zero+390 $zero+1630
v via1 a $zero+130 $zero+1990 $zero+390 $zero+2250
v via1 a $zero+130 $zero+2610 $zero+390 $zero+2870
v via1 a $zero+750 $zero+130 $zero+1010 $zero+390
v via1 a $zero+750 $zero+750 $zero+1010 $zero+1010
v via1 a $zero+750 $zero+1370 $zero+1010 $zero+1630
v via1 a $zero+750 $zero+1990 $zero+1010 $zero+2250
v via1 a $zero+750 $zero+2610 $zero+1010 $zero+2870
v via1 a $zero+1370 $zero+130 $zero+1630 $zero+390
v via1 a $zero+1370 $zero+750 $zero+1630 $zero+1010
v via1 a $zero+1370 $zero+1370 $zero+1630 $zero+1630
v via1 a $zero+1370 $zero+1990 $zero+1630 $zero+2250
v via1 a $zero+1370 $zero+2610 $zero+1630 $zero+2870
v via1 a $zero+1990 $zero+130 $zero+2250 $zero+390
v via1 a $zero+1990 $zero+750 $zero+2250 $zero+1010
v via1 a $zero+1990 $zero+1370 $zero+2250 $zero+1630
v via1 a $zero+1990 $zero+1990 $zero+2250 $zero+2250
v via1 a $zero+1990 $zero+2610 $zero+2250 $zero+2870
v via1 a $zero+2610 $zero+130 $zero+2870 $zero+390
v via1 a $zero+2610 $zero+750 $zero+2870 $zero+1010
v via1 a $zero+2610 $zero+1370 $zero+2870 $zero+1630
v via1 a $zero+2610 $zero+1990 $zero+2870 $zero+2250
v via1 a $zero+2610 $zero+2610 $zero+2870 $zero+2870
v m1 a $zero+0 $zero+0 $zero+3000 $zero+3000
v m2 a $zero+0 $zero+0 $zero+3000 $zero+3000
== a row on gf180mcuD
v via1 a $zero+70 $zero+0 $zero+330 $zero+260
v via1 a $zero+590 $zero+0 $zero+850 $zero+260
v via1 a $zero+1110 $zero+0 $zero+1370 $zero+260
v via1 a $zero+1630 $zero+0 $zero+1890 $zero+260
v via1 a $zero+2150 $zero+0 $zero+2410 $zero+260
v via1 a $zero+2670 $zero+0 $zero+2930 $zero+260
v m1 a $zero+0 $zero+-60 $zero+3000 $zero+320
v m2 a $zero+0 $zero+-60 $zero+3000 $zero+320
== at a point
v via2 a $zero+100 $zero+1900 $zero+300 $zero+2100
v via2 a $zero+500 $zero+1900 $zero+700 $zero+2100
v via2 a $zero+900 $zero+1900 $zero+1100 $zero+2100
v via2 a $zero+1300 $zero+1900 $zero+1500 $zero+2100
v via2 a $zero+1700 $zero+1900 $zero+1900 $zero+2100
v m2 a v.x+-1000 v.y+-140 v.x+1000 v.y+140
v m3 a v.x+-1000 v.y+-165 v.x+1000 v.y+165
x m2 b v.x+-1000 v.y+500 v.x+1000 v.y+780
== a via of two cuts on its layer
v via2 a $zero+0 $zero+0 $zero+200 $zero+200
v via2 a $zero+400 $zero+0 $zero+600 $zero+200
w m2 a $zero+-1000 $zero+-40 $zero+1000 $zero+240
w m3 a $zero+-1000 $zero+-65 $zero+1000 $zero+265
== a via of no cut on its first layer
v via3 a $zero+0 $zero+0 $zero+200 $zero+200
w m2 a $zero+-1000 $zero+-40 $zero+1000 $zero+240
w m3 a $zero+-1000 $zero+-65 $zero+1000 $zero+265
w m4 a $zero+-1000 $zero+-65 $zero+1000 $zero+265
== a stack's first cut
v via1 a $zero+-875 $zero+0 $zero+-725 $zero+150
v via1 a $zero+-555 $zero+0 $zero+-405 $zero+150
v via1 a $zero+-235 $zero+0 $zero+-85 $zero+150
v via1 a $zero+85 $zero+0 $zero+235 $zero+150
v via1 a $zero+405 $zero+0 $zero+555 $zero+150
v via1 a $zero+725 $zero+0 $zero+875 $zero+150
v via2 a $zero+0 $zero+0 $zero+200 $zero+200
w m1 a $zero+-1000 $zero+-55 $zero+1000 $zero+205
w m2 a $zero+-1000 $zero+-55 $zero+1000 $zero+255
w m3 a $zero+-1000 $zero+-65 $zero+1000 $zero+265
== another net's metal
v via2 a $zero+0 $zero+0 $zero+200 $zero+200
v m2 a $zero+-85 $zero+-40 $zero+285 $zero+240
v m3 a $zero+-65 $zero+-65 $zero+265 $zero+265
w m2 b $zero+-1000 $zero+-40 $zero+1000 $zero+240
w m3 b $zero+-1000 $zero+-65 $zero+1000 $zero+265
== native metal below and above
v via2 a $zero+-900 $zero+0 $zero+-700 $zero+200
v via2 a $zero+-500 $zero+0 $zero+-300 $zero+200
v via2 a $zero+-100 $zero+0 $zero+100 $zero+200
v via2 a $zero+300 $zero+0 $zero+500 $zero+200
v via2 a $zero+700 $zero+0 $zero+900 $zero+200
== a landing on no native metal
v via2 a $zero+0 $zero+0 $zero+200 $zero+200
w m2 a $zero+-1000 $zero+-40 $zero+1000 $zero+240
w m3 a $zero+-1000 $zero+-65 $zero+1000 $zero+265
== a landing on another net's native metal
v via2 a $zero+0 $zero+0 $zero+200 $zero+200
w m2 a $zero+-1000 $zero+-40 $zero+1000 $zero+240
w m3 a $zero+-1000 $zero+-65 $zero+1000 $zero+265
== a landing on native metal of its net
v via2 a $zero+-900 $zero+0 $zero+-700 $zero+200
v via2 a $zero+-500 $zero+0 $zero+-300 $zero+200
v via2 a $zero+-100 $zero+0 $zero+100 $zero+200
v via2 a $zero+300 $zero+0 $zero+500 $zero+200
v via2 a $zero+700 $zero+0 $zero+900 $zero+200
w m3 a $zero+-1000 $zero+-65 $zero+1000 $zero+265
== a landing on native metal that it misses
v via2 a $zero+0 $zero+0 $zero+200 $zero+200
w m2 a $zero+-1000 $zero+-40 $zero+1000 $zero+240
w m3 a $zero+-1000 $zero+-65 $zero+1000 $zero+265
== two vias that share a track
u via2 a $zero+-1905 $zero+0 $zero+-1705 $zero+200
u via2 a $zero+-1505 $zero+0 $zero+-1305 $zero+200
u via2 a $zero+-1105 $zero+0 $zero+-905 $zero+200
u via2 a $zero+-705 $zero+0 $zero+-505 $zero+200
u via2 a $zero+-305 $zero+0 $zero+-105 $zero+200
v via2 a $zero+105 $zero+0 $zero+305 $zero+200
v via2 a $zero+505 $zero+0 $zero+705 $zero+200
v via2 a $zero+905 $zero+0 $zero+1105 $zero+200
v via2 a $zero+1305 $zero+0 $zero+1505 $zero+200
v via2 a $zero+1705 $zero+0 $zero+1905 $zero+200
w m2 a $zero+-2000 $zero+-40 $zero+2000 $zero+240
w m3 a $zero+-2000 $zero+-65 $zero+2000 $zero+265
== two vias that share a column
u via2 a $zero+0 $zero+-1905 $zero+200 $zero+-1705
u via2 a $zero+0 $zero+-1505 $zero+200 $zero+-1305
u via2 a $zero+0 $zero+-1105 $zero+200 $zero+-905
u via2 a $zero+0 $zero+-705 $zero+200 $zero+-505
u via2 a $zero+0 $zero+-305 $zero+200 $zero+-105
v via2 a $zero+0 $zero+105 $zero+200 $zero+305
v via2 a $zero+0 $zero+505 $zero+200 $zero+705
v via2 a $zero+0 $zero+905 $zero+200 $zero+1105
v via2 a $zero+0 $zero+1305 $zero+200 $zero+1505
v via2 a $zero+0 $zero+1705 $zero+200 $zero+1905
w m2 a $zero+-65 $zero+-2000 $zero+265 $zero+2000
w m3 a $zero+-65 $zero+-2000 $zero+265 $zero+2000
== two vias that share a square diagonally
u via2 a $zero+-1905 $zero+-1900 $zero+-1705 $zero+-1700
u via2 a $zero+-1905 $zero+-1500 $zero+-1705 $zero+-1300
u via2 a $zero+-1905 $zero+-1100 $zero+-1705 $zero+-900
u via2 a $zero+-1905 $zero+-700 $zero+-1705 $zero+-500
u via2 a $zero+-1905 $zero+-300 $zero+-1705 $zero+-100
u via2 a $zero+-1905 $zero+100 $zero+-1705 $zero+300
u via2 a $zero+-1905 $zero+500 $zero+-1705 $zero+700
u via2 a $zero+-1905 $zero+900 $zero+-1705 $zero+1100
u via2 a $zero+-1905 $zero+1300 $zero+-1705 $zero+1500
u via2 a $zero+-1905 $zero+1700 $zero+-1705 $zero+1900
u via2 a $zero+-1505 $zero+-1900 $zero+-1305 $zero+-1700
u via2 a $zero+-1505 $zero+-1500 $zero+-1305 $zero+-1300
u via2 a $zero+-1505 $zero+-1100 $zero+-1305 $zero+-900
u via2 a $zero+-1505 $zero+-700 $zero+-1305 $zero+-500
u via2 a $zero+-1505 $zero+-300 $zero+-1305 $zero+-100
u via2 a $zero+-1505 $zero+100 $zero+-1305 $zero+300
u via2 a $zero+-1505 $zero+500 $zero+-1305 $zero+700
u via2 a $zero+-1505 $zero+900 $zero+-1305 $zero+1100
u via2 a $zero+-1505 $zero+1300 $zero+-1305 $zero+1500
u via2 a $zero+-1505 $zero+1700 $zero+-1305 $zero+1900
u via2 a $zero+-1105 $zero+-1900 $zero+-905 $zero+-1700
u via2 a $zero+-1105 $zero+-1500 $zero+-905 $zero+-1300
u via2 a $zero+-1105 $zero+-1100 $zero+-905 $zero+-900
u via2 a $zero+-1105 $zero+-700 $zero+-905 $zero+-500
u via2 a $zero+-1105 $zero+-300 $zero+-905 $zero+-100
u via2 a $zero+-1105 $zero+100 $zero+-905 $zero+300
u via2 a $zero+-1105 $zero+500 $zero+-905 $zero+700
u via2 a $zero+-1105 $zero+900 $zero+-905 $zero+1100
u via2 a $zero+-1105 $zero+1300 $zero+-905 $zero+1500
u via2 a $zero+-1105 $zero+1700 $zero+-905 $zero+1900
u via2 a $zero+-705 $zero+-1900 $zero+-505 $zero+-1700
u via2 a $zero+-705 $zero+-1500 $zero+-505 $zero+-1300
u via2 a $zero+-705 $zero+-1100 $zero+-505 $zero+-900
u via2 a $zero+-705 $zero+-700 $zero+-505 $zero+-500
u via2 a $zero+-705 $zero+-300 $zero+-505 $zero+-100
u via2 a $zero+-705 $zero+100 $zero+-505 $zero+300
u via2 a $zero+-705 $zero+500 $zero+-505 $zero+700
u via2 a $zero+-705 $zero+900 $zero+-505 $zero+1100
u via2 a $zero+-705 $zero+1300 $zero+-505 $zero+1500
u via2 a $zero+-705 $zero+1700 $zero+-505 $zero+1900
u via2 a $zero+-305 $zero+-1900 $zero+-105 $zero+-1700
u via2 a $zero+-305 $zero+-1500 $zero+-105 $zero+-1300
u via2 a $zero+-305 $zero+-1100 $zero+-105 $zero+-900
u via2 a $zero+-305 $zero+-700 $zero+-105 $zero+-500
u via2 a $zero+-305 $zero+-300 $zero+-105 $zero+-100
u via2 a $zero+-305 $zero+100 $zero+-105 $zero+300
u via2 a $zero+-305 $zero+500 $zero+-105 $zero+700
u via2 a $zero+-305 $zero+900 $zero+-105 $zero+1100
u via2 a $zero+-305 $zero+1300 $zero+-105 $zero+1500
u via2 a $zero+-305 $zero+1700 $zero+-105 $zero+1900
v via2 a $zero+105 $zero+-1900 $zero+305 $zero+-1700
v via2 a $zero+105 $zero+-1500 $zero+305 $zero+-1300
v via2 a $zero+105 $zero+-1100 $zero+305 $zero+-900
v via2 a $zero+105 $zero+-700 $zero+305 $zero+-500
v via2 a $zero+105 $zero+-300 $zero+305 $zero+-100
v via2 a $zero+105 $zero+100 $zero+305 $zero+300
v via2 a $zero+105 $zero+500 $zero+305 $zero+700
v via2 a $zero+105 $zero+900 $zero+305 $zero+1100
v via2 a $zero+105 $zero+1300 $zero+305 $zero+1500
v via2 a $zero+105 $zero+1700 $zero+305 $zero+1900
v via2 a $zero+505 $zero+-1900 $zero+705 $zero+-1700
v via2 a $zero+505 $zero+-1500 $zero+705 $zero+-1300
v via2 a $zero+505 $zero+-1100 $zero+705 $zero+-900
v via2 a $zero+505 $zero+-700 $zero+705 $zero+-500
v via2 a $zero+505 $zero+-300 $zero+705 $zero+-100
v via2 a $zero+505 $zero+100 $zero+705 $zero+300
v via2 a $zero+505 $zero+500 $zero+705 $zero+700
v via2 a $zero+505 $zero+900 $zero+705 $zero+1100
v via2 a $zero+505 $zero+1300 $zero+705 $zero+1500
v via2 a $zero+505 $zero+1700 $zero+705 $zero+1900
v via2 a $zero+905 $zero+-1900 $zero+1105 $zero+-1700
v via2 a $zero+905 $zero+-1500 $zero+1105 $zero+-1300
v via2 a $zero+905 $zero+-1100 $zero+1105 $zero+-900
v via2 a $zero+905 $zero+-700 $zero+1105 $zero+-500
v via2 a $zero+905 $zero+-300 $zero+1105 $zero+-100
v via2 a $zero+905 $zero+100 $zero+1105 $zero+300
v via2 a $zero+905 $zero+500 $zero+1105 $zero+700
v via2 a $zero+905 $zero+900 $zero+1105 $zero+1100
v via2 a $zero+905 $zero+1300 $zero+1105 $zero+1500
v via2 a $zero+905 $zero+1700 $zero+1105 $zero+1900
v via2 a $zero+1305 $zero+-1900 $zero+1505 $zero+-1700
v via2 a $zero+1305 $zero+-1500 $zero+1505 $zero+-1300
v via2 a $zero+1305 $zero+-1100 $zero+1505 $zero+-900
v via2 a $zero+1305 $zero+-700 $zero+1505 $zero+-500
v via2 a $zero+1305 $zero+-300 $zero+1505 $zero+-100
v via2 a $zero+1305 $zero+100 $zero+1505 $zero+300
v via2 a $zero+1305 $zero+500 $zero+1505 $zero+700
v via2 a $zero+1305 $zero+900 $zero+1505 $zero+1100
v via2 a $zero+1305 $zero+1300 $zero+1505 $zero+1500
v via2 a $zero+1305 $zero+1700 $zero+1505 $zero+1900
v via2 a $zero+1705 $zero+-1900 $zero+1905 $zero+-1700
v via2 a $zero+1705 $zero+-1500 $zero+1905 $zero+-1300
v via2 a $zero+1705 $zero+-1100 $zero+1905 $zero+-900
v via2 a $zero+1705 $zero+-700 $zero+1905 $zero+-500
v via2 a $zero+1705 $zero+-300 $zero+1905 $zero+-100
v via2 a $zero+1705 $zero+100 $zero+1905 $zero+300
v via2 a $zero+1705 $zero+500 $zero+1905 $zero+700
v via2 a $zero+1705 $zero+900 $zero+1905 $zero+1100
v via2 a $zero+1705 $zero+1300 $zero+1905 $zero+1500
v via2 a $zero+1705 $zero+1700 $zero+1905 $zero+1900
w m2 a $zero+-2000 $zero+-2000 $zero+2000 $zero+2000
w m3 a $zero+-2000 $zero+-2000 $zero+2000 $zero+2000
== two vias that share a square nearer across
u via2 a $zero+-1900 $zero+-1905 $zero+-1700 $zero+-1705
u via2 a $zero+-1900 $zero+-1505 $zero+-1700 $zero+-1305
u via2 a $zero+-1900 $zero+-1105 $zero+-1700 $zero+-905
u via2 a $zero+-1900 $zero+-705 $zero+-1700 $zero+-505
u via2 a $zero+-1900 $zero+-305 $zero+-1700 $zero+-105
u via2 a $zero+-1500 $zero+-1905 $zero+-1300 $zero+-1705
u via2 a $zero+-1500 $zero+-1505 $zero+-1300 $zero+-1305
u via2 a $zero+-1500 $zero+-1105 $zero+-1300 $zero+-905
u via2 a $zero+-1500 $zero+-705 $zero+-1300 $zero+-505
u via2 a $zero+-1500 $zero+-305 $zero+-1300 $zero+-105
u via2 a $zero+-1100 $zero+-1905 $zero+-900 $zero+-1705
u via2 a $zero+-1100 $zero+-1505 $zero+-900 $zero+-1305
u via2 a $zero+-1100 $zero+-1105 $zero+-900 $zero+-905
u via2 a $zero+-1100 $zero+-705 $zero+-900 $zero+-505
u via2 a $zero+-1100 $zero+-305 $zero+-900 $zero+-105
u via2 a $zero+-700 $zero+-1905 $zero+-500 $zero+-1705
u via2 a $zero+-700 $zero+-1505 $zero+-500 $zero+-1305
u via2 a $zero+-700 $zero+-1105 $zero+-500 $zero+-905
u via2 a $zero+-700 $zero+-705 $zero+-500 $zero+-505
u via2 a $zero+-700 $zero+-305 $zero+-500 $zero+-105
u via2 a $zero+-300 $zero+-1905 $zero+-100 $zero+-1705
u via2 a $zero+-300 $zero+-1505 $zero+-100 $zero+-1305
u via2 a $zero+-300 $zero+-1105 $zero+-100 $zero+-905
u via2 a $zero+-300 $zero+-705 $zero+-100 $zero+-505
u via2 a $zero+-300 $zero+-305 $zero+-100 $zero+-105
u via2 a $zero+100 $zero+-1905 $zero+300 $zero+-1705
u via2 a $zero+100 $zero+-1505 $zero+300 $zero+-1305
u via2 a $zero+100 $zero+-1105 $zero+300 $zero+-905
u via2 a $zero+100 $zero+-705 $zero+300 $zero+-505
u via2 a $zero+100 $zero+-305 $zero+300 $zero+-105
u via2 a $zero+500 $zero+-1905 $zero+700 $zero+-1705
u via2 a $zero+500 $zero+-1505 $zero+700 $zero+-1305
u via2 a $zero+500 $zero+-1105 $zero+700 $zero+-905
u via2 a $zero+500 $zero+-705 $zero+700 $zero+-505
u via2 a $zero+500 $zero+-305 $zero+700 $zero+-105
u via2 a $zero+900 $zero+-1905 $zero+1100 $zero+-1705
u via2 a $zero+900 $zero+-1505 $zero+1100 $zero+-1305
u via2 a $zero+900 $zero+-1105 $zero+1100 $zero+-905
u via2 a $zero+900 $zero+-705 $zero+1100 $zero+-505
u via2 a $zero+900 $zero+-305 $zero+1100 $zero+-105
u via2 a $zero+1300 $zero+-1905 $zero+1500 $zero+-1705
u via2 a $zero+1300 $zero+-1505 $zero+1500 $zero+-1305
u via2 a $zero+1300 $zero+-1105 $zero+1500 $zero+-905
u via2 a $zero+1300 $zero+-705 $zero+1500 $zero+-505
u via2 a $zero+1300 $zero+-305 $zero+1500 $zero+-105
u via2 a $zero+1700 $zero+-1905 $zero+1900 $zero+-1705
u via2 a $zero+1700 $zero+-1505 $zero+1900 $zero+-1305
u via2 a $zero+1700 $zero+-1105 $zero+1900 $zero+-905
u via2 a $zero+1700 $zero+-705 $zero+1900 $zero+-505
u via2 a $zero+1700 $zero+-305 $zero+1900 $zero+-105
v via2 a $zero+-1900 $zero+105 $zero+-1700 $zero+305
v via2 a $zero+-1900 $zero+505 $zero+-1700 $zero+705
v via2 a $zero+-1900 $zero+905 $zero+-1700 $zero+1105
v via2 a $zero+-1900 $zero+1305 $zero+-1700 $zero+1505
v via2 a $zero+-1900 $zero+1705 $zero+-1700 $zero+1905
v via2 a $zero+-1500 $zero+105 $zero+-1300 $zero+305
v via2 a $zero+-1500 $zero+505 $zero+-1300 $zero+705
v via2 a $zero+-1500 $zero+905 $zero+-1300 $zero+1105
v via2 a $zero+-1500 $zero+1305 $zero+-1300 $zero+1505
v via2 a $zero+-1500 $zero+1705 $zero+-1300 $zero+1905
v via2 a $zero+-1100 $zero+105 $zero+-900 $zero+305
v via2 a $zero+-1100 $zero+505 $zero+-900 $zero+705
v via2 a $zero+-1100 $zero+905 $zero+-900 $zero+1105
v via2 a $zero+-1100 $zero+1305 $zero+-900 $zero+1505
v via2 a $zero+-1100 $zero+1705 $zero+-900 $zero+1905
v via2 a $zero+-700 $zero+105 $zero+-500 $zero+305
v via2 a $zero+-700 $zero+505 $zero+-500 $zero+705
v via2 a $zero+-700 $zero+905 $zero+-500 $zero+1105
v via2 a $zero+-700 $zero+1305 $zero+-500 $zero+1505
v via2 a $zero+-700 $zero+1705 $zero+-500 $zero+1905
v via2 a $zero+-300 $zero+105 $zero+-100 $zero+305
v via2 a $zero+-300 $zero+505 $zero+-100 $zero+705
v via2 a $zero+-300 $zero+905 $zero+-100 $zero+1105
v via2 a $zero+-300 $zero+1305 $zero+-100 $zero+1505
v via2 a $zero+-300 $zero+1705 $zero+-100 $zero+1905
v via2 a $zero+100 $zero+105 $zero+300 $zero+305
v via2 a $zero+100 $zero+505 $zero+300 $zero+705
v via2 a $zero+100 $zero+905 $zero+300 $zero+1105
v via2 a $zero+100 $zero+1305 $zero+300 $zero+1505
v via2 a $zero+100 $zero+1705 $zero+300 $zero+1905
v via2 a $zero+500 $zero+105 $zero+700 $zero+305
v via2 a $zero+500 $zero+505 $zero+700 $zero+705
v via2 a $zero+500 $zero+905 $zero+700 $zero+1105
v via2 a $zero+500 $zero+1305 $zero+700 $zero+1505
v via2 a $zero+500 $zero+1705 $zero+700 $zero+1905
v via2 a $zero+900 $zero+105 $zero+1100 $zero+305
v via2 a $zero+900 $zero+505 $zero+1100 $zero+705
v via2 a $zero+900 $zero+905 $zero+1100 $zero+1105
v via2 a $zero+900 $zero+1305 $zero+1100 $zero+1505
v via2 a $zero+900 $zero+1705 $zero+1100 $zero+1905
v via2 a $zero+1300 $zero+105 $zero+1500 $zero+305
v via2 a $zero+1300 $zero+505 $zero+1500 $zero+705
v via2 a $zero+1300 $zero+905 $zero+1500 $zero+1105
v via2 a $zero+1300 $zero+1305 $zero+1500 $zero+1505
v via2 a $zero+1300 $zero+1705 $zero+1500 $zero+1905
v via2 a $zero+1700 $zero+105 $zero+1900 $zero+305
v via2 a $zero+1700 $zero+505 $zero+1900 $zero+705
v via2 a $zero+1700 $zero+905 $zero+1900 $zero+1105
v via2 a $zero+1700 $zero+1305 $zero+1900 $zero+1505
v via2 a $zero+1700 $zero+1705 $zero+1900 $zero+1905
w m2 a $zero+-2000 $zero+-2000 $zero+2000 $zero+2000
w m3 a $zero+-2000 $zero+-2000 $zero+2000 $zero+2000
== the halfway line off the grid
u via2 a $zero+-1910 $zero+0 $zero+-1710 $zero+200
u via2 a $zero+-1510 $zero+0 $zero+-1310 $zero+200
u via2 a $zero+-1110 $zero+0 $zero+-910 $zero+200
u via2 a $zero+-710 $zero+0 $zero+-510 $zero+200
u via2 a $zero+-310 $zero+0 $zero+-110 $zero+200
v via2 a $zero+105 $zero+0 $zero+305 $zero+200
v via2 a $zero+505 $zero+0 $zero+705 $zero+200
v via2 a $zero+905 $zero+0 $zero+1105 $zero+200
v via2 a $zero+1305 $zero+0 $zero+1505 $zero+200
v via2 a $zero+1705 $zero+0 $zero+1905 $zero+200
w m2 a $zero+-2000 $zero+-40 $zero+2000 $zero+240
w m3 a $zero+-2000 $zero+-65 $zero+2000 $zero+265
== three vias on a track
u via2 a $zero+-2855 $zero+0 $zero+-2655 $zero+200
u via2 a $zero+-2455 $zero+0 $zero+-2255 $zero+200
u via2 a $zero+-2055 $zero+0 $zero+-1855 $zero+200
u via2 a $zero+-1655 $zero+0 $zero+-1455 $zero+200
u via2 a $zero+-1255 $zero+0 $zero+-1055 $zero+200
u via2 a $zero+-855 $zero+0 $zero+-655 $zero+200
v via2 a $zero+-250 $zero+0 $zero+-50 $zero+200
v via2 a $zero+150 $zero+0 $zero+350 $zero+200
x via2 a $zero+705 $zero+0 $zero+905 $zero+200
x via2 a $zero+1105 $zero+0 $zero+1305 $zero+200
x via2 a $zero+1505 $zero+0 $zero+1705 $zero+200
x via2 a $zero+1905 $zero+0 $zero+2105 $zero+200
x via2 a $zero+2305 $zero+0 $zero+2505 $zero+200
x via2 a $zero+2705 $zero+0 $zero+2905 $zero+200
w m2 a $zero+-3000 $zero+-40 $zero+3000 $zero+240
w m3 a $zero+-3000 $zero+-65 $zero+3000 $zero+265
== two vias of two nets
u via2 a $zero+-1900 $zero+0 $zero+-1700 $zero+200
u via2 a $zero+-1500 $zero+0 $zero+-1300 $zero+200
u via2 a $zero+-1100 $zero+0 $zero+-900 $zero+200
u via2 a $zero+-700 $zero+0 $zero+-500 $zero+200
u via2 a $zero+-300 $zero+0 $zero+-100 $zero+200
v via2 b $zero+350 $zero+0 $zero+550 $zero+200
v via2 b $zero+750 $zero+0 $zero+950 $zero+200
v via2 b $zero+1150 $zero+0 $zero+1350 $zero+200
v via2 b $zero+1550 $zero+0 $zero+1750 $zero+200
w m2 a $zero+-2000 $zero+-40 $zero+0 $zero+240
w m3 a $zero+-2000 $zero+-65 $zero+0 $zero+265
x m2 b $zero+100 $zero+-40 $zero+2000 $zero+240
x m3 b $zero+100 $zero+-65 $zero+2000 $zero+265
== two vias that share only their shape below
u via2 a $zero+-1890 $zero+0 $zero+-1690 $zero+200
u via2 a $zero+-1490 $zero+0 $zero+-1290 $zero+200
u via2 a $zero+-1090 $zero+0 $zero+-890 $zero+200
u via2 a $zero+-690 $zero+0 $zero+-490 $zero+200
u via2 a $zero+-290 $zero+0 $zero+-90 $zero+200
v via2 a $zero+340 $zero+0 $zero+540 $zero+200
v via2 a $zero+740 $zero+0 $zero+940 $zero+200
v via2 a $zero+1140 $zero+0 $zero+1340 $zero+200
v via2 a $zero+1540 $zero+0 $zero+1740 $zero+200
w m2 a $zero+-2000 $zero+-40 $zero+2000 $zero+240
w m3 a $zero+-2000 $zero+-65 $zero+0 $zero+265
x m3 a $zero+100 $zero+-65 $zero+2000 $zero+265
== two vias that clash
u via2 a $zero+-500 $zero+0 $zero+-300 $zero+200
v via2 b $zero+300 $zero+0 $zero+500 $zero+200
w m2 a $zero+-2000 $zero+-40 $zero+50 $zero+240
w m3 a $zero+-2000 $zero+-65 $zero+50 $zero+265
x m2 b $zero+-50 $zero+-40 $zero+2000 $zero+240
x m3 b $zero+-50 $zero+-65 $zero+2000 $zero+265
== two vias of two cut layers near
u via2 a $zero+-1875 $zero+0 $zero+-1675 $zero+200
u via2 a $zero+-1475 $zero+0 $zero+-1275 $zero+200
u via2 a $zero+-1075 $zero+0 $zero+-875 $zero+200
u via2 a $zero+-675 $zero+0 $zero+-475 $zero+200
u via2 a $zero+-275 $zero+0 $zero+-75 $zero+200
v via1 b $zero+100 $zero+0 $zero+250 $zero+150
v via1 b $zero+420 $zero+0 $zero+570 $zero+150
v via1 b $zero+740 $zero+0 $zero+890 $zero+150
v via1 b $zero+1060 $zero+0 $zero+1210 $zero+150
v via1 b $zero+1380 $zero+0 $zero+1530 $zero+150
v via1 b $zero+1700 $zero+0 $zero+1850 $zero+150
w m2 a $zero+-2000 $zero+-40 $zero+50 $zero+240
w m3 a $zero+-2000 $zero+-65 $zero+50 $zero+265
x m1 b $zero+-50 $zero+-55 $zero+2000 $zero+205
x m2 b $zero+-50 $zero+-55 $zero+2000 $zero+205
== a cut drawn before
v via2 a $zero+-900 $zero+0 $zero+-700 $zero+200
v via2 a $zero+-500 $zero+0 $zero+-300 $zero+200
v via2 a $zero+-100 $zero+0 $zero+100 $zero+200
w m2 a $zero+-1000 $zero+-40 $zero+1000 $zero+240
w m3 a $zero+-1000 $zero+-65 $zero+1000 $zero+265
== a cut drawn before far off
v via2 a $zero+-900 $zero+0 $zero+-700 $zero+200
v via2 a $zero+-500 $zero+0 $zero+-300 $zero+200
v via2 a $zero+-100 $zero+0 $zero+100 $zero+200
v via2 a $zero+300 $zero+0 $zero+500 $zero+200
v via2 a $zero+700 $zero+0 $zero+900 $zero+200
w m2 a $zero+-1000 $zero+-40 $zero+1000 $zero+240
w m3 a $zero+-1000 $zero+-65 $zero+1000 $zero+265
== another via's cut near
v via2 a $zero+-900 $zero+0 $zero+-700 $zero+200
v via2 a $zero+-500 $zero+0 $zero+-300 $zero+200
v via2 a $zero+-100 $zero+0 $zero+100 $zero+200
v via2 a $zero+300 $zero+0 $zero+500 $zero+200
v via2 a $zero+700 $zero+0 $zero+900 $zero+200
u via2 a $zero+0 $zero+600 $zero+200 $zero+800
w m2 a $zero+-1000 $zero+-40 $zero+1000 $zero+240
w m3 a $zero+-1000 $zero+-65 $zero+1000 $zero+265
y m2 a $zero+-65 $zero+560 $zero+265 $zero+840
y m3 a $zero+-65 $zero+535 $zero+265 $zero+865
== a shape off the grid
refused: (-1.003, -0.04)-(1, 0.24) um is off the 5 nm grid
== a matched figure that snaps to none
v via1 a $zero+70 $zero+0 $zero+330 $zero+260
v via1 a $zero+590 $zero+0 $zero+850 $zero+260
v via1 a $zero+1110 $zero+0 $zero+1370 $zero+260
v via1 a $zero+1630 $zero+0 $zero+1890 $zero+260
v via1 a $zero+2150 $zero+0 $zero+2410 $zero+260
v via1 a $zero+2670 $zero+0 $zero+2930 $zero+260
v m1 a $zero+0 $zero+-60 $zero+3000 $zero+320
v m2 a $zero+0 $zero+-60 $zero+3000 $zero+320
== a matched figure of another cut
v via1 a $zero+70 $zero+0 $zero+330 $zero+260
v via1 a $zero+590 $zero+0 $zero+850 $zero+260
v via1 a $zero+1110 $zero+0 $zero+1370 $zero+260
v via1 a $zero+1630 $zero+0 $zero+1890 $zero+260
v via1 a $zero+2150 $zero+0 $zero+2410 $zero+260
v via1 a $zero+2670 $zero+0 $zero+2930 $zero+260
v m1 a $zero+0 $zero+-60 $zero+3000 $zero+320
v m2 a $zero+0 $zero+-60 $zero+3000 $zero+320
== two vias at one place
u via2 a $zero+0 $zero+0 $zero+200 $zero+200
v via2 a $zero+0 $zero+0 $zero+200 $zero+200
w m2 a $zero+-2000 $zero+-40 $zero+2000 $zero+240
w m3 a $zero+-2000 $zero+-65 $zero+2000 $zero+265
== a cut off the grid
refused: the cut or its bounds are off the 5 nm grid
== a cut drawn before off the grid
refused: (0.401, 0)-(0.601, 0.2) um is off the 5 nm grid
== a pad as its wire and a wire beside
v via2 a $zero+-900 $zero+0 $zero+-700 $zero+200
v via2 a $zero+-500 $zero+0 $zero+-300 $zero+200
v via2 a $zero+-100 $zero+0 $zero+100 $zero+200
v via2 a $zero+300 $zero+0 $zero+500 $zero+200
v via2 a $zero+700 $zero+0 $zero+900 $zero+200
v m2 a $zero+-1000 $zero+-40 $zero+1000 $zero+240
w m2 a $zero+-1000 $zero+-40 $zero+1000 $zero+240
w m3 a $zero+-1000 $zero+-65 $zero+1000 $zero+265
x m3 a $zero+-1000 $zero+500 $zero+1000 $zero+830
== shields that the cuts keep
v via2 a $zero+-900 $zero+0 $zero+-700 $zero+200
v via2 a $zero+-500 $zero+0 $zero+-300 $zero+200
v via2 a $zero+-100 $zero+0 $zero+100 $zero+200
v via2 a $zero+300 $zero+0 $zero+500 $zero+200
v via2 a $zero+700 $zero+0 $zero+900 $zero+200
w m2 a $zero+-1000 $zero+-40 $zero+1000 $zero+240
w m3 a $zero+-1000 $zero+-65 $zero+1000 $zero+265
== a via whose cuts the shields lose
v via2 o $zero+50 $zero+1000 $zero+250 $zero+1200
v m2 o $zero+10 $zero+915 $zero+290 $zero+1685
v m3 o $zero+-15 $zero+935 $zero+315 $zero+1665
== two vias of which the shields lose one
v via2 o $zero+50 $zero+1000 $zero+250 $zero+1200
v m2 o $zero+10 $zero+915 $zero+290 $zero+1685
v m3 o $zero+-15 $zero+935 $zero+315 $zero+1665
u via2 o $zero+2050 $zero+1000 $zero+2250 $zero+1200
u via2 o $zero+2050 $zero+1400 $zero+2250 $zero+1600
u m2 o $zero+2010 $zero+915 $zero+2290 $zero+1685
u m3 o $zero+1985 $zero+935 $zero+2315 $zero+1665
== two vias that the shields lose both of
v via2 o $zero+50 $zero+1000 $zero+250 $zero+1200
v m2 o $zero+10 $zero+915 $zero+290 $zero+1685
v m3 o $zero+-15 $zero+935 $zero+315 $zero+1665
u via2 o $zero+50 $zero+3000 $zero+250 $zero+3200
u m2 o $zero+10 $zero+2915 $zero+290 $zero+3685
u m3 o $zero+-15 $zero+2935 $zero+315 $zero+3665
== a via whose cuts the shields shrink
v via2 o $zero+50 $zero+1000 $zero+250 $zero+1200
v m2 o $zero+10 $zero+915 $zero+290 $zero+1705
v m2 o $zero+-35 $zero+960 $zero+735 $zero+1240
v m3 o $zero+-15 $zero+935 $zero+315 $zero+1685
v m3 o $zero+-15 $zero+935 $zero+715 $zero+1265
== a column that the shields' check finds before
v via2 o $zero+50 $zero+1000 $zero+250 $zero+1200
v via2 o $zero+50 $zero+1400 $zero+250 $zero+1600
v via2 o $zero+50 $zero+1800 $zero+250 $zero+2000
v m2 o $zero+10 $zero+915 $zero+290 $zero+2085
v m3 o $zero+-15 $zero+935 $zero+315 $zero+2065
== a narrow contact at a pitch below 0
refused: cuts 0.2 um wide and -1 um apart, whose pitch, -0.8 um, isn't positive, stand on each other where the lowering places as many as fit
== a contact at a pitch below 0 that its shapes just hold
refused: cuts 0.2 um wide and -0.36 um apart, whose pitch, -0.16 um, isn't positive, stand on each other where the lowering places as many as fit
== a contact at a pitch below 0 that its shapes just don't hold
refused: cuts 0.2 um wide and -0.365 um apart, whose pitch, -0.165 um, isn't positive, stand on each other where the lowering places as many as fit
== a wide contact at a pitch below 0
refused: cuts 0.2 um wide and -1 um apart, whose pitch, -0.8 um, isn't positive, stand on each other where the lowering places as many as fit
== a contact at a pitch below 0 with no room
v via2 a $zero+0 $zero+0 $zero+200 $zero+200
w m2 a $zero+-1000 $zero+-40 $zero+1000 $zero+240
v m3 a $zero+0 $zero+0 $zero+200 $zero+200
w m3 a $zero+0 $zero+-1000 $zero+200 $zero+1000
== vias that the shields need none of
v via2 t $zero+50 $zero+1000 $zero+250 $zero+1200
v m2 t $zero+10 $zero+915 $zero+290 $zero+1685
v m3 t $zero+-15 $zero+935 $zero+315 $zero+1665
u via2 t $zero+50 $zero+3000 $zero+250 $zero+3200
u m2 t $zero+10 $zero+2915 $zero+290 $zero+3685
u m3 t $zero+-15 $zero+2935 $zero+315 $zero+3665
w via2 o $zero+4150 $zero+1000 $zero+4350 $zero+1200
w via2 o $zero+4550 $zero+1000 $zero+4750 $zero+1200
w m2 o $zero+4000 $zero+960 $zero+5300 $zero+1240
w m3 o $zero+4000 $zero+935 $zero+5300 $zero+1265
== another net's native metal
v via2 a $zero+0 $zero+0 $zero+200 $zero+200
v m2 a $zero+-85 $zero+-40 $zero+285 $zero+240
v m3 a $zero+-65 $zero+-65 $zero+265 $zero+265
== a cut drawn before past the shapes
v via2 a $zero+-2700 $zero+0 $zero+-2500 $zero+200
v via2 a $zero+-1500 $zero+0 $zero+-1300 $zero+200
v via2 a $zero+-300 $zero+0 $zero+-100 $zero+200
v via2 a $zero+900 $zero+0 $zero+1100 $zero+200
v via2 a $zero+2100 $zero+0 $zero+2300 $zero+200
w m2 a $zero+-3000 $zero+-40 $zero+3000 $zero+240
w m3 a $zero+-3000 $zero+-65 $zero+3000 $zero+265
== a matched figure below alone
not yet
== a matched via
not yet
== a cut drawn before that would break a symmetry
v via2 a $zero+-500 $zero+-100 $zero+-300 $zero+100
v via2 a $zero+-100 $zero+-100 $zero+100 $zero+100
v via2 a $zero+300 $zero+-100 $zero+500 $zero+100
w m2 a $zero+-775 $zero+-370 $zero+775 $zero+370
w m3 a $zero+-810 $zero+-405 $zero+810 $zero+405
== two vias of two nets on the same rectangles
u via2 a $zero+-600 $zero+0 $zero+-400 $zero+200
v via2 b $zero+400 $zero+0 $zero+600 $zero+200
w m2 a $zero+-2000 $zero+-40 $zero+2000 $zero+240
w m3 a $zero+-2000 $zero+-65 $zero+2000 $zero+265
x m2 b $zero+-2000 $zero+-40 $zero+2000 $zero+240
x m3 b $zero+-2000 $zero+-65 $zero+2000 $zero+265
== the halfway line off the grid at a track's end
u via2 a $zero+-1910 $zero+0 $zero+-1710 $zero+200
u via2 a $zero+-1510 $zero+0 $zero+-1310 $zero+200
u via2 a $zero+-1110 $zero+0 $zero+-910 $zero+200
u via2 a $zero+-710 $zero+0 $zero+-510 $zero+200
u via2 a $zero+-310 $zero+0 $zero+-110 $zero+200
v via2 a $zero+105 $zero+0 $zero+305 $zero+200
v via2 a $zero+505 $zero+0 $zero+705 $zero+200
v via2 a $zero+905 $zero+0 $zero+1105 $zero+200
v via2 a $zero+1305 $zero+0 $zero+1505 $zero+200
v via2 a $zero+1705 $zero+0 $zero+1905 $zero+200
w m2 a $zero+-2000 $zero+-40 $zero+1995 $zero+240
w m3 a $zero+-2000 $zero+-65 $zero+1995 $zero+265
"#;
