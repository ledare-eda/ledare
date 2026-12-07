// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of two rows' gate straps joined on one via by a joint (joints.rs):
//! sampled placements across the band where two vias don't fit, on both
//! PDKs, the via kept over either join, the reaching strap on either side
//! and each marking, each drawn with one via over the keeping join, metal 1
//! from it to both straps, the wire's run on metal 2 from it to the column,
//! the joint's region where the drawn escape and pad put it, no gap or notch
//! of metal 1 among the joint's members and, where either strap is marked,
//! the matched enclosure of its cuts; the same checks failed by a drawing
//! without its region and by one without its run, and DRC passed by a
//! sample and failed without the region; stated cuts; another net's escape
//! that the joint blocks, refused; a neighbouring wire beside a kept via
//! that the reaching join's mark widens; a reflected fixture, which draws as
//! its image; an unmarked turn, which draws no region; the joints that the
//! reading refuses, in its words; and an ignored sweep of every offset.

use std::collections::BTreeSet;

use expansion_cases::LoweredFixture;
use expansion_cases::joints::{self, Beside, Case, Column, Drawn, Joins, Joint, Marked, R};

/// What two vias need, by the descriptor's figures, of the wire on m2 over
/// two joins marked as `marked` on `pdk`: the band's end (the proposal's
/// "Where each form holds").
fn figure(pdk: &str, marked: Marked) -> i64 {
    match (pdk, marked) {
        ("gf180mcuD", Marked::Neither) => 520,
        ("gf180mcuD", Marked::Both) => 730,
        ("gf180mcuD", _) => 610,
        _ => 400,
    }
}

/// Every way of placing the two joins: the via kept over the upper join or
/// over the lower, the column before both or after them, so that the
/// reaching strap stands on either side (`Case`).
fn placements() -> [(bool, Column); 4] {
    [
        (true, Column::Before),
        (true, Column::After),
        (false, Column::Before),
        (false, Column::After),
    ]
}

/// `case` lowered, or a panic with the lowering's words.
fn drawn(case: &Case) -> (LoweredFixture, Joint, Drawn) {
    let ready = joints::ready(case);
    let joints::Lowered {
        fixture: lowered,
        joint,
        keeping,
        reaching,
    } = joints::lowered(ready)
        .unwrap_or_else(|e| panic!("{}: refused: {}", case.label(), e.refusal.failure.said()));
    let found = joints::drawn(&lowered, &keeping.1, &reaching.1);
    assert_drawn(case, &lowered, &joint, &keeping.1, &found);
    (lowered, joint, found)
}

/// What every drawn case holds: one via of "g" from metal 1, the kept one,
/// over the keeping strap, of one cut or two; metal 1 from its cuts to both
/// straps; the wire's run on metal 2 unbroken from the kept via to the
/// column (`joints::wire_spans`); where either strap is marked, its cuts enclosed on each metal by
/// the descriptor's matched enclosure, where it gives one; and the joint
/// sound as drawn (`joints::faults`): its region the rectangle that the
/// drawn escape's and pad's edges give, and no gap or notch of the net's
/// metal 1 under its space among the joint's members.
fn assert_drawn(
    case: &Case,
    lowered: &LoweredFixture,
    joint: &Joint,
    keeping: &cell_rust_proto::ledare::Shape,
    found: &Drawn,
) {
    let label = case.label();
    let owners: Vec<&String> = found.stacks.keys().collect();
    assert_eq!(owners, [&joint.via], "{label}: the vias of g: {found:?}");
    let cuts = &found.stacks[&joint.via];
    assert!(
        (1..=2).contains(&cuts.len()),
        "{label}: {} cuts",
        cuts.len()
    );
    let (x, _) = lowered.points()[joint.via.as_str()];
    let strap = joints::rect_of(keeping);
    assert!(
        strap.0 <= x && x <= strap.2,
        "{label}: the via at x {x}, off the keeping strap {strap:?}"
    );
    assert_eq!(
        found.joined,
        (true, true),
        "{label}: metal 1 from the cuts to the keeping strap and to the reaching one"
    );
    let tech = &lowered.inputs.tech;
    if let Err(why) = joints::wire_spans(lowered, joint) {
        panic!("{label}: the wire's run on m2 from the kept via to the column: {why}");
    }
    let faults = joints::faults(lowered, joint, m1_space(lowered));
    assert!(
        faults.is_empty(),
        "{label}: the joint as drawn: {} fault(s), the first {:?}",
        faults.len(),
        &faults[..faults.len().min(5)]
    );
    for (metal, at) in [("m1", 1), ("m2", 2)] {
        let least = tech
            .matched_enclosure(metal, joints::FIRST_CUT)
            .expect("the matched enclosure");
        if case.marked == Marked::Neither || least == 0 {
            continue;
        }
        for (cut, m1, m2) in &found.enclosures {
            let sides = if at == 1 { m1 } else { m2 };
            assert!(
                sides.iter().all(|&e| e >= least),
                "{label}: the cut {cut:?} enclosed by {sides:?} on {metal}, under {least}"
            );
        }
    }
}

