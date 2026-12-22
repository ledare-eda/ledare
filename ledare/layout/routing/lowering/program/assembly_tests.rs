// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Lowering passes and selected-pad contracts: conditional geometry,
//! returned discovery groups, native clearances, and bounded construction.
//! The small inputs derive their optima from cut enclosures, metal area,
//! connected components, and independently stated model-size limits.

#[path = "../testing/request_testing.rs"]
pub(crate) mod request_testing;

use request_testing::graph::segment::Direction::{DOWN, LEFT, RIGHT, UP};
use request_testing::{junction, request, rich, segment};

use super::*;

/// `how` of the reading's request without its order, on sky130A, edited
/// by `edit`, and its events.
fn lowered(
    how: How<'_>,
    edit: impl Fn(&mut lowering_rust_proto::ledare::lowering::Request),
) -> (Result<Lowered<metric::Native>, Error>, Vec<trace::Event>) {
    let mut m = rich("sky130A");
    m.graph.get_or_insert_default().orders.clear();
    edit(&mut m);
    let req = request(&m);
    let tech = Tech::new(req.rules.clone()).expect("the rules");
    let events = std::cell::RefCell::new(Vec::new());
    let found = lower(
        &req,
        &req.graph,
        &req.pins,
        req.objects.as_ref(),
        &how,
        &tech,
        metric::Native,
        &|e| events.borrow_mut().push(e),
    );
    (found, events.into_inner())
}

fn kinds(events: &[trace::Event]) -> Vec<&'static str> {
    use trace_rust_proto::ledare::routing::__buffa::oneof::event::Kind;
    events
        .iter()
        .map(|e| match &e.kind {
            Some(Kind::Assembled(_)) => "assembled",
            Some(Kind::Discovered(_)) => "discovered",
            _ => "other",
        })
        .collect()
}

#[test]
fn the_single_cut_pass_gives_what_it_would_draw() {
    let alike: Vec<Vec<usize>> = Vec::new();
    let how = How {
        dry: true,
        free_gaps: true,
        alike: &alike,
        completing: true,
        ..How::default()
    };
    let (found, events) = lowered(how, |_| {});
    let Ok(Lowered::Dried(dried)) = found else {
        panic!("a pass that draws nothing");
    };
    let (first, found) = *dried;
    // Its events: its assembly's and its discovery's, then nothing of its
    // own, as the passes' trace them, but its metrics'.
    assert_eq!(kinds(&events)[..2], ["assembled", "discovered"]);
    // What it would draw: its shapes with their owners, the fills among
    // them, and each node's net; and what it found, the orders' candidates
    // of a pass that completes them.
    let owners: Vec<&str> = first.drawn.iter().map(|(o, _)| o.as_str()).collect();
    assert!(owners.contains(&"t") && owners.contains(&"L"), "{owners:?}");
    assert_eq!(first.nets.get("u").map(String::as_str), Some("x"));
    assert!(found.candidates.is_some() && found.clusters.is_none());
}

const MOST: i64 = i64::MAX;

#[test]
fn a_shape_moved_with_its_row_past_64_bits_is_refused() {
    // The frames' requests' later frame moved across by the single-cut pass
    // so far that its shape's right side stands at 2^63 - 1 nm, or a nm
    // further, past the 64 bits in which a shape holds its rectangle,
    // refused where the pass moves it (decisions/routing.md, "The
    // lowering's requests and its results, ...").
    let mut m = request_testing::frames_request(request_testing::frames_rows());
    // The rows' shapes drawn before the routing, as a layout's snapshot
    // gives them.
    let placed = m.placed.get_or_insert_default();
    placed.shapes = placed
        .native_rows
        .as_option()
        .expect("the rows")
        .shapes
        .clone();
    let req = request(&m);
    let tech = Tech::new(req.rules.clone()).expect("the rules");
    let read = reading::read(&req, &req.graph, &req.pins, req.objects.as_ref(), &tech)
        .expect("the reading");
    let held = reading::rows_held(&req, &read.graph, &req.pins, &read.objects, true)
        .expect("the rows held");
    assert!(held.free_rows.iter().any(|n| n == "$frame.right"));
    for (by, refused) in [(MOST - 1100, false), (MOST - 1099, true)] {
        let mut coordinates: Coordinates = held
            .free_rows
            .iter()
            .map(|n| {
                (
                    n.clone(),
                    i128::from(*held.rows_at.get(n.as_str()).expect("an offset")),
                )
            })
            .collect();
        *coordinates.get_mut("$frame.right").expect("the frame") += i128::from(by);
        let found = moved_with_rows(&read, &held, &coordinates, true);
        let said = refused.then(|| {
            format!(
                "m1 (right) {}: moved with its row to ({}, 0)-({}, 0.1) um, past the 64 bits \
                 in which a shape holds its rectangle",
                Rect::new(1000, 0, 1100, 100),
                placing::um(1000 + i128::from(by)),
                placing::um(1100 + i128::from(by))
            )
        });
        let refusal = match found {
            Ok(_) => None,
            Err(Error::Layout(text)) => Some(text),
            Err(_) => panic!("not a refusal"),
        };
        assert_eq!(refusal, said, "{by}");
    }
}

#[test]
fn the_rooms_builds_give_their_constraints() {
    let alike: Vec<Vec<usize>> = Vec::new();
    let none = BTreeSet::new();
    let finding = How {
        build_only: true,
        dry: true,
        crossings: Some(&none),
        free_gaps: true,
        alike: &alike,
        completing: true,
        ..How::default()
    };
    // Through its completion: its discovery's event, then Built with how
    // its solve holds the stated orders, none here.
    let (found, events) = lowered(finding, |_| {});
    let Ok(Lowered::Built(built)) = found else {
        panic!("built");
    };
    assert_eq!(kinds(&events), ["assembled", "discovered"]);
    assert_eq!(built.added, built.constraints.added().len());
    assert!(built.held.is_empty() && built.crossed.is_empty());
    // With the orders that it holds stated: Built before its discovery.
    let holding: Vec<SpatialOrder> = Vec::new();
    let held = How {
        holding: Some(&holding),
        ..finding
    };
    let (found, events) = lowered(held, |_| {});
    assert!(matches!(found, Ok(Lowered::Built(_))));
    assert_eq!(kinds(&events), ["assembled"]);
}

#[test]
fn a_constraint_error_carries_what_the_rooms_request_reads_after_the_discovery() {
    let alike: Vec<Vec<usize>> = Vec::new();
    let how = How {
        dry: true,
        free_gaps: true,
        alike: &alike,
        completing: true,
        ..How::default()
    };
    // Straight runs in a cycle, which the reading refuses before any
    // constraint: no crossings.
    let (found, events) = lowered(how, |m| {
        let g = m.graph.get_or_insert_default();
        g.nodes.push(junction("p", "m2", false));
        g.nodes.push(junction("q", "m2", false));
        g.segments.push(segment("h", "m2", "u", "p", UP, 0, false));
        g.segments
            .push(segment("y1", "m2", "p", "q", RIGHT, 0, false));
        g.segments
            .push(segment("y2", "m2", "q", "p", RIGHT, 0, false));
    });
    assert!(events.is_empty());
    let Err(Error::Constraint {
        orders, crossings, ..
    }) = found
    else {
        panic!("a ConstraintError");
    };
    assert!(orders.is_empty() && crossings.is_none());
}

/// gf180mcuD's via2 cuts of four vias, 2 x 2 each at the cuts' space,
/// `gap` apart both ways, by owner: footprints fixed where they are.
fn square_cuts(gap: i64) -> Vec<Footprint> {
    let side = 2 * 260 + 260;
    let mut found = Vec::new();
    for (k, (x, y)) in [
        (0, 0),
        (side + gap, 0),
        (0, side + gap),
        (side + gap, side + gap),
    ]
    .into_iter()
    .enumerate()
    {
        for i in 0..2 {
            for j in 0..2 {
                let (cx, cy) = (x + i * 520, y + j * 520);
                let cut = Shape::new("via2", Rect::new(cx, cy, cx + 260, cy + 260), "a");
                found.push(placing::fixed(&format!("v{k}"), &cut));
            }
        }
    }
    found
}

#[test]
fn the_drawings_cuts_are_checked_as_the_decks_read_them() {
    // `array_rule::check_clusters` as the realization calls it
    // (`clusters_checked`), on four vias of 2 x 2 cuts 400 nm apart both
    // ways, which gf180mcuD's decks read as an array where the rule held no
    // gap: a fault of the lowering's own, of the cuts drawn, and of two vias
    // drawn and two drawn before; and none 405 nm apart. A metal footprint
    // and a metal shape drawn before stand beside them, which it doesn't
    // read.
    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).expect("the rules");
    let coordinates: Coordinates = Coordinates::from([("$zero".to_string(), 0)]);
    let metal = Shape::new("m2", Rect::new(-5000, -5000, -4000, -4000), "a");
    let fault = |text: &str| Err(Error::Metric(metric::Error::Fault(text.to_string())));
    let mut drawn = square_cuts(400);
    drawn.push(placing::fixed("w", &metal));
    assert_eq!(
        clusters_checked(&tech, &drawn, std::slice::from_ref(&metal), &coordinates),
        fault(
            "gf180mcuD's decks would read the lowering's cuts as an array under its space, \
             where the arrays' rule held no gap between the vias, a fault of the lowering: \
             [('via2', ['v0', 'v1'], 405), ('via2', ['v0', 'v2'], 405), ('via2', ['v0', 'v3'], \
             405), ('via2', ['v1', 'v2'], 405), ('via2', ['v1', 'v3'], 405), ('via2', ['v2', \
             'v3'], 405)]"
        )
    );
    let (two, before): (Vec<Footprint>, Vec<Footprint>) = square_cuts(400)
        .into_iter()
        .partition(|f| f.owner == "v0" || f.owner == "v1");
    let mut before: Vec<Shape> = before
        .iter()
        .map(|f| f.shape(&coordinates).expect("a shape"))
        .collect();
    before.push(metal.clone());
    assert_eq!(
        clusters_checked(&tech, &two, &before, &coordinates),
        fault(
            "gf180mcuD's decks would read the lowering's cuts as an array under its space, \
             where the arrays' rule held no gap between the vias, a fault of the lowering: \
             [('via2', ['the cuts drawn before at (0, 1.18) um', 'v0'], 405), ('via2', ['the \
             cuts drawn before at (0, 1.18) um', 'v1'], 405), ('via2', ['v0', 'v1'], 405)]"
        )
    );
    assert_eq!(
        clusters_checked(&tech, &square_cuts(405), &[metal], &coordinates),
        Ok(())
    );
}

#[test]
fn the_shields_are_the_statements_of_shields() {
    // The statements of shields alone, in their order.
    let shield = |net: &str| Shielded {
        net: net.into(),
        by: "g".into(),
    };
    let stated = vec![
        Stated::Shielded(shield("s")),
        Stated::Spaced(statements::Spaced {
            a: vec!["s".into()],
            b: vec!["t".into()],
            times: 1,
        }),
        Stated::Shielded(shield("t")),
    ];
    assert_eq!(shields_of(&stated), [shield("s"), shield("t")]);
    assert_eq!(shields_of(&[]), Vec::<Shielded>::new());
}

// Small selected-pad inputs. No native rows are needed: the pins anchor
// the geometry and the PDK supplies all widths, enclosures and areas.
use request_testing::graph as g;
use results::Way;

type SmallRequest = lowering_rust_proto::ledare::lowering::Request;

fn small_request() -> SmallRequest {
    let mut m = SmallRequest {
        rules: buffa::MessageField::some(request_testing::descriptor("gf180mcuD")),
        completion: buffa::EnumValue::from(
            lowering_rust_proto::ledare::lowering::request::Completion::RULE,
        ),
        ..Default::default()
    };
    let circuit = m.circuit.get_or_insert_default();
    circuit.name = "pads".into();
    let module = circuit.module.get_or_insert_default();
    module.name = "pads".into();
    module.body = Some(circuit_rust_proto::ledare::module::Body::Netlist(Box::new(
        circuit_rust_proto::ledare::Netlist {
            nets: vec!["x".into(), "y".into(), "other".into()],
            ..Default::default()
        },
    )));
    m.graph.get_or_insert_default();
    m.placed.get_or_insert_default();
    m
}

