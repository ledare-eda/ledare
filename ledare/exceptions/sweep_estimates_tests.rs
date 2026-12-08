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
    EffectiveEstimateOverride, EffectiveInputs, EffectiveTransientFigure, EstimateReasons,
    ExtractedEstimateDecline, ExtractedEstimateFigure, ExtractedEstimateOverride, TakenEstimate,
    TakenEstimates,
};

use super::{effective_inputs, file_problem, own, reasons, run, taken, unapplied};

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
    let out_own = dir.join("own.binpb");
    run(&[
        format!("--sweep={SWEEP}"),
        "--pdk=gf180mcuD".to_owned(),
        format!("--exceptions={}", exceptions.display()),
        format!("--own={}", out_own.display()),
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

    // The sweep's own, apart from the block's, which its record names.
    let mine = TakenEstimates::decode_from_slice(&fs::read(&out_own).unwrap()).unwrap();
    assert_eq!(mine.declined, vec!["estimated_diffusion_stress"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_sweeps_own_of_every_kind() {
    let found = own(&[
        TakenEstimates {
            declined: vec!["b".to_owned()],
            overridden: vec![taken_estimate("d", 4.0)],
            ..Default::default()
        },
        TakenEstimates {
            declined: vec!["a".to_owned()],
            overridden: vec![taken_estimate("c", 3.0)],
            ..Default::default()
        },
    ]);
    assert_eq!(found.declined, vec!["a", "b"]);
    assert_eq!(
        found
            .overridden
            .iter()
            .map(|found| found.estimate.as_str())
            .collect::<Vec<_>>(),
        vec!["c", "d"]
    );
}

#[test]
fn a_checks_figure_is_refused() {
    // The estimates of a check's figure, which no `TakenEstimates` holds, on
    // the sweep's process; not one of another process's.
    let text = "target: \"pair\"\n\
                estimate_decline { estimate: \"estimated_resistor_mismatch\" why: \"a\" }\n\
                estimate_decline { estimate: \"estimated_hot_carriers\" why: \"b\" }\n\
                estimate_override { pdk: \"gf180mcuD\" estimate: \"estimated_tap_contacts\" value: 5 why: \"c\" }\n\
                estimate_override { pdk: \"sky130A\" estimate: \"estimated_well_bias\" value: 1 why: \"d\" }\n";
    let applied = ["estimated_resistor_mismatch".to_owned()]
        .into_iter()
        .collect();
    assert_eq!(
        unapplied(text, "gf180mcuD", &applied),
        vec!["estimated_hot_carriers", "estimated_tap_contacts"]
    );

    // And the merge refuses the file, naming the sweep, writing nothing.
    let dir = directory("figure");
    let exceptions = dir.join("pair_exceptions.txtpb");
    fs::write(
        &exceptions,
        "target: \"pair\"\nestimate_decline { estimate: \"estimated_hot_carriers\" why: \"b\" }\n",
    )
    .unwrap();
    let empty = dir.join("empty.binpb");
    fs::write(&empty, b"").unwrap();
    let out = dir.join("out.binpb");
    let out_own = dir.join("own.binpb");
    let refused = run(&[
        format!("--sweep={SWEEP}"),
        "--pdk=gf180mcuD".to_owned(),
        format!("--exceptions={}", exceptions.display()),
        format!("--own={}", out_own.display()),
        format!(
            "--estimates=mismatch|{}|{}|{}",
            empty.display(),
            empty.display(),
            out.display()
        ),
    ])
    .expect_err("refused");
    assert!(
        refused.starts_with(&format!(
            "{SWEEP}: its exceptions file, {}, declines or overrides estimated_hot_carriers on \
             gf180mcuD, the PDK package's estimates of a check's figure",
            exceptions.display()
        )),
        "{refused}"
    );
    assert!(!out.exists() && !out_own.exists());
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
             sweep's states what its variants take of the PDK package's estimates alone, \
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
        "--pdk=gf180mcuD".to_owned(),
        format!("--exceptions={}", exceptions.display()),
        format!("--own={}", dir.join("own.binpb").display()),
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

#[test]
fn effective_inputs_merges_sweep_over_block_and_keeps_transients_and_empty_unchecked() {
    let block = EffectiveInputs {
        declined: vec!["a_declined".to_owned(), "c_declined".to_owned()],
        overridden: vec![
            EffectiveEstimateOverride {
                estimate: "b_overridden".to_owned(),
                figures: vec![ExtractedEstimateFigure {
                    name: String::new(),
                    value: 2.0,
                    ..Default::default()
                }],
                ..Default::default()
            },
            EffectiveEstimateOverride {
                estimate: "d_overridden".to_owned(),
                figures: vec![ExtractedEstimateFigure {
                    name: String::new(),
                    value: 4.0,
                    ..Default::default()
                }],
                ..Default::default()
            },
            EffectiveEstimateOverride {
                estimate: "e_named".to_owned(),
                figures: vec![
                    ExtractedEstimateFigure {
                        name: "thick_oxide: pmos".to_owned(),
                        value: 3.5,
                        ..Default::default()
                    },
                    ExtractedEstimateFigure {
                        name: "core: pmos".to_owned(),
                        value: 2.45,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        ],
        transient_figures: vec![
            EffectiveTransientFigure {
                device_class: "thick_oxide".to_owned(),
                peak: 1.15,
                duty: 0.02,
                ..Default::default()
            },
            EffectiveTransientFigure {
                device_class: "core".to_owned(),
                peak: 1.1,
                duty: 0.05,
                ..Default::default()
            },
        ],
        unchecked: vec!["drops".to_owned()],
        ..Default::default()
    };
    let swept = EffectiveInputs {
        declined: vec!["d_overridden".to_owned()],
        overridden: vec![
            EffectiveEstimateOverride {
                estimate: "a_declined".to_owned(),
                figures: vec![ExtractedEstimateFigure {
                    name: String::new(),
                    value: 1.5,
                    ..Default::default()
                }],
                ..Default::default()
            },
            EffectiveEstimateOverride {
                estimate: "b_overridden".to_owned(),
                figures: vec![ExtractedEstimateFigure {
                    name: String::new(),
                    value: 2.5,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let merged = effective_inputs(&block, &swept);
    assert_eq!(merged.declined, vec!["c_declined", "d_overridden"]);
    let overrides: Vec<(&str, Vec<(&str, f64)>)> = merged
        .overridden
        .iter()
        .map(|o| {
            (
                o.estimate.as_str(),
                o.figures
                    .iter()
                    .map(|f| (f.name.as_str(), f.value))
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        overrides,
        vec![
            ("a_declined", vec![("", 1.5)]),
            ("b_overridden", vec![("", 2.5)]),
            (
                "e_named",
                vec![("core: pmos", 2.45), ("thick_oxide: pmos", 3.5)],
            ),
        ]
    );
    let transients: Vec<(&str, f64, f64)> = merged
        .transient_figures
        .iter()
        .map(|t| (t.device_class.as_str(), t.peak, t.duty))
        .collect();
    assert_eq!(
        transients,
        vec![("core", 1.1, 0.05), ("thick_oxide", 1.15, 0.02)]
    );
    assert!(merged.unchecked.is_empty());

    // Empty block + empty sweep encodes to 0 bytes.
    let empty = effective_inputs(&EffectiveInputs::default(), &EffectiveInputs::default());
    assert!(empty.encode_to_vec().is_empty());
}

#[test]
fn run_writes_merged_effective_inputs_file() {
    let dir = directory("effective_inputs");
    let exceptions = dir.join("pair_exceptions.txtpb");
    fs::write(
        &exceptions,
        "target: \"pair\"\n\
         estimate_decline { estimate: \"estimated_diffusion_stress\" why: \"what it moves\" }\n",
    )
    .unwrap();
    let block_est = dir.join("block_est.binpb");
    fs::write(&block_est, b"").unwrap();
    let swept_est = dir.join("swept_est.binpb");
    fs::write(
        &swept_est,
        TakenEstimates {
            declined: vec!["estimated_diffusion_stress".to_owned()],
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();
    let block_eff = dir.join("block_eff.binpb");
    fs::write(
        &block_eff,
        EffectiveInputs {
            overridden: vec![EffectiveEstimateOverride {
                estimate: "estimated_forward_bias".to_owned(),
                figures: vec![ExtractedEstimateFigure {
                    name: "core: pmos".to_owned(),
                    value: 0.55,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            transient_figures: vec![EffectiveTransientFigure {
                device_class: "core".to_owned(),
                peak: 1.2,
                duty: 0.04,
                ..Default::default()
            }],
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();
    let swept_eff = dir.join("swept_eff.binpb");
    fs::write(
        &swept_eff,
        EffectiveInputs {
            declined: vec!["estimated_diffusion_stress".to_owned()],
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();
    let out_est = dir.join("out_est.binpb");
    let out_own = dir.join("out_own.binpb");
    let out_eff = dir.join("out_eff.binpb");
    run(&[
        format!("--sweep={SWEEP}"),
        "--pdk=gf180mcuD".to_owned(),
        format!("--exceptions={}", exceptions.display()),
        format!("--own={}", out_own.display()),
        format!(
            "--estimates=stress|{}|{}|{}",
            block_est.display(),
            swept_est.display(),
            out_est.display()
        ),
        format!(
            "--effective-inputs={}|{}|{}",
            block_eff.display(),
            swept_eff.display(),
            out_eff.display()
        ),
    ])
    .expect("the merge runs");
    let merged = EffectiveInputs::decode_from_slice(&fs::read(&out_eff).unwrap()).unwrap();
    assert_eq!(merged.declined, vec!["estimated_diffusion_stress"]);
    assert_eq!(merged.overridden.len(), 1);
    assert_eq!(merged.overridden[0].estimate, "estimated_forward_bias");
    assert_eq!(merged.transient_figures.len(), 1);
    assert_eq!(merged.transient_figures[0].device_class, "core");
    assert!(merged.unchecked.is_empty());
    let _ = fs::remove_dir_all(&dir);
}
