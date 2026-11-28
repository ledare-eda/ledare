//! The lowering requests of `ledare/layout/stick/cases/requests_test.py`'s
//! `RequestsTest`, `StatedBackTest` and `PathsTest` (11 tests).

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::sync::Mutex;

use buffa::{Message, MessageField};
use draw_inputs::Inputs;
use draw_rows::Drawing;
use lowering_cases::{Given, drawn, first, result_of};
use lowering_rust_proto::ledare::lowering;
use lowering_rust_proto::ledare::lowering::request::Completion;
use placement_rust_proto::ledare::rows::Placed;
use statements_rust_proto::ledare::{Ordered, Sided, Statement, ordered, statement};

use crate::stick_frames_rooms::no_end_pads_message;
use crate::stick_schematics::{
    CaseSpec, dummy_switches_stepped, frames_top, landings_track, widths_neighbours, widths_square,
    widths_square_small, widths_stacked_pads,
};
use crate::{
    StickPrepared, WorkDir, at_gaps, decided_pair_recorded, drawing, load_pins_case, room, runfile,
};

macro_rules! id {
    ($class:literal, $name:literal) => {
        concat!(
            "ledare.layout.stick.cases.requests_test.",
            $class,
            ".",
            $name
        )
    };
}

/// Each case here by its Python test's id, with its requests, in their order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    let mut completion_reqs = Vec::new();
    let _ = completion_rule_case(&mut completion_reqs);

    let mut decision_orders_reqs = Vec::new();
    let _ = decision_with_completed_orders(&mut decision_orders_reqs);

    let mut decision_arrays_reqs = Vec::new();
    let _ = decision_with_arrays_selection(&mut decision_arrays_reqs);

    let mut discovery_reqs = Vec::new();
    let _ = discovery_passes(&mut discovery_reqs);

    let mut first_draws_reqs = Vec::new();
    let _ = first_request_that_draws(&mut first_draws_reqs);

    let mut stated_orders_reqs = Vec::new();
    let _ = stated_back_orders_rooms_and_gaps(&mut stated_orders_reqs);

    let mut pad_side_reqs = Vec::new();
    let _ = stated_back_pad_side(&mut pad_side_reqs);

    let mut key_once_reqs = Vec::new();
    let _ = stated_back_key_once(&mut key_once_reqs);

    let mut one_cut_reqs = Vec::new();
    let _ = stated_back_one_cut_group(&mut one_cut_reqs);

    let mut paths_four_reqs = Vec::new();
    let _ = paths_four_small_arrays(&mut paths_four_reqs);

    let mut paths_paired_reqs = Vec::new();
    let _ = paths_stated_paired_array(&mut paths_paired_reqs);

    vec![
        (
            id!(
                "RequestsTest",
                "test_the_completion_takes_the_rule_that_the_request_names"
            ),
            completion_reqs,
        ),
        (
            id!(
                "RequestsTest",
                "test_a_cases_decision_with_completed_orders_draws_its_cell"
            ),
            decision_orders_reqs,
        ),
        (
            id!(
                "RequestsTest",
                "test_a_cases_decision_with_the_arrays_selection_draws_its_cell"
            ),
            decision_arrays_reqs,
        ),
        (
            id!(
                "RequestsTest",
                "test_a_lowerings_discovery_is_what_its_passes_found"
            ),
            discovery_reqs,
        ),
        (
            id!(
                "RequestsTest",
                "test_a_first_request_that_draws_reports_both_passes"
            ),
            first_draws_reqs,
        ),
        (
            id!(
                "StatedBackTest",
                "test_a_cases_orders_rooms_and_gaps_stated_back_draw_the_same"
            ),
            stated_orders_reqs,
        ),
        (
            id!(
                "StatedBackTest",
                "test_a_pads_side_is_reported_by_its_key_and_its_statement_holds_it"
            ),
            pad_side_reqs,
        ),
        (
            id!(
                "StatedBackTest",
                "test_a_key_of_two_open_pairs_is_reported_once"
            ),
            key_once_reqs,
        ),
        (
            id!(
                "StatedBackTest",
                "test_a_one_cut_rooms_group_stated_back_is_split_and_its_cuts_accepted"
            ),
            one_cut_reqs,
        ),
        (
            id!(
                "PathsTest",
                "test_four_small_arrays_report_the_selection_that_parts_them"
            ),
            paths_four_reqs,
        ),
        (
            id!(
                "PathsTest",
                "test_a_stated_paired_array_order_survives_replay_once_and_keeps_its_gap"
            ),
            paths_paired_reqs,
        ),
    ]
}