fn small_pin(m: &mut SmallRequest, name: &str, layer: &str, net: &str, rect: Rect) {
    let s = request_testing::shape(
        layer,
        net,
        request_testing::rect(rect.x0, rect.y0, rect.x1, rect.y1),
    );
    m.pins.push(request_testing::request_pin(name, s.clone()));
    m.placed.get_or_insert_default().shapes.push(s);
    m.graph
        .get_or_insert_default()
        .nodes
        .push(request_testing::pin(name, name, g::pin::NativeArea::OFF));
}

fn small_via(name: &str, bottom: &str, top: &str, at: Option<&str>) -> g::Node {
    request_testing::via(name, bottom, top, at, None)
}

fn cut_statement(m: &mut SmallRequest, names: &[&str], way: Way) {
    use statements_rust_proto::ledare::{Statement, TwoCuts, statement::Kind, two_cuts::Axis};
    let kind = match way {
        Way::One => Kind::SingleCuts(Box::new(parameters_rust_proto::ledare::SingleCuts {
            nets: vec!["x".into()],
            at: names.iter().map(|n| (*n).into()).collect(),
            why: Some("the selected room".into()),
            ..Default::default()
        })),
        _ => Kind::TwoCuts(Box::new(TwoCuts {
            at: names.iter().map(|n| (*n).into()).collect(),
            along: buffa::EnumValue::from(if way == Way::X { Axis::X } else { Axis::Y }),
            ..Default::default()
        })),
    };
    m.stated.push(Statement {
        kind: Some(kind),
        ..Default::default()
    });
}

fn draw_small(m: &SmallRequest) -> results::Drawn {
    match passes::first(&request(m), metric::Limits::DEFAULT, &mut traces::Untraced)
        .expect("a small drawing")
    {
        passes::Lowered::Drawn(drawn) => *drawn,
        other => panic!("no rows need moving: {other:?}"),
    }
}

fn point_of(drawn: &results::Drawn, name: &str) -> (i64, i64) {
    let (_, x, y) = drawn
        .points
        .iter()
        .find(|(n, _, _)| n == name)
        .expect("a point");
    (*x, *y)
}

/// No wire on m2: both vias' pads there must meet minimum area themselves.
/// A separate, lower m1 wire reaches the right edge, so its endpoint is
/// controlled by the junction's pads rather than its own wire length.
fn pad_junction() -> SmallRequest {
    use g::boundary::Side::{LEFT, RIGHT as EDGE_RIGHT};
    let mut m = small_request();
    small_pin(&mut m, "a", "m1", "x", Rect::new(-120, 0, 120, 2000));
    small_pin(
        &mut m,
        "b",
        "m1",
        "x",
        Rect::new(-4000, -3000, -3000, -2760),
    );
    let graph = m.graph.get_or_insert_default();
    graph.nodes.extend([
        junction("j", "m2", false),
        small_via("v1", "m1", "m2", Some("j")),
        small_via("v2", "m2", "m3", Some("j")),
        request_testing::boundary("w", "m3", LEFT),
        request_testing::boundary("e", "m1", EDGE_RIGHT),
    ]);
    graph.segments = vec![
        segment("rise", "m1", "a", "v1", UP, 0, false),
        segment(
            "back",
            "m3",
            "v2",
            "w",
            g::segment::Direction::LEFT,
            0,
            false,
        ),
        segment("out", "m1", "b", "e", RIGHT, 0, false),
    ];
    m
}

#[test]
fn the_junction_edge_and_both_drawn_pads_follow_the_selected_rooms() {
    for way in [Way::Y, Way::One] {
        let mut m = pad_junction();
        cut_statement(&mut m, &["v1", "v2"], way);
        let drawn = draw_small(&m);
        let (x, y) = point_of(&drawn, "j");
        // gf180's cuts are 260 square with 60 enclosure on m2. Two
        // along y: width=260+2*60=380, height=2*260+260+2*10=800.
        // One cut: ceil(144400/280) rounded to 10 nm is 520,
        // so 520*280=145600 meets area, while 510*280=142800 does not.
        // Thus the right edge is max(pad.x1) = j.x + 190 or +260.
        let (width, height) = if way == Way::Y {
            (260 + 2 * 60, 800)
        } else {
            (520, 280)
        };
        // At two cuts along y, v2's m3 pad is a line of its own past each
        // cut, which the back wire leaves across: G13's pad at either cut
        // is 380 + 2 * 60 wide, which the edge holds too, without what its
        // room keeps for a line that G13 widens toward it
        // (decisions/routing.md, "The lowering keeps the room of
        // the end pad ..."), past the pads' 190; at one cut the pads reach
        // further than any room.
        let reach = if way == Way::Y {
            (380 + 2 * 60) / 2
        } else {
            width / 2
        };
        // The boundary point is the wire centre; the drawn endcap
        // extends half the m1 wire width beyond it to the cell edge.
        let bbox = Rect::bounding(drawn.shapes.iter().map(|(_, s)| s.rect)).unwrap();
        assert_eq!(bbox.x1 - x, reach);
        let out = drawn.shapes.iter().find(|(o, _)| o == "out").unwrap();
        assert_eq!(out.1.rect.x1 - x, reach);
        for owner in ["v1", "v2"] {
            let pads: Vec<_> = drawn
                .shapes
                .iter()
                .filter(|(o, s)| o == owner && s.layer == "m2")
                .collect();
            assert_eq!(pads.len(), 1, "each selected via contributes its m2 pad");
            assert_eq!(
                pads[0].1.rect,
                Rect::new(x - width / 2, y - height / 2, x + width / 2, y + height / 2)
            );
        }
        assert_eq!(
            drawn
                .shapes
                .iter()
                .filter(|(_, s)| s.layer == "m2")
                .map(|(_, s)| s.rect.width())
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([width])
        );
    }
}

/// A horizontal m2 run with two via end pads. With one-cut rooms, each
/// end contributes a 380-by-280 nm pad; the 280-wide run joins them.
fn two_ended_run(mirrored: bool) -> SmallRequest {
    let mut m = small_request();
    small_pin(&mut m, "p", "m1", "x", Rect::new(-400, 0, 400, 2000));
    let graph = m.graph.get_or_insert_default();
    graph.nodes.extend([
        small_via("vp", "m1", "m2", Some("p")),
        small_via("vq", "m2", "m3", None),
    ]);
    graph.segments = vec![segment("run", "m2", "vp", "vq", RIGHT, 0, false)];
    if mirrored {
        // Pair the two ends about the native pin centre. Both cut layers
        // use the same figures, so their selected m2 pads are identical.
        graph.correspondences.push(g::Correspondence {
            name: "ends".into(),
            pairs: vec![g::Pair {
                first: "vp".into(),
                second: "vq".into(),
                ..Default::default()
            }],
            about: buffa::MessageField::some(g::Pair {
                first: "p".into(),
                second: "p".into(),
                ..Default::default()
            }),
            transform: buffa::EnumValue::from(g::correspondence::Transform::MIRROR_X),
            ..Default::default()
        });
    }
    m
}

fn m2_area_at(length: i64) -> i128 {
    // The 380-by-280 end pads overlap at these lengths; the 280-wide
    // wire stays inside their union, a rectangle (length+380) by 280.
    i128::from(length + 380) * 280
}

#[test]
fn a_run_meets_area_with_both_selected_end_pads_in_open_and_split_groups() {
    let need = 144400;
    // 520*280=145600 >= 144400, but 515*280=144200 < 144400.
    // The first grid length meeting area is 520-380=140.
    assert_eq!(m2_area_at(140), 145600);
    assert!(m2_area_at(135) < need);
    let mut drawings = Vec::new();
    for split in [false, true] {
        let mut m = two_ended_run(true);
        if split {
            cut_statement(&mut m, &["vp", "vq"], Way::One);
        }
        // Without the statement, a narrow native window excludes both
        // two-cut orientations at vp, hence at both paired vias; single cuts win by
        // feasibility. Stating the whole group must keep that optimum.
        m.pins[0].shape.get_or_insert_default().rect =
            buffa::MessageField::some(request_testing::rect(-250, 0, 250, 500));
        // The supplied pin is a placement window; its source geometry
        // is outside this unit drawing. Only routed pads contribute area.
        m.placed.get_or_insert_default().shapes.clear();
        let drawn = draw_small(&m);
        assert_eq!(point_of(&drawn, "vq").0 - point_of(&drawn, "vp").0, 140);
        assert!(drawn.choices.ways().values().all(|w| *w == Way::One));
        let rects: Vec<_> = drawn
            .shapes
            .iter()
            .filter(|(_, s)| s.layer == "m2")
            .map(|(_, s)| s.rect)
            .collect();
        assert_eq!(geometry::union_area(&rects), Some(m2_area_at(140)));
        drawings.push(drawn.shapes);
    }
    assert_eq!(
        drawings[0], drawings[1],
        "pinning the chosen group keeps its geometry"
    );
}

#[test]
fn a_two_choice_run_has_the_derived_area_optimum_or_one_step_without_area() {
    for area in [0, 144400] {
        let mut m = two_ended_run(false);
        cut_statement(&mut m, &["vp", "vq"], Way::One);
        m.rules
            .get_or_insert_default()
            .layout
            .get_or_insert_default()
            .layers
            .iter_mut()
            .find(|l| l.name == "m2")
            .unwrap()
            .min_area_nm2 = area;
        let drawn = draw_small(&m);
        let length = point_of(&drawn, "vq").0 - point_of(&drawn, "vp").0;
        // ceil_grid(144400/280 - 380)=140; without area, one grid step.
        assert_eq!(length, if area == 0 { 5 } else { 140 });
        assert!(m2_area_at(length) >= i128::from(area));
    }
}

/// A collector with n vertical m1 escapes and one horizontal m2 track.
/// Each access's envelope names all its landings, one free group. A whole
/// single-cut statement splits its choices, while its free group stays one.
fn collector(n: usize) -> (SmallRequest, Vec<CutChoice>) {
    let mut m = small_request();
    let names: Vec<String> = (0..n).map(|i| format!("v{i}")).collect();
    for i in 0..n {
        let x = i64::try_from(i).unwrap() * 2000;
        small_pin(
            &mut m,
            &format!("p{i}"),
            "m1",
            "x",
            Rect::new(x - 115, 0, x + 115, 2000),
        );
        let graph = m.graph.get_or_insert_default();
        graph.nodes.push(small_via(&names[i], "m1", "m2", None));
        graph.segments.push(segment(
            &format!("escape{i}"),
            "m1",
            &format!("p{i}"),
            &names[i],
            UP,
            0,
            false,
        ));
        graph.accesses.push(g::NativeAccess {
            name: format!("access{i}"),
            pin: format!("p{i}"),
            landing: names[i].clone(),
            side: buffa::EnumValue::from(g::native_access::Side::UP),
            envelope: names.clone(),
            ..Default::default()
        });
        if i > 0 {
            graph.segments.push(segment(
                &format!("track{i}"),
                "m2",
                &names[i - 1],
                &names[i],
                RIGHT,
                0,
                false,
            ));
        }
    }
    let refs: Vec<_> = names.iter().map(String::as_str).collect();
    cut_statement(&mut m, &refs, Way::One);
    let choices = names
        .into_iter()
        .map(|name| {
            CutChoice {
                free: "collector".into(),
                ..via_choices::one_cut(&name, &BTreeSet::from(["via1".into()]))
            }
            .every_way()
        })
        .collect();
    (m, choices)
}

