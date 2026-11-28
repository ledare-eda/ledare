//! What the lowering program made of `requests_test.py`'s `RequestsTest`,
//! `StatedBackTest` and `PathsTest` (`stick_cases::stick_requests`).

use std::collections::{BTreeMap, BTreeSet};

use buffa::Message;
use draw_inputs::Failure;
use graph_rust_proto::ledare::routing::spatial_order::Direction;
use lowering_cases::Given;
use lowering_rust_proto::ledare::lowering;
use lowering_rust_proto::ledare::lowering::Pass;
use lowering_rust_proto::ledare::lowering::cut_choice::Way;
use lowering_rust_proto::ledare::lowering::room_taken::Mode;
use rows_cases::rect_of;
use statements_rust_proto::ledare::ordered;
use stick_cases::stick_requests::{
    DecisionCheckRun, StatedBackRun, TurnedOutcome, completion_rule_case,
    decision_with_arrays_selection, decision_with_completed_orders, discovery_passes,
    first_request_that_draws, paths_four_small_arrays, paths_stated_paired_array,
    stated_back_key_once, stated_back_one_cut_group, stated_back_orders_rooms_and_gaps,
    stated_back_pad_side,
};

const SQUARE: [&str; 4] = [
    "vss_pin@taps",
    "vss_col@taps",
    "vss_pin@taps2",
    "vss_col@taps2",
];

/// Canonical representation of `Clusters` matching Python's `Clusters`
/// comparison: sorted `(layer, [a, b])` pairs, `(layer, space, past)` gaps,
/// sorted `(via, layer)` tight set, and `before`.
type ClustersKey = (
    BTreeSet<(String, Vec<String>)>,
    BTreeMap<String, (i64, i64)>,
    BTreeSet<(String, String)>,
    BTreeMap<(String, String), (Vec<String>, bool)>,
);

fn clusters_key(c: &lowering::Clusters) -> ClustersKey {
    let pairs = c
        .pairs
        .iter()
        .map(|p| {
            let mut vias = p.vias.clone();
            vias.sort();
            (p.layer.clone(), vias)
        })
        .collect();
    let gaps = c
        .gaps
        .iter()
        .map(|g| (g.layer.clone(), (g.space, g.past)))
        .collect();
    let tight = c
        .tight
        .iter()
        .map(|t| (t.via.clone(), t.layer.clone()))
        .collect();
    let before = c
        .before
        .iter()
        .map(|b| {
            let mut holders = b.holders.clone();
            holders.sort();
            ((b.via.clone(), b.layer.clone()), (holders, b.crowded))
        })
        .collect();
    (pairs, gaps, tight, before)
}

fn square_selection() -> ClustersKey {
    let mut pairs = BTreeSet::new();
    for (i, a) in SQUARE.iter().enumerate() {
        for b in SQUARE.iter().skip(i + 1) {
            let mut pair = vec![(*a).to_string(), (*b).to_string()];
            pair.sort();
            pairs.insert(("via2".to_string(), pair));
        }
    }
    let gaps = [
        ("via1".to_string(), (360, 405)),
        ("via2".to_string(), (360, 405)),
    ]
    .into_iter()
    .collect();
    let tight = SQUARE
        .iter()
        .flat_map(|v| [("via1", *v), ("via2", *v)])
        .map(|(l, v)| (v.to_string(), l.to_string()))
        .collect();
    (pairs, gaps, tight, BTreeMap::new())
}

fn assert_decision_draws_the_same(run: &DecisionCheckRun) {
    assert_eq!(run.rebuilt_decision, run.decision);
    assert_eq!(
        run.rebuilt_decision.encode_to_vec(),
        run.decision.encode_to_vec()
    );
    assert_eq!(run.through_drawing, run.original_drawing);
    assert_eq!(
        run.through_drawing.encode_to_vec(),
        run.original_drawing.encode_to_vec()
    );
    assert_eq!(
        run.drawn_by_decision.encode_to_vec(),
        run.drawn_by_lower.encode_to_vec()
    );
    assert_eq!(
        run.choices_by_decision.encode_to_vec(),
        run.choices_by_lower.encode_to_vec()
    );
    assert_eq!(
        run.moved_by_decision.encode_to_vec(),
        run.moved_by_lower.encode_to_vec()
    );
    assert_eq!(run.applied_by_decision, run.applied_by_lower);
}