/// Metal 1's least space on `lowered`'s PDK.
fn m1_space(lowered: &LoweredFixture) -> i64 {
    lowered.inputs.tech.space("m1", None).expect("m1's space")
}

/// The offsets that a sample takes of the band on `pdk` under `marked`:
/// where the two ranges part, a few inside, and the grid points at and on
/// each side of what two vias need.
fn sampled(pdk: &str, marked: Marked) -> Vec<i64> {
    let end = figure(pdk, marked);
    let mut found = vec![5, 90, 250, end - 5, end, end + 5];
    if end > 520 {
        found.push(515);
    }
    found.sort_unstable();
    found
}

fn draws_across_the_band(pdk: &'static str, markings: &[Marked]) {
    for &marked in markings {
        for offset in sampled(pdk, marked) {
            for (upper_keeps, column) in placements() {
                drawn(&Case::new(pdk, offset, upper_keeps, column, marked));
            }
        }
    }
}

#[test]
fn a_joint_draws_across_the_band_on_gf180mcud_unmarked_and_both_marked() {
    draws_across_the_band("gf180mcuD", &[Marked::Neither, Marked::Both]);
}

#[test]
fn a_joint_draws_across_the_band_on_gf180mcud_one_marked() {
    draws_across_the_band("gf180mcuD", &[Marked::Upper, Marked::Lower]);
}

#[test]
fn a_joint_draws_across_the_band_on_sky130a() {
    draws_across_the_band(
        "sky130A",
        &[Marked::Neither, Marked::Both, Marked::Upper, Marked::Lower],
    );
}

/// [`draws_across_the_band`], of two rows' contacts (`Case::contacts`).
fn contacts_draw_across_the_band(pdk: &'static str, markings: &[Marked]) {
    for &marked in markings {
        for offset in sampled(pdk, marked) {
            for (upper_keeps, column) in placements() {
                drawn(&Case::contacts(pdk, offset, upper_keeps, column, marked));
            }
        }
    }
}

#[test]
fn contacts_reach_across_the_band_on_gf180mcud() {
    contacts_draw_across_the_band(
        "gf180mcuD",
        &[Marked::Neither, Marked::Both, Marked::Upper, Marked::Lower],
    );
}

#[test]
fn contacts_reach_across_the_band_on_sky130a() {
    contacts_draw_across_the_band(
        "sky130A",
        &[Marked::Neither, Marked::Both, Marked::Upper, Marked::Lower],
    );
}

/// The axis of `cuts`, two of them: "x" where they stand side by side.
fn axis(cuts: &[R]) -> &'static str {
    let [a, b] = cuts else {
        panic!("two cuts: {cuts:?}");
    };
    if a.1 == b.1 && a.0 != b.0 {
        "x"
    } else if a.0 == b.0 && a.1 != b.1 {
        "y"
    } else {
        "neither"
    }
}

