//! One lowering as far as the port goes: the single-cut pass of the
//! reading's request (`request_testing::rich`), what it would draw, with
//! what it found; a shape that it moves with its row past 64 bits refused,
//! on both sides of the boundary; the room's
//! builds of it, through its completion and with the orders that it holds
//! stated before it; and what a ConstraintError carries, raised before the
//! discovery and after it. Each pass's events as the passes' tests hold
//! them to the Python's (passes_tests.rs); here what a caller reads of it.

#[path = "request_testing.rs"]
mod request_testing;

use request_testing::graph::segment::Direction::{RIGHT, UP};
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
    // What it would draw: each node's point, its shapes with their owners,
    // the fills among them, what was drawn before it, each node's net and
    // the pins' shapes; and what it found, the orders' candidates of a pass
    // that completes them.
    for node in ["pa", "pb", "u", "v", "L", "j", "k"] {
        assert!(first.points.contains_key(node), "{node}");
    }
    let owners: Vec<&str> = first.drawn.iter().map(|(o, _)| o.as_str()).collect();
    assert!(owners.contains(&"t") && owners.contains(&"L"), "{owners:?}");
    assert!(!first.base.is_empty());
    assert_eq!(first.nets.get("u").map(String::as_str), Some("x"));
    assert!(first.terminals.contains_key("pa"));
    assert!(found.candidates.is_some() && found.clusters.is_none());
}

const MOST: i64 = i64::MAX;

#[test]
fn a_shape_moved_with_its_row_past_64_bits_is_refused() {
    // past_64_bits_test.py's `test_a_shape_moved_with_its_row`: the frames'
    // requests' later frame moved across by the single-cut pass so far that
    // its shape's right side stands at 2^63 - 1 nm, or a nm further.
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
    // scratch/step8/clusters.py: array_rule.check_clusters as `_realized`
    // calls it, on four vias of 2 x 2 cuts 400 nm apart both ways, which
    // gf180mcuD's decks read as an array where the rule held no gap: the
    // Python's fault of the cuts drawn, and of two vias drawn and two drawn
    // before; and none 405 nm apart. A metal footprint and a metal shape
    // drawn before stand beside them, which it doesn't read.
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
    // `[s for s in request.stated if isinstance(s, Shielded)]`, in order.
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