fn assert_stated_back(run: &StatedBackRun) {
    assert_eq!(run.stated.points, run.derived.points);
    assert_eq!(run.stated.shapes, run.derived.shapes);
    let taken = run.derived.choices.as_option().expect("derived choices");
    assert_eq!(
        taken.encode_to_vec(),
        run.expected_choices.encode_to_vec(),
        "derived choices diverged from committed pins_cases.txtpb"
    );
    let pinned = run.stated.choices.as_option().expect("stated choices");
    fn gap_view(g: &lowering::GapTaken) -> (&str, &str, &str, i64, Option<i64>) {
        let stated_nm = match g.stated.as_option().and_then(|s| s.gap.as_ref()) {
            Some(placed_rust_proto::ledare::rows::gap::Gap::Nm(nm)) => Some(*nm),
            _ => None,
        };
        (
            g.upper.as_str(),
            g.lower.as_str(),
            g.frame.as_str(),
            g.nm,
            stated_nm,
        )
    }
    assert_eq!(
        pinned.gaps.iter().map(gap_view).collect::<Vec<_>>(),
        taken
            .gaps
            .iter()
            .map(|g| (
                g.upper.as_str(),
                g.lower.as_str(),
                g.frame.as_str(),
                g.nm,
                Some(g.nm)
            ))
            .collect::<Vec<_>>()
    );
    fn frame_gap_view(g: &lowering::FrameGapTaken) -> (&str, &str, i64, Option<i64>) {
        let stated_nm = match g.stated.as_option().and_then(|s| s.gap.as_ref()) {
            Some(placed_rust_proto::ledare::rows::gap::Gap::Nm(nm)) => Some(*nm),
            _ => None,
        };
        (g.left.as_str(), g.right.as_str(), g.nm, stated_nm)
    }
    assert_eq!(
        pinned
            .frame_gaps
            .iter()
            .map(frame_gap_view)
            .collect::<Vec<_>>(),
        taken
            .frame_gaps
            .iter()
            .map(|g| (g.left.as_str(), g.right.as_str(), g.nm, Some(g.nm)))
            .collect::<Vec<_>>()
    );
    fn ways(c: &lowering::Choices) -> BTreeMap<&str, Way> {
        c.rooms
            .iter()
            .flat_map(|r| {
                let way = r.way.as_known().expect("way");
                r.vias.iter().map(move |v| (v.via.as_str(), way))
            })
            .collect()
    }
    assert_eq!(ways(pinned), ways(taken));
    assert!(
        pinned
            .rooms
            .iter()
            .all(|r| r.mode.as_known() == Some(Mode::STATED))
    );
    assert_eq!(
        pinned
            .orders
            .iter()
            .map(|o| o.order.as_option())
            .collect::<Vec<_>>(),
        taken
            .orders
            .iter()
            .map(|o| o.order.as_option())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        pinned.orders.iter().map(|o| o.stated).collect::<Vec<_>>(),
        taken
            .orders
            .iter()
            .map(|o| o.stated || o.open)
            .collect::<Vec<_>>()
    );
    assert!(pinned.sides.is_empty());
}

#[test]
fn the_completion_takes_the_rule_that_the_request_names() {
    let mut recorded = Vec::new();
    let results = completion_rule_case(&mut recorded);
    assert_eq!(results.len(), 2);
    for (rule, req, res) in results {
        assert_eq!(req.completion.as_known(), Some(rule));
        assert!(
            matches!(res.result, Some(Given::Drawn(_)) | Some(Given::Decision(_))),
            "rule={rule:?}: got {res:?}"
        );
    }
}