#[test]
fn the_keeping_joins_stated_cuts_are_drawn_at_the_kept_via() {
    for pdk in ["gf180mcuD", "sky130A"] {
        for (cuts, along) in [("two_x", "x"), ("two_y", "y")] {
            let case = Case {
                cuts: Some(cuts),
                ..Case::new(pdk, 250, true, Column::Before, Marked::Neither)
            };
            let (_, joint, found) = drawn(&case);
            assert_eq!(
                axis(&found.stacks[&joint.via]),
                along,
                "{}: {found:?}",
                case.label()
            );
        }
    }
}

/// `lowered` without its joint's region, as a lowering that drew none
/// would leave it: the turn's shapes taken from what it drew and from the
/// cell.
fn stripped(lowered: &mut LoweredFixture, joint: &Joint) {
    let regions: Vec<cell_rust_proto::ledare::Shape> = lowered
        .drawn
        .shapes
        .iter()
        .filter(|o| o.owner == joint.turn)
        .filter_map(|o| o.shape.as_option().cloned())
        .collect();
    assert!(!regions.is_empty(), "the turn draws its region");
    lowered.drawn.shapes.retain(|o| o.owner != joint.turn);
    for region in &regions {
        let at = lowered
            .drawing
            .cell
            .shapes
            .iter()
            .position(|s| {
                s.layer == region.layer
                    && s.net == region.net
                    && joints::rect_of(s) == joints::rect_of(region)
            })
            .expect("the region among the cell's shapes");
        lowered.drawing.cell.shapes.remove(at);
    }
}

/// The cases whose region the checks are shown to need: the keeping join's
/// stated cuts on both PDKs, the two cuts side by side and one above the
/// other, which leave a notch between the escape and the pad on metal 1
/// where no region covers it.
fn stated_cuts() -> Vec<Case> {
    ["gf180mcuD", "sky130A"]
        .into_iter()
        .flat_map(|pdk| {
            ["two_x", "two_y"].map(|cuts| Case {
                cuts: Some(cuts),
                ..Case::new(pdk, 250, true, Column::Before, Marked::Neither)
            })
        })
        .collect()
}

#[test]
fn the_checks_find_a_joint_drawn_without_its_region() {
    // As review removed it: every drawn case's checks pass with the region
    // and fail without it, the one above the other's for the notch too.
    for case in stated_cuts() {
        let (mut lowered, joint, _) = drawn(&case);
        stripped(&mut lowered, &joint);
        let faults = joints::faults(&lowered, &joint, m1_space(&lowered));
        assert!(
            faults.iter().any(|f| f.starts_with("the region [],")),
            "{}: {faults:?}",
            case.label()
        );
        if case.cuts == Some("two_y") {
            assert!(
                faults.iter().any(|f| f.starts_with("a gap of ")),
                "{}: no notch found without the region: {faults:?}",
                case.label()
            );
        }
    }
}

/// `lowered` without its wire's run on metal 2, as a lowering that drew a
/// shorter one or none would leave it: the shapes on m2 that the graph's
/// segments of m2 own taken from what it drew and from the cell, the vias'
/// pads left.
fn stripped_wire(lowered: &mut LoweredFixture) {
    let wires: BTreeSet<String> = lowered
        .graph
        .segments
        .iter()
        .filter(|s| s.layer == "m2")
        .map(|s| s.name.clone())
        .collect();
    let runs: Vec<cell_rust_proto::ledare::Shape> = lowered
        .drawn
        .shapes
        .iter()
        .filter(|o| wires.contains(&o.owner))
        .filter_map(|o| o.shape.as_option().cloned())
        .filter(|s| s.layer == "m2")
        .collect();
    assert!(!runs.is_empty(), "the wire draws its run on m2");
    lowered.drawn.shapes.retain(|o| {
        !(wires.contains(&o.owner) && o.shape.as_option().is_some_and(|s| s.layer == "m2"))
    });
    for run in &runs {
        let at = lowered
            .drawing
            .cell
            .shapes
            .iter()
            .position(|s| {
                s.layer == run.layer
                    && s.net == run.net
                    && joints::rect_of(s) == joints::rect_of(run)
            })
            .expect("the run among the cell's shapes");
        lowered.drawing.cell.shapes.remove(at);
    }
}