/// What `requests_test.py`'s `_case(...)` does: draws the case once (recording
/// its requests) and returns the pre-lowering `StickPrepared`.
pub fn baseline_case(
    spec: &CaseSpec,
    pdk: &str,
    gaps: Option<&[Option<i64>]>,
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> StickPrepared {
    let prep = match gaps {
        Some(gaps) => {
            let placing = at_gaps(gaps);
            StickPrepared::prepare(spec, pdk, Some(&placing))
        }
        None => StickPrepared::prepare(spec, pdk, None),
    };
    let _ = prep.lower_recorded(prep.first_request(None), recorded);
    prep
}

/// `RequestsTest.test_the_completion_takes_the_rule_that_the_request_names`.
///
/// Production `draw_lowering::request::first` always builds `Completion::RULE`
/// (no production path chooses `REVERSED`); the builder is checked directly on
/// `first`, and `REVERSED` is set on a copy of that request to exercise the
/// lowering's handling of the reversed completion rule.
pub fn completion_rule_case(
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> Vec<(Completion, lowering::Request, lowering::Result)> {
    let prep = baseline_case(&landings_track(), "gf180mcuD", None, recorded);
    let rule_req = prep.first_request(None);
    let mut reversed_req = rule_req.clone();
    reversed_req.completion = Completion::REVERSED.into();
    [
        (Completion::RULE, rule_req),
        (Completion::REVERSED, reversed_req),
    ]
    .into_iter()
    .map(|(rule, req)| {
        let msg = first(req.clone());
        recorded.push(msg.clone());
        (rule, req, result_of(&msg))
    })
    .collect()
}

/// Rebuilds `Clusters` explicitly field by field (`request_checks.py`'s
/// `clusters_again`).
fn rebuilt_clusters(c: &lowering::Clusters) -> lowering::Clusters {
    lowering::Clusters {
        pairs: c
            .pairs
            .iter()
            .map(|p| lowering::ClusterPair {
                layer: p.layer.clone(),
                vias: p.vias.clone(),
                ..Default::default()
            })
            .collect(),
        gaps: c
            .gaps
            .iter()
            .map(|g| lowering::LayerGap {
                layer: g.layer.clone(),
                space: g.space,
                past: g.past,
                ..Default::default()
            })
            .collect(),
        tight: c
            .tight
            .iter()
            .map(|t| lowering::ViaLayer {
                via: t.via.clone(),
                layer: t.layer.clone(),
                ..Default::default()
            })
            .collect(),
        before: c
            .before
            .iter()
            .map(|b| lowering::HeldBefore {
                via: b.via.clone(),
                layer: b.layer.clone(),
                holders: b.holders.clone(),
                crowded: b.crowded,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// Rebuilds `Discovery` explicitly field by field (`request_checks.py`'s
/// `rebuilt`).
fn rebuilt_discovery(d: &lowering::Discovery) -> lowering::Discovery {
    lowering::Discovery {
        groups: d
            .groups
            .iter()
            .map(|g| lowering::Group {
                vias: g.vias.clone(),
                ..Default::default()
            })
            .collect(),
        passes: d
            .passes
            .iter()
            .map(|p| lowering::Found {
                clusters: p.clusters.as_option().map_or_else(MessageField::none, |c| {
                    MessageField::some(rebuilt_clusters(c))
                }),
                candidates: p
                    .candidates
                    .as_option()
                    .map_or_else(MessageField::none, |cand| MessageField::some(cand.clone())),
                pass: p.pass,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// Rebuilds `Decision` explicitly field by field (`request_checks.py`'s
/// `rebuilt`) so a field omitted by the rebuild fails equality against the
/// returned decision.
fn rebuilt_decision(d: &lowering::Decision) -> lowering::Decision {
    lowering::Decision {
        chosen: d
            .chosen
            .iter()
            .map(|c| lowering::Chosen {
                choice: c.choice.clone(),
                option: c.option,
                ..Default::default()
            })
            .collect(),
        row_offsets: d
            .row_offsets
            .iter()
            .map(|o| lowering::RowOffset {
                row: o.row.clone(),
                offset: o.offset,
                ..Default::default()
            })
            .collect(),
        frame_offsets: d
            .frame_offsets
            .iter()
            .map(|o| lowering::FrameOffset {
                frame: o.frame.clone(),
                offset: o.offset,
                ..Default::default()
            })
            .collect(),
        gaps: d.gaps.clone(),
        orders: d.orders.clone(),
        apart: d.apart.clone(),
        clusters: d.clusters.as_option().map_or_else(MessageField::none, |c| {
            MessageField::some(rebuilt_clusters(c))
        }),
        crossings: d.crossings.clone(),
        choices: d.choices.clone(),
        targets: d
            .targets
            .iter()
            .map(|t| lowering::Target {
                via: t.via.clone(),
                cuts: t.cuts.clone(),
                ..Default::default()
            })
            .collect(),
        stated: d.stated.clone(),
        discovery: d
            .discovery
            .as_option()
            .map_or_else(MessageField::none, |found| {
                MessageField::some(rebuilt_discovery(found))
            }),
        work: d
            .work
            .as_option()
            .map_or_else(MessageField::none, |w| MessageField::some(w.clone())),
        levels: d
            .levels
            .as_option()
            .map_or_else(MessageField::none, |l| MessageField::some(l.clone())),
        bounds: d
            .bounds
            .as_option()
            .map_or_else(MessageField::none, |b| MessageField::some(b.clone())),
        sides: d.sides.clone(),
        point: d
            .point
            .iter()
            .map(|p| lowering::Coordinate {
                variable: p.variable.clone(),
                value: p.value,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// The state of a `Drawing` after `draw_lowering::applied::applied`, held
/// equal between the replayed decision and production `draw_lowering::lowered`.
#[derive(Debug, PartialEq)]
pub struct AppliedState {
    pub cell_shapes: Vec<Vec<u8>>,
    pub cell_pins: Vec<Vec<u8>>,
    pub cell_placements: Vec<Vec<u8>>,
    pub reserved_pads: Vec<geometry::Rect>,
    pub lowerings: usize,
    pub rows: Vec<u8>,
    pub snapshot_shapes: Vec<Vec<u8>>,
}

fn applied_state(drawing: &Drawing, inputs: &Inputs, given: &Placed) -> AppliedState {
    let after = draw_lowering::placed_of(drawing)
        .unwrap_or_else(|f| panic!("applied placed rows: {}", f.said()));
    let snapshot = draw_lowering::snapshot_of(drawing, inputs, &after, given)
        .unwrap_or_else(|f| panic!("applied snapshot: {}", f.said()));
    AppliedState {
        cell_shapes: drawing
            .cell
            .shapes
            .iter()
            .map(Message::encode_to_vec)
            .collect(),
        cell_pins: drawing
            .cell
            .pins
            .iter()
            .map(Message::encode_to_vec)
            .collect(),
        cell_placements: drawing
            .cell
            .placements
            .iter()
            .map(Message::encode_to_vec)
            .collect(),
        reserved_pads: drawing.own.reserved_pads.clone(),
        lowerings: usize::try_from(drawing.own.lowerings).expect("lowerings count"),
        rows: after.encode_to_vec(),
        snapshot_shapes: snapshot.shapes.iter().map(Message::encode_to_vec).collect(),
    }
}

/// Result of `DecisionChecks.assert_drawn_by_the_decision`, comparing the
/// decision replay (with applied drawing) against production
/// `draw_lowering::lowered` (with applied drawing).
pub struct DecisionCheckRun {
    pub decision: lowering::Decision,
    pub rebuilt_decision: lowering::Decision,
    pub through_drawing: lowering::Drawing,
    pub original_drawing: lowering::Drawing,
    pub drawn_by_decision: lowering::Drawn,
    pub drawn_by_lower: lowering::Drawn,
    pub choices_by_decision: lowering::Choices,
    pub choices_by_lower: lowering::Choices,
    pub moved_by_decision: Placed,
    pub moved_by_lower: Placed,
    pub applied_by_decision: AppliedState,
    pub applied_by_lower: AppliedState,
}

/// Restores environment variables modified by `record_lowered_requests` on drop.
struct RestoreEnv(Vec<(&'static str, Option<OsString>)>);

impl Drop for RestoreEnv {
    fn drop(&mut self) {
        for (key, value) in &self.0 {
            // SAFETY: serialized by `ENV_LOCK` in `record_lowered_requests`;
            // test binaries run single-threaded (`--test-threads=1`).
            unsafe {
                match value {
                    Some(v) => std::env::set_var(key, v),
                    None => std::env::remove_var(key),
                }
            }
        }
    }
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Runs `f` with a recording stand-in for the lowering program in `RUNFILES_DIR`
/// (as `draw_compare.py`'s `stand_in` does, forwarding each request's bytes to
/// the real `lower`), returning `f`'s result and every `LoweringRequest` that
/// `draw_lowering::lowered` actually wrote on stdin in order.
fn record_lowered_requests<T>(f: impl FnOnce() -> T) -> (T, Vec<lowering::LoweringRequest>) {
    static ENV_LOCK: Mutex<()> = Mutex::new(());
    let _lock = ENV_LOCK.lock().expect("env lock");

    let real_lower = runfile("LOWER");
    let work = WorkDir::new();
    let asked = work.0.join("requests");
    let runfiles_root = work.0.join("runfiles");
    // Must match `lowering.rs`'s `PROGRAM`.
    let stand_in = runfiles_root.join("_main/ledare/layout/routing/lowering/program/lower");
    std::fs::create_dir_all(&asked).expect("requests dir");
    std::fs::create_dir_all(stand_in.parent().expect("stand-in parent")).expect("runfiles dir");
    let script = format!(
        "#!/bin/sh\nset -eu\ndir={}\nn=$(ls -1 \"$dir\" | wc -l | tr -d ' ')\n\
         req=\"$dir/$n.binpb\"\ncat > \"$req\"\nexec {} \"$@\" < \"$req\"\n",
        sh_quote(asked.to_str().expect("utf-8 requests dir")),
        sh_quote(real_lower.to_str().expect("utf-8 lower path")),
    );
    std::fs::write(&stand_in, script).expect("write lower stand-in");
    std::fs::set_permissions(&stand_in, std::fs::Permissions::from_mode(0o755))
        .expect("chmod lower stand-in");

    const VARS: [&str; 4] = [
        "RUNFILES_DIR",
        "RUNFILES_MANIFEST_FILE",
        "RUNFILES_MANIFEST_ONLY",
        "TEST_SRCDIR",
    ];
    let saved = VARS
        .iter()
        .map(|&k| (k, std::env::var_os(k)))
        .collect::<Vec<_>>();
    let restore = RestoreEnv(saved);
    // SAFETY: serialized by `ENV_LOCK` and restored by `RestoreEnv` on drop;
    // test binaries run single-threaded (`--test-threads=1`).
    unsafe {
        for &k in &VARS[1..] {
            std::env::remove_var(k);
        }
        std::env::set_var("RUNFILES_DIR", &runfiles_root);
    }
    let out = f();
    drop(restore);

    let mut entries = std::fs::read_dir(&asked)
        .expect("read recorded requests")
        .map(|e| e.expect("dir entry").path())
        .collect::<Vec<_>>();
    entries.sort_by_key(|p| {
        p.file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.parse::<usize>().ok())
            .expect("numeric request filename")
    });
    let requests = entries
        .into_iter()
        .map(|path| {
            let bytes = std::fs::read(&path).expect("read recorded request");
            let decoded =
                lowering::LoweringRequest::decode_from_slice(&bytes).expect("decode request");
            assert_eq!(
                decoded.encode_to_vec(),
                bytes,
                "recorded LoweringRequest bytes did not round-trip"
            );
            decoded
        })
        .collect();
    (out, requests)
}

fn run_decision_check(
    spec: &CaseSpec,
    pdk: &str,
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> DecisionCheckRun {
    let mut prep = baseline_case(spec, pdk, None, recorded);
    let req = prep.first_request(None);
    let first_msg = first(req.clone());
    recorded.push(first_msg.clone());
    let first_res = result_of(&first_msg);
    let Some(Given::Decision(decision)) = first_res.result else {
        panic!("expected a Decision, got {first_res:?}");
    };
    let rebuilt_decision = rebuilt_decision(&decision);
    let moved_by_decision = prep.place_again(&rebuilt_decision.gaps, &rebuilt_decision.apart);
    let original_drawing = prep.drawing_request(&req, &rebuilt_decision, &moved_by_decision);
    let through_drawing = lowering::Drawing::decode_from_slice(&original_drawing.encode_to_vec())
        .expect("drawing round-trip");
    let draw_msg = drawing(through_drawing.clone());
    recorded.push(draw_msg.clone());
    let draw_res = result_of(&draw_msg);
    let drawn_by_decision = drawn(&draw_res).clone();
    let choices_by_decision = lowering_cases::choices(&draw_res);

    // Normal side: run production `draw_lowering::lowered` + `applied::applied`
    // on a fresh pre-lowering layout of the same case, capturing the exact
    // requests that `lowered` itself sends to `lower` via the stand-in.
    let (mut prod_placed, prod_expanded, prod_diagram, _) =
        StickPrepared::prepare_rows(spec, pdk, None);
    let prod_given = draw_lowering::placed_of(&prod_placed.drawing)
        .unwrap_or_else(|f| panic!("production given rows: {}", f.said()));
    let prod_block = prod_placed.inputs.package.top.clone();
    let prod_said = draw_lowering::Said {
        block: &prod_block,
        name: spec.diagram,
        path: prod_diagram.as_os_str(),
        script: false,
    };
    let (prod_lowered, prod_requests) = record_lowered_requests(|| {
        draw_lowering::lowered(
            &mut prod_placed.drawing,
            &prod_placed.inputs,
            &prod_expanded,
            &prod_said,
            &[],
        )
    });
    let prod_lowered = prod_lowered.unwrap_or_else(|r| {
        panic!(
            "production draw_lowering::lowered failed: {}",
            r.failure.said()
        )
    });
    assert_eq!(
        prod_requests.len(),
        2,
        "expected production draw_lowering::lowered to send First + Drawing, got {}",
        prod_requests.len()
    );
    recorded.extend(prod_requests);

    let prod_result =
        lowering::Result::decode_from_slice(&prod_lowered.result).expect("production Result");
    let drawn_by_lower = drawn(&prod_result).clone();
    let moved_by_lower = prod_lowered
        .moved
        .clone()
        .expect("production lowered moved rows");
    let choices_by_lower = prod_lowered.choices.clone();

    // Apply both drawings and compare the resulting applied state.
    draw_lowering::applied::applied(
        &mut prep.placed.drawing,
        &prep.placed.inputs,
        &draw_res.encode_to_vec(),
        Some(moved_by_decision.clone()),
        &choices_by_decision,
    )
    .unwrap_or_else(|r| panic!("replay applied failed: {}", r.failure.said()));
    let applied_by_decision = applied_state(&prep.placed.drawing, &prep.placed.inputs, &prep.given);

    draw_lowering::applied::applied(
        &mut prod_placed.drawing,
        &prod_placed.inputs,
        &prod_lowered.result,
        prod_lowered.moved,
        &prod_lowered.choices,
    )
    .unwrap_or_else(|r| panic!("production applied failed: {}", r.failure.said()));
    let applied_by_lower = applied_state(&prod_placed.drawing, &prod_placed.inputs, &prod_given);

    DecisionCheckRun {
        decision: *decision,
        rebuilt_decision,
        through_drawing,
        original_drawing,
        drawn_by_decision,
        drawn_by_lower,
        choices_by_decision,
        choices_by_lower,
        moved_by_decision,
        moved_by_lower,
        applied_by_decision,
        applied_by_lower,
    }
}

pub fn decision_with_completed_orders(
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> DecisionCheckRun {
    run_decision_check(&frames_top(), "gf180mcuD", recorded)
}

pub fn decision_with_arrays_selection(
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> DecisionCheckRun {
    run_decision_check(&widths_square(), "gf180mcuD", recorded)
}

/// `RequestsTest.test_a_lowerings_discovery_is_what_its_passes_found`.
pub fn discovery_passes(
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> (lowering::Decision, lowering::Drawn) {
    let mut prep = baseline_case(&widths_neighbours(), "gf180mcuD", None, recorded);
    prep.state(&[no_end_pads_message(
        "the test's subject is the discovery's report",
    )]);
    let first_msg = first(prep.first_request(None));
    recorded.push(first_msg.clone());
    let first_res = result_of(&first_msg);
    let Some(Given::Decision(decision)) = first_res.result else {
        panic!("expected Decision, got {first_res:?}");
    };
    let (lower_res, _) = prep.lower_recorded(prep.first_request(None), recorded);
    (*decision, drawn(&lower_res).clone())
}

/// `RequestsTest.test_a_first_request_that_draws_reports_both_passes`.
pub fn first_request_that_draws(recorded: &mut Vec<lowering::LoweringRequest>) -> lowering::Drawn {
    let prep = baseline_case(&widths_stacked_pads(), "gf180mcuD", None, recorded);
    let first_msg = first(prep.first_request(None));
    recorded.push(first_msg.clone());
    let first_res = result_of(&first_msg);
    drawn(&first_res).clone()
}

/// Result of `StatedBackChecks.assert_stated_back`.
pub struct StatedBackRun {
    pub given: StickPrepared,
    pub derived: lowering::Drawn,
    pub expected_choices: lowering::Choices,
    pub stated: lowering::Drawn,
}

fn run_stated_back(
    case_name: &'static str,
    spec: &CaseSpec,
    pdk: &str,
    gaps: Option<&[Option<i64>]>,
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> StatedBackRun {
    let pins_case = load_pins_case(case_name);
    let expected_choices = pins_case
        .choices
        .as_option()
        .expect("PinsCase choices")
        .clone();
    let given = baseline_case(spec, pdk, gaps, recorded);
    let (derived_res, _) = given.lower_recorded(given.first_request(None), recorded);
    let derived = drawn(&derived_res).clone();
    let again = given.stated_back(&pins_case);
    let (stated_res, _) = again.lower_recorded(again.first_request(None), recorded);
    let stated = drawn(&stated_res).clone();
    StatedBackRun {
        given,
        derived,
        expected_choices,
        stated,
    }
}

/// Runs the five `StatedBackTest` baseline lowerings and returns each case's
/// `(name, why, choices)`, used by `:pins_cases_choices` / `:update_pins_cases`
/// to regenerate `ledare/layout/routing/testdata/pins_cases.txtpb` end to end.
pub fn stated_back_baseline_choices() -> Vec<(&'static str, &'static str, lowering::Choices)> {
    const WHY: &str = "the solve's choice";
    struct Baseline {
        name: &'static str,
        spec: CaseSpec,
        pdk: &'static str,
        gaps: Option<&'static [Option<i64>]>,
    }
    let entries = [
        Baseline {
            name: "frames_top_gf180mcuD",
            spec: frames_top(),
            pdk: "gf180mcuD",
            gaps: None,
        },
        Baseline {
            name: "widths_neighbours_gf180mcuD",
            spec: widths_neighbours(),
            pdk: "gf180mcuD",
            gaps: None,
        },
        Baseline {
            name: "dummy_switches_stepped_sky130A",
            spec: dummy_switches_stepped(),
            pdk: "sky130A",
            gaps: None,
        },
        Baseline {
            name: "widths_square_gf180mcuD",
            spec: widths_square(),
            pdk: "gf180mcuD",
            gaps: None,
        },
        Baseline {
            name: "landings_track_500_sky130A",
            spec: landings_track(),
            pdk: "sky130A",
            gaps: Some(&[Some(500), Some(500)]),
        },
    ];
    entries
        .into_iter()
        .map(|entry| {
            let mut ignored = Vec::new();
            let given = baseline_case(&entry.spec, entry.pdk, entry.gaps, &mut ignored);
            let (derived_res, _) = given.lower_recorded(given.first_request(None), &mut ignored);
            let choices = lowering_cases::choices(&derived_res);
            (entry.name, WHY, choices)
        })
        .collect()
}

pub fn stated_back_orders_rooms_and_gaps(
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> Vec<(&'static str, StatedBackRun)> {
    vec![
        (
            "frames top gaps=auto",
            run_stated_back(
                "frames_top_gf180mcuD",
                &frames_top(),
                "gf180mcuD",
                None,
                recorded,
            ),
        ),
        (
            "widths neighbours",
            run_stated_back(
                "widths_neighbours_gf180mcuD",
                &widths_neighbours(),
                "gf180mcuD",
                None,
                recorded,
            ),
        ),
    ]
}

/// Outcome of stating the opposite side on `dummy_switches/stepped`.
pub enum TurnedOutcome {
    Conflict { refusal: draw_lowering::Refusal },
    Drawn(Box<lowering::Drawn>),
}

pub fn stated_back_pad_side(
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> (StatedBackRun, TurnedOutcome) {
    let run = run_stated_back(
        "dummy_switches_stepped_sky130A",
        &dummy_switches_stepped(),
        "sky130A",
        None,
        recorded,
    );
    let left = "t_y.y/sw.y.sd.4.via";
    let right = "t_a.a/sw.a.sd.2.via";
    let turned = Statement {
        kind: Some(statement::Kind::Sided(Box::new(Sided {
            via: left.into(),
            other: right.into(),
            relation: ordered::Relation::RIGHT_OF.into(),
            layer: "m1".into(),
            shape: None,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mut again = StickPrepared::prepare(&dummy_switches_stepped(), "sky130A", None);
    again.state(&[turned]);
    let req = again.first_request(None);
    let (res, _) = again.lower_recorded(req.clone(), recorded);
    let outcome = match &res.result {
        Some(Given::Drawn(d)) => TurnedOutcome::Drawn(d.clone()),
        Some(Given::Failure(_)) => {
            let room_msg = room(StickPrepared::room_request(&req, &res));
            recorded.push(room_msg);
            let refusal = draw_lowering::failed_of(
                &req,
                &res,
                Some(&again.declared),
                &again.expanded,
                &again.said(),
                &[],
            )
            .unwrap_or_else(|r| panic!("failed_of refused: {}", r.failure.said()));
            TurnedOutcome::Conflict { refusal }
        }
        other => panic!("unexpected result of turned side: {other:?}"),
    };
    (run, outcome)
}

pub fn stated_back_key_once(recorded: &mut Vec<lowering::LoweringRequest>) -> StatedBackRun {
    run_stated_back(
        "widths_square_gf180mcuD",
        &widths_square(),
        "gf180mcuD",
        None,
        recorded,
    )
}

pub fn stated_back_one_cut_group(recorded: &mut Vec<lowering::LoweringRequest>) -> StatedBackRun {
    run_stated_back(
        "landings_track_500_sky130A",
        &landings_track(),
        "sky130A",
        Some(&[Some(500), Some(500)]),
        recorded,
    )
}

/// `PathsTest.test_four_small_arrays_report_the_selection_that_parts_them`.
pub fn paths_four_small_arrays(
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> (lowering::Decision, lowering::Drawn) {
    let given = baseline_case(&widths_square_small(), "gf180mcuD", None, recorded);
    decided_pair_recorded(&given, given.first_request(None), recorded)
}

/// `PathsTest.test_a_stated_paired_array_order_survives_replay_once_and_keeps_its_gap`.
pub fn paths_stated_paired_array(
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> (lowering::Decision, lowering::Drawn) {
    let given = baseline_case(&widths_square_small(), "gf180mcuD", None, recorded);
    let pair = ("vss_pin@taps", "vss_col@taps");
    let pair_set: BTreeSet<&str> = [pair.0, pair.1].into_iter().collect();
    let mut req = given.first_request(None);
    if let Some(graph) = req.graph.as_option_mut() {
        graph.orders.retain(|o| {
            let items: BTreeSet<&str> = o.items.iter().map(String::as_str).collect();
            items != pair_set
        });
    }
    req.stated.retain(|s| match &s.kind {
        Some(statement::Kind::Ordered(o)) => {
            let items: BTreeSet<&str> = [o.first.as_str(), o.second.as_str()].into_iter().collect();
            items != pair_set
        }
        _ => true,
    });
    req.stated.push(Statement {
        kind: Some(statement::Kind::Ordered(Box::new(Ordered {
            first: pair.0.into(),
            second: pair.1.into(),
            relation: ordered::Relation::LEFT_OF.into(),
            layers: vec!["via2".into(), "m2".into(), "m3".into()],
            ..Default::default()
        }))),
        ..Default::default()
    });
    decided_pair_recorded(&given, req, recorded)
}
