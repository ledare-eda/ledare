//! The assembly as graph_footprints.py's `assembled` gives it, each case's
//! answer the Python's on the same edits, which assembled_cases.py writes in
//! the build (assembled_cases.txt): the hand-written drawing request's
//! first request, without its order of rows that it doesn't hold, and the
//! reading's request, on both PDKs, completing or not, with no choice, the
//! hand-written decision's choices and clusters, or each choice's every
//! way; with a stated order, matched heads and a matched contact, an access,
//! a correspondence, a boundary, a stated order of the layout's, and each
//! refusal that the assembly makes: an access reserved or landing on no
//! node, an order of an unknown object, a correspondence of no pairs, and a
//! pin that nothing reaches. Each assembly is written as text, every field
//! of it and what it set in its reading (assembled_testing.rs). And the
//! two values that the assembly gives the rules' `_core` in 64 bits, each
//! refused past them in the Python's words (assembled_test.py,
//! scratch/words): a via's regions, and a rail window's middle.

use lowering_rust_proto::ledare::lowering;
use request::Request;

#[path = "request_testing.rs"]
mod request_testing;

#[path = "assembled_testing.rs"]
mod assembled_testing;

use request_testing::graph;
use request_testing::graph::boundary::Side;
use request_testing::graph::correspondence::Transform;
use request_testing::graph::native_access::Side as AccessSide;
use request_testing::graph::pin::NativeArea;
use request_testing::graph::segment::Direction::RIGHT;
use request_testing::graph::spatial_order::Direction as Towards;

use super::*;

type Edit = fn(&mut lowering::Request);

fn graph_of(m: &mut lowering::Request) -> &mut graph::Graph {
    m.graph.get_or_insert_default()
}

/// The hand-written first request on `pdk`, without its order of rows that
/// it doesn't hold, which the assembly refuses first.
fn first(pdk: &str) -> lowering::Request {
    let mut m = request_testing::first(pdk);
    graph_of(&mut m).orders.clear();
    m
}

/// The reading's request on `pdk`, without that order.
fn rich(pdk: &str) -> lowering::Request {
    let mut m = request_testing::rich(pdk);
    graph_of(&mut m).orders.clear();
    m
}

fn order(towards: Towards, items: &[&str]) -> graph::SpatialOrder {
    graph::SpatialOrder {
        direction: buffa::EnumValue::from(towards),
        items: items.iter().map(|i| i.to_string()).collect(),
        ..Default::default()
    }
}

fn base(_m: &mut lowering::Request) {}

fn with_order(m: &mut lowering::Request) {
    graph_of(m)
        .orders
        .push(order(Towards::TOP_TO_BOTTOM, &["row.upper", "w"]));
}

fn matched_heads(m: &mut lowering::Request) {
    // pa stands on a matched resistor's head, pb on its net elsewhere.
    let head = m.placed.get_or_insert_default().matched_terminals[0].clone();
    m.pins[0].shape = buffa::MessageField::some(head);
    let pb = m.pins[1].shape.get_or_insert_default();
    pb.layer = "m1".into();
    pb.net = "a".into();
}

fn matched_rows(m: &mut lowering::Request) {
    // The hand-written rows' matched contact on the request's one row, and a
    // via at its pin.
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
    let g = graph_of(m);
    g.nodes.extend([
        request_testing::pin("m", "upper.a.sd.0", NativeArea::OFF),
        request_testing::via("mv", "m1", "m3", Some("m"), None),
        request_testing::junction("mj", "m3", false),
    ]);
    g.segments.push(request_testing::segment(
        "ms", "m3", "mv", "mj", RIGHT, 0, false,
    ));
}

fn access_of(name: &str, landing: &str) -> graph::NativeAccess {
    graph::NativeAccess {
        name: name.into(),
        pin: "pa".into(),
        landing: landing.into(),
        side: buffa::EnumValue::from(AccessSide::UP),
        ..Default::default()
    }
}

fn access(m: &mut lowering::Request) {
    graph_of(m).accesses.push(access_of("acc", "v"));
}

fn access_reserved(m: &mut lowering::Request) {
    graph_of(m).accesses.push(access_of("$acc", "v"));
}

fn access_nowhere(m: &mut lowering::Request) {
    graph_of(m).accesses.push(access_of("acc", "nowhere"));
}

fn unknown_item(m: &mut lowering::Request) {
    graph_of(m)
        .orders
        .push(order(Towards::LEFT_TO_RIGHT, &["w", "nothing"]));
}