#[test]
fn the_checks_find_a_wire_drawn_without_its_run() {
    // As review asked: a drawn case's wire passes with its run on m2 and
    // fails without it, where the column stands beside both joins so far
    // from the kept via that their pads on m2 don't meet: the stated cuts
    // one above the other on each PDK, and gf180mcuD's straps 250 nm apart
    // with the via kept left and right.
    let mut cases: Vec<Case> = stated_cuts()
        .into_iter()
        .filter(|c| c.cuts == Some("two_y"))
        .collect();
    cases.extend([
        Case::new("gf180mcuD", 250, true, Column::Before, Marked::Neither),
        Case::new("gf180mcuD", 250, false, Column::Before, Marked::Neither),
    ]);
    for case in cases {
        let (mut lowered, joint, _) = drawn(&case);
        stripped_wire(&mut lowered);
        let spans = joints::wire_spans(&lowered, &joint);
        assert!(
            spans
                .as_ref()
                .is_err_and(|why| why.starts_with("no piece of g's m2")),
            "{}: the wire spans without its run: {spans:?}",
            case.label()
        );
    }
}

/// The mandatory DRC violations of the cell that `lowered` drew, before
/// `finish`, as the repository's decks find them.
fn violations(lowered: &LoweredFixture, name: &str) -> i64 {
    let tech = &lowered.inputs.tech;
    let library = cell_rust_proto::ledare::Library {
        cells: vec![draw_finishing::cell_message(name, &lowered.drawing.cell)],
        top: name.into(),
        pdk: tech.pdk().name.clone(),
        ..Default::default()
    };
    let report = drc_cases::mandatory(drc_cases::violations(
        tech,
        &library,
        name,
        &drc_cases::program(),
        &drc_cases::outputs(&tech.pdk().name),
    ));
    report.violations
}

#[test]
fn a_drawn_joint_passes_drc_and_one_without_its_region_fails_it() {
    // The drawn cell, before `finish`, on each PDK: the stated cuts one
    // above the other, both straps marked just under what two vias need,
    // and the shortest piece.
    for (k, case) in ["gf180mcuD", "sky130A"]
        .into_iter()
        .flat_map(|pdk| {
            [
                Case {
                    cuts: Some("two_y"),
                    ..Case::new(pdk, 250, true, Column::Before, Marked::Neither)
                },
                Case::new(
                    pdk,
                    figure(pdk, Marked::Both) - 5,
                    false,
                    Column::Before,
                    Marked::Both,
                ),
                Case::new(pdk, 5, true, Column::After, Marked::Neither),
            ]
        })
        .enumerate()
    {
        let (mut lowered, joint, _) = drawn(&case);
        let name = format!("joint_drc_{k}");
        assert_eq!(violations(&lowered, &name), 0, "{}", case.label());
        if case.cuts == Some("two_y") {
            stripped(&mut lowered, &joint);
            assert!(
                violations(&lowered, &format!("{name}_stripped")) > 0,
                "{}: DRC passes without the region",
                case.label()
            );
        }
    }
}