#[test]
fn a_cases_decision_with_completed_orders_draws_its_cell() {
    let mut recorded = Vec::new();
    let run = decision_with_completed_orders(&mut recorded);
    assert_decision_draws_the_same(&run);
    let d = &run.decision;
    assert!(!d.chosen.is_empty());
    assert!(!d.choices.is_empty());
    assert!(!d.targets.is_empty());
    assert!(!d.orders.is_empty());
    assert!(!d.apart.is_empty());
    assert!(d.orders.iter().any(|o| o.own));
    assert!(!d.clusters.as_option().expect("clusters").gaps.is_empty());
    let found = d.discovery.as_option().expect("discovery");
    assert!(!found.groups.is_empty());
    assert_eq!(
        found
            .passes
            .iter()
            .map(|p| p.candidates.is_set())
            .collect::<Vec<_>>(),
        vec![true, true]
    );
}

#[test]
fn a_cases_decision_with_the_arrays_selection_draws_its_cell() {
    let mut recorded = Vec::new();
    let run = decision_with_arrays_selection(&mut recorded);
    assert_decision_draws_the_same(&run);
    let clusters = run.decision.clusters.as_option().expect("clusters");
    assert!(!clusters.pairs.is_empty());
    assert!(!clusters.gaps.is_empty());
    assert!(!clusters.tight.is_empty());
    let passes = &run
        .decision
        .discovery
        .as_option()
        .expect("discovery")
        .passes;
    assert_eq!(
        passes
            .iter()
            .map(|p| (p.clusters.is_set(), p.candidates.is_set()))
            .collect::<Vec<_>>(),
        vec![(false, true), (true, true)]
    );
    assert_eq!(
        clusters_key(passes[1].clusters.as_option().expect("decide clusters")),
        square_selection()
    );
}

#[test]
fn a_lowerings_discovery_is_what_its_passes_found() {
    let mut recorded = Vec::new();
    let (decision, drawn) = discovery_passes(&mut recorded);
    let found = decision.discovery.as_option().expect("decision discovery");
    assert_eq!(
        drawn
            .discovery
            .as_option()
            .expect("drawn discovery")
            .encode_to_vec(),
        found.encode_to_vec()
    );
    let mut collector: Vec<String> = (1..=16)
        .map(|i| format!("t_out.out/sw.out.sd.{i}.via"))
        .collect();
    collector.sort();
    let groups: Vec<Vec<String>> = found.groups.iter().map(|g| g.vias.clone()).collect();
    assert_eq!(
        groups,
        vec![
            vec!["t_g.g/sw.g.gate.0.via".to_string()],
            vec!["g_pin@t_g".to_string()],
            collector,
        ]
    );
    assert_eq!(found.passes.len(), 2);
    let (single, decide) = (&found.passes[0], &found.passes[1]);
    assert_eq!(
        (single.pass.as_known(), decide.pass.as_known()),
        (Some(Pass::SINGLE_CUT), Some(Pass::DECIDE))
    );
    let s_cand = single.candidates.as_option().expect("single candidates");
    let d_cand = decide.candidates.as_option().expect("decide candidates");
    assert_eq!(s_cand.encode_to_vec(), d_cand.encode_to_vec());
    assert!(s_cand.forced.is_empty());
    assert!(!s_cand.pairs.is_empty());
    assert!(s_cand.pairs.iter().all(|p| p.relations.len() == 4));
    let mut pair = vec!["vss_pin@taps".to_string(), "vss_pin@taps2".to_string()];
    pair.sort();
    let want: ClustersKey = (
        [("via2".to_string(), pair)].into_iter().collect(),
        [
            ("via1".to_string(), (360, 405)),
            ("via2".to_string(), (360, 405)),
        ]
        .into_iter()
        .collect(),
        [
            ("vss_pin@taps".to_string(), "via1".to_string()),
            ("vss_pin@taps2".to_string(), "via1".to_string()),
        ]
        .into_iter()
        .collect(),
        BTreeMap::new(),
    );
    assert_eq!(
        clusters_key(decide.clusters.as_option().expect("decide clusters")),
        want
    );
}