#[test]
fn a_wholly_stated_collectors_option_and_joint_contributions_grow_affinely() {
    let mut sizes = Vec::new();
    for n in [3, 6, 12] {
        let (m, choices) = collector(n);
        let req = request(&m);
        let tech = Tech::new(req.rules.clone()).unwrap();
        let mut read =
            reading::read(&req, &req.graph, &req.pins, req.objects.as_ref(), &tech).unwrap();
        let held = reading::rows_held(&req, &read.graph, &req.pins, &read.objects, false).unwrap();
        let mut made = assembled(
            &mut read,
            &held,
            &req.pins,
            &choices,
            None,
            false,
            false,
            false,
            None,
            metric::Native,
        )
        .unwrap();
        // Include the access-envelope contributions which are added after
        // assembly, rather than counting only one helper's invocations.
        let big = placing::big(&made.read.base_shapes);
        bounds_by_option(&mut made, big).unwrap();
        let rows = &made.option_rows;
        let options: usize = rows
            .by
            .iter()
            .map(|(_, os)| os.iter().map(Vec::len).sum::<usize>())
            .sum();
        let joint_rows: usize = rows.joint.iter().map(|(_, rs)| rs.len()).sum();
        sizes.push([options, joint_rows, rows.joint.len()]);
    }
    for k in 0..3 {
        let [a, b, c] = [sizes[0][k], sizes[1][k], sizes[2][k]];
        // Adding six members contributes twice what adding three does;
        // fixed endpoints may supply an intercept, so test affine O(n).
        assert!(b >= a, "nondecreasing contributions: {sizes:?}");
        assert_eq!(c - b, 2 * (b - a), "{sizes:?}");
    }
}

/// Two mirrored vertical m3 tracks, lifted from m2 at both ends, with
/// m4 lifts at the diagonally opposite ends. The extra via is disconnected
/// from this construction and anchored on its own native pin.
fn small_crossing() -> SmallRequest {
    let mut m = small_request();
    small_pin(
        &mut m,
        "unrelated_pin",
        "m2",
        "other",
        Rect::new(-500, -6500, 500, -5500),
    );
    m.graph.get_or_insert_default().nodes.push(small_via(
        "unrelated",
        "m2",
        "m3",
        Some("unrelated_pin"),
    ));
    let mut pairs = Vec::new();
    for (side, x, net) in [("left", -4000, "x"), ("right", 4000, "y")] {
        for (end, y) in [("low", 0), ("high", 6000)] {
            let name = format!("{side}_{end}");
            let feed = format!("{name}_feed");
            small_pin(
                &mut m,
                &feed,
                "m2",
                net,
                Rect::new(x - 500, y - 500, x + 500, y + 500),
            );
            let graph = m.graph.get_or_insert_default();
            graph.nodes.extend([
                junction(&name, "m3", false),
                small_via(&format!("{name}_lift"), "m2", "m3", Some(&name)),
            ]);
            let direction = if end == "high" {
                UP
            } else if side == "left" {
                g::segment::Direction::LEFT
            } else {
                RIGHT
            };
            graph.segments.push(segment(
                &format!("{name}_wire"),
                "m2",
                &format!("{name}_lift"),
                &feed,
                direction,
                0,
                false,
            ));
        }
        m.graph.get_or_insert_default().segments.push(segment(
            &format!("{side}_track"),
            "m3",
            &format!("{side}_low"),
            &format!("{side}_high"),
            UP,
            0,
            false,
        ));
    }
    for end in ["low", "high"] {
        for suffix in ["", "_lift", "_feed"] {
            pairs.push(g::Pair {
                first: format!("left_{end}{suffix}"),
                second: format!("right_{end}{suffix}"),
                ..Default::default()
            });
        }
    }
    let graph = m.graph.get_or_insert_default();
    graph.nodes.extend([
        small_via("cross_a", "m3", "m4", Some("right_low")),
        small_via("cross_b", "m3", "m4", Some("left_high")),
    ]);
    graph.correspondences.push(g::Correspondence {
        name: "tracks".into(),
        pairs,
        about: buffa::MessageField::some(g::Pair {
            first: "left_low_feed".into(),
            second: "right_low_feed".into(),
            ..Default::default()
        }),
        transform: buffa::EnumValue::from(g::correspondence::Transform::MIRROR_X),
        ..Default::default()
    });
    m
}

fn discovered_groups(drawn: &results::Drawn) -> BTreeSet<Vec<String>> {
    // The returned group members are sorted by name. Compare components,
    // not internal representative IDs or the order of union operations.
    drawn.discovery.groups.iter().cloned().collect()
}

fn groups_named(groups: &[&[&str]]) -> BTreeSet<Vec<String>> {
    groups
        .iter()
        .map(|members| {
            let mut names: Vec<String> = members.iter().map(|s| (*s).into()).collect();
            names.sort();
            names
        })
        .collect()
}

#[test]
fn an_access_landing_and_its_collector_track_choose_their_room_together() {
    let (mut m, _) = collector(3);
    m.stated.clear();
    let drawn = draw_small(&m);
    // Each access's envelope contains its landing and the two other
    // vias on the connected m2 track. Their shared membership joins all
    // three into one group; there is no unrelated target in this graph.
    assert_eq!(
        discovered_groups(&drawn),
        groups_named(&[&["v0", "v1", "v2"]])
    );
    let cuts = drawn.choices.ways();
    assert_eq!(cuts.len(), 3);
    assert_eq!(cuts["v0"], cuts["v1"]);
    assert_eq!(cuts["v1"], cuts["v2"]);
}

#[test]
fn crossing_discovery_couples_both_heights_and_leaves_the_unrelated_via_alone() {
    let expected = groups_named(&[
        &["cross_a", "cross_b"],
        &[
            "left_low_lift",
            "right_low_lift",
            "left_high_lift",
            "right_high_lift",
        ],
        &["unrelated"],
    ]);
    for aliases in ["all", "vias", "junctions"] {
        let mut m = small_crossing();
        if aliases != "all" {
            m.graph.get_or_insert_default().correspondences[0]
                .pairs
                .retain(|p| {
                    if aliases == "vias" {
                        p.first.ends_with("_lift")
                    } else {
                        !p.first.ends_with("_lift")
                    }
                });
        }
        let drawn = draw_small(&m);
        assert_eq!(discovered_groups(&drawn), expected, "{aliases}");
        let cuts = drawn.choices.ways();
        for group in &expected {
            let w = cuts[group[0].as_str()];
            assert!(
                group.iter().all(|v| cuts[v.as_str()] == w),
                "a coupled group chooses one room"
            );
        }
    }
}

#[test]
fn mirrored_or_incomplete_crossings_keep_the_two_heights_separate() {
    for edit in ["mirrored", "one_lift", "one_track"] {
        let mut m = small_crossing();
        let graph = m.graph.get_or_insert_default();
        if edit == "mirrored" {
            graph.nodes.extend([
                small_via("cross_c", "m3", "m4", Some("left_low")),
                small_via("cross_d", "m3", "m4", Some("right_high")),
            ]);
        } else if edit == "one_lift" {
            graph.nodes.retain(|n| !matches!(&n.kind,Some(g::__buffa::oneof::node::Kind::Via(v)) if v.name == "cross_b"));
        } else {
            graph.segments.retain(|s| s.name != "left_track");
        }
        let drawn = draw_small(&m);
        let mut expected = groups_named(&[
            &["unrelated"],
            &["left_low_lift", "right_low_lift"],
            &["left_high_lift", "right_high_lift"],
            &["cross_a"],
        ]);
        if edit != "one_lift" {
            expected.insert(vec!["cross_b".into()]);
        }
        if edit == "mirrored" {
            expected.insert(vec!["cross_c".into()]);
            expected.insert(vec!["cross_d".into()]);
        }
        assert_eq!(discovered_groups(&drawn), expected, "{edit}");
        assert_eq!(
            drawn.choices.ways().len(),
            expected.iter().map(Vec::len).sum::<usize>()
        );
    }
}

/// General model-building unit: these are supplied independent groups,
/// not targets claimed to have been discovered by a public request.
/// Five at one pin need 5*3 contributions, not a refused 3^5 joint site.
fn independent_pin_model(n: usize) -> [usize; 4] {
    let mut m = small_request();
    small_pin(&mut m, "a", "m1", "x", Rect::new(-2000, -2000, 2000, 2000));
    let mut choices = Vec::new();
    for i in 0..n {
        let name = format!("v{i}");
        m.graph
            .get_or_insert_default()
            .nodes
            .push(small_via(&name, "m1", "m2", Some("a")));
        let mut choice = via_choices::one_cut(&name, &BTreeSet::from(["via1".into()])).every_way();
        choice.left_out.clear(); // All three ways are open in this supplied group.
        choices.push(choice);
    }
    let graph = m.graph.get_or_insert_default();
    graph.nodes.push(request_testing::boundary(
        "edge",
        "m2",
        g::boundary::Side::RIGHT,
    ));
    graph
        .segments
        .push(segment("out", "m2", "v0", "edge", RIGHT, 0, false));
    let req = request(&m);
    let tech = Tech::new(req.rules.clone()).unwrap();
    let mut read = reading::read(&req, &req.graph, &req.pins, req.objects.as_ref(), &tech).unwrap();
    let held = reading::rows_held(&req, &read.graph, &req.pins, &read.objects, false).unwrap();
    let made = assembled(
        &mut read,
        &held,
        &req.pins,
        &choices,
        None,
        false,
        false,
        false,
        None,
        metric::Native,
    )
    .unwrap();
    // Count the actual edge/window model contributions. The run touches
    // only v0; the remaining groups must add independently at a's window
    // and the common boundary. Counting calls to free_groups would miss a
    // Cartesian product materialized inside one call.
    let option_rows = made
        .option_rows
        .by
        .iter()
        .map(|(_, os)| os.iter().map(Vec::len).sum::<usize>())
        .sum();
    let base_rows = made.constraints.edges.len();
    let joint_rows = made.option_rows.joint.iter().map(|(_, rs)| rs.len()).sum();
    [
        option_rows,
        base_rows,
        joint_rows,
        made.option_rows.joint.len(),
    ]
}

#[test]
fn independent_edges_and_windows_use_linear_model_space_including_five_groups() {
    let sizes = [
        independent_pin_model(3),
        independent_pin_model(6),
        independent_pin_model(12),
    ];
    for k in 0..4 {
        if k < 2 {
            assert!(sizes[1][k] > sizes[0][k]);
        } else {
            assert!(sizes[1][k] >= sizes[0][k]);
        }
        assert_eq!(
            sizes[2][k] - sizes[1][k],
            2 * (sizes[1][k] - sizes[0][k]),
            "{sizes:?}"
        );
    }
    // Five supplied groups are a general supported unit input even though
    // discovery cannot produce these five targets at one point. Each is
    // one third of the 3-to-6 increment past the three-group model.
    let five = independent_pin_model(5);
    for k in 0..4 {
        assert_eq!(3 * (five[k] - sizes[0][k]), 2 * (sizes[1][k] - sizes[0][k]));
    }
}

#[test]
fn corresponding_final_points_and_pads_reflect_about_each_pin_axis() {
    for horizontal in [true, false] {
        let mut m = small_request();
        small_pin(&mut m, "p", "m1", "x", Rect::new(0, 0, 1000, 1000));
        let rect = if horizontal {
            Rect::new(3000, 0, 4000, 1000)
        } else {
            Rect::new(0, 3000, 1000, 4000)
        };
        small_pin(&mut m, "q", "m1", "y", rect);
        let graph = m.graph.get_or_insert_default();
        graph.nodes.extend([
            small_via("vp", "m1", "m2", Some("p")),
            small_via("vq", "m1", "m2", Some("q")),
        ]);
        graph.correspondences.push(g::Correspondence {
            name: "reflection".into(),
            pairs: vec![g::Pair {
                first: "vp".into(),
                second: "vq".into(),
                ..Default::default()
            }],
            about: buffa::MessageField::some(g::Pair {
                first: "p".into(),
                second: "q".into(),
                ..Default::default()
            }),
            transform: buffa::EnumValue::from(if horizontal {
                g::correspondence::Transform::MIRROR_X
            } else {
                g::correspondence::Transform::MIRROR_Y
            }),
            ..Default::default()
        });
        cut_statement(&mut m, &["vp", "vq"], Way::Y);
        let drawn = draw_small(&m);
        let (p, q) = (point_of(&drawn, "vp"), point_of(&drawn, "vq"));
        // Source centres 500 and 3500 give axis sum 4000. The other
        // coordinate is preserved. A rectangle reflects its high edge
        // into the other's low edge: low'=4000-high.
        if horizontal {
            assert_eq!((p.0 + q.0, p.1 - q.1), (4000, 0));
        } else {
            assert_eq!((p.1 + q.1, p.0 - q.0), (4000, 0));
        }
        for (_, s) in drawn.shapes.iter().filter(|(o, _)| o == "vp") {
            let r = s.rect;
            let reflected = if horizontal {
                Rect::new(4000 - r.x1, r.y0, 4000 - r.x0, r.y1)
            } else {
                Rect::new(r.x0, 4000 - r.y1, r.x1, 4000 - r.y0)
            };
            assert!(
                drawn
                    .shapes
                    .iter()
                    .any(|(o, t)| o == "vq" && t.layer == s.layer && t.rect == reflected)
            );
        }
    }
}