#[test]
fn another_nets_escape_across_the_joint_is_refused_naming_it() {
    // "h"'s strap in the reaching row between the two, its track on the
    // keeping row's side of "g"'s: its escape crosses "g"'s track where the
    // piece runs and the region stands. The rows are centred, so "h"'s
    // device in the reaching row moves its strap half a device's pitch
    // further off: the spacers' 1100 nm places the two straps 1610 nm apart
    // on gf180mcuD, "h"'s 590 nm from the keeping one.
    for (pdk, offset) in [("gf180mcuD", 1100), ("sky130A", 1100)] {
        let case = Case {
            beside: Beside::Crossing,
            ..Case::new(pdk, offset, true, Column::Before, Marked::Neither)
        };
        assert!(case.keeping_right(), "the keeping strap on the right");
        let ready = joints::ready(&case);
        let turn = ready.joint.turn.clone();
        let piece = ready.joint.piece.clone();
        let Err(refused) = joints::lowered(ready) else {
            panic!("{}: drawn", case.label());
        };
        let said = refused.refusal.failure.said();
        // The pairs that the proof lacks a separation between: "h"'s escape
        // and the piece, and "h"'s escape and the region, named by the turn
        // that owns it.
        let lacking = said
            .split_once("The pairs of shapes that the proof lacks a separation between:")
            .map_or("", |(_, pairs)| pairs);
        for (owner, what) in [(&piece, "the piece"), (&turn, "the region, by its turn")] {
            assert!(
                lacking.contains(&format!("{owner} (m1)")),
                "{}: refused without naming {what}, {owner}: {said}",
                case.label()
            );
        }
    }
}

/// How far apart `a` and `b` stand, edge to edge, across x or y where they
/// overlap along the other, or corner to corner.
fn apart(a: R, b: R) -> f64 {
    let dx = (b.0 - a.2).max(a.0 - b.2).max(0) as f64;
    let dy = (b.1 - a.3).max(a.1 - b.3).max(0) as f64;
    (dx * dx + dy * dy).sqrt()
}

#[test]
fn a_neighbouring_wire_clears_a_kept_via_that_the_reaching_mark_widens() {
    // On gf180mcuD, whose matched enclosure of via1 by m2 widens the kept
    // via's pad there, the reaching join alone marked: "h"'s wire on m2 on a
    // track of its own between "g"'s and the keeping row.
    for (upper_keeps, column, marked) in [
        (true, Column::Before, Marked::Lower),
        (false, Column::Before, Marked::Upper),
    ] {
        let case = Case {
            beside: Beside::Neighbour,
            ..Case::new("gf180mcuD", 300, upper_keeps, column, marked)
        };
        assert!(
            !case.marked.marks(case.upper_keeps()),
            "the reaching join alone marked"
        );
        let (lowered, joint, found) = drawn(&case);
        let shapes = |net: &str, owner: Option<&str>| -> Vec<R> {
            lowered
                .drawn
                .shapes
                .iter()
                .filter(|o| owner.is_none_or(|w| o.owner == w))
                .filter_map(|o| o.shape.as_option())
                .filter(|s| s.layer == "m2" && s.net == net)
                .map(joints::rect_of)
                .collect()
        };
        let pads = shapes("g", Some(&joint.via));
        let space = lowered.inputs.tech.space("m2", None).expect("m2's space");
        for pad in &pads {
            for wire in shapes("h", None) {
                assert!(
                    apart(*pad, wire) >= space as f64,
                    "{}: g's pad {pad:?} and h's {wire:?} under {space} apart",
                    case.label()
                );
            }
        }
        assert!(!found.enclosures.is_empty());
    }
}

/// The routing that `lowered` draws, each shape by its layer, net and
/// rectangle, its x reflected about the cell's axis where `reflect`,
/// sorted: by no owner, as the wire's pieces are named by the order of its
/// stops in its text, which the reflected fixture writes the other way.
fn routing(lowered: &LoweredFixture, reflect: bool) -> Vec<(String, String, R)> {
    let mut found: Vec<_> = lowered
        .drawn
        .shapes
        .iter()
        .map(|o| {
            let s = o.shape.as_option().expect("a drawn shape");
            let r = joints::rect_of(s);
            let r = if reflect { (-r.2, r.1, -r.0, r.3) } else { r };
            (s.layer.clone(), s.net.clone(), r)
        })
        .collect();
    found.sort();
    found
}