#[test]
fn a_first_request_that_draws_reports_both_passes() {
    let mut recorded = Vec::new();
    let drawn = first_request_that_draws(&mut recorded);
    let passes = &drawn.discovery.as_option().expect("discovery").passes;
    assert_eq!(
        passes
            .iter()
            .map(|p| (p.clusters.is_set(), p.candidates.is_set()))
            .collect::<Vec<_>>(),
        vec![(false, true), (true, true)]
    );
    let selection = clusters_key(passes[1].clusters.as_option().expect("decide clusters"));
    let mut pair = vec!["vss_pin@taps".to_string(), "out_pin@t_out".to_string()];
    pair.sort();
    assert_eq!(
        selection.0,
        [("via2".to_string(), pair)].into_iter().collect()
    );
}

#[test]
fn a_cases_orders_rooms_and_gaps_stated_back_draw_the_same() {
    let mut recorded = Vec::new();
    for (label, run) in stated_back_orders_rooms_and_gaps(&mut recorded) {
        assert_stated_back(&run);
        let orders = &run.derived.choices.as_option().expect("choices").orders;
        assert!(!orders.is_empty(), "{label}");
        assert!(orders.iter().all(|o| o.open), "{label}");
    }
}

#[test]
fn a_pads_side_is_reported_by_its_key_and_its_statement_holds_it() {
    let mut recorded = Vec::new();
    let (run, outcome) = stated_back_pad_side(&mut recorded);
    assert_stated_back(&run);
    let left = "t_y.y/sw.y.sd.4.via";
    let right = "t_a.a/sw.a.sd.2.via";
    let sides: Vec<(&str, &str, &str, Option<ordered::Relation>)> = run
        .derived
        .choices
        .as_option()
        .expect("choices")
        .sides
        .iter()
        .filter(|s| (s.via == left && s.other == right) || (s.via == right && s.other == left))
        .map(|s| {
            (
                s.via.as_str(),
                s.layer.as_str(),
                s.other.as_str(),
                s.relation.as_known(),
            )
        })
        .collect();
    assert_eq!(
        sides,
        vec![
            (right, "m1", left, Some(ordered::Relation::RIGHT_OF)),
            (right, "via1", left, Some(ordered::Relation::RIGHT_OF)),
            (left, "m1", right, Some(ordered::Relation::LEFT_OF)),
            (left, "via1", right, Some(ordered::Relation::LEFT_OF)),
        ]
    );
    let space = run
        .given
        .placed
        .inputs
        .tech
        .space("m1", None)
        .expect("m1 space");
    let apart = |d: &lowering::Drawn, a: &str, b: &str| {
        let pads = |via: &str| -> Vec<geometry::Rect> {
            d.shapes
                .iter()
                .filter(|o| o.owner == via)
                .filter_map(|o| o.shape.as_option())
                .filter(|s| s.layer == "m1")
                .map(rect_of)
                .collect()
        };
        let pa = pads(a);
        let pb = pads(b);
        !pa.is_empty()
            && !pb.is_empty()
            && pa
                .iter()
                .all(|pad| pb.iter().all(|r| r.x0 - pad.x1 >= space))
    };
    assert!(apart(&run.derived, left, right));
    match outcome {
        TurnedOutcome::Conflict { refusal } => {
            let turned_text = format!("side('{left}', '{right}', 'right of', layer='m1')");
            let Failure::Refused(text) = &refusal.failure else {
                panic!("expected Failure::Refused, got {:?}", refusal.failure);
            };
            assert!(
                text.contains(&turned_text),
                "expected {turned_text} in:\n{text}"
            );
        }
        TurnedOutcome::Drawn(moved) => {
            assert!(apart(&moved, right, left));
        }
    }
}

#[test]
fn a_key_of_two_open_pairs_is_reported_once() {
    let mut recorded = Vec::new();
    let run = stated_back_key_once(&mut recorded);
    assert_stated_back(&run);
    let keys: Vec<(&str, &str, &str)> = run
        .derived
        .choices
        .as_option()
        .expect("choices")
        .sides
        .iter()
        .map(|s| (s.via.as_str(), s.layer.as_str(), s.other.as_str()))
        .collect();
    let unique: BTreeSet<_> = keys.iter().copied().collect();
    assert_eq!(keys.len(), unique.len());
    assert!(keys.contains(&("t_out.out/sw.out.sd.1.via", "m2", "vss_pin@taps")));
}