#[test]
fn a_width_scoped_to_m2_keeps_the_other_drawn_wires_at_their_least_widths() {
    let mut m = small_request();
    small_pin(&mut m, "p", "m1", "x", Rect::new(-120, 0, 120, 1000));
    small_pin(&mut m, "q", "m3", "x", Rect::new(3860, 5000, 4140, 6000));
    let graph = m.graph.get_or_insert_default();
    graph.nodes.extend([
        small_via("v1", "m1", "m2", None),
        small_via("v2", "m2", "m3", None),
    ]);
    graph.segments = vec![
        segment("m1wire", "m1", "p", "v1", UP, 0, false),
        segment("m2wire", "m2", "v1", "v2", RIGHT, 0, false),
        segment("m3wire", "m3", "v2", "q", UP, 0, false),
    ];
    graph.widths.push(g::Width {
        name: "wide".into(),
        nets: vec!["x".into()],
        nm: 600,
        layers: vec!["m2".into()],
        ..Default::default()
    });
    cut_statement(&mut m, &["v1", "v2"], Way::One);
    let drawn = draw_small(&m);
    for (owner, width, horizontal) in [
        ("m1wire", 230, false),
        ("m2wire", 600, true),
        ("m3wire", 280, false),
    ] {
        let rect = drawn
            .shapes
            .iter()
            .find(|(o, _)| o == owner)
            .unwrap()
            .1
            .rect;
        // Only m2 is in layers=. Its exact stated width is 600; the
        // perpendicular extents of m1 and m3 stay at their PDK minima.
        assert_eq!(
            if horizontal {
                rect.height()
            } else {
                rect.width()
            },
            width
        );
    }
}

#[test]
fn an_access_landing_exactly_at_minimum_area_adds_no_length() {
    let mut drawings = Vec::new();
    for area in [0, 260 * 380] {
        let (mut m, _) = collector(1);
        let pin = m.pins[0].shape.get_or_insert_default();
        pin.rect = buffa::MessageField::some(request_testing::rect(-115, 0, 115, 230));
        m.placed.get_or_insert_default().shapes[0] = pin.clone();
        if let Some(g::__buffa::oneof::node::Kind::Pin(p)) =
            &mut m.graph.get_or_insert_default().nodes[0].kind
        {
            p.native_area = buffa::EnumValue::from(g::pin::NativeArea::AUTO);
        }
        m.rules
            .get_or_insert_default()
            .layout
            .get_or_insert_default()
            .layers
            .iter_mut()
            .find(|l| l.name == "m1")
            .unwrap()
            .min_area_nm2 = area;
        let drawn = draw_small(&m);
        // 260 nm cut, zero side enclosure and 60 nm end enclosure:
        // the landing pad's 260*380=98800 area meets the rule exactly.
        // The native pin is only 230^2=52900; it cannot credit this area.
        let pad = drawn
            .shapes
            .iter()
            .find(|(o, s)| o == "v0" && s.layer == "m1")
            .unwrap()
            .1
            .rect;
        assert_eq!(
            i128::from(pad.width()) * i128::from(pad.height()),
            260 * 380
        );
        // With area already met, the directed escape needs one grid step.
        assert_eq!(point_of(&drawn, "v0").1 - point_of(&drawn, "p0").1, 5);
        drawings.push(drawn.shapes);
    }
    assert_eq!(drawings[0], drawings[1]);
}

fn small_ordered<K: Clone + Eq + std::hash::Hash, V>(
    entries: impl IntoIterator<Item = (K, V)>,
) -> Ordered<K, V> {
    let mut out = Ordered::new();
    for (k, v) in entries {
        out.insert(k, v);
    }
    out
}

/// An old via1 cut's case of `larger_pad_position`: the arrays' rule as
/// the solve holds it, and the lower end of v's available interval in x.
struct OldCut {
    clustered: Clusters,
    low: i128,
}

/// The arrays' rule that holds via v apart, on via1, from the cuts drawn
/// before the routing that the placed objects `holders` hold: via1's
/// array space, 360 nm, and its reach and a grid step, 405 nm.
fn arrays_holding(holders: &[&str]) -> Clusters {
    let mut clustered = Clusters::default();
    clustered.gaps.insert("via1".into(), (360, 405));
    clustered.before.insert(
        ("v".into(), "via1".into()),
        results::Before {
            holders: holders.iter().map(|h| h.to_string()).collect(),
            crowded: false,
        },
    );
    clustered
}

/// A local pad-side solve. The footprints describe one via's selected
/// pad and a native rectangle, of via1 where `old_cuts` gives its case;
/// the metric's interval is the surrounding routing's available room.
/// Classification uses the real native-piece relation, and only final
/// feasibility/clearance is asserted.
fn larger_pad_position(
    old_cuts: Option<OldCut>,
    joined: bool,
    cut_only: bool,
    coordinate_tie: bool,
    impossible: bool,
) -> Result<(i128, Way), via_rows::Error> {
    let tech = Tech::new(request_testing::descriptor("gf180mcuD")).unwrap();
    let (layer, one, large, native) = if old_cuts.is_some() {
        (
            "via1",
            Rect::new(-130, -130, 130, 130),
            Rect::new(-650, -130, 130, 130),
            Rect::new(-260, -130, 0, 130),
        )
    } else {
        (
            "m1",
            Rect::new(-180, -180, 180, 180),
            Rect::new(-450, -180, 450, 180),
            Rect::new(-100, -100, 100, 100),
        )
    };
    let sh = |r| Shape::new(layer, r, "x");
    let options = vec![vec![sh(large)], vec![sh(one)]];
    let (fps, _, by) = via_rows::choice_footprints("v", "x", &options, "a", 5, "pad");
    let graph = g::Graph {
        nodes: vec![
            request_testing::pin("a", "a", g::pin::NativeArea::OFF),
            small_via("v", "m1", "m2", Some("a")),
        ],
        ..Default::default()
    };
    let base = sh(native);
    let mut fixed = placing::fixed("native", &base);
    if old_cuts.is_none() {
        let terminal = Shape::new(
            "m1",
            if joined {
                native
            } else {
                Rect::new(-4000, -100, -3800, 100)
            },
            "x",
        );
        let terminals = small_ordered([(String::from("a"), terminal)]);
        fixed.joins = proofs::native_joints(
            &tech,
            &graph,
            &terminals,
            &fps,
            std::slice::from_ref(&base),
            &BTreeSet::new(),
        )
        .unwrap()
        .remove(0);
    }
    let mut cs = Constraints::new(5, &[("v.y", 0)], metric::Native);
    let (low, high) = if let Some(old) = &old_cuts {
        (old.low, 2000)
    } else {
        (
            if impossible { -700 } else { -1000 },
            if impossible {
                700
            } else if coordinate_tie {
                1000
            } else {
                300
            },
        )
    };
    cs.add("$zero", "v.x", low, "available interval", &[], "")
        .unwrap();
    cs.add("v.x", "$zero", -high, "available interval", &[], "")
        .unwrap();
    if !coordinate_tie {
        cs.objective
            .insert("v.x".into(), if old_cuts.is_some() { 1 } else { -1 });
    }
    let ways = small_ordered([(
        String::from("v"),
        small_ordered([(Way::X, vec![sh(large)]), (Way::One, vec![sh(one)])]),
    )]);
    let clustered = old_cuts.map(|old| old.clustered).unwrap_or_default();
    let pairs = sides::near_sides(
        &mut cs,
        &fps,
        &[(fixed, base)],
        &sides::Near {
            tech: &tech,
            ways: &ways,
            spaced: &Default::default(),
            clustered: &clustered,
            continued: &Ordered::new(),
            sources: &small_ordered([("a".into(), "a".into())]),
            holding: &(Ordered::new(), Ordered::new()),
            pieces: &Ordered::new(),
            rail_sides: &Ordered::new(),
            widths: &Default::default(),
        },
    )
    .unwrap();
    let choice = CutChoice {
        name: "v".into(),
        members: vec![("v".into(), BTreeSet::from(["via1".into()]))],
        options: vec![
            vec![("via1".into(), Way::X)],
            vec![("via1".into(), Way::One)],
        ],
        axis: None,
        line: None,
        left_out: if cut_only {
            BTreeSet::from([Way::One])
        } else {
            BTreeSet::new()
        },
        free: String::new(),
    };
    let rows = via_rows::OptionRows {
        by: small_ordered([("v".into(), by)]),
        ..Default::default()
    };
    let decision = choose_cuts(
        &mut cs,
        &graph,
        std::slice::from_ref(&choice),
        &rows,
        &Ordered::new(),
        &pairs,
        10000,
    )?;
    let mut ties = decision.ties.clone();
    ties.push("v.x".into());
    let levels: Vec<_> = decision
        .levels
        .iter()
        .map(|(n, t)| (n.clone(), t.iter().map(|(n, c)| (n.clone(), *c)).collect()))
        .collect();
    let preference: Vec<_> = decision
        .preference
        .iter()
        .map(|(n, c)| (n.clone(), *c))
        .collect();
    let solved: HashMap<_, _> = cs
        .decide(&levels, &preference, &ties, false)?
        .into_iter()
        .collect();
    // The first objective selects two cuts whenever feasible, including
    // with the same room pinned; no selected-pad side may be lost.
    let options = decision.options.get("v").unwrap();
    let selected = options
        .iter()
        .find(|(_, (binary, _))| options.len() == 1 || solved[binary] != 0)
        .unwrap()
        .0;
    Ok((solved["v.x"], results::way(&choice.options[*selected])))
}

#[test]
fn a_larger_selected_pad_keeps_unjoined_metal_and_held_old_cuts_clear() {
    // C's left edge -100, pad's right offset 450, m1 space 230:
    // x <= -100-450-230 = -780. Its right side needs x>=780,
    // outside the available interval ending at 300. Maximal x is -780.
    assert_eq!(
        larger_pad_position(None, false, true, false, false),
        Ok((-780, Way::X))
    );
    // A native piece containing the routing's pin is joined, so it adds
    // no separation; the interval's own upper end, 300, remains feasible.
    assert_eq!(
        larger_pad_position(None, true, true, false, false),
        Ok((300, Way::X))
    );
    // Old cuts end at 0. The enlarged cut box reaches 650 left of v.
    // Its 260 pitch-space is below array space, requiring reach+grid=405:
    // x>=0+650+405=1055, rather than 950 (a merely 300 nm gap).
    let held = OldCut {
        clustered: arrays_holding(&["native"]),
        low: 950,
    };
    assert_eq!(
        larger_pad_position(Some(held), false, true, false, false),
        Ok((650 + 405, Way::X))
    );
}

#[test]
fn a_larger_selected_pad_keeps_only_the_cut_space_from_an_old_cut_that_no_rule_holds() {
    // The old cut, of placed object native, that the arrays' rule doesn't
    // hold v apart from: where the solve holds no rule, or one that holds
    // v apart from another object's cuts alone. The enlarged cut box,
    // from 650 left of v, keeps via1's space, 260, from the cut's right
    // edge at 0, not the rule's 405: x >= 0+650+260 = 910. Its left side,
    // x+130 <= -260-260, is outside the interval, and y is fixed at 0,
    // where the two overlap in y.
    for clustered in [Clusters::default(), arrays_holding(&["array"])] {
        // From 950, the box's left edge stands 300 from the cut, past its
        // 260: the differences prove them apart, so the pad takes no side
        // and v stands at the interval's lower end, 950, not 1055.
        let old = OldCut {
            clustered: clustered.clone(),
            low: 950,
        };
        assert_eq!(
            larger_pad_position(Some(old), false, true, false, false),
            Ok((950, Way::X))
        );
        // From 800, the box could stand 150 from the cut: it takes the
        // right side, at the cut's space, 910, between the interval's 800
        // and the held rule's 1055.
        let old = OldCut {
            clustered,
            low: 800,
        };
        assert_eq!(
            larger_pad_position(Some(old), false, true, false, false),
            Ok((650 + 260, Way::X))
        );
    }
}