#[test]
fn a_reflected_fixture_draws_as_its_image() {
    // The column on the other side, the rows' devices written the other way
    // round with it: the same rows reflected about the cell's axis, x = 0,
    // and the joint with them.
    for (pdk, marked) in [("gf180mcuD", Marked::Both), ("sky130A", Marked::Neither)] {
        let case = Case::new(pdk, 250, true, Column::Before, marked);
        let image = Case::new(pdk, 250, true, Column::After, marked);
        assert!(image.reversed() && !case.reversed());
        assert_eq!(case.upper_keeps(), image.upper_keeps());
        assert_ne!(case.keeping_right(), image.keeping_right());
        let (as_written, _, _) = drawn(&case);
        let (reflected, _, _) = drawn(&image);
        assert_eq!(
            routing(&as_written, false),
            routing(&reflected, true),
            "{}: the reflected fixture's routing",
            case.label()
        );
    }
}

#[test]
fn an_unmarked_turn_draws_no_region() {
    // The same graph, the turn unmarked, where the lowering drew it before
    // joints: the turn owns no shape.
    for (pdk, offset, marked) in [
        ("gf180mcuD", 720, Marked::Both),
        ("sky130A", 390, Marked::Neither),
    ] {
        let case = Case::new(pdk, offset, true, Column::Before, marked);
        let mut ready = joints::ready(&case);
        let turn = ready.joint.turn.clone();
        for n in &mut ready.expanded.graph.get_or_insert_default().nodes {
            if let Some(graph::node::Kind::Junction(j)) = &mut n.kind
                && j.name == turn
            {
                j.joint = false;
            }
        }
        let lowered = joints::lowered(ready)
            .map(|l| l.fixture)
            .unwrap_or_else(|e| panic!("{}: {}", case.label(), e.refusal.failure.said()));
        assert!(
            lowered.drawn.shapes.iter().all(|o| o.owner != turn),
            "{}: the unmarked turn owns a shape",
            case.label()
        );
    }
}

use graph_rust_proto::ledare::routing as graph;

/// An edit of a case's graph, given its joint's names.
type Edit = Box<dyn FnOnce(&mut graph::Graph, &Joint)>;

/// The refusal of `case`'s graph once `edit` has changed it.
fn refused_after(case: &Case, edit: impl FnOnce(&mut graph::Graph, &Joint)) -> String {
    let mut ready = joints::ready(case);
    let joint = ready.joint.clone();
    edit(ready.expanded.graph.get_or_insert_default(), &joint);
    match joints::lowered(ready) {
        Ok(_) => panic!("{}: drawn after the edit", case.label()),
        Err(e) => e.refusal.failure.said(),
    }
}