#[test]
fn a_one_cut_rooms_group_stated_back_is_split_and_its_cuts_accepted() {
    let mut recorded = Vec::new();
    let run = stated_back_one_cut_group(&mut recorded);
    assert_stated_back(&run);
    let group = "t_upper.tail/upper.tail.sd.1.via";
    let vias: Vec<String> = (1..=3)
        .map(|i| format!("t_upper.tail/upper.tail.sd.{i}.via"))
        .collect();
    let derived_ones: Vec<&lowering::RoomTaken> = run
        .derived
        .choices
        .as_option()
        .expect("derived choices")
        .rooms
        .iter()
        .filter(|r| r.way.as_known() == Some(Way::ONE_CUT))
        .collect();
    assert_eq!(derived_ones.len(), 1);
    let one = derived_ones[0];
    assert_eq!(one.choice, group);
    assert_eq!(
        one.vias.iter().map(|v| v.via.clone()).collect::<Vec<_>>(),
        vias
    );
    assert_eq!(one.free, group);

    let split: Vec<(&str, &str, Option<Mode>)> = run
        .stated
        .choices
        .as_option()
        .expect("stated choices")
        .rooms
        .iter()
        .filter(|r| r.way.as_known() == Some(Way::ONE_CUT))
        .map(|r| (r.choice.as_str(), r.free.as_str(), r.mode.as_known()))
        .collect();
    assert_eq!(
        split,
        vias.iter()
            .map(|v| (v.as_str(), group, Some(Mode::STATED)))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        (
            run.derived
                .objective
                .as_option()
                .expect("derived objective")
                .connections_by_one_cut,
            run.stated
                .objective
                .as_option()
                .expect("stated objective")
                .connections_by_one_cut,
        ),
        (3, 0)
    );
}

#[test]
fn four_small_arrays_report_the_selection_that_parts_them() {
    let mut recorded = Vec::new();
    let (decision, drawing) = paths_four_small_arrays(&mut recorded);
    let passes = &decision.discovery.as_option().expect("discovery").passes;
    assert_eq!(passes.len(), 2);
    assert!(!passes[0].clusters.is_set());
    assert_eq!(
        clusters_key(passes[1].clusters.as_option().expect("decide clusters")),
        square_selection()
    );
    assert_eq!(
        drawing
            .discovery
            .as_option()
            .expect("drawing discovery")
            .encode_to_vec(),
        decision
            .discovery
            .as_option()
            .expect("decision discovery")
            .encode_to_vec()
    );
}

#[test]
fn a_stated_paired_array_order_survives_replay_once_and_keeps_its_gap() {
    let mut recorded = Vec::new();
    let pair = ("vss_pin@taps", "vss_col@taps");
    let pair_set: BTreeSet<&str> = [pair.0, pair.1].into_iter().collect();
    let (decision, drawing) = paths_stated_paired_array(&mut recorded);
    for orders in [&decision.orders, &drawing.orders] {
        let matched: Vec<(Option<Direction>, Vec<&str>)> = orders
            .iter()
            .filter(|o| {
                let items: BTreeSet<&str> = o.items.iter().map(String::as_str).collect();
                items == pair_set
            })
            .map(|o| {
                (
                    o.direction.as_known(),
                    o.items.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            matched,
            vec![(Some(Direction::LEFT_TO_RIGHT), vec![pair.0, pair.1])],
            "orders: {orders:?}"
        );
    }
    let cuts = |owner: &str| -> Vec<geometry::Rect> {
        drawing
            .shapes
            .iter()
            .filter(|o| o.owner == owner)
            .filter_map(|o| o.shape.as_option())
            .filter(|s| s.layer == "via2")
            .map(rect_of)
            .collect()
    };
    let left_cuts = cuts(pair.0);
    let right_cuts = cuts(pair.1);
    assert_eq!((left_cuts.len(), right_cuts.len()), (4, 4));
    let right_x0 = right_cuts.iter().map(|r| r.x0).min().expect("right x0");
    let left_x1 = left_cuts.iter().map(|r| r.x1).max().expect("left x1");
    assert!(
        right_x0 - left_x1 >= 405,
        "gap {} < 405",
        right_x0 - left_x1
    );
}