#[test]
fn pad_sides_do_not_preempt_the_callers_coordinate_tie_when_cuts_are_pinned() {
    // Both left and right are feasible in [-1000,1000]. Among two-cut
    // optima the caller minimizes x, hence -1000. Stating that cut room
    // keeps this result: a side binary must not win the tie before x.
    for pinned in [false, true] {
        assert_eq!(
            larger_pad_position(None, false, pinned, true, false),
            Ok((-1000, Way::X))
        );
    }
}

#[test]
fn a_room_with_no_possible_side_is_excluded_and_fails_when_pinned() {
    // In [-700,700], neither x<=-780 nor x>=780 fits. The y=0
    // pad also overlaps vertically, so no side admits the larger room.
    // The one-cut pad reaches 180: at x=700 its gap from the
    // native edge at 100 is 420, above the required 230.
    assert_eq!(
        larger_pad_position(None, false, false, false, true),
        Ok((700, Way::One))
    );
    assert!(matches!(
        larger_pad_position(None, false, true, false, true),
        Err(via_rows::Error::Constraint(
            metric::Error::Constraint { .. }
        ))
    ));
}

/// The native solver, but for a clearance query, the minimum of a
/// difference, which a separation proof asks (`Constraints::proves`): it
/// answers each with its work limit, and counts them.
#[derive(Clone, Default)]
struct NoClearance(std::rc::Rc<std::cell::Cell<usize>>);