#[test]
fn a_joint_of_another_shape_is_refused_in_the_readings_words() {
    let case = Case::new("gf180mcuD", 250, true, Column::Before, Marked::Neither);
    let what = "a joint's turn ends two segments of m1, an escape up or down to it from a \
                native pin and a piece left or right from it to a via from m1, which an escape \
                from another native pin reaches the other way";
    let segment = |name: &str, start: &str, end: &str, direction| graph::Segment {
        name: name.into(),
        layer: "m1".into(),
        start: start.into(),
        end: end.into(),
        direction: buffa::EnumValue::from(direction),
        ..Default::default()
    };
    let junction = |name: &str| graph::Node {
        kind: Some(graph::node::Kind::Junction(Box::new(graph::Junction {
            name: name.into(),
            layer: "m1".into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    use graph::segment::Direction::{DOWN, LEFT, UP};
    let cases: Vec<(&str, Edit, String)> = vec![
        (
            "its escape running the other way",
            Box::new(move |g: &mut graph::Graph, j: &Joint| {
                let e = g.segments.iter_mut().find(|s| s.name == j.escape).unwrap();
                e.direction = buffa::EnumValue::from(DOWN);
            }),
            "{escape} runs down from {pin}, whose native escape leaves it up".into(),
        ),
        (
            "a via at it",
            Box::new(move |g: &mut graph::Graph, j: &Joint| {
                g.nodes.push(graph::Node {
                    kind: Some(graph::node::Kind::Via(Box::new(graph::Via {
                        name: "lift".into(),
                        bottom: "m1".into(),
                        top: "m2".into(),
                        at: Some(j.turn.clone()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                });
            }),
            "the via lift stands at it".into(),
        ),
        (
            "a third segment",
            Box::new(move |g: &mut graph::Graph, j: &Joint| {
                g.nodes.push(junction("stub"));
                g.segments.push(segment("spur", &j.turn, "stub", LEFT));
            }),
            "it ends 3".into(),
        ),
        (
            "a second segment of m1 at the via",
            Box::new(move |g: &mut graph::Graph, j: &Joint| {
                g.nodes.push(junction("stub"));
                g.segments.push(segment("spur", &j.via, "stub", UP));
            }),
            "{via} ends 2 segments of m1 beside {piece}, where it ends one, the other escape"
                .into(),
        ),
        (
            "its piece to a junction",
            Box::new(move |g: &mut graph::Graph, j: &Joint| {
                g.nodes.push(junction("stub"));
                let p = g.segments.iter_mut().find(|s| s.name == j.piece).unwrap();
                p.end = "stub".into();
            }),
            "{piece} runs from it to stub, which is no via".into(),
        ),
    ];
    for (name, edit, why) in cases {
        let ready = joints::ready(&case);
        let j = ready.joint.clone();
        drop(ready);
        let why = why
            .replace("{escape}", &j.escape)
            .replace("{pin}", &j.pin)
            .replace("{via}", &j.via)
            .replace("{piece}", &j.piece);
        let said = refused_after(&case, edit);
        let expected = format!("{}: {what}; {why}", j.turn);
        assert!(
            said.contains(&expected),
            "{name}: {said}\nwanted: {expected}"
        );
    }
}

/// The ignored sweep: every offset on the grid from 5 nm, where the two
/// joins' ranges part, to what two vias need and a space past it, in steps
/// of `JOINT_SWEEP_STEP` nm (5 where unset), of each placement and of each
/// PDK and marking that `JOINT_SWEEP` selects (`selected`; all where
/// unset), of gate straps, or of contacts where `JOINT_SWEEP_JOINS` is
/// `contacts`, each line a case and what it drew or the lowering's first
/// words; failed, after its summary, where any case is refused or fails
/// `assert_drawn`, and where it runs no case. Run by hand:
/// `bazel test //ledare/layout/draw/lowering_cases:joints_test
/// --test_arg=--ignored --test_arg=sweep --test_output=all
/// --test_timeout=7200`.
#[test]
#[ignore]
fn sweep() {
    let step: i64 = match std::env::var("JOINT_SWEEP_STEP") {
        Err(_) => 5,
        Ok(text) => text
            .trim()
            .parse()
            .ok()
            .filter(|&n: &i64| n > 0)
            .unwrap_or_else(|| panic!("JOINT_SWEEP_STEP: `{text}` is no step of nm above 0")),
    };
    let chosen = selected(&std::env::var("JOINT_SWEEP").unwrap_or_default())
        .unwrap_or_else(|why| panic!("JOINT_SWEEP: {why}"));
    let joins = match std::env::var("JOINT_SWEEP_JOINS").as_deref() {
        Err(_) | Ok("gates") => Joins::Gates,
        Ok("contacts") => Joins::Contacts,
        Ok(other) => panic!("JOINT_SWEEP_JOINS: `{other}` is neither `gates` nor `contacts`"),
    };
    let mut drawn_count = 0;
    let mut refused: Vec<String> = Vec::new();
    for pdk in SWEPT {
        for (word, marked) in MARKINGS {
            if chosen.as_ref().is_some_and(|c| !c.contains(&(pdk, word))) {
                continue;
            }
            // A space past the figure, as step 5's hand-off stands.
            let space = if pdk == "gf180mcuD" { 230 } else { 140 };
            let end = figure(pdk, marked) + space;
            let mut offsets: BTreeSet<i64> = (1..=end / step).map(|k| k * step).collect();
            offsets.insert(5);
            for offset in offsets {
                for (upper_keeps, column) in placements() {
                    let case = Case {
                        joins,
                        ..Case::new(pdk, offset, upper_keeps, column, marked)
                    };
                    let outcome = std::panic::catch_unwind(|| {
                        let ready = joints::ready(&case);
                        let joints::Lowered {
                            fixture: lowered,
                            joint,
                            keeping,
                            reaching,
                        } = joints::lowered(ready).map_err(|e| e.refusal.failure.said())?;
                        let found = joints::drawn(&lowered, &keeping.1, &reaching.1);
                        assert_drawn(&case, &lowered, &joint, &keeping.1, &found);
                        Ok::<_, String>(found.stacks[&joint.via].len())
                    });
                    match outcome {
                        Ok(Ok(cuts)) => {
                            drawn_count += 1;
                            println!("SWEEP drawn {} ({cuts} cuts)", case.label());
                        }
                        Ok(Err(said)) => {
                            let first: String = said.chars().take(300).collect();
                            println!("SWEEP refused {}: {first}", case.label());
                            refused.push(case.label());
                        }
                        Err(_) => {
                            println!("SWEEP failed {}", case.label());
                            refused.push(case.label());
                        }
                    }
                }
            }
        }
    }
    println!(
        "SWEEP drawn {drawn_count}, refused or failed {}",
        refused.len()
    );
    for r in &refused {
        println!("SWEEP not drawn: {r}");
    }
    assert!(
        drawn_count + refused.len() > 0,
        "the sweep ran no case: JOINT_SWEEP_STEP {step} leaves no offset"
    );
    assert!(
        refused.is_empty(),
        "{} of {} cases refused or failed",
        refused.len(),
        drawn_count + refused.len()
    );
}

/// The markings that the sweep takes, by their words in `JOINT_SWEEP`.
const MARKINGS: [(&str, Marked); 4] = [
    ("neither", Marked::Neither),
    ("both", Marked::Both),
    ("upper", Marked::Upper),
    ("lower", Marked::Lower),
];

/// The PDKs that the sweep takes.
const SWEPT: [&str; 2] = ["gf180mcuD", "sky130A"];

/// The PDKs and markings that `text`, the value of `JOINT_SWEEP`, selects
/// (`selected`): None, every one, where it is empty; else each of its
/// selectors, `<pdk>:<marking>` joined by commas, a PDK of `SWEPT` and a
/// marking of `MARKINGS`, refused, naming it, where it is no such pair, as
/// is a value of no selector.
fn selected(text: &str) -> Result<Option<BTreeSet<(&'static str, &'static str)>>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    let mut chosen = BTreeSet::new();
    for selector in text.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let found = selector.split_once(':').and_then(|(pdk, marking)| {
            let pdk = SWEPT.into_iter().find(|p| *p == pdk)?;
            let (word, _) = MARKINGS.into_iter().find(|(w, _)| *w == marking)?;
            Some((pdk, word))
        });
        let Some(pair) = found else {
            return Err(format!(
                "`{selector}` is no `<pdk>:<marking>` of the PDKs {SWEPT:?} and the markings {:?}",
                MARKINGS.map(|(w, _)| w)
            ));
        };
        chosen.insert(pair);
    }
    if chosen.is_empty() {
        return Err(format!("`{text}` selects nothing"));
    }
    Ok(Some(chosen))
}
