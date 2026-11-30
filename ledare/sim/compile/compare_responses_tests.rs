// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `compare_responses`:
//! - Streaming wire reader & framing refusals.
//! - Fast path (raw byte equality) & slow path (field-by-field + Decided 4).
//! - Injected-difference test for EVERY compared response/session/stress/request field.
//! - Non-finite IEEE-754 bit comparison (`NaN`, `-NaN`, `+0.0` vs `-0.0`, `±inf`).
//! - Refusals (`compile_refusals`), `done`, and passthrough `error` NEVER count as
//!   compared request bytes.
//! - Independent raw-round and manifest coverage verification (missing/extra fails).
//! - CLI parsing and exit-code behavior.

use std::io::Cursor;
use std::slice;

use buffa::MessageField;
use compile_rust_proto::ledare::sim::{Analysis, Simulation};
use protocol_rust_proto::ledare::measurements::Responses;
use session_buffa_proto::ledare::sim::{Output, SessionRequest};

use super::*;

fn make_raw_plan_response(id: &str, count: usize, state: Option<WorkflowState>) -> Response {
    let plans = (0..count)
        .map(|_| Simulation {
            analyses: vec![Analysis {
                kind: Some(compile_rust_proto::ledare::sim::analysis::Kind::Op(
                    Box::default(),
                )),
                ..Default::default()
            }],
            ..Default::default()
        })
        .collect();
    Response {
        id: id.to_string(),
        outcome: Some(response::Outcome::Planned(Box::new(Planned {
            plans,
            state: MessageField::from(state),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn make_dealt_mc_deck(val0: &str, val1: &str) -> (String, u32, Vec<u32>) {
    let part0 = format!(
        "* ledare testbench tb\n\
         .options klu\n\
         .temp 27.0\n\
         .param ledare_sign=1\n\
         .param ledare_mm_0=0\n\
         .param ledare_mm_1=0\n\
         \n\
         XM1 d g 0 0 nfet\n\
         .control\n\
         set filetype=binary\n\
         setseed 1\n\
         alterparam ledare_sign=1\n\
         alterparam ledare_mm_0={val0}\n\
         alterparam ledare_mm_1={val1}\n\
         mc_source\n\
         save v(d)\n"
    );
    let part1 = "\
         destroy all\n\
         op\n\
         write @LEDARE_OUTPUT@/1_0.raw all\n"
        .to_string();
    let part2 = format!(
        "setseed 2\n\
         alterparam ledare_sign=1\n\
         alterparam ledare_mm_0={val1}\n\
         alterparam ledare_mm_1={val0}\n\
         mc_source\n\
         save v(d)\n"
    );
    let part3 = "\
         destroy all\n\
         op\n\
         write @LEDARE_OUTPUT@/2_0.raw all\n\
         .endc\n\
         .end\n"
        .to_string();
    let shared = part0.chars().count() as u32;
    let seam1 = shared + part1.chars().count() as u32;
    let seam2 = seam1 + part2.chars().count() as u32;
    let deck = format!("{part0}{part1}{part2}{part3}");
    (deck, shared, vec![seam1, seam2])
}

fn make_sim(
    deck: String,
    seed: u32,
    mismatch_models: bool,
    shared: u32,
    seams: Vec<u32>,
    scales: Option<Vec<f64>>,
) -> PlannedSimulation {
    let outputs = if seed > 0 {
        vec![
            Output {
                name: "1_0.raw".to_string(),
                plot_prefix: "operating point".to_string(),
                ..Default::default()
            },
            Output {
                name: "2_0.raw".to_string(),
                plot_prefix: "operating point".to_string(),
                ..Default::default()
            },
        ]
    } else {
        vec![Output {
            name: "0_0.raw".to_string(),
            plot_prefix: "operating point".to_string(),
            ..Default::default()
        }]
    };
    let req = SessionRequest {
        deck,
        spiceinit: vec!["set ngbehavior=hs".to_string()],
        outputs,
        ..Default::default()
    };
    let digest = sha256_hex(&req.encode_to_vec());
    let stressed = scales.map(|sc| StressedSession {
        digest: digest.clone(),
        mismatch_models,
        read_back: "show".to_string(),
        mosfets: 2,
        fingers: 4,
        modules: vec![StressedModule {
            module: "dut".to_string(),
            instances: 2,
            scaled: 2,
            scales: sc,
            ..Default::default()
        }],
        ..Default::default()
    });
    let session = PreparedSession {
        digest,
        seed,
        commands: vec!["option reltol=1e-4\nop".to_string()],
        plot_prefixes: vec!["operating point".to_string()],
        mismatch_models,
        shared,
        seams,
        estimates: if mismatch_models {
            vec!["est_r".to_string()]
        } else {
            vec![]
        },
        added: if mismatch_models {
            vec!["cap_mim".to_string()]
        } else {
            vec![]
        },
        read_back: "show".to_string(),
        mosfets: 2,
        fingers: 4,
        ..Default::default()
    };
    PlannedSimulation {
        request: MessageField::some(req),
        session: MessageField::some(session),
        stressed: MessageField::from(stressed),
        probes: vec!["DUT.mid".to_string()],
        ..Default::default()
    }
}

fn make_compiled_response(
    id: &str,
    sims: Vec<PlannedSimulation>,
    state: Option<WorkflowState>,
) -> Response {
    Response {
        id: id.to_string(),
        outcome: Some(response::Outcome::Planned(Box::new(Planned {
            simulations: sims,
            state: MessageField::from(state),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn run_stream_compare(
    plans: &[Response],
    py: &[Response],
    rs: &[Response],
) -> Result<RoundComparison, String> {
    let p_bytes = Responses {
        responses: plans.to_vec(),
        ..Default::default()
    }
    .encode_to_vec();
    let py_bytes = Responses {
        responses: py.to_vec(),
        ..Default::default()
    }
    .encode_to_vec();
    let rs_bytes = Responses {
        responses: rs.to_vec(),
        ..Default::default()
    }
    .encode_to_vec();
    let mut p_stream = ResponseStream::from_reader(Cursor::new(p_bytes), "plans");
    let mut py_stream = ResponseStream::from_reader(Cursor::new(py_bytes), "python");
    let mut rs_stream = ResponseStream::from_reader(Cursor::new(rs_bytes), "rust");
    compare_response_streams(&mut p_stream, &mut py_stream, &mut rs_stream, "test")
}

fn encode_varint_minimal(mut n: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let mut b = (n & 0x7f) as u8;
        n >>= 7;
        if n != 0 {
            b |= 0x80;
        }
        out.push(b);
        if n == 0 {
            break;
        }
    }
    out
}

fn frame_single_response(payload: &[u8]) -> Vec<u8> {
    let mut out = vec![RESPONSES_FIELD_TAG];
    out.extend_from_slice(&encode_varint_minimal(payload.len() as u64));
    out.extend_from_slice(payload);
    out
}

fn run_raw_stream_compare(
    plans_bytes: Vec<u8>,
    py_bytes: Vec<u8>,
    rs_bytes: Vec<u8>,
) -> Result<RoundComparison, String> {
    let mut p_stream = ResponseStream::from_reader(Cursor::new(plans_bytes), "plans");
    let mut py_stream = ResponseStream::from_reader(Cursor::new(py_bytes), "python");
    let mut rs_stream = ResponseStream::from_reader(Cursor::new(rs_bytes), "rust");
    compare_response_streams(&mut p_stream, &mut py_stream, &mut rs_stream, "test")
}

#[test]
fn streaming_reader_rejects_corrupt_framing() {
    // Unexpected field tag 0x12 (field 2 instead of field 1).
    let mut s = ResponseStream::from_reader(Cursor::new(vec![0x12, 0x00]), "bad_tag");
    assert!(
        s.next_record()
            .unwrap_err()
            .contains("unexpected protobuf field tag")
    );

    // Truncated payload (claims 10 bytes, only 2 present).
    let mut s = ResponseStream::from_reader(Cursor::new(vec![0x0a, 10, 1, 2]), "trunc");
    assert!(s.next_record().unwrap_err().contains("truncated"));

    // Varint exceeding 10 bytes.
    let mut s = ResponseStream::from_reader(
        Cursor::new(
            vec![0x0a; 12]
                .into_iter()
                .enumerate()
                .map(|(i, _)| if i == 0 { 0x0a } else { 0xff })
                .collect::<Vec<_>>(),
        ),
        "varint",
    );
    assert!(s.next_record().unwrap_err().contains("varint"));

    // Non-minimal (extended) length varint (0x81 0x00 for length 1).
    let mut s = ResponseStream::from_reader(Cursor::new(vec![0x0a, 0x81, 0x00, 0x00]), "overlong");
    assert!(s.next_record().unwrap_err().contains("non-minimal varint"));

    // Corrupt field-1 frame declaring length u64::MAX with no payload MUST
    // return a clean truncation error rather than panicking with capacity overflow.
    let mut huge = vec![0x0a];
    huge.extend_from_slice(&[0xff; 9]);
    huge.push(0x01);
    let mut s = ResponseStream::from_reader(Cursor::new(huge), "huge_len");
    assert!(s.next_record().unwrap_err().contains("truncated"));
}

#[test]
fn raw_wire_differences_and_refusal_unknown_fields_fail() {
    let base_sim = make_sim(
        "* nominal\n.control\nop\n.endc\n.end\n".to_string(),
        0,
        false,
        0,
        vec![],
        None,
    );
    let base_plan = make_raw_plan_response("c0", 1, None);
    let base_py = make_compiled_response("c0", vec![base_sim.clone()], None);
    let plans_bytes = frame_single_response(&base_plan.encode_to_vec());
    let py_payload = base_py.encode_to_vec();
    let py_bytes = frame_single_response(&py_payload);

    // Build exact field-1 (`id`) and field-2 (`planned`) wire slices from base_py.
    let id_field = {
        let mut v = vec![0x0a, 0x02];
        v.extend_from_slice(b"c0");
        v
    };
    let planned_field = {
        let Some(response::Outcome::Planned(ref p)) = base_py.outcome else {
            unreachable!();
        };
        let pb = p.encode_to_vec();
        let mut v = vec![0x12];
        v.extend_from_slice(&encode_varint_minimal(pb.len() as u64));
        v.extend_from_slice(&pb);
        v
    };
    let mut canonical_check = id_field.clone();
    canonical_check.extend_from_slice(&planned_field);
    assert_eq!(canonical_check, py_payload);

    // 1. Reordered `id` and `planned` fields MUST fail.
    let mut reordered_payload = planned_field.clone();
    reordered_payload.extend_from_slice(&id_field);
    let err = run_raw_stream_compare(
        plans_bytes.clone(),
        py_bytes.clone(),
        frame_single_response(&reordered_payload),
    )
    .unwrap_err();
    assert!(err.contains("non-canonical"), "reordered: {err}");

    // 2. Repeated `id` field MUST fail.
    let mut dup_id_payload = id_field.clone();
    dup_id_payload.extend_from_slice(&id_field);
    dup_id_payload.extend_from_slice(&planned_field);
    let err = run_raw_stream_compare(
        plans_bytes.clone(),
        py_bytes.clone(),
        frame_single_response(&dup_id_payload),
    )
    .unwrap_err();
    assert!(err.contains("non-canonical"), "repeated id: {err}");

    // 3. Explicit proto3 default `Output.text = false` (`18 00`) inside
    //    `SessionRequest.outputs[0]` MUST fail (even with matching digest).
    let mut explicit_out_payload = base_sim.request.as_option().unwrap().outputs[0].encode_to_vec();
    explicit_out_payload.extend_from_slice(&[0x18, 0x00]); // field 3 (text) = false
    let mut explicit_req_bytes = Vec::new();
    {
        let req = base_sim.request.as_option().unwrap();
        // Field 1: deck
        explicit_req_bytes.push(0x0a);
        explicit_req_bytes.extend_from_slice(&encode_varint_minimal(req.deck.len() as u64));
        explicit_req_bytes.extend_from_slice(req.deck.as_bytes());
        // Field 2: spiceinit
        for line in &req.spiceinit {
            explicit_req_bytes.push(0x12);
            explicit_req_bytes.extend_from_slice(&encode_varint_minimal(line.len() as u64));
            explicit_req_bytes.extend_from_slice(line.as_bytes());
        }
        // Field 3: Output with explicit `18 00`
        explicit_req_bytes.push(0x1a);
        explicit_req_bytes
            .extend_from_slice(&encode_varint_minimal(explicit_out_payload.len() as u64));
        explicit_req_bytes.extend_from_slice(&explicit_out_payload);
    }
    // Verify it decodes to the exact same SessionRequest while differing on the wire.
    assert_eq!(
        SessionRequest::decode_from_slice(&explicit_req_bytes).unwrap(),
        *base_sim.request.as_option().unwrap()
    );
    assert_ne!(
        explicit_req_bytes,
        base_sim.request.as_option().unwrap().encode_to_vec()
    );
    let mut explicit_sim_bytes = Vec::new();
    {
        // Field 1: request (with explicit Output.text = false)
        explicit_sim_bytes.push(0x0a);
        explicit_sim_bytes
            .extend_from_slice(&encode_varint_minimal(explicit_req_bytes.len() as u64));
        explicit_sim_bytes.extend_from_slice(&explicit_req_bytes);
        // Field 2: session
        let sess_bytes = base_sim.session.as_option().unwrap().encode_to_vec();
        explicit_sim_bytes.push(0x12);
        explicit_sim_bytes.extend_from_slice(&encode_varint_minimal(sess_bytes.len() as u64));
        explicit_sim_bytes.extend_from_slice(&sess_bytes);
        // Field 4: probes
        for probe in &base_sim.probes {
            explicit_sim_bytes.push(0x22);
            explicit_sim_bytes.extend_from_slice(&encode_varint_minimal(probe.len() as u64));
            explicit_sim_bytes.extend_from_slice(probe.as_bytes());
        }
    }
    let mut explicit_planned_bytes = vec![0x0a];
    explicit_planned_bytes
        .extend_from_slice(&encode_varint_minimal(explicit_sim_bytes.len() as u64));
    explicit_planned_bytes.extend_from_slice(&explicit_sim_bytes);
    let mut explicit_resp_payload = id_field.clone();
    explicit_resp_payload.push(0x12);
    explicit_resp_payload
        .extend_from_slice(&encode_varint_minimal(explicit_planned_bytes.len() as u64));
    explicit_resp_payload.extend_from_slice(&explicit_planned_bytes);
    assert_eq!(
        Response::decode_from_slice(&explicit_resp_payload).unwrap(),
        base_py
    );
    assert_ne!(explicit_resp_payload, py_payload);
    let err = run_raw_stream_compare(
        plans_bytes.clone(),
        py_bytes.clone(),
        frame_single_response(&explicit_resp_payload),
    )
    .unwrap_err();
    assert!(
        err.contains("non-canonical"),
        "explicit Output.text=false: {err}"
    );

    // 3b. Explicit proto3 default `Output.text = false` (`18 00`) on a valid
    //     Decided 4 differing MC simulation MUST STILL fail.
    let (mc_py_deck, mc_py_sh, mc_py_sm) = make_dealt_mc_deck("0.1", "-0.2");
    let (mc_rs_deck, mc_rs_sh, mc_rs_sm) = make_dealt_mc_deck("0.123456789", "-0.23456789");
    let mc_py_sim = make_sim(mc_py_deck, 2, true, mc_py_sh, mc_py_sm, None);
    let mc_rs_sim = make_sim(mc_rs_deck, 2, true, mc_rs_sh, mc_rs_sm, None);
    let mc_plan = make_raw_plan_response("mc0", 1, None);
    let mc_py_resp = make_compiled_response("mc0", vec![mc_py_sim], None);
    let mc_rs_resp = make_compiled_response("mc0", vec![mc_rs_sim.clone()], None);
    // Rebuild mc_rs_resp's SessionRequest with explicit `18 00` on outputs[0].
    let mut mc_exp_req = Vec::new();
    {
        let req = mc_rs_sim.request.as_option().unwrap();
        mc_exp_req.push(0x0a);
        mc_exp_req.extend_from_slice(&encode_varint_minimal(req.deck.len() as u64));
        mc_exp_req.extend_from_slice(req.deck.as_bytes());
        for line in &req.spiceinit {
            mc_exp_req.push(0x12);
            mc_exp_req.extend_from_slice(&encode_varint_minimal(line.len() as u64));
            mc_exp_req.extend_from_slice(line.as_bytes());
        }
        for (i, out) in req.outputs.iter().enumerate() {
            let mut ob = out.encode_to_vec();
            if i == 0 {
                ob.extend_from_slice(&[0x18, 0x00]);
            }
            mc_exp_req.push(0x1a);
            mc_exp_req.extend_from_slice(&encode_varint_minimal(ob.len() as u64));
            mc_exp_req.extend_from_slice(&ob);
        }
    }
    let mut mc_exp_sim = vec![0x0a];
    mc_exp_sim.extend_from_slice(&encode_varint_minimal(mc_exp_req.len() as u64));
    mc_exp_sim.extend_from_slice(&mc_exp_req);
    let mc_sess_bytes = mc_rs_sim.session.as_option().unwrap().encode_to_vec();
    mc_exp_sim.push(0x12);
    mc_exp_sim.extend_from_slice(&encode_varint_minimal(mc_sess_bytes.len() as u64));
    mc_exp_sim.extend_from_slice(&mc_sess_bytes);
    for probe in &mc_rs_sim.probes {
        mc_exp_sim.push(0x22);
        mc_exp_sim.extend_from_slice(&encode_varint_minimal(probe.len() as u64));
        mc_exp_sim.extend_from_slice(probe.as_bytes());
    }
    let mut mc_exp_planned = vec![0x0a];
    mc_exp_planned.extend_from_slice(&encode_varint_minimal(mc_exp_sim.len() as u64));
    mc_exp_planned.extend_from_slice(&mc_exp_sim);
    let mut mc_exp_resp = vec![0x0a, 0x03];
    mc_exp_resp.extend_from_slice(b"mc0");
    mc_exp_resp.push(0x12);
    mc_exp_resp.extend_from_slice(&encode_varint_minimal(mc_exp_planned.len() as u64));
    mc_exp_resp.extend_from_slice(&mc_exp_planned);
    assert_eq!(
        Response::decode_from_slice(&mc_exp_resp).unwrap(),
        mc_rs_resp
    );
    let err = run_raw_stream_compare(
        frame_single_response(&mc_plan.encode_to_vec()),
        frame_single_response(&mc_py_resp.encode_to_vec()),
        frame_single_response(&mc_exp_resp),
    )
    .unwrap_err();
    assert!(
        err.contains("non-canonical"),
        "Decided 4 explicit Output.text=false: {err}"
    );

    // 4. Outer length varint extended (non-minimal) MUST fail.
    let mut extended_varint = encode_varint_minimal(py_payload.len() as u64);
    if let Some(last) = extended_varint.last_mut() {
        *last |= 0x80;
    }
    extended_varint.push(0x00);
    let mut extended_rs = vec![RESPONSES_FIELD_TAG];
    extended_rs.extend_from_slice(&extended_varint);
    extended_rs.extend_from_slice(&py_payload);
    let err =
        run_raw_stream_compare(plans_bytes.clone(), py_bytes.clone(), extended_rs).unwrap_err();
    assert!(err.contains("non-minimal varint"), "extended varint: {err}");

    // 5. Added unknown field (field 100) on a compile refusal MUST fail.
    let py_refusal = Response {
        id: "c0".to_string(),
        outcome: Some(response::Outcome::Error(
            "Traceback...\nProtocolError: bad".to_string(),
        )),
        ..Default::default()
    };
    let rs_refusal = Response {
        id: "c0".to_string(),
        outcome: Some(response::Outcome::Error("bad".to_string())),
        ..Default::default()
    };
    let mut rs_refusal_unknown_payload = rs_refusal.encode_to_vec();
    rs_refusal_unknown_payload.extend_from_slice(&[0xa0, 0x06, 0x01]);
    let err = run_raw_stream_compare(
        plans_bytes.clone(),
        frame_single_response(&py_refusal.encode_to_vec()),
        frame_single_response(&rs_refusal_unknown_payload),
    )
    .unwrap_err();
    assert!(
        err.contains("differs outside error text"),
        "refusal unknown field: {err}"
    );

    // 6. Repeated `id` on a compile refusal MUST fail.
    let mut rs_refusal_dup_id = id_field;
    rs_refusal_dup_id.extend_from_slice(&rs_refusal.encode_to_vec());
    let err = run_raw_stream_compare(
        plans_bytes,
        frame_single_response(&py_refusal.encode_to_vec()),
        frame_single_response(&rs_refusal_dup_id),
    )
    .unwrap_err();
    assert!(err.contains("non-canonical"), "refusal repeated id: {err}");
}

#[test]
fn fast_path_passthrough_and_refusals_exclude_non_planned_bytes() {
    let state = WorkflowState {
        type_name: "t".to_string(),
        payload: vec![1, 2, 3],
        ..Default::default()
    };
    let sim = make_sim(
        "* nominal\n.control\nop\n.endc\n.end\n".to_string(),
        0,
        false,
        0,
        vec![],
        Some(vec![0.5, 0.75]),
    );
    let expected_req_bytes = sim.request.as_option().unwrap().encode_to_vec().len() as u64;

    let plans = vec![
        make_raw_plan_response("ok", 1, Some(state.clone())),
        Response {
            id: "done_id".to_string(),
            outcome: Some(response::Outcome::Done(Box::new(state.clone()))),
            ..Default::default()
        },
        Response {
            id: "err_id".to_string(),
            outcome: Some(response::Outcome::Error("type boom".to_string())),
            ..Default::default()
        },
        make_raw_plan_response("refused_id", 1, None),
    ];
    let py = vec![
        make_compiled_response("ok", vec![sim.clone()], Some(state.clone())),
        plans[1].clone(),
        plans[2].clone(),
        Response {
            id: "refused_id".to_string(),
            outcome: Some(response::Outcome::Error(
                "Traceback...\nProtocolError: bad drive".to_string(),
            )),
            ..Default::default()
        },
    ];
    let rs = vec![
        make_compiled_response("ok", vec![sim], Some(state)),
        plans[1].clone(),
        plans[2].clone(),
        Response {
            id: "refused_id".to_string(),
            outcome: Some(response::Outcome::Error("bad drive".to_string())),
            ..Default::default()
        },
    ];

    let cmp = run_stream_compare(&plans, &py, &rs).expect("valid mixed round");
    assert_eq!(cmp.stats.responses, 4);
    assert_eq!(cmp.stats.planned_simulations, 1);
    assert_eq!(cmp.stats.byte_identical, 1);
    assert_eq!(cmp.stats.done_responses, 1);
    assert_eq!(cmp.stats.passthrough_errors, 1);
    assert_eq!(cmp.stats.compile_refusals, 1);
    // Only the compiled Planned simulation contributes compared request bytes;
    // done, passthrough error, and compile refusal contribute ZERO.
    assert_eq!(cmp.stats.compared_request_bytes, expected_req_bytes);
}

#[test]
fn injected_diff_fails_on_every_compared_response_field() {
    let state = WorkflowState {
        type_name: "t".to_string(),
        payload: vec![9, 8, 7],
        ..Default::default()
    };
    let base_sim = make_sim(
        "* nominal\n.control\nop\n.endc\n.end\n".to_string(),
        0,
        false,
        10,
        vec![],
        Some(vec![0.0, 0.75]),
    );
    let base_plan = make_raw_plan_response("c0", 1, Some(state.clone()));
    let base_py = make_compiled_response("c0", vec![base_sim.clone()], Some(state.clone()));

    // Baseline passes.
    run_stream_compare(
        slice::from_ref(&base_plan),
        slice::from_ref(&base_py),
        slice::from_ref(&base_py),
    )
    .expect("baseline");

    let assert_fails = |label: &str, mut_rs: Response, expected_substr: &str| {
        let err = run_stream_compare(
            slice::from_ref(&base_plan),
            slice::from_ref(&base_py),
            slice::from_ref(&mut_rs),
        )
        .expect_err(label);
        assert!(
            err.contains(expected_substr),
            "{label}: expected {expected_substr:?} in {err:?}"
        );
    };

    // Response-level diffs: id, outcome mismatch, count mismatch, Done state, Error passthrough,
    // Planned.plans non-empty, Planned.state bytes/presence, simulation count.
    let mut bad_id = base_py.clone();
    bad_id.id = "wrong".to_string();
    assert_fails("id", bad_id, "response id mismatch");

    let bad_outcome = Response {
        id: "c0".to_string(),
        outcome: Some(response::Outcome::Error("rust refused".to_string())),
        ..Default::default()
    };
    assert_fails("outcome", bad_outcome, "outcome mismatch");

    let bad_result = Response {
        id: "c0".to_string(),
        outcome: Some(response::Outcome::Result(Box::default())),
        ..Default::default()
    };
    assert_fails("result_outcome", bad_result, "outcome mismatch");

    let err_count = run_stream_compare(slice::from_ref(&base_plan), slice::from_ref(&base_py), &[])
        .unwrap_err();
    assert!(err_count.contains("response count mismatch"));

    let mut bad_state = base_py.clone();
    if let Some(response::Outcome::Planned(ref mut p)) = bad_state.outcome {
        p.state = MessageField::some(WorkflowState {
            type_name: "t".to_string(),
            payload: vec![0],
            ..Default::default()
        });
    }
    assert_fails("state_bytes", bad_state, "WorkflowState bytes differ");

    let mut missing_state = base_py.clone();
    if let Some(response::Outcome::Planned(ref mut p)) = missing_state.outcome {
        p.state = MessageField::none();
    }
    assert_fails(
        "state_missing",
        missing_state,
        "WorkflowState presence mismatch",
    );

    let mut stray_plan = base_py.clone();
    if let Some(response::Outcome::Planned(ref mut p)) = stray_plan.outcome {
        p.plans.push(Simulation::default());
    }
    assert_fails("stray_plans", stray_plan, "still holds raw plans");

    let mut extra_sim = base_py.clone();
    if let Some(response::Outcome::Planned(ref mut p)) = extra_sim.outcome {
        p.simulations.push(base_sim.clone());
    }
    assert_fails("sim_count", extra_sim, "simulation count mismatch");

    // Done & passthrough Error mutation checks.
    let done_plan = Response {
        id: "d".to_string(),
        outcome: Some(response::Outcome::Done(Box::new(state.clone()))),
        ..Default::default()
    };
    let mut bad_done = done_plan.clone();
    bad_done.outcome = Some(response::Outcome::Done(Box::new(WorkflowState {
        type_name: "other".to_string(),
        ..Default::default()
    })));
    assert!(
        run_stream_compare(
            slice::from_ref(&done_plan),
            slice::from_ref(&done_plan),
            slice::from_ref(&bad_done),
        )
        .unwrap_err()
        .contains("WorkflowState bytes differ")
    );

    let err_plan = Response {
        id: "e".to_string(),
        outcome: Some(response::Outcome::Error("orig".to_string())),
        ..Default::default()
    };
    let mut bad_err = err_plan.clone();
    bad_err.outcome = Some(response::Outcome::Error("mutated".to_string()));
    assert!(
        run_stream_compare(
            slice::from_ref(&err_plan),
            slice::from_ref(&err_plan),
            slice::from_ref(&bad_err),
        )
        .unwrap_err()
        .contains("passthrough error mismatch")
    );

    // Every PlannedSimulation / PreparedSession / StressedSession / SessionRequest field.
    let mutate_sim = |f: &dyn Fn(&mut PlannedSimulation)| -> Response {
        let mut r = base_py.clone();
        if let Some(response::Outcome::Planned(ref mut p)) = r.outcome {
            f(&mut p.simulations[0]);
        }
        r
    };

    assert_fails(
        "missing_request",
        mutate_sim(&|s| s.request = MessageField::none()),
        "missing request",
    );
    assert_fails(
        "missing_session",
        mutate_sim(&|s| s.session = MessageField::none()),
        "missing session",
    );
    assert_fails(
        "bad_digest",
        mutate_sim(&|s| s.session.get_or_insert_default().digest = "0".repeat(64)),
        "PreparedSession.digest",
    );
    assert_fails(
        "seed",
        mutate_sim(&|s| s.session.get_or_insert_default().seed = 1),
        "PreparedSession.seed mismatch",
    );
    assert_fails(
        "commands",
        mutate_sim(&|s| s.session.get_or_insert_default().commands = vec!["op".to_string()]),
        "PreparedSession.commands mismatch",
    );
    assert_fails(
        "plot_prefixes",
        mutate_sim(&|s| s.session.get_or_insert_default().plot_prefixes = vec!["ac".to_string()]),
        "PreparedSession.plot_prefixes mismatch",
    );
    assert_fails(
        "mismatch_models",
        mutate_sim(&|s| s.session.get_or_insert_default().mismatch_models = true),
        "PreparedSession.mismatch_models mismatch",
    );
    assert_fails(
        "shared",
        mutate_sim(&|s| s.session.get_or_insert_default().shared = 11),
        "PreparedSession.shared mismatch",
    );
    assert_fails(
        "seams",
        mutate_sim(&|s| s.session.get_or_insert_default().seams = vec![12]),
        "PreparedSession.seams mismatch",
    );
    assert_fails(
        "estimates",
        mutate_sim(&|s| s.session.get_or_insert_default().estimates = vec!["e".to_string()]),
        "PreparedSession.estimates mismatch",
    );
    assert_fails(
        "added",
        mutate_sim(&|s| s.session.get_or_insert_default().added = vec!["a".to_string()]),
        "PreparedSession.added mismatch",
    );
    assert_fails(
        "read_back",
        mutate_sim(&|s| {
            s.session.get_or_insert_default().read_back = "other".to_string();
            s.stressed.get_or_insert_default().read_back = "other".to_string();
        }),
        "PreparedSession.read_back mismatch",
    );
    assert_fails(
        "mosfets",
        mutate_sim(&|s| s.session.get_or_insert_default().mosfets = 99),
        "mosfets/fingers mismatch",
    );
    assert_fails(
        "fingers",
        mutate_sim(&|s| s.session.get_or_insert_default().fingers = 99),
        "mosfets/fingers mismatch",
    );
    assert_fails(
        "probes",
        mutate_sim(&|s| s.probes.push("DUT.x".to_string())),
        "PlannedSimulation.probes mismatch",
    );
    assert_fails(
        "stressed_presence",
        mutate_sim(&|s| s.stressed = MessageField::none()),
        "StressedSession presence mismatch",
    );
    assert_fails(
        "stressed_meta",
        mutate_sim(&|s| s.stressed.get_or_insert_default().mosfets = 99),
        "StressedSession metadata inconsistent",
    );
    assert_fails(
        "stressed_module_count",
        mutate_sim(&|s| s.stressed.get_or_insert_default().modules.clear()),
        "StressedSession module count mismatch",
    );
    assert_fails(
        "stressed_module_name",
        mutate_sim(&|s| s.stressed.get_or_insert_default().modules[0].module = "other".to_string()),
        "StressedSession module[0] metadata mismatch",
    );
    assert_fails(
        "stressed_module_scaled",
        mutate_sim(&|s| s.stressed.get_or_insert_default().modules[0].scaled = 1),
        "StressedSession module[0] metadata mismatch",
    );
    // Non-finite and signed-zero float bit checks.
    assert_fails(
        "neg_zero",
        mutate_sim(&|s| s.stressed.get_or_insert_default().modules[0].scales[0] = -0.0_f64),
        "bit mismatch",
    );
    for (label, val) in [
        ("nan", f64::NAN),
        ("pos_inf", f64::INFINITY),
        ("neg_inf", f64::NEG_INFINITY),
    ] {
        assert_fails(
            label,
            mutate_sim(&|s| s.stressed.get_or_insert_default().modules[0].scales[0] = val),
            "non-finite",
        );
    }

    // Non-finite scales on BOTH sides (even with identical NaN bits hitting the
    // fast path) MUST be rejected.
    for val in [
        f64::from_bits(0x7ff8_0000_0000_0001),
        f64::INFINITY,
        f64::NEG_INFINITY,
    ] {
        let sim_nf = make_sim(
            "* nominal\n.control\nop\n.endc\n.end\n".to_string(),
            0,
            false,
            0,
            vec![],
            Some(vec![val]),
        );
        let resp_nf = make_compiled_response("c0", vec![sim_nf], Some(state.clone()));
        assert!(
            run_stream_compare(
                slice::from_ref(&base_plan),
                slice::from_ref(&resp_nf),
                slice::from_ref(&resp_nf),
            )
            .unwrap_err()
            .contains("non-finite")
        );
    }

    // Extra unknown protobuf field (field 100) on PreparedSession or Response
    // MUST fail on the slow path even when all known fields match.
    let mut raw_sess_unknown = base_sim.session.as_option().unwrap().encode_to_vec();
    raw_sess_unknown.extend_from_slice(&[0xa0, 0x06, 0x01]);
    let decoded_sess_unknown =
        PreparedSession::decode_from_slice(&raw_sess_unknown).expect("decode unknown session");
    assert_fails(
        "unknown_session_field",
        mutate_sim(&|s| s.session = MessageField::some(decoded_sess_unknown.clone())),
        "canonical bytes differ",
    );
    let mut raw_resp_unknown = base_py.encode_to_vec();
    raw_resp_unknown.extend_from_slice(&[0xa0, 0x06, 0x01]);
    let decoded_resp_unknown =
        Response::decode_from_slice(&raw_resp_unknown).expect("decode unknown response");
    assert_fails(
        "unknown_response_field",
        decoded_resp_unknown,
        "envelope canonical bytes differ",
    );

    // Non-MC 1-byte deck diff with updated valid digest MUST fail.
    assert_fails(
        "non_mc_deck_diff",
        mutate_sim(&|s| {
            s.request.get_or_insert_default().deck.push(' ');
            let d = sha256_hex(&s.request.as_option().unwrap().encode_to_vec());
            s.session.get_or_insert_default().digest = d.clone();
            s.stressed.get_or_insert_default().digest = d;
        }),
        "non-MC-mismatch SessionRequest bytes differ",
    );
}

#[test]
fn decided4_mc_pairing_accepts_dealt_value_and_rejects_everything_else() {
    let (py_deck, py_shared, py_seams) = make_dealt_mc_deck("0.1", "-0.2");
    let (rs_deck, rs_shared, rs_seams) = make_dealt_mc_deck("0.123456789", "-0.23456789");
    assert_ne!(py_shared, rs_shared);
    assert_ne!(py_seams, rs_seams);

    let py_sim = make_sim(py_deck, 2, true, py_shared, py_seams, Some(vec![0.5]));
    let rs_sim = make_sim(rs_deck, 2, true, rs_shared, rs_seams, Some(vec![0.5]));
    let plan = make_raw_plan_response("mc0", 1, None);
    let py_resp = make_compiled_response("mc0", vec![py_sim], None);
    let rs_resp = make_compiled_response("mc0", vec![rs_sim.clone()], None);

    // 1. Positive Decided 4 acceptance.
    let cmp = run_stream_compare(
        slice::from_ref(&plan),
        slice::from_ref(&py_resp),
        slice::from_ref(&rs_resp),
    )
    .expect("valid Decided 4 dealt-MC value difference");
    assert_eq!(cmp.stats.planned_simulations, 1);
    assert_eq!(cmp.stats.mc_mismatch, 1);
    assert_eq!(cmp.stats.byte_identical, 0);
    assert_eq!(cmp.stats.differing_mc_sims, 1);

    let rehash = |sim: &mut PlannedSimulation| {
        let d = sha256_hex(&sim.request.as_option().unwrap().encode_to_vec());
        sim.session.get_or_insert_default().digest = d.clone();
        if let Some(st) = sim.stressed.as_option_mut() {
            st.digest = d;
        }
    };

    // 2. Rejects spiceinit change.
    let mut bad_init = rs_sim.clone();
    bad_init
        .request
        .get_or_insert_default()
        .spiceinit
        .push("set x=1".to_string());
    rehash(&mut bad_init);
    assert!(
        run_stream_compare(
            slice::from_ref(&plan),
            slice::from_ref(&py_resp),
            &[make_compiled_response("mc0", vec![bad_init], None)]
        )
        .unwrap_err()
        .contains("spiceinit mismatch")
    );

    // 3. Rejects outputs change.
    let mut bad_out = rs_sim.clone();
    bad_out.request.get_or_insert_default().outputs[0].name = "9_0.raw".to_string();
    rehash(&mut bad_out);
    assert!(
        run_stream_compare(
            slice::from_ref(&plan),
            slice::from_ref(&py_resp),
            &[make_compiled_response("mc0", vec![bad_out], None)]
        )
        .unwrap_err()
        .contains("outputs mismatch")
    );

    // 4. Rejects non-dealt deck mutation.
    let mut bad_line = rs_sim.clone();
    let d = bad_line
        .request
        .as_option()
        .unwrap()
        .deck
        .replace(".temp 27.0", ".temp 28.0");
    bad_line.request.get_or_insert_default().deck = d;
    rehash(&mut bad_line);
    assert!(
        run_stream_compare(
            slice::from_ref(&plan),
            slice::from_ref(&py_resp),
            &[make_compiled_response("mc0", vec![bad_line], None)]
        )
        .unwrap_err()
        .contains("stripped deck differs outside dealt values")
    );

    // 5. Rejects shifted shared/seams mismatch.
    let mut bad_shared = rs_sim.clone();
    bad_shared.session.get_or_insert_default().shared += 1;
    assert!(
        run_stream_compare(
            slice::from_ref(&plan),
            slice::from_ref(&py_resp),
            &[make_compiled_response("mc0", vec![bad_shared], None)]
        )
        .unwrap_err()
        .contains("normalized shared/seams mismatch")
    );

    // 6. Rejects non-finite / malformed dealt values (`nan`, `inf`, `1_000`, `1u`).
    for bad_val in ["nan", "inf", "1_000", "1u"] {
        let (bad_deck, sh, sm) = make_dealt_mc_deck(bad_val, "-0.2");
        let bad_sim = make_sim(bad_deck, 2, true, sh, sm, Some(vec![0.5]));
        assert!(
            run_stream_compare(
                slice::from_ref(&plan),
                slice::from_ref(&py_resp),
                &[make_compiled_response("mc0", vec![bad_sim], None)]
            )
            .unwrap_err()
            .contains("without positive dealt-MC eligibility"),
            "expected rejection for {bad_val}"
        );
    }

    // 7. Rejects extra unknown top-level protobuf field (field 100) on a dealt
    //    MC SessionRequest even when the dealt value change is valid and digest
    //    is recomputed.
    let mut raw_req_with_unknown = rs_sim.request.as_option().unwrap().encode_to_vec();
    // Field 100, wire type 0 (varint): tag = (100 << 3) | 0 = 800 -> [0xa0, 0x06], val = 1.
    raw_req_with_unknown.extend_from_slice(&[0xa0, 0x06, 0x01]);
    let decoded_unknown_req =
        SessionRequest::decode_from_slice(&raw_req_with_unknown).expect("decode unknown field");
    assert_eq!(decoded_unknown_req.encode_to_vec(), raw_req_with_unknown);
    let mut bad_unknown = rs_sim.clone();
    bad_unknown.request = MessageField::some(decoded_unknown_req);
    rehash(&mut bad_unknown);
    assert!(
        run_stream_compare(
            slice::from_ref(&plan),
            slice::from_ref(&py_resp),
            &[make_compiled_response("mc0", vec![bad_unknown], None)]
        )
        .unwrap_err()
        .contains("normalized SessionRequest bytes differ")
    );

    // 8. Rejects shared MC session digest split within one round (sample 1 maps
    //    D_py -> D_rs_1 while sample 2 maps D_py -> D_py).
    let plan2 = make_raw_plan_response("mc1", 1, None);
    let mut py_sim_s2 = py_resp.clone();
    py_sim_s2.id = "mc1".to_string();
    if let Some(response::Outcome::Planned(ref mut p)) = py_sim_s2.outcome {
        p.simulations[0].session.get_or_insert_default().seed = 1;
    }
    let split_err = run_stream_compare(
        &[plan.clone(), plan2],
        &[py_resp.clone(), py_sim_s2.clone()],
        &[rs_resp.clone(), py_sim_s2],
    )
    .unwrap_err();
    assert!(
        split_err.contains("Decided 4 digest bijection split"),
        "expected bijection split error, got {split_err:?}"
    );

    // 9. Rejects mismatch_models=true with seed=0.
    let mut zero_seed_py = py_resp.clone();
    let mut zero_seed_rs = rs_resp.clone();
    if let Some(response::Outcome::Planned(ref mut p)) = zero_seed_py.outcome {
        p.simulations[0].session.get_or_insert_default().seed = 0;
    }
    if let Some(response::Outcome::Planned(ref mut p)) = zero_seed_rs.outcome {
        p.simulations[0].session.get_or_insert_default().seed = 0;
    }
    assert!(
        run_stream_compare(&[plan], &[zero_seed_py], &[zero_seed_rs])
            .unwrap_err()
            .contains("non-MC-mismatch SessionRequest bytes differ")
    );
}

#[test]
fn independent_pool_coverage_catches_missing_round_or_manifest_drift() {
    let sim = make_sim(
        "* nominal\n.control\nop\n.endc\n.end\n".to_string(),
        0,
        false,
        0,
        vec![],
        Some(vec![0.0]),
    );
    let sess = sim.session.as_option().unwrap().clone();
    let stressed = sim.stressed.as_option().unwrap().clone();
    let done_state = WorkflowState {
        type_name: "s".to_string(),
        payload: vec![42],
        ..Default::default()
    };

    let inv = PreparedInvocation {
        id: "c1".to_string(),
        state: MessageField::some(done_state.clone()),
        complete: true,
        sessions: vec![sess.clone()],
        stages: 1,
        stressed: vec![stressed.clone()],
        ..Default::default()
    };
    let mut invocations = BTreeMap::new();
    invocations.insert("c1".to_string(), inv.clone());

    let required = PoolRequiredInventory {
        input_call_ids: BTreeSet::from(["c1".to_string()]),
        responses: BTreeMap::from([
            (("c1".to_string(), 0), RawExpectedOutcome::Planned(1)),
            (
                ("c1".to_string(), 1),
                RawExpectedOutcome::Done(done_state.encode_to_vec()),
            ),
        ]),
        plans: BTreeSet::from([("c1".to_string(), 0, 0)]),
    };

    let compared_sim = ComparedSim {
        py_session: sess.clone(),
        rust_digest: sess.digest.clone(),
        stressed: Some(stressed),
        differing_mc: false,
    };
    let compared = BTreeMap::from([
        (
            ("c1".to_string(), 0),
            ComparedOutcome::Planned(vec![compared_sim.clone()]),
        ),
        (
            ("c1".to_string(), 1),
            ComparedOutcome::Done(done_state.encode_to_vec()),
        ),
    ]);

    verify_pool_coverage(&invocations, &required, &compared, 1).expect("full coverage passes");

    // Missing terminal `done` round fails.
    let mut missing_done = compared.clone();
    missing_done.remove(&("c1".to_string(), 1));
    assert!(
        verify_pool_coverage(&invocations, &required, &missing_done, 1)
            .unwrap_err()
            .contains("round response coverage mismatch")
    );

    // CompileRefusal on a manifest invocation fails.
    let mut refused = compared.clone();
    refused.insert(("c1".to_string(), 0), ComparedOutcome::CompileRefusal);
    assert!(
        verify_pool_coverage(&invocations, &required, &refused, 1)
            .unwrap_err()
            .contains("planned simulation coverage mismatch")
    );

    // Non-MC rust_digest mismatch fails; Decided 4 allows distinct rust_digest
    // ONLY when mismatch_models=true, seed > 0, and differing_mc=true.
    let mut bad_digest = compared.clone();
    let mut cs_bad = compared_sim.clone();
    cs_bad.rust_digest = "e".repeat(64);
    bad_digest.insert(
        ("c1".to_string(), 0),
        ComparedOutcome::Planned(vec![cs_bad]),
    );
    assert!(
        verify_pool_coverage(&invocations, &required, &bad_digest, 1)
            .unwrap_err()
            .contains("non-MC-mismatch simulation")
    );

    let mut mc_sess = sess.clone();
    mc_sess.mismatch_models = true;
    mc_sess.seed = 2;
    let mut mc_inv = inv.clone();
    mc_inv.sessions[0] = mc_sess.clone();
    mc_inv.stressed[0].mismatch_models = true;
    let mut mc_invs = BTreeMap::new();
    mc_invs.insert("c1".to_string(), mc_inv);
    let mut mc_stressed = inv.stressed[0].clone();
    mc_stressed.mismatch_models = true;
    let mut diff_mc = compared.clone();
    let cs_mc = ComparedSim {
        py_session: mc_sess,
        rust_digest: "e".repeat(64),
        stressed: Some(mc_stressed),
        differing_mc: true,
    };
    diff_mc.insert(("c1".to_string(), 0), ComparedOutcome::Planned(vec![cs_mc]));
    verify_pool_coverage(&mc_invs, &required, &diff_mc, 1)
        .expect("differing_mc allows distinct rust_digest on MC mismatch session");

    // Manifest StressedSession scale bit drift (-0.0 vs 0.0) fails.
    let mut bad_inv = inv;
    bad_inv.stressed[0].modules[0].scales[0] = -0.0;
    let mut bad_invs = BTreeMap::new();
    bad_invs.insert("c1".to_string(), bad_inv);
    assert!(
        verify_pool_coverage(&bad_invs, &required, &compared, 1)
            .unwrap_err()
            .contains("bit mismatch")
    );
}

#[test]
fn cli_validation_rejects_bad_subcommands_and_flags() {
    let os = |s: &[&str]| s.iter().map(OsString::from).collect::<Vec<_>>();
    assert!(parse_args(&os(&[])).is_err());
    assert!(parse_args(&os(&["bogus"])).is_err());
    assert!(parse_args(&os(&["pair", "--plans=a"])).is_err());
    assert!(
        parse_args(&os(&[
            "pair",
            "--plans=a",
            "--python=b",
            "--rust=c",
            "--extra=d"
        ]))
        .is_err()
    );
    assert!(
        parse_args(&os(&[
            "pool",
            "--compile-python=a",
            "--compile-rust=b",
            "--cell-devices=c",
            "--manifest=d",
            "--stages=0",
            "--empty-pool"
        ]))
        .is_err()
    );
    assert!(
        parse_args(&os(&[
            "pool",
            "--compile-python=a",
            "--compile-rust=b",
            "--cell-devices=c",
            "--manifest=d",
            "--stages=1",
            "--empty-pool",
            "--expected-type=t"
        ]))
        .is_err()
    );
    assert!(
        parse_args(&os(&[
            "pool",
            "--compile-python=a",
            "--compile-rust=b",
            "--cell-devices=c",
            "--manifest=d",
            "--stages=1",
            "--print-rust-digests=yes",
            "--empty-pool"
        ]))
        .is_err()
    );
    assert!(
        parse_args(&os(&[
            "pool",
            "--compile-python=a",
            "--compile-rust=b",
            "--cell-devices=c",
            "--manifest=d",
            "--stages=1",
            "--print-rust-digests",
            "--empty-pool"
        ]))
        .is_ok()
    );
}

#[test]
fn hashing_stream_matches_exact_file_length_and_sha256() {
    let tmp = TempDirGuard::new("hashing_stream").expect("tempdir");
    let plans_path = tmp.path().join("plans.binpb");
    let py_path = tmp.path().join("py.binpb");
    let rs_path = tmp.path().join("rs.binpb");

    let sim = make_sim(
        "* nominal\n.control\nop\n.endc\n.end\n".to_string(),
        0,
        false,
        0,
        vec![],
        None,
    );
    let plan = make_raw_plan_response("c0", 1, None);
    let compiled = make_compiled_response("c0", vec![sim], None);
    let plans_bytes = Responses {
        responses: vec![plan],
        ..Default::default()
    }
    .encode_to_vec();
    let compiled_bytes = Responses {
        responses: vec![compiled],
        ..Default::default()
    }
    .encode_to_vec();

    fs::write(&plans_path, &plans_bytes).expect("write plans");
    fs::write(&py_path, &compiled_bytes).expect("write py");
    fs::write(&rs_path, &compiled_bytes).expect("write rs");

    let (round, rs_len, rs_sha) =
        compare_response_files(&plans_path, &py_path, &rs_path, "hash_check")
            .expect("compare_response_files");
    assert_eq!(round.stats.responses, 1);
    assert_eq!(rs_len, compiled_bytes.len() as u64);
    assert_eq!(rs_sha, sha256_hex(&compiled_bytes));
}
