// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a sweep's variants take of Ledare's estimates (`sweep_estimates`): the
//! block's, each estimate that the sweep declines or overrides in place of the
//! block's, sorted by name, its reason naming the sweep; and a sweep's
//! exceptions file that states anything else, refused.

use std::fs;
use std::path::PathBuf;

use buffa::Message;
use exceptions_rust_proto::ledare::{
    EstimateReasons, ExtractedEstimateDecline, ExtractedEstimateFigure, ExtractedEstimateOverride,
    TakenEstimate, TakenEstimates,
};

use super::{file_problem, reasons, run, taken};

const SWEEP: &str = "@@//scratch/sweeps:pair";

fn directory(tag: &str) -> PathBuf {
    let found = std::env::temp_dir().join(format!(
        "ledare_sweep_estimates_test_{}_{tag}",
        std::process::id()
    ));
    fs::create_dir_all(&found).expect("create the test's directory");
    found
}

fn taken_estimate(estimate: &str, value: f64) -> TakenEstimate {
    TakenEstimate {
        estimate: estimate.to_owned(),
        value,
        ..Default::default()
    }
}

fn decline(estimate: &str, why: &str) -> ExtractedEstimateDecline {
    ExtractedEstimateDecline {
        estimate: estimate.to_owned(),
        why: why.to_owned(),
        ..Default::default()
    }
}

#[test]
fn the_sweeps_take_the_place_of_the_blocks() {
    let block = TakenEstimates {
        declined: vec!["a_declined".to_owned(), "c_declined".to_owned()],
        overridden: vec![
            taken_estimate("b_overridden", 2.0),
            taken_estimate("d_overridden", 4.0),
        ],
        ..Default::default()
    };
    // The sweep overrides what the block declines, and declines what it
    // overrides; the block's others stand.
    let swept = TakenEstimates {
        declined: vec!["d_overridden".to_owned()],
        overridden: vec![taken_estimate("a_declined", 1.5)],
        ..Default::default()
    };
    let merged = taken(&block, &swept);
    assert_eq!(merged.declined, vec!["c_declined", "d_overridden"]);
    assert_eq!(
        merged
            .overridden
            .iter()
            .map(|found| (found.estimate.as_str(), found.value))
            .collect::<Vec<_>>(),
        vec![("a_declined", 1.5), ("b_overridden", 2.0)]
    );

    // Neither takes anything: the empty message, as an extraction of no file
    // writes it.
    let empty = taken(&TakenEstimates::default(), &TakenEstimates::default());
    assert!(empty.encode_to_vec().is_empty());
}

#[test]
fn the_sweeps_reasons_name_it() {
    let block = EstimateReasons {
        declined: vec![decline("x", "block's x")],
        overridden: vec![ExtractedEstimateOverride {
            estimate: "y".to_owned(),
            why: "block's y".to_owned(),
            figures: vec![ExtractedEstimateFigure {
                name: "core: pmos".to_owned(),
                value: 2.0,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let swept = EstimateReasons {
        declined: vec![decline("y", "what it moves")],
        ..Default::default()
    };
    let merged = reasons(&block, &swept, SWEEP);
    assert_eq!(
        merged
            .declined
            .iter()
            .map(|found| (found.estimate.as_str(), found.why.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("x", "block's x"),
            ("y", &*format!("the sweep {SWEEP}: what it moves")),
        ]
    );
    assert!(merged.overridden.is_empty());
}

#[test]
fn it_writes_each_file() {
    let dir = directory("run");
    let exceptions = dir.join("pair_exceptions.txtpb");
    fs::write(
        &exceptions,
        "target: \"pair\"\n\
         estimate_decline { estimate: \"estimated_diffusion_stress\" why: \"what it moves\" }\n",
    )
    .unwrap();
    let block = dir.join("block.binpb");
    fs::write(
        &block,
        TakenEstimates {
            declined: vec!["estimated_resistor_mismatch".to_owned()],
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();
    let swept = dir.join("swept.binpb");
    fs::write(
        &swept,
        TakenEstimates {
            declined: vec!["estimated_diffusion_stress".to_owned()],
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();
    let swept_reasons = dir.join("reasons.binpb");
    fs::write(
        &swept_reasons,
        EstimateReasons {
            declined: vec![decline("estimated_diffusion_stress", "what it moves")],
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();
    let out = dir.join("out.binpb");
    let out_reasons = dir.join("out_reasons.binpb");
    run(&[
        format!("--sweep={SWEEP}"),
        format!("--exceptions={}", exceptions.display()),
        format!(
            "--estimates=stress|{}|{}|{}",
            block.display(),
            swept.display(),
            out.display()
        ),
        // A block without an exceptions file has no files of reasons.
        format!(
            "--reasons=spec||{}|{}",
            swept_reasons.display(),
            out_reasons.display()
        ),
    ])
    .expect("the merge runs");
    let merged = TakenEstimates::decode_from_slice(&fs::read(&out).unwrap()).unwrap();
    assert_eq!(
        merged.declined,
        vec!["estimated_diffusion_stress", "estimated_resistor_mismatch"]
    );
    let merged = EstimateReasons::decode_from_slice(&fs::read(&out_reasons).unwrap()).unwrap();
    assert_eq!(
        merged
            .declined
            .iter()
            .map(|found| found.why.as_str())
            .collect::<Vec<_>>(),
        vec![&*format!("the sweep {SWEEP}: what it moves")]
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_sweeps_file_states_estimates_alone() {
    let path = PathBuf::from("pair_exceptions.txtpb");
    assert_eq!(
        file_problem(
            &path,
            "target: \"pair\"\n\
             estimate_decline { estimate: \"estimated_diffusion_stress\" why: \"what it moves\" }\n",
            SWEEP,
        ),
        None
    );

    // A shortfall's listing, which no sweep's variant takes.
    let problem = file_problem(
        &path,
        "target: \"pair\"\nknown_violation { check: \"drc\" why: \"...\" }\n",
        SWEEP,
    )
    .expect("refused");
    assert_eq!(
        problem,
        format!(
            "{SWEEP}: its exceptions file, pair_exceptions.txtpb, has known_violation, but a \
             sweep's states what its variants take of Ledare's estimates alone, \
             `estimate_decline` and `estimate_override`: a sweep's variant lists no shortfalls \
             of its own"
        )
    );

    // And nothing is written of a refused file.
    let dir = directory("refused");
    let exceptions = dir.join("pair_exceptions.txtpb");
    fs::write(
        &exceptions,
        "target: \"pair\"\nunchecked { check: \"electromigration\" why: \"...\" }\n",
    )
    .unwrap();
    let out = dir.join("out.binpb");
    let refused = run(&[
        format!("--sweep={SWEEP}"),
        format!("--exceptions={}", exceptions.display()),
        format!(
            "--estimates=stress||{}|{}",
            exceptions.display(),
            out.display()
        ),
    ])
    .expect_err("refused");
    assert!(
        refused.contains("has unchecked, but a sweep's states"),
        "{refused}"
    );
    assert!(!out.exists());
    let _ = fs::remove_dir_all(&dir);
}