fn correspondence(pairs: &[(&str, &str)]) -> graph::Correspondence {
    graph::Correspondence {
        name: "mirror".into(),
        transform: buffa::EnumValue::from(Transform::MIRROR_X),
        pairs: pairs
            .iter()
            .map(|&(a, b)| graph::Pair {
                first: a.into(),
                second: b.into(),
                ..Default::default()
            })
            .collect(),
        about: buffa::MessageField::some(graph::Pair {
            first: "pa".into(),
            second: "pb".into(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn mirror(m: &mut lowering::Request) {
    graph_of(m)
        .correspondences
        .push(correspondence(&[("v", "u")]));
}

fn mirror_empty(m: &mut lowering::Request) {
    graph_of(m).correspondences.push(correspondence(&[]));
}

fn lone_pin(m: &mut lowering::Request) {
    graph_of(m)
        .nodes
        .push(request_testing::pin("pc", "pa", NativeArea::OFF));
}

fn no_area(m: &mut lowering::Request) {
    least_area(m, "m2", 0);
}

fn boundary_edge(m: &mut lowering::Request) {
    let g = graph_of(m);
    g.nodes
        .push(request_testing::boundary("eb", "m2", Side::RIGHT));
    g.segments.push(request_testing::segment(
        "we", "m2", "u", "eb", RIGHT, 0, false,
    ));
    m.placed.get_or_insert_default().abutting.clear();
}

/// A run of two wires on m1 from the via at pa, whose native metal meets
/// m1's area on the reading's request.
fn native_run(m: &mut lowering::Request) {
    let g = graph_of(m);
    g.nodes.extend([
        request_testing::junction("nj", "m1", false),
        request_testing::junction("nk", "m1", false),
    ]);
    g.segments.extend([
        request_testing::segment("ns", "m1", "v", "nj", RIGHT, 0, false),
        request_testing::segment("nt", "m1", "nj", "nk", RIGHT, 0, false),
    ]);
}

/// The rules' least area of `layer`, `nm2`.
fn least_area(m: &mut lowering::Request, layer: &str, nm2: i64) {
    let layout = m
        .rules
        .get_or_insert_default()
        .layout
        .get_or_insert_default();
    for l in &mut layout.layers {
        if l.name == layer {
            l.min_area_nm2 = nm2;
        }
    }
}

/// The access's landing's m1 pad exactly m1's least area.
fn access_exact_area(m: &mut lowering::Request) {
    access(m);
    least_area(m, "m1", 83200);
}

/// The reading's request's width on m2 alone.
fn width_layers(m: &mut lowering::Request) {
    graph_of(m).widths[0].layers = vec!["m2".into()];
}

/// A via of a stated width's arrays on the tap row's rail.
fn rail_widened(m: &mut lowering::Request) {
    let g = graph_of(m);
    g.nodes.extend([
        request_testing::via("rv", "m1", "m2", Some("r"), None),
        request_testing::junction("rj", "m2", false),
    ]);
    g.segments.push(request_testing::segment(
        "rs", "m2", "rv", "rj", RIGHT, 0, false,
    ));
    g.widths.push(graph::Width {
        name: "rails".into(),
        nets: vec!["vss".into()],
        nm: 400,
        ..Default::default()
    });
}

fn stated_order(m: &mut lowering::Request) {
    use statements_rust_proto::ledare::{Ordered, Statement, ordered, statement};
    m.stated.push(Statement {
        kind: Some(statement::Kind::Ordered(Box::new(Ordered {
            first: "v".into(),
            second: "u".into(),
            relation: buffa::EnumValue::from(ordered::Relation::LEFT_OF),
            ..Default::default()
        }))),
        ..Default::default()
    });
}

/// Which choices a case's pass takes: none, the decision's, or each of
/// theirs every way.
#[derive(Clone, Copy, PartialEq)]
enum Choosing {
    None,
    Decided,
    Every,
}

type Case = (
    &'static str,
    fn(&str) -> lowering::Request,
    Edit,
    &'static [&'static str],
    bool,
    Choosing,
    bool,
);

const BOTH: &[&str] = &["sky130A", "gf180mcuD"];
const SKY: &[&str] = &["sky130A"];
const GF: &[&str] = &["gf180mcuD"];

/// Each case, as assembled_cases.py's `_cases` has it: its name, its
/// request, its edit, its PDKs, whether its pass completes, its choices and
/// whether it has the decision's clusters.
fn cases() -> Vec<Case> {
    use Choosing::{Decided, Every, None as No};
    vec![
        ("order", first, with_order, BOTH, true, No, false),
        ("drawing", first, base, BOTH, true, No, false),
        ("drawing not completing", first, base, SKY, false, No, false),
        ("drawing decided", first, base, BOTH, false, Decided, true),
        ("drawing every way", first, base, BOTH, true, Every, false),
        ("rich", rich, base, BOTH, true, No, false),
        ("rich every way", rich, base, BOTH, true, Every, true),
        ("matched heads", first, matched_heads, BOTH, true, No, false),
        (
            "matched heads every way",
            first,
            matched_heads,
            GF,
            true,
            Every,
            false,
        ),
        ("matched rows", first, matched_rows, BOTH, true, No, false),
        ("access", first, access, BOTH, true, No, false),
        ("access every way", first, access, SKY, true, Every, false),
        (
            "access reserved",
            first,
            access_reserved,
            SKY,
            true,
            No,
            false,
        ),
        (
            "access nowhere",
            first,
            access_nowhere,
            SKY,
            true,
            No,
            false,
        ),
        ("unknown item", first, unknown_item, SKY, true, No, false),
        ("mirror", first, mirror, BOTH, true, No, false),
        ("mirror empty", first, mirror_empty, SKY, true, No, false),
        ("lone pin", first, lone_pin, SKY, true, No, false),
        ("no area", first, no_area, SKY, true, No, false),
        ("boundary", first, boundary_edge, BOTH, true, Every, false),
        ("stated order", first, stated_order, SKY, true, No, false),
        (
            "stated order not completing",
            first,
            stated_order,
            SKY,
            false,
            No,
            false,
        ),
        ("native run", rich, native_run, BOTH, true, No, false),
        (
            "access exact area",
            first,
            access_exact_area,
            SKY,
            true,
            No,
            false,
        ),
        ("width layers", rich, width_layers, BOTH, true, No, false),
        ("rail widened", rich, rail_widened, BOTH, true, No, false),
    ]
}

/// A refusal as assembled_cases.py's `_failure` writes it.
fn failure_text(error: &Error) -> String {
    match error {
        Error::Layout(text) => format!("LayoutError: {text}"),
        Error::Geometry(text) => format!("UnspecifiedGeometry: {text}"),
        Error::Constraint(metric::Error::Constraint {
            held: Some(held),
            reason,
            conflict: None,
        }) => format!(
            "ConstraintError {} {}",
            held.name(),
            python_format::repr(reason)
        ),
        Error::Constraint(metric::Error::Constraint { .. }) => "ConstraintError conflict".into(),
        Error::Constraint(other) => format!("{other:?}"),
        Error::Rules(tech::Error::Rules(text)) => format!("TechError: {text}"),
        Error::Rules(other) => format!("{other}"),
    }
}

fn read_failure(error: &reading::Error) -> String {
    match error {
        reading::Error::Layout(text) => format!("LayoutError: {text}"),
        reading::Error::RunCycle => "ConstraintError run_cycle ''".into(),
        reading::Error::Rules(tech::Error::Rules(text)) => format!("TechError: {text}"),
        reading::Error::Rules(other) => format!("{other}"),
    }
}

/// The hand-written decision's choices and clusters.
fn decision() -> (Vec<CutChoice>, Clusters) {
    let drawing = request_testing::drawing();
    let message = drawing.decision.as_option().expect("a decision");
    let decided = messages::decision_of_message(message).expect("a decision that converts");
    (decided.choices, decided.clusters)
}

/// The assembly of `m`'s request as text, or its refusal.
fn assembled_lines(
    m: &lowering::Request,
    completing: bool,
    which: Choosing,
    clustered: bool,
) -> Vec<String> {
    let req: Request = request_testing::request(m);
    let tech = Tech::new(req.rules.clone()).expect("its rules");
    let objects = req.objects.clone().unwrap_or_default();
    let (graph, _) = open_orders::stated_orders(&req, &req.graph, &objects);
    let (choices, clusters) = decision();
    let choices: Vec<CutChoice> = match which {
        Choosing::None => Vec::new(),
        Choosing::Decided => choices,
        Choosing::Every => choices.iter().map(CutChoice::every_way).collect(),
    };
    let mut read = match reading::read(&req, &graph, &req.pins, req.objects.as_ref(), &tech) {
        Ok(read) => read,
        Err(e) => return vec![format!("error {}", read_failure(&e))],
    };
    let held = match reading::rows_held(&req, &read.graph, &req.pins, &read.objects, true) {
        Ok(held) => held,
        Err(e) => return vec![format!("error {}", read_failure(&e))],
    };
    match assembled(
        &mut read,
        &held,
        &req.pins,
        &choices,
        clustered.then_some(&clusters),
        completing,
        metric::Native,
    ) {
        Ok(found) => assembled_testing::assembled_text(found.read, &found),
        Err(e) => vec![format!("error {}", failure_text(&e))],
    }
}

/// What the Python gives on the same cases, as assembled_cases.py writes
/// it in the build.
fn expected() -> String {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("ASSEMBLED_CASES").expect("an rlocation path");
    std::fs::read_to_string(runfiles.rlocation(&path).expect("the file")).expect("its text")
}

#[test]
fn each_assembly_is_the_pythons() {
    let mut lines = Vec::new();
    for (name, make, edit, pdks, completing, which, clustered) in cases() {
        for pdk in pdks {
            let mut m = make(pdk);
            edit(&mut m);
            lines.push(format!("-- {name} {pdk}"));
            lines.extend(assembled_lines(&m, completing, which, clustered));
        }
    }
    let expected = expected();
    let expected: Vec<&str> = expected.lines().collect();
    for (i, (found, wanted)) in lines.iter().zip(&expected).enumerate() {
        assert_eq!(found, wanted, "line {}", i + 1);
    }
    assert_eq!(lines.len(), expected.len());
}

const MOST: i64 = i64::MAX;

#[test]
fn a_vias_pads_that_the_rules_would_take_past_64_bits_are_refused() {
    // sky130A's via1, from m1 to m2: a cut of 3,037,000,166 nm held and a nm
    // more refused, its pads' bound past the 64 bits of their area; and with
    // a region 2 um square, its space at 1,518,499,008 nm held and a nm more
    // refused, which a via of no region doesn't read; and the figure of a
    // matched device's enclosure (`_pads_held`, the Python's answers from
    // scratch/raster_size/pads.py).
    let via = Via {
        name: "v".into(),
        bottom: "m1".into(),
        top: "m2".into(),
        ..Default::default()
    };
    let tech_with = |edit: &dyn Fn(&mut pdk_rust_proto::ledare::Cut)| {
        let mut descriptor = request_testing::descriptor("sky130A");
        let layout = descriptor.layout.get_or_insert_default();
        for cut in layout.cuts.iter_mut().filter(|c| c.name == "via1") {
            edit(cut);
        }
        Tech::new(descriptor).expect("the rules")
    };
    let refused = || {
        Err(Error::Layout(
            "v: its pads 3037000500 nm across, as far as its cuts' rules and regions reach, an \
             area past the 64 bits in which the rules take one"
                .into(),
        ))
    };
    let sized = |size: i64| tech_with(&|c| c.size_nm = size);
    assert_eq!(pads_held(&sized(3_037_000_166), &via, &[], None), Ok(()));
    assert_eq!(pads_held(&sized(3_037_000_167), &via, &[], None), refused());
    let region = [("via1".to_string(), Rect::new(-1000, -1000, 1000, 1000))];
    let spaced = |space: i64| tech_with(&|c| c.space_nm = space);
    assert_eq!(
        pads_held(&spaced(1_518_499_008), &via, &region, None),
        Ok(())
    );
    assert_eq!(
        pads_held(&spaced(1_518_499_009), &via, &region, None),
        refused()
    );
    assert_eq!(pads_held(&spaced(1_518_499_009), &via, &[], None), Ok(()));
    // A matched device's figure by which a pad encloses the cut, at
    // 1,518,500,008 nm held and a nm more refused.
    let around = |figure: i64| -> Around { vec![("via1".into(), vec![("m1".into(), figure)])] };
    let plain = tech_with(&|_| {});
    assert_eq!(
        pads_held(&plain, &via, &[], Some(&around(1_518_500_008))),
        Ok(())
    );
    assert_eq!(
        pads_held(&plain, &via, &[], Some(&around(1_518_500_009))),
        refused()
    );
}

#[test]
fn a_via_whose_pads_the_rules_would_draw_empty_is_refused() {
    // drawable_test.py's cases, each the Python's answer: on sky130A, a cut
    // of no size and of 5 nm; m1's enclosure of via1, 150 nm wide, half of
    // it below 0 and 5 nm less; a matched device's figure as far; via2's
    // region that its pads' inset of 85 nm leaves nothing of, 170 nm
    // across, and 175 nm; and via2's cuts in a region at a pitch of 0, the
    // array's too, and of 5 nm (`_pads_drawable`).
    let via = |bottom: &str, top: &str| Via {
        name: "v".into(),
        bottom: bottom.into(),
        top: top.into(),
        ..Default::default()
    };
    let tech_with =
        |cut: &str, rule: Option<(&str, i64)>, edit: &dyn Fn(&mut pdk_rust_proto::ledare::Cut)| {
            let mut descriptor = request_testing::descriptor("sky130A");
            let layout = descriptor.layout.get_or_insert_default();
            for c in layout.cuts.iter_mut().filter(|c| c.name == cut) {
                edit(c);
            }
            if let Some((layer, value)) = rule {
                for r in layout
                    .rules
                    .iter_mut()
                    .filter(|r| r.layer == layer && r.other == cut)
                {
                    r.enclosure_nm = Some(value);
                    r.end_enclosure_nm = Some(value);
                }
            }
            Tech::new(descriptor).expect("the rules")
        };
    let refused = |words: &str| Err(Error::Layout(words.into()));
    let one = via("m1", "m2");
    assert_eq!(
        pads_drawable(
            &tech_with("via1", None, &|c| c.size_nm = 0),
            &one,
            &[],
            None
        ),
        refused("v: its via1 cut 0 nm wide, which no square holds")
    );
    assert_eq!(
        pads_drawable(
            &tech_with("via1", None, &|c| c.size_nm = 5),
            &one,
            &[],
            None
        ),
        Ok(())
    );
    assert_eq!(
        pads_drawable(
            &tech_with("via1", Some(("m1", -75)), &|_| {}),
            &one,
            &[],
            None
        ),
        refused(
            "v: its m1 pad around its via1 cuts, enclosing them by -75 nm on their sides and -75 \
             nm on their ends, empty"
        )
    );
    assert_eq!(
        pads_drawable(
            &tech_with("via1", Some(("m1", -70)), &|_| {}),
            &one,
            &[],
            None
        ),
        Ok(())
    );
    let plain = tech_with("via1", None, &|_| {});
    let around = |figure: i64| -> Around { vec![("via1".into(), vec![("m2".into(), figure)])] };
    assert_eq!(
        pads_drawable(&plain, &one, &[], Some(&around(-75))),
        refused(
            "v: its m2 pad around its via1 cuts, enclosing them by -75 nm on every side, the \
             PDK's figure for a matched device's cuts, empty"
        )
    );
    assert_eq!(pads_drawable(&plain, &one, &[], Some(&around(-70))), Ok(()));
    let two = via("m2", "m3");
    let square = |side: i64| {
        [(
            "via2".to_string(),
            Rect::new(-(side / 2), -(side / 2), side - side / 2, side - side / 2),
        )]
    };
    let via2 = tech_with("via2", None, &|_| {});
    assert_eq!(
        pads_drawable(&via2, &two, &square(170), None),
        refused(
            "v: its via2 cuts' region (-0.085, -0.085)-(0.085, 0.085) um, of which the inset by \
             which their pads hold them, 85 nm, leaves nothing"
        )
    );
    assert_eq!(pads_drawable(&via2, &two, &square(175), None), Ok(()));
    let region = [("via2".to_string(), Rect::new(-1000, -1000, 1000, 1000))];
    let pitch_0 = || {
        refused(
            "v: its via2 cuts 200 nm wide and -200 nm apart, at a pitch of 0, by which no count \
             of them in its region divides",
        )
    };
    let spaced = |space: i64| tech_with("via2", None, &move |c| c.space_nm = space);
    assert_eq!(pads_drawable(&spaced(-200), &two, &region, None), pitch_0());
    assert_eq!(pads_drawable(&spaced(-195), &two, &region, None), Ok(()));
    let arrayed = |space: i64| {
        tech_with("via2", None, &move |c| {
            c.array_space_nm = space;
            c.array_cuts = 2;
        })
    };
    assert_eq!(
        pads_drawable(&arrayed(-200), &two, &region, None),
        pitch_0()
    );
    assert_eq!(pads_drawable(&arrayed(-195), &two, &region, None), Ok(()));
}

#[test]
fn an_arrays_pad_is_held_by_its_sides_and_its_ends() {
    // drawable_test.py's ArrayPadsTest, the Python's answers: via2's cuts,
    // 200 nm wide and apart, in a region that its pads' inset of 85 nm
    // leaves 1,000 by 200 nm, three columns in one row; m2's sides 100 nm
    // below 0 empty its pad across y; and an array of three or more both
    // ways at 100 nm apart, which one row is none, with m3's sides, across
    // x, of 450 nm below 0 held and of 500 nm refused.
    let via = Via {
        name: "v".into(),
        bottom: "m2".into(),
        top: "m3".into(),
        ..Default::default()
    };
    let refusal = |layer: &str, sides: i64, ends: i64, array: Option<(i64, i32)>| {
        let mut descriptor = request_testing::descriptor("sky130A");
        let layout = descriptor.layout.get_or_insert_default();
        for r in layout
            .rules
            .iter_mut()
            .filter(|r| r.layer == layer && r.other == "via2")
        {
            r.enclosure_nm = Some(sides);
            r.end_enclosure_nm = Some(ends);
        }
        if let Some((space, count)) = array {
            for c in layout.cuts.iter_mut().filter(|c| c.name == "via2") {
                c.array_space_nm = space;
                c.array_cuts = count;
            }
        }
        let tech = Tech::new(descriptor).expect("the rules");
        let region = [("via2".to_string(), Rect::new(-585, -185, 585, 185))];
        pads_drawable(&tech, &via, &region, None)
    };
    let empty = |layer: &str, sides: i64, ends: i64| {
        Err(Error::Layout(format!(
            "v: its {layer} pad around its via2 cuts, enclosing them by {sides} nm on their sides \
             and {ends} nm on their ends, empty"
        )))
    };
    assert_eq!(refusal("m2", -100, 0, None), empty("m2", -100, 0));
    assert_eq!(refusal("m3", -450, 0, Some((100, 3))), Ok(()));
    assert_eq!(refusal("m3", -500, 0, Some((100, 3))), empty("m3", -500, 0));
}

#[test]
fn a_rule_that_the_rules_via_reads_first_fails_before_a_later_pad() {
    // drawable_test.py's RulesFirstTest, the Python's answers: sky130A's
    // via from m1 to m3, m3's enclosure of via2 100 nm below 0, which
    // empties its pad, with m2's least width as the descriptor gives it,
    // refused there, and of 0, which `primitives::via` reads at m2's pad
    // of via1, before, the rules' error there.
    let via = Via {
        name: "v".into(),
        bottom: "m1".into(),
        top: "m3".into(),
        ..Default::default()
    };
    let drawable = |no_width: bool| {
        let mut descriptor = request_testing::descriptor("sky130A");
        let layout = descriptor.layout.get_or_insert_default();
        for r in layout
            .rules
            .iter_mut()
            .filter(|r| r.layer == "m3" && r.other == "via2")
        {
            r.enclosure_nm = Some(-100);
            r.end_enclosure_nm = Some(-100);
        }
        if no_width {
            for l in layout.layers.iter_mut().filter(|l| l.name == "m2") {
                l.min_width_nm = 0;
            }
        }
        pads_drawable(&Tech::new(descriptor).expect("the rules"), &via, &[], None)
    };
    assert_eq!(
        drawable(false),
        Err(Error::Layout(
            "v: its m3 pad around its via2 cuts, enclosing them by -100 nm on their sides and \
             -100 nm on their ends, empty"
                .into()
        ))
    );
    assert_eq!(
        drawable(true),
        Err(Error::Rules(tech::Error::Rules(
            "sky130A's layout rules don't give the m2 width".into()
        )))
    );
}

#[test]
fn a_vias_regions_past_64_bits_are_refused() {
    let via = Via {
        name: "v".into(),
        bottom: "m1".into(),
        top: "m2".into(),
        ..Default::default()
    };
    let region = |x0: i128, y0: i128, x1: i128, y1: i128| Region { x0, y0, x1, y1 };
    let most = i128::from(MOST);
    let mut held = Ordered::new();
    held.insert("via1".to_string(), region(-most - 1, -most - 1, most, most));
    assert_eq!(
        regions_held(&via, &held).expect("held"),
        vec![(
            "via1".to_string(),
            Rect::new(-MOST - 1, -MOST - 1, MOST, MOST)
        )]
    );
    // Each edge past 64 bits, the others within them, after a region that
    // is held.
    for (past, text) in [
        (
            region(-most - 2, -5, 5, 5),
            "(-9.22337e+15, -0.005)-(0.005, 0.005)",
        ),
        (
            region(-5, -most - 2, 5, 5),
            "(-0.005, -9.22337e+15)-(0.005, 0.005)",
        ),
        (
            region(-5, -5, most + 1, 5),
            "(-0.005, -0.005)-(9.22337e+15, 0.005)",
        ),
        (
            region(-5, -5, 5, most + 1),
            "(-0.005, -0.005)-(0.005, 9.22337e+15)",
        ),
    ] {
        let mut given = Ordered::new();
        given.insert("via1".to_string(), region(-5, -5, 5, 5));
        given.insert("via2".to_string(), past);
        let Err(Error::Layout(words)) = regions_held(&via, &given) else {
            panic!("a refusal");
        };
        assert_eq!(
            words,
            format!(
                "v: its via2 cuts' region {text} um, past the 64 bits in which the rules take \
                 a rectangle"
            )
        );
    }
}

#[test]
fn a_rail_windows_middle_past_64_bits_is_refused() {
    // A pin that a choice's two cuts centre across its rail: its window
    // from the terminal's bottom to its top, less the pads' reach; its
    // middle within 64 bits where the pads stand about the point, and past
    // them where they stand far below it.
    let tech = Tech::new(request_testing::descriptor("sky130A")).expect("its rules");
    let held = RowsHeld {
        placed: None,
        rows_at: Ordered::new(),
        pin_rows: Ordered::new(),
        object_rows: Ordered::new(),
        pin_frames: Ordered::new(),
        object_frames: Ordered::new(),
        shape_rows: Ordered::new(),
        shape_frames: Ordered::new(),
        row_names: Vec::new(),
        free_rows: Vec::new(),
    };
    let terminal = Shape::new("m1", Rect::new(0, MOST - 1000, 100, MOST), "a");
    let about = [Region {
        x0: -5,
        y0: -5,
        x1: 5,
        y1: 5,
    }];
    let found = window(&tech, &held, "p", &terminal, &about, true, "").expect("a window");
    let found: Vec<(&str, &str, i128)> = found
        .iter()
        .map(|d| (d.before.as_str(), d.after.as_str(), d.distance))
        .collect();
    assert_eq!(
        found,
        vec![
            ("$zero", "p.x", 5),
            ("p.x", "$zero", -95),
            ("$zero", "p.y", 9223372036854775305),
            ("p.y", "$zero", -9223372036854775305),
        ]
    );
    // A window whose two edges' sum is odd, its middle rounded down, then
    // to the grid; and one of no height, which isn't centred.
    for (rect, pad, wanted) in [
        (
            Rect::new(0, 0, 100, 99),
            (-5, -5, 5, 5),
            [
                ("$zero", "p.x", 5),
                ("p.x", "$zero", -95),
                ("$zero", "p.y", 45),
                ("p.y", "$zero", -45),
            ],
        ),
        (
            Rect::new(0, 0, 100, 10),
            (-3, -3, 3, 7),
            [
                ("$zero", "p.x", 3),
                ("p.x", "$zero", -97),
                ("$zero", "p.y", 3),
                ("p.y", "$zero", -3),
            ],
        ),
    ] {
        let terminal = Shape::new("m1", rect, "a");
        let pads = [Region {
            x0: pad.0,
            y0: pad.1,
            x1: pad.2,
            y1: pad.3,
        }];
        let found = window(&tech, &held, "p", &terminal, &pads, true, "").expect("a window");
        let found: Vec<(&str, &str, i128)> = found
            .iter()
            .map(|d| (d.before.as_str(), d.after.as_str(), d.distance))
            .collect();
        assert_eq!(found, wanted);
    }
    let far = [Region {
        x0: -5,
        y0: -(1 << 62) - 10,
        x1: 5,
        y1: -(1 << 62),
    }];
    let Err(via_rows::Error::Layout(text)) = window(&tech, &held, "p", &terminal, &far, true, "")
    else {
        panic!("a refusal");
    };
    assert_eq!(
        text,
        "p: the middle of its native m1 pin window, 13835058055282163216 nm, past the 64 bits \
         in which the rules take a length"
    );
}