impl metric::Solver for NoClearance {
    fn minimize(
        &mut self,
        rows: &cpsat::Rows<'_>,
        objective: &cpsat::Objective<'_>,
        hint: &[i64],
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solution, cpsat::Fault> {
        if objective.columns.is_empty() {
            // A point within half the box (`anchored`), which no proof asks.
            return cpsat::minimize(rows, objective, hint, budget, limits);
        }
        self.0.set(self.0.get() + 1);
        Ok(cpsat::Solution {
            outcome: cpsat::Outcome::WorkLimit,
            objective: 0,
            point: Vec::new(),
            work: 0.0,
            conflicts: 0,
        })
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
fn the_single_cut_pass_proves_nothing_and_a_pass_that_draws_proves_what_it_draws() {
    // The small crossing's left high lift's m2 pad and its net's low feed
    // pin, two pieces of x on m2 that only the m3 track joins: where a pass
    // stands the pad above the pin by m2's 280 nm space or more, its proof
    // holds them apart on that side, the pad's centre at least its 140 nm
    // half height and the space above the pin's top at y = 500, 920 nm up,
    // which the differences alone don't prove, so it asks the metric's
    // least of `left_high_lift.y - $zero`, written in its key's order. A
    // solver that meets its work limit on every such query: the single-cut
    // pass (`dry`), which proves nothing (decisions/routing.md, "A
    // clearance proof is sought only where ..."), asks none and gives what
    // it would draw; a pass that draws, every via at one cut and nothing
    // open, as the decide pass draws where nothing is open, asks that one,
    // and its work limit is the pass's failure. A single-cut pass that
    // proved and dropped its failures would still ask one; one that proved
    // and kept them would fail; a lowering whose drawing proved nothing
    // would draw.
    let req = request(&small_crossing());
    let tech = Tech::new(req.rules.clone()).expect("the rules");
    let alike: Vec<Vec<usize>> = Vec::new();
    for dry in [true, false] {
        let how = How {
            dry,
            free_gaps: true,
            alike: &alike,
            completing: true,
            ..How::default()
        };
        let solver = NoClearance::default();
        let found = lower(
            &req,
            &req.graph,
            &req.pins,
            req.objects.as_ref(),
            &how,
            &tech,
            solver.clone(),
            &|_| {},
        );
        if dry {
            assert!(matches!(found, Ok(Lowered::Dried(_))), "{:?}", found.err());
            assert_eq!(solver.0.get(), 0);
        } else {
            let Err(Error::Limited { limited, open }) = found else {
                panic!("the work limit of the pass that draws: {:?}", found.err());
            };
            // The proof's, which names what the pass left its solve, as
            // its solve met nothing: nothing, as it has no choice of cuts,
            // no rows and no order of the completion's with more than one
            // relation left, which would have made it a decide pass that
            // ends at its solve, and nothing comes near a pad or a matched
            // gate.
            assert_eq!(*open, failures::OpenChoices::default());
            // The query's work limit, a build's 50 units, which the query,
            // answered in no work, spent among the pass's calls.
            assert_eq!(
                (limited.what.as_str(), limited.limit),
                (
                    "the minimum of -$zero + left_high_lift.y",
                    metric::Limit::Work(50.0)
                )
            );
            let minima: Vec<_> = limited
                .spent
                .iter()
                .filter(|s| s.call == work::Call::Minimum)
                .map(|s| (s.calls, s.units))
                .collect();
            assert_eq!(minima, [(1, 0.0)]);
            assert_eq!(solver.0.get(), 1);
        }
    }
}

/// The small crossing (`small_crossing`) with two matched devices, M1 and
/// M2, of a statement that their coverage is equal, far below it: their
/// gates' channels, 500 nm wide and 1 um tall, from x = 20000 to 20500 and
/// 21000 to 21500, y = -20000 to -19000, and a wire of net other on m3 from
/// a window 7 um wide below them to one above them, its x free, which
/// crosses them.
fn small_crossing_over_gates() -> SmallRequest {
    use circuit_rust_proto::ledare::{
        Device, Intent, MatchGroup, Mosfet, device, intent, match_group, module,
    };
    let mut m = small_crossing();
    let Some(module::Body::Netlist(netlist)) = &mut m
        .circuit
        .get_or_insert_default()
        .module
        .get_or_insert_default()
        .body
    else {
        unreachable!("a netlist");
    };
    netlist
        .nets
        .extend(["g", "s", "d1", "d2", "b"].map(String::from));
    for (name, drain) in [("M1", "d1"), ("M2", "d2")] {
        netlist.devices.push(Device {
            name: name.into(),
            kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                d: drain.into(),
                g: "g".into(),
                s: "s".into(),
                b: "b".into(),
                fingers: 1,
                multiplier: 1,
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    netlist.intents.push(Intent {
        kind: Some(intent::Kind::Match(Box::new(MatchGroup {
            members: vec!["M1".into(), "M2".into()],
            geometry: vec![match_group::Geometry::EQUAL_METAL_COVERAGE.into()],
            ..Default::default()
        }))),
        ..Default::default()
    });
    m.graph
        .get_or_insert_default()
        .same_metals
        .push(g::SameMetal {
            name: "equal".into(),
            members: vec!["M1".into(), "M2".into()],
            coverage: g::same_metal::Coverage::EQUAL.into(),
            ..Default::default()
        });
    for ((x0, x1), drain) in [((20000, 20500), "d1"), ((21000, 21500), "d2")] {
        let (y0, y1) = (-20000, -19000);
        for (layer, net, r) in [
            ("diff", "", (x0, y0, x1, y1)),
            ("poly", "g", (x0, y0 - 100, x1, y1 + 100)),
            ("diff", "s", (x0 - 200, y0, x0, y1)),
            ("diff", drain, (x1, y0, x1 + 200, y1)),
        ] {
            m.placed
                .get_or_insert_default()
                .shapes
                .push(request_testing::shape(
                    layer,
                    net,
                    request_testing::rect(r.0, r.1, r.2, r.3),
                ));
        }
    }
    for (name, y0, y1) in [("below", -21500, -21200), ("above", -17800, -17500)] {
        small_pin(&mut m, name, "m3", "other", Rect::new(17000, y0, 24000, y1));
    }
    m.graph
        .get_or_insert_default()
        .segments
        .push(segment("over", "m3", "below", "above", UP, 0, false));
    m
}

#[test]
fn a_proofs_work_limit_names_the_choices_that_its_solve_held() {
    // The small crossing with a wire of its own over two matched gates
    // under equal coverage (`small_crossing_over_gates`), lowered as the
    // decide pass draws where nothing else is open, every via at one cut,
    // no rows. Its solve holds one choice of its own: where the wire,
    // whose x is free, stands across the gates, its edges meeting the
    // channels' four edges at eight x, so in one of nine places; the
    // crossing's shapes stand above the gates, as their windows hold them.
    // Its proof then asks the metric the least of `left_high_lift.y -
    // $zero` (as in `the_single_cut_pass_proves_nothing_and_a_pass_that_
    // draws_proves_what_it_draws`), which meets its work limit
    // (`NoClearance`). The proof's failure names that one choice, as the
    // pass held it before `settle` dropped it with its rows: a record
    // counted after `settle`, or none, names 0.
    let req = request(&small_crossing_over_gates());
    let tech = Tech::new(req.rules.clone()).expect("the rules");
    let alike: Vec<Vec<usize>> = Vec::new();
    let how = How {
        free_gaps: true,
        alike: &alike,
        completing: true,
        ..How::default()
    };
    let solver = NoClearance::default();
    let found = lower(
        &req,
        &req.graph,
        &req.pins,
        req.objects.as_ref(),
        &how,
        &tech,
        solver.clone(),
        &|_| {},
    );
    let Err(Error::Limited { limited, open }) = found else {
        panic!("the work limit of the proof: {:?}", found.err());
    };
    assert_eq!(
        (limited.what.as_str(), solver.0.get()),
        ("the minimum of -$zero + left_high_lift.y", 1)
    );
    assert_eq!(
        *open,
        failures::OpenChoices {
            same_metal: 1,
            ..Default::default()
        }
    );
}

#[test]
fn a_first_requests_single_cut_pass_and_a_rooms_ask_no_minimum() {
    // The same crossing's first request, whose single-cut pass's proof,
    // were it to prove, would ask the metric the side above, a trace's
    // `minimum` event: its single-cut pass, every event before the decide
    // pass's `assembled`, the second, holds none, and the request draws.
    // The room that it needs (`needed_room`) solves its single-cut pass,
    // for the crossings, and builds the rest without a solve, so its trace
    // holds no `minimum` event at all.
    use trace_rust_proto::ledare::routing::__buffa::oneof::event::Kind;
    let req = request(&small_crossing());
    let minima_before_second_assembly = |events: &[trace::Event]| {
        events
            .iter()
            .scan(0, |assembled, e| {
                *assembled += usize::from(matches!(e.kind, Some(Kind::Assembled(_))));
                Some((*assembled, e))
            })
            .filter(|(assembled, e)| *assembled < 2 && matches!(e.kind, Some(Kind::Minimum(_))))
            .count()
    };
    let mut events: Vec<trace::Event> = Vec::new();
    let drawn = passes::first(&req, metric::Limits::DEFAULT, &mut events);
    assert!(
        matches!(drawn, Ok(passes::Lowered::Drawn(_))),
        "{:?}",
        drawn.err()
    );
    let assemblies = events
        .iter()
        .filter(|e| matches!(e.kind, Some(Kind::Assembled(_))))
        .count();
    assert!(assemblies >= 2, "{assemblies}");
    assert_eq!(minima_before_second_assembly(&events), 0);
    let mut events: Vec<trace::Event> = Vec::new();
    let room = passes::needed_room(&req, metric::Limits::DEFAULT, &mut events);
    assert!(
        matches!(room, Ok(passes::Lowered::NoRoom)),
        "{:?}",
        room.err()
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.kind, Some(Kind::Minimum(_)))),
        "{} events",
        events.len()
    );
}

#[test]
fn the_objectives_terms_at_a_point_are_exact_and_refused_past_64_bits() {
    // 2 a - b + c at a = 7, b = -3, c = 10: 14 + 3 + 10 = 27; a sum that
    // left a sign off, or read a term's variable for another's, gives
    // another.
    let mut terms: Ordered<String, i64> = Ordered::new();
    for (name, k) in [("a", 2), ("b", -1), ("c", 1)] {
        terms.insert(name.to_string(), k);
    }
    let point: HashMap<&str, i128> = [("a", 7), ("b", -3), ("c", 10), ("d", 1000)]
        .into_iter()
        .collect();
    assert_eq!(at_point(&terms, &point), Some(27));
    // No terms, nothing to add: 0, as a cell without a boundary's reach.
    assert_eq!(at_point(&Ordered::new(), &point), Some(0));
    // Past 128 bits, where a term's product overflows: None, which no
    // message holds.
    let far: HashMap<&str, i128> = [("a", i128::MAX), ("b", 0), ("c", 0)].into_iter().collect();
    assert_eq!(at_point(&terms, &far), None);
    // The drawing holds a level in 64 bits: 2^63 - 1 held, 2^63 refused, and
    // -2^63 held, -2^63 - 1 refused, each in the words that name what passes
    // them; None refused alike.
    let most = i128::from(i64::MAX);
    let least = i128::from(i64::MIN);
    assert_eq!(held_nm("wire length", Some(most)), Ok(i64::MAX));
    assert_eq!(held_nm("wire length", Some(least)), Ok(i64::MIN));
    for past in [Some(most + 1), Some(least - 1), None] {
        assert_eq!(
            held_nm("wire length", past),
            Err(Error::Layout(
                "the drawing's wire length passes the 64 bits in which its message holds it".into()
            ))
        );
    }
    // The decision holds its decide pass's levels alike, in its own words.
    assert_eq!(held_in("decision", "wire length", Some(most)), Ok(i64::MAX));
    assert_eq!(
        held_in("decision", "wire length", Some(most + 1)),
        Err(Error::Layout(
            "the decision's wire length passes the 64 bits in which its message holds it".into()
        ))
    );
}

#[test]
fn the_solves_own_choices_are_counted_by_what_each_chooses() {
    // Of the cuts' rows, a pad of three sides that may hold and one of
    // one, whose side its way decides; of the constraints, two of the
    // frames', three of the same metal's and four latch-up steps,
    // `one_of`'s, and two places by gates of their rows' own: 1 pad's
    // side, 2 of the frames', 3 + 2 of the same metal's and 4 steps, so
    // that a kind counted as another's, a pad of one side counted, or the
    // rows' own left out, shows; and nothing else.
    let choice = |chooses| constraints::Choice {
        chooses,
        options: Vec::new(),
        rows: Vec::new(),
    };
    let mut choices = Vec::new();
    for (kind, n) in [
        (constraints::Chooses::FrameSide, 2),
        (constraints::Chooses::SameMetal, 3),
        (constraints::Chooses::LatchUpStep, 4),
    ] {
        choices.extend(std::iter::repeat_n(choice(kind), n));
    }
    let side = |j: usize| (j, format!("$binary.side.0.{j}"));
    let sides = vec![(0, vec![side(0), side(1), side(3)]), (1, vec![side(2)])];
    let rows = [constraints::Chooses::SameMetal; 2];
    assert_eq!(
        solve_choices(&sides, &choices, &rows),
        failures::OpenChoices {
            pad_sides: 1,
            frame_sides: 2,
            same_metal: 5,
            latch_up_steps: 4,
            ..Default::default()
        }
    );
}

#[test]
fn an_open_pair_is_named_by_its_items_as_the_candidates_read_them() {
    // Three pairs of the completion's that the solve chooses among, the
    // graph's places v, s1, s2 and w in that order, s1 and s2 a straight run
    // and w a segment of its own, m an object after them all:
    // - v and the run, its first relation's v above the run naming the
    //   run's last segment, s2, as a relation along a run does: named by
    //   the run's first, s1, and v first, which the graph's order puts first,
    //   of two relations, a via's and a segment's;
    // - w and m, of three relations, a segment's and a row's metal's, which
    //   a statement of its order left open (`held`'s None);
    // - m and the run, which a stated order holds at its side, its other
    //   relation barred: not open.
    // A record that named the run by the segment that the relation names
    // says s2; one that kept the relation's order says s1 before v; one that
    // took every stated order's pair for held drops w and m; one that kept
    // the held pair says three pairs.
    use g::spatial_order::Direction::{BOTTOM_TO_TOP as UP_ORDER, LEFT_TO_RIGHT};
    let order = |direction: g::spatial_order::Direction, items: [&str; 2]| g::SpatialOrder {
        direction: direction.into(),
        items: items.iter().map(|i| i.to_string()).collect(),
        own: true,
        ..Default::default()
    };
    let options = |orders: Vec<g::SpatialOrder>| -> Vec<(String, g::SpatialOrder)> {
        orders
            .into_iter()
            .enumerate()
            .map(|(k, o)| (format!("$binary.order.0.{k}"), o))
            .collect()
    };
    let choices = vec![
        options(vec![
            order(UP_ORDER, ["s2", "v"]),
            order(UP_ORDER, ["v", "s1"]),
        ]),
        options(vec![
            order(LEFT_TO_RIGHT, ["w", "m"]),
            order(LEFT_TO_RIGHT, ["m", "w"]),
            order(UP_ORDER, ["m", "w"]),
        ]),
        options(vec![
            order(UP_ORDER, ["m", "s1"]),
            order(UP_ORDER, ["s1", "m"]),
        ]),
    ];
    let held = vec![
        (order(LEFT_TO_RIGHT, ["w", "m"]), None),
        (
            order(UP_ORDER, ["s1", "m"]),
            Some(order(UP_ORDER, ["s1", "m"])),
        ),
    ];
    let runs = vec![
        vec![
            segment("s1", "m2", "a", "b", RIGHT, 0, false),
            segment("s2", "m2", "b", "c", RIGHT, 0, false),
        ],
        vec![segment("w", "m2", "c", "d", RIGHT, 0, false)],
    ];
    let mut places = graph_order::Places::default();
    for (k, name) in ["v", "s1", "s2", "w"].into_iter().enumerate() {
        places.graph.insert(name.into(), k);
    }
    let kind = |item: &str| match item {
        "v" => failures::ItemKind::Via,
        "m" => failures::ItemKind::Metal,
        _ => failures::ItemKind::Segment,
    };
    let (pairs, kinds) = open_pairs(&choices, &held, &runs, &places, &kind);
    let pair = |items: [&str; 2], relations| failures::OpenPair {
        items: items.iter().map(|i| i.to_string()).collect(),
        relations,
    };
    assert_eq!(pairs, [pair(["v", "s1"], 2), pair(["w", "m"], 3)]);
    assert_eq!(
        kinds,
        [
            (failures::ItemKind::Via, failures::ItemKind::Segment, 2),
            (failures::ItemKind::Segment, failures::ItemKind::Metal, 3),
        ]
    );
}

#[test]
fn open_pairs_stand_in_the_graphs_order_of_the_items_that_name_them() {
    // Three vertical runs of two segments each, their segments in the
    // graph's order a0, b0, c0, c1, b1, a1, each pair of runs a choice whose
    // first relation names the lower run by its last segment, as a relation
    // along a run does, so that the choices come by those names: c0 and a1
    // (a1 last), a0 and b1, b0 and c1. Named by the runs' first segments,
    // they are (a0, c0), (a0, b0), (b0, c0); in the graph's order (a0, b0),
    // (a0, c0), (b0, c0), where pairs kept in the order of the choices
    // stand (a0, c0) first.
    use g::spatial_order::Direction::BOTTOM_TO_TOP as UP_ORDER;
    let order = |items: [&str; 2]| g::SpatialOrder {
        direction: UP_ORDER.into(),
        items: items.iter().map(|i| i.to_string()).collect(),
        own: true,
        ..Default::default()
    };
    let choice = |a: [&str; 2], b: [&str; 2]| {
        vec![
            ("$binary.order.0.0".to_string(), order(a)),
            ("$binary.order.0.1".to_string(), order(b)),
        ]
    };
    let choices = vec![
        choice(["c0", "a1"], ["a1", "c0"]),
        choice(["a0", "b1"], ["b1", "a0"]),
        choice(["b0", "c1"], ["c1", "b0"]),
    ];
    let run = |name: &str| {
        vec![
            segment(&format!("{name}0"), "m3", "p", "q", UP, 0, false),
            segment(&format!("{name}1"), "m3", "q", "r", UP, 0, false),
        ]
    };
    let runs = vec![run("a"), run("b"), run("c")];
    let mut places = graph_order::Places::default();
    for (k, name) in ["a0", "b0", "c0", "c1", "b1", "a1"].into_iter().enumerate() {
        places.graph.insert(name.into(), k);
    }
    let kind = |_: &str| failures::ItemKind::Segment;
    let (pairs, kinds) = open_pairs(&choices, &[], &runs, &places, &kind);
    let named: Vec<Vec<String>> = pairs.into_iter().map(|p| p.items).collect();
    assert_eq!(named, [["a0", "b0"], ["a0", "c0"], ["b0", "c0"]]);
    assert_eq!(kinds.len(), 3);
}

#[test]
fn an_items_kind_is_its_nodes_its_segments_or_its_objects_role() {
    // A node of each kind, a segment, an object of each role and one of
    // none, each its own kind; and a name that none of them holds, which
    // the candidates make only of an object that holds a shape drawn
    // before the routing, an object's. A node's kind read as another's, a
    // segment read as an object, or a role as another, shows.
    use g::boundary::Side;
    let mut nodes = Ordered::new();
    for node in [
        request_testing::pin("p", "p", g::pin::NativeArea::OFF),
        junction("j", "m2", false),
        small_via("v", "m1", "m2", None),
        request_testing::boundary("b", "m2", Side::TOP),
    ] {
        nodes.insert(proofs::name(&node).to_string(), node);
    }
    let segments = HashSet::from(["w"]);
    let mut objects = Ordered::new();
    for (name, role) in [
        ("o.bound", Some(Role::Bound)),
        ("o.rail", Some(Role::Rail)),
        ("o.metal", Some(Role::Metal)),
        ("o.support", Some(Role::Support)),
        ("o.none", None),
    ] {
        let mut o = Object::of(Rect::new(0, 0, 10, 10));
        o.role = role;
        objects.insert(name.to_string(), o);
    }
    let kinds: Vec<(&str, failures::ItemKind)> = [
        "p",
        "j",
        "v",
        "b",
        "w",
        "o.bound",
        "o.rail",
        "o.metal",
        "o.support",
        "o.none",
        "x",
    ]
    .into_iter()
    .map(|i| (i, item_kind(&nodes, &segments, &objects, i)))
    .collect();
    use failures::ItemKind as K;
    assert_eq!(
        kinds,
        [
            ("p", K::Pin),
            ("j", K::Junction),
            ("v", K::Via),
            ("b", K::Boundary),
            ("w", K::Segment),
            ("o.bound", K::Bound),
            ("o.rail", K::Rail),
            ("o.metal", K::Metal),
            ("o.support", K::Support),
            ("o.none", K::Object),
            ("x", K::Object),
        ]
    );
}

#[test]
fn a_pin_wider_than_64_bits_holds_its_vias_pads_without_a_fault() {
    // A pin whose edges stand within the 64 bits of a rectangle, -5e18 to
    // 5e18 nm, but whose width doesn't: the assembly reads a via's pads at
    // it against its spans in 128 bits (`fits_pin`), as the window does,
    // and goes on, never a fault on its width; what it can't hold it
    // refuses in its own words.
    let mut m = small_request();
    let far = 5_000_000_000_000_000_000;
    small_pin(&mut m, "a", "m1", "x", Rect::new(-far, 0, far, 400));
    m.graph
        .get_or_insert_default()
        .nodes
        .push(small_via("v", "m1", "m2", Some("a")));
    let req = request(&m);
    let tech = Tech::new(req.rules.clone()).unwrap();
    let mut read = reading::read(&req, &req.graph, &req.pins, req.objects.as_ref(), &tech)
        .expect("the reading");
    let held = reading::rows_held(&req, &read.graph, &req.pins, &read.objects, false)
        .expect("the rows held");
    let made = assembled(
        &mut read,
        &held,
        &req.pins,
        &[],
        None,
        false,
        false,
        false,
        None,
        metric::Native,
    );
    if let Err(error) = made {
        assert!(
            matches!(error, graph_footprints::Error::Layout(_)),
            "{error:?}"
        );
    }
}

#[test]
fn explicit_continuations_solve_insets_coinciding_bridge_alignment_and_decoupled_landings() {
    use buffa::{EnumValue, MessageField};
    use cell_rust_proto::ledare::{Rect as ProtoRect, Shape as ProtoShape};
    use circuit_rust_proto::ledare::port;
    use physical_interface_rust_proto::ledare::{
        Axis, CanonicalRegion, MatingEnd, RegionSlab, YInterval,
    };
    use placed_rust_proto::ledare::rows::{
        Align as ProtoAlign, Anchor as ProtoAnchor, Contact as ProtoContact, Frame as ProtoFrame,
        Gap as ProtoGap, Object as ProtoObject, Pin as ProtoPin, Row as ProtoRow,
        Rows as ProtoRows, align as proto_align, contact::Kind as ProtoContactKind,
        gap as proto_gap, object::Role as ProtoRole,
    };

    let proto_rect = |r: Rect| ProtoRect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    };
    let proto_shape = |layer: &str, net: &str, r: Rect| ProtoShape {
        layer: layer.into(),
        net: net.into(),
        rect: MessageField::some(proto_rect(r)),
        ..Default::default()
    };
    let checked_contact = |name: &str,
                           device: &str,
                           layer: &str,
                           net: &str,
                           strip: Rect,
                           upright: bool,
                           ends: &[port::Edge]|
     -> ProtoContact {
        let shape = proto_shape(layer, net, strip);
        ProtoContact {
            name: name.into(),
            device: device.into(),
            terminal: net.into(),
            shape: MessageField::some(shape),
            region: MessageField::some(proto_rect(strip)),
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
                MessageField::some(proto_rect(strip))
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
    let cont_pin_node = |name: &str, source: &str, continues: bool| g::Node {
        kind: Some(g::node::Kind::Pin(Box::new(g::Pin {
            name: name.into(),
            source: source.into(),
            native_area: EnumValue::from(g::pin::NativeArea::OFF),
            continues,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let build_req = |pdk: &str,
                     rows: Vec<ProtoRow>,
                     frames: Vec<ProtoFrame>,
                     stated: Vec<ProtoGap>,
                     least: Vec<i64>,
                     frame_gaps: Vec<ProtoGap>,
                     align: Option<ProtoAlign>,
                     nodes: Vec<g::Node>,
                     segments: Vec<g::Segment>|
     -> SmallRequest {
        let mut m = small_request();
        m.rules = MessageField::some(request_testing::descriptor(pdk));
        let mut pins = Vec::new();
        let mut rows_pins = Vec::new();
        let mut anchors = Vec::new();
        let mut objects = Vec::new();
        let mut all_shapes = Vec::new();
        let mut owners = Vec::new();
        for row in &rows {
            let mut row_box: Option<Rect> = None;
            for c in &row.contacts {
                let s = c.shape.as_option().unwrap().clone();
                let cr = s.rect.as_option().unwrap();
                let r = Rect::new(cr.x0, cr.y0, cr.x1, cr.y1);
                row_box = Some(row_box.map_or(r, |b| b.union(&r)));
                pins.push(request_testing::request_pin(&c.name, s.clone()));
                rows_pins.push(ProtoPin {
                    name: c.name.clone(),
                    shape: MessageField::some(s.clone()),
                    ..Default::default()
                });
                let idx = all_shapes.len() as i32;
                all_shapes.push(s.clone());
                owners.push(placed_rust_proto::ledare::rows::Owner {
                    shape: idx,
                    row: row.name.clone(),
                    ..Default::default()
                });
                anchors.push(ProtoAnchor {
                    name: c.name.clone(),
                    row: row.name.clone(),
                    ..Default::default()
                });
            }
            let b = row_box.unwrap_or(Rect::new(0, 0, 1000, 1000));
            objects.push(ProtoObject {
                name: format!("row.{}", row.name),
                row: row.name.clone(),
                role: EnumValue::from(ProtoRole::BOUND),
                rect: MessageField::some(proto_rect(b)),
                ..Default::default()
            });
            anchors.push(ProtoAnchor {
                name: format!("row.{}", row.name),
                row: row.name.clone(),
                ..Default::default()
            });
        }
        let mut rows_with_env = rows;
        for row in &mut rows_with_env {
            if !row.envelope.is_set() {
                let mut b: Option<Rect> = None;
                for c in &row.contacts {
                    let cr = c.shape.as_option().unwrap().rect.as_option().unwrap();
                    let r = Rect::new(cr.x0, cr.y0, cr.x1, cr.y1);
                    b = Some(b.map_or(r, |acc| acc.union(&r)));
                }
                row.envelope =
                    MessageField::some(proto_rect(b.unwrap_or(Rect::new(0, 0, 1000, 1000))));
            }
        }
        let placed_rows = ProtoRows {
            rows: rows_with_env,
            frames,
            pins: rows_pins,
            anchors,
            objects,
            shapes: all_shapes.clone(),
            owners,
            stated,
            least,
            frame_gaps,
            align: align.map_or_else(MessageField::none, MessageField::some),
            ..Default::default()
        };
        m.pins = pins;
        let placed = m.placed.get_or_insert_default();
        placed.shapes = all_shapes;
        placed.native_rows = MessageField::some(placed_rows);
        m.graph = MessageField::some(g::Graph {
            nodes,
            segments,
            ..Default::default()
        });
        m
    };

    // 1. Exact anchor insets on both PDKs:
    //    w = 1000, d = 1500 -> inset = 500 -> anchor x = 1000
    //    w = 1000, d = 600  -> inset = 100 -> anchor x = 500
    //    w = 1000, d = 500  -> inset = 0   -> anchor x = 500
    for pdk in ["gf180mcuD", "sky130A"] {
        for (depth, expected_x) in [(1500_i64, 1000_i64), (600, 500), (500, 500)] {
            let strip = Rect::new(0, 0, depth, 1000);
            let row = ProtoRow {
                name: "r0".into(),
                contacts: vec![checked_contact(
                    "r0.X1.x",
                    "X1",
                    "m1",
                    "x",
                    strip,
                    false,
                    &[port::Edge::RIGHT],
                )],
                ..Default::default()
            };
            let m = build_req(
                pdk,
                vec![row],
                vec![],
                vec![],
                vec![],
                vec![],
                None,
                vec![
                    cont_pin_node("x1_r", "r0.X1.x", true),
                    request_testing::boundary("east", "m1", g::boundary::Side::RIGHT),
                ],
                vec![segment("ext", "m1", "x1_r", "east", RIGHT, 0, false)],
            );
            let drawn = draw_small(&m);
            assert_eq!(
                point_of(&drawn, "x1_r"),
                (expected_x, 500),
                "pdk={pdk} depth={depth}"
            );
            let wire = drawn
                .shapes
                .iter()
                .find(|(o, s)| o == "ext" && s.layer == "m1")
                .expect("ext wire");
            assert_eq!((wire.1.rect.y0, wire.1.rect.y1), (0, 1000));
            assert_eq!(wire.1.rect.x0, expected_x - 500);
        }
    }

    // 2. Coinciding explicit bridge anchors at d = w/2 abutting at seam x = 500 fails
    //    suggesting seam or >= 1 grid step gap; separating by 1 grid step (5 nm) solves!
    let run_seam_bridge = |gap_nm: i64| {
        let s1 = Rect::new(0, 0, 500, 1000);
        let s2 = Rect::new(500 + gap_nm, 0, 1000 + gap_nm, 1000);
        let row = ProtoRow {
            name: "r0".into(),
            contacts: vec![
                checked_contact("r0.X1.x", "X1", "m1", "x", s1, false, &[port::Edge::RIGHT]),
                checked_contact("r0.X2.x", "X2", "m1", "x", s2, false, &[port::Edge::LEFT]),
            ],
            ..Default::default()
        };
        let m = build_req(
            "sky130A",
            vec![row],
            vec![],
            vec![],
            vec![],
            vec![],
            None,
            vec![
                cont_pin_node("x1_r", "r0.X1.x", true),
                cont_pin_node("x2_l", "r0.X2.x", true),
            ],
            vec![segment("bridge", "m1", "x1_r", "x2_l", RIGHT, 0, false)],
        );
        passes::first(&request(&m), metric::Limits::DEFAULT, &mut traces::Untraced)
    };
    let seam_err = format!(
        "{:?}",
        run_seam_bridge(0).expect_err("coinciding d = w/2 bridge anchors must fail")
    );
    assert!(
        seam_err.contains("coincide") && seam_err.contains("seam") && seam_err.contains("grid"),
        "{seam_err}"
    );
    assert!(
        matches!(run_seam_bridge(5), Ok(passes::Lowered::Drawn(_))),
        "5 nm (1 grid step) gap between d = w/2 strips must solve cleanly"
    );

    // 3. Reversed script bridge AND via-split bridge with m2 branch solve cleanly on both PDKs;
    //    fixed misalignment fails with identical conflict in either segment order;
    //    free row gap moves the row to align the strips!
    for pdk in ["gf180mcuD", "sky130A"] {
        for reversed in [false, true] {
            let s1 = Rect::new(0, 0, 1000, 500);
            let s2 = Rect::new(3000, 0, 4000, 500);
            let row = ProtoRow {
                name: "r0".into(),
                contacts: vec![
                    checked_contact("r0.X1.x", "X1", "m1", "x", s1, false, &[port::Edge::RIGHT]),
                    checked_contact("r0.X2.x", "X2", "m1", "x", s2, false, &[port::Edge::LEFT]),
                ],
                ..Default::default()
            };
            let segs = if !reversed {
                vec![
                    segment("from_x1", "m1", "x1_r", "v_mid", RIGHT, 0, false),
                    segment("from_x2", "m1", "x2_l", "v_mid", LEFT, 0, false),
                    segment("up_m2", "m2", "v_mid", "top_m2", UP, 0, false),
                ]
            } else {
                vec![
                    segment("from_x2", "m1", "v_mid", "x2_l", RIGHT, 0, false),
                    segment("from_x1", "m1", "v_mid", "x1_r", LEFT, 0, false),
                    segment("up_m2", "m2", "v_mid", "top_m2", UP, 0, false),
                ]
            };
            let m = build_req(
                pdk,
                vec![row],
                vec![],
                vec![],
                vec![],
                vec![],
                None,
                vec![
                    cont_pin_node("x1_r", "r0.X1.x", true),
                    cont_pin_node("x2_l", "r0.X2.x", true),
                    small_via("v_mid", "m1", "m2", None),
                    request_testing::boundary("top_m2", "m2", g::boundary::Side::TOP),
                ],
                segs,
            );
            let drawn = draw_small(&m);
            for seg_name in ["from_x1", "from_x2"] {
                let owner = drawn
                    .runs
                    .iter()
                    .find(|(_, segs)| segs.iter().any(|s| s == seg_name))
                    .map(|(n, _)| n.as_str())
                    .unwrap_or(seg_name);
                let wire = drawn
                    .shapes
                    .iter()
                    .find(|(o, s)| o == owner && s.layer == "m1")
                    .expect("m1 wire");
                assert_eq!((wire.1.rect.y0, wire.1.rect.y1), (0, 500));
            }
            let m2_wire = drawn
                .shapes
                .iter()
                .find(|(o, s)| o == "up_m2" && s.layer == "m2")
                .expect("m2 branch wire");
            assert!(
                m2_wire.1.rect.width() < 500,
                "m2 branch must stay at its own width, not inherit m1 strip width"
            );
        }
    }

    // Fixed misalignment (same row, y = [0, 500] vs y = [200, 700]): identical error in either order!
    let run_misaligned = |reversed: bool| {
        let row = ProtoRow {
            name: "r0".into(),
            contacts: vec![
                checked_contact(
                    "r0.X1.x",
                    "X1",
                    "m1",
                    "x",
                    Rect::new(0, 0, 1000, 500),
                    false,
                    &[port::Edge::RIGHT],
                ),
                checked_contact(
                    "r0.X2.x",
                    "X2",
                    "m1",
                    "x",
                    Rect::new(2500, 200, 3500, 700),
                    false,
                    &[port::Edge::LEFT],
                ),
            ],
            ..Default::default()
        };
        let seg = if !reversed {
            segment("bridge", "m1", "x1_r", "x2_l", RIGHT, 0, false)
        } else {
            segment("bridge", "m1", "x2_l", "x1_r", LEFT, 0, false)
        };
        let m = build_req(
            "sky130A",
            vec![row],
            vec![],
            vec![],
            vec![],
            vec![],
            None,
            vec![
                cont_pin_node("x1_r", "r0.X1.x", true),
                cont_pin_node("x2_l", "r0.X2.x", true),
            ],
            vec![seg],
        );
        format!(
            "{:?}",
            passes::first(&request(&m), metric::Limits::DEFAULT, &mut traces::Untraced)
                .expect_err("fixed misalignment must fail")
        )
    };
    let mis_a = run_misaligned(false);
    let mis_b = run_misaligned(true);
    assert_eq!(
        mis_a, mis_b,
        "fixed misalignment error must be order-independent"
    );
    assert!(mis_a.contains("x1_r") && mis_a.contains("x2_l"), "{mis_a}");

    // Free row gap alignment across two frames aligned at BOTTOM:
    // Frame f0 has r0_top (y = 2000..2500) above r0_bot (y = 0..500) with a free gap.
    // Frame f1 has r1_top (y = 2200..2700) above r1_bot (y = 0..500) with a free gap.
    // Bridging r0_top.X1.x -> r1_top.X2.x widens f0's free gap by +200 nm to align!
    let free_gap = ProtoGap {
        gap: Some(proto_gap::Gap::AtLeast(0)),
        ..Default::default()
    };
    let m_free = build_req(
        "sky130A",
        vec![
            ProtoRow {
                name: "r0_top".into(),
                frame: "f0".into(),
                offset: 2000,
                envelope: MessageField::some(proto_rect(Rect::new(0, 2000, 1000, 2500))),
                contacts: vec![checked_contact(
                    "r0_top.X1.x",
                    "X1",
                    "m1",
                    "x",
                    Rect::new(0, 2000, 1000, 2500),
                    false,
                    &[port::Edge::RIGHT],
                )],
                ..Default::default()
            },
            ProtoRow {
                name: "r0_bot".into(),
                frame: "f0".into(),
                offset: 0,
                envelope: MessageField::some(proto_rect(Rect::new(0, 0, 1000, 500))),
                contacts: vec![checked_contact(
                    "r0_bot.X3.y",
                    "X3",
                    "m1",
                    "y",
                    Rect::new(0, 0, 1000, 500),
                    false,
                    &[],
                )],
                ..Default::default()
            },
            ProtoRow {
                name: "r1_top".into(),
                frame: "f1".into(),
                offset: 2200,
                envelope: MessageField::some(proto_rect(Rect::new(3000, 2200, 4000, 2700))),
                contacts: vec![checked_contact(
                    "r1_top.X2.x",
                    "X2",
                    "m1",
                    "x",
                    Rect::new(3000, 2200, 4000, 2700),
                    false,
                    &[port::Edge::LEFT],
                )],
                ..Default::default()
            },
            ProtoRow {
                name: "r1_bot".into(),
                frame: "f1".into(),
                offset: 0,
                envelope: MessageField::some(proto_rect(Rect::new(3000, 0, 4000, 500))),
                contacts: vec![checked_contact(
                    "r1_bot.X4.y",
                    "X4",
                    "m1",
                    "y",
                    Rect::new(3000, 0, 4000, 500),
                    false,
                    &[],
                )],
                ..Default::default()
            },
        ],
        vec![
            ProtoFrame {
                name: "f0".into(),
                offset: 0,
                envelope: MessageField::some(proto_rect(Rect::new(0, 0, 1000, 3000))),
                extent: MessageField::some(proto_rect(Rect::new(0, 0, 1000, 3000))),
                rows: vec!["r0_top".into(), "r0_bot".into()],
                ..Default::default()
            },
            ProtoFrame {
                name: "f1".into(),
                offset: 0,
                envelope: MessageField::some(proto_rect(Rect::new(3000, 0, 4000, 3200))),
                extent: MessageField::some(proto_rect(Rect::new(3000, 0, 4000, 3200))),
                rows: vec!["r1_top".into(), "r1_bot".into()],
                ..Default::default()
            },
        ],
        vec![free_gap.clone(), free_gap],
        vec![1500, 1700],
        vec![ProtoGap {
            gap: Some(proto_gap::Gap::Nm(2000)),
            ..Default::default()
        }],
        Some(ProtoAlign {
            align: Some(proto_align::Align::Side(EnumValue::from(
                proto_align::Side::BOTTOM,
            ))),
            ..Default::default()
        }),
        vec![
            cont_pin_node("x1_r", "r0_top.X1.x", true),
            cont_pin_node("x2_l", "r1_top.X2.x", true),
        ],
        vec![segment("bridge", "m1", "x1_r", "x2_l", RIGHT, 0, false)],
    );
    match passes::first(
        &request(&m_free),
        metric::Limits::DEFAULT,
        &mut traces::Untraced,
    )
    .expect("free row alignment across two frames must succeed")
    {
        passes::Lowered::Drawn(drawn) => {
            assert_eq!(point_of(&drawn, "x1_r").1, point_of(&drawn, "x2_l").1);
        }
        passes::Lowered::Decision(decision) => {
            assert_eq!(
                decision.row_offsets.get("r0_top"),
                Some(&2200),
                "r0_top must shift up +200 nm to align with r1_top: {decision:?}"
            );
        }
        other => panic!("unexpected lowered result: {other:?}"),
    }

    // 4. Changing child width & removing offer under identical ordinary vs continued routes:
    //    - Ordinary landing on continuable site stays identical whether offer is present or removed
    //      and does NOT force rail centering (pulled down to bottom edge!).
    //    - Continued route follows the child's width automatically when widened (500 -> 800 nm)
    //      and fails cleanly when the offer is removed!
    let run_route = |strip_w: i64, offer: bool, request_continues: bool| {
        let ends: &[port::Edge] = if offer { &[port::Edge::RIGHT] } else { &[] };
        let row = ProtoRow {
            name: "r0".into(),
            contacts: vec![checked_contact(
                "r0.X1.x",
                "X1",
                "m1",
                "x",
                Rect::new(0, 0, 1500, strip_w),
                false,
                ends,
            )],
            ..Default::default()
        };
        let (nodes, segs) = if request_continues {
            (
                vec![
                    cont_pin_node("p", "r0.X1.x", true),
                    request_testing::boundary("east", "m1", g::boundary::Side::RIGHT),
                ],
                vec![segment("w", "m1", "p", "east", RIGHT, 0, false)],
            )
        } else {
            // Ordinary via landing pulled toward bottom edge (`m2` down to bottom boundary):
            (
                vec![
                    cont_pin_node("p", "r0.X1.x", false),
                    small_via("v", "m1", "m2", Some("p")),
                    request_testing::boundary("south", "m2", g::boundary::Side::BOTTOM),
                ],
                vec![segment("w", "m2", "v", "south", DOWN, 0, false)],
            )
        };
        let m = build_req(
            "sky130A",
            vec![row],
            vec![],
            vec![],
            vec![],
            vec![],
            None,
            nodes,
            segs,
        );
        passes::first(&request(&m), metric::Limits::DEFAULT, &mut traces::Untraced)
    };
    let ord_with_offer = match run_route(1000, true, false).unwrap() {
        passes::Lowered::Drawn(d) => d,
        other => panic!("{other:?}"),
    };
    let ord_without_offer = match run_route(1000, false, false).unwrap() {
        passes::Lowered::Drawn(d) => d,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        point_of(&ord_with_offer, "v"),
        point_of(&ord_without_offer, "v"),
        "continuable offer must have zero effect on ordinary landing"
    );
    assert_ne!(
        point_of(&ord_with_offer, "v").1,
        500,
        "ordinary landing on a 1000 nm continuable site must not be rail-centred (y = {})",
        point_of(&ord_with_offer, "v").1
    );

    let cont_500 = match run_route(500, true, true).unwrap() {
        passes::Lowered::Drawn(d) => d,
        other => panic!("{other:?}"),
    };
    let cont_800 = match run_route(800, true, true).unwrap() {
        passes::Lowered::Drawn(d) => d,
        other => panic!("{other:?}"),
    };
    let w_of = |d: &results::Drawn| {
        d.shapes
            .iter()
            .find(|(o, s)| o == "w" && s.layer == "m1")
            .unwrap()
            .1
            .rect
            .height()
    };
    assert_eq!(w_of(&cont_500), 500);
    assert_eq!(w_of(&cont_800), 800);
    assert!(
        run_route(800, false, true).is_err(),
        "removing continuable offer must reject continued route"
    );
}

#[test]
fn reversed_tap_rail_extension_segments_solve_and_export_on_both_pdks() {
    use buffa::{EnumValue, MessageField};
    use cell_rust_proto::ledare::{Rect as ProtoRect, Shape as ProtoShape};
    use placed_rust_proto::ledare::rows::{
        Contact as ProtoContact, Pin as ProtoPin, Row as ProtoRow, Rows as ProtoRows,
        contact::Kind as ProtoContactKind,
    };

    for pdk in ["gf180mcuD", "sky130A"] {
        let mut m = small_request();
        m.circuit
            .get_or_insert_default()
            .module
            .get_or_insert_default()
            .ports
            .push(circuit_rust_proto::ledare::Port {
                name: "x".into(),
                ..Default::default()
            });
        m.rules = MessageField::some(request_testing::descriptor(pdk));
        m.pins.clear();
        let rail_rect = ProtoRect {
            x0: -1000,
            y0: 0,
            x1: 1000,
            y1: 380,
            ..Default::default()
        };
        let rail_shape = ProtoShape {
            layer: "m1".into(),
            net: "x".into(),
            rect: MessageField::some(rail_rect.clone()),
            ..Default::default()
        };
        let rail_contact = ProtoContact {
            name: "vdd.rail".into(),
            shape: MessageField::some(rail_shape.clone()),
            region: MessageField::some(rail_rect.clone()),
            kind: EnumValue::from(ProtoContactKind::RAIL),
            ..Default::default()
        };
        m.pins.push(ProtoPin {
            name: "vdd.rail".into(),
            shape: MessageField::some(rail_shape.clone()),
            ..Default::default()
        });
        let placed = m.placed.get_or_insert_default();
        placed.shapes = vec![rail_shape];
        placed.native_rows = MessageField::some(ProtoRows {
            rows: vec![ProtoRow {
                name: "vdd".into(),
                envelope: MessageField::some(rail_rect),
                rail: MessageField::some(rail_contact),
                ..Default::default()
            }],
            ..Default::default()
        });

        let pin_node = |name: &str, continues: bool| g::Node {
            kind: Some(g::node::Kind::Pin(Box::new(g::Pin {
                name: name.into(),
                source: "vdd.rail".into(),
                native_area: EnumValue::from(g::pin::NativeArea::OFF),
                continues,
                ..Default::default()
            }))),
            ..Default::default()
        };
        let graph = m.graph.get_or_insert_default();
        graph.nodes = vec![
            pin_node("vdd_pin", false),
            pin_node("vdd_el", true),
            pin_node("vdd_er", true),
            request_testing::boundary("vdd_bl", "m1", g::boundary::Side::LEFT),
            request_testing::boundary("vdd_br", "m1", g::boundary::Side::RIGHT),
        ];
        // Both extension segments authored inward (boundary -> rail pin):
        // `vdd_to_l` runs RIGHT from left boundary to `vdd_el`, and `vdd_to_r`
        // runs LEFT from right boundary to `vdd_er`.
        graph.segments = vec![
            segment("vdd_to_l", "m1", "vdd_bl", "vdd_el", RIGHT, 0, false),
            segment("vdd_to_r", "m1", "vdd_br", "vdd_er", LEFT, 0, false),
        ];
        graph.exports = vec![g::Export {
            net: "x".into(),
            segment: "vdd_pin".into(),
            parts: vec!["vdd_to_l".into(), "vdd_to_r".into()],
            ..Default::default()
        }];

        let drawn = draw_small(&m);
        assert_eq!(drawn.pins.len(), 1, "{pdk}: expected one exported vdd pin");
        let pin_rect = drawn.pins[0].1.rect;
        assert_eq!(
            (pin_rect.y0, pin_rect.y1),
            (0, 380),
            "{pdk}: exported reversed tap-rail pin must preserve rail height"
        );
        assert!(
            pin_rect.x0 < -1000 && pin_rect.x1 > 1000,
            "{pdk}: exported reversed tap-rail pin must span beyond both rail ends: {pin_rect:?}"
        );
    }
}
