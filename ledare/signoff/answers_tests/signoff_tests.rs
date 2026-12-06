// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off test as answers_reading.py's `check_signoff` ran it: what
//! fails it, what the target takes of Ledare's estimates applied after the
//! report is written to the outputs, and its words of each. Its words, and
//! every other case, are held to answers_reading.py's by the parity probe
//! of the block's sign-off tests and mutations of them.

use std::path::PathBuf;

use buffa::Message;
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use exceptions_rust_proto::ledare::{
    CheckExceptions, EstimateReasons, ExtractedEstimateDecline, ExtractedEstimateFigure,
    ExtractedEstimateOverride, ExtractedItem,
};
use report_rust_proto::ledare::SignoffFinding;

use super::*;

/// A new directory of the test's own, in Bazel's TEST_TMPDIR.
fn directory(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let made = root.join(name);
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(&made).unwrap();
    made
}

/// The test of `report`, on the PDK `toy`, of `extra` arguments, its
/// runfiles of `at`'s manifest alone, with the sign-off tool's configuration
/// of no answer: its verdict, what it printed, and the report it wrote to its
/// outputs.
fn judged(
    at: &Path,
    report: &SignoffReport,
    extra: &[&str],
) -> (Result<bool, Raised>, String, Option<Vec<u8>>) {
    judged_by(at, report, &SignoffToolConfig::default(), extra)
}

/// `judged`, with the sign-off tool's configuration `config`.
fn judged_by(
    at: &Path,
    report: &SignoffReport,
    config: &SignoffToolConfig,
    extra: &[&str],
) -> (Result<bool, Raised>, String, Option<Vec<u8>>) {
    let write = |name: &str, bytes: Vec<u8>| {
        std::fs::write(at.join(name), bytes).unwrap();
        format!("{} {}\n", name.replace('-', "/"), at.join(name).display())
    };
    let manifest = [
        write(
            "_main-pdks-toy-signoff_tool_config.binpb",
            config.encode_to_vec(),
        ),
        write("_main-report.binpb", report.encode_to_vec()),
    ]
    .concat();
    std::fs::write(at.join("MANIFEST"), manifest).unwrap();
    let mut argv: Vec<String> = vec![
        "signoff".into(),
        "--report=_main/report.binpb".into(),
        "--config=_main/pdks/toy/signoff_tool_config.binpb".into(),
    ];
    argv.extend(extra.iter().map(|arg| arg.to_string()));
    let args = tests_program::command::parse(crate::PROG, crate::ANSWERS, &argv).unwrap();
    let outputs = at.join("outputs");
    let _ = std::fs::remove_dir_all(&outputs);
    std::fs::create_dir_all(&outputs).unwrap();
    // SAFETY: the tests run on one thread, which alone reads the
    // environment.
    unsafe {
        std::env::set_var("RUNFILES_MANIFEST_FILE", at.join("MANIFEST"));
        std::env::remove_var("RUNFILES_DIR");
    }
    let mut out = Vec::new();
    let judged = signoff(&args, &outputs, &mut out);
    let written = std::fs::read(outputs.join("signoff_report.txtpb")).ok();
    (judged, String::from_utf8(out).unwrap(), written)
}

/// The argument of a file in `at`, `name`, of what the target takes of
/// Ledare's estimates on the toy PDK, as its extraction writes it: each of
/// `declined` with why, and each of `overridden` with why and its one
/// figure.
fn estimates(
    at: &Path,
    name: &str,
    declined: &[(&str, &str)],
    overridden: &[(&str, &str, f64)],
) -> String {
    let path = at.join(name);
    let reasons = EstimateReasons {
        declined: declined
            .iter()
            .map(|&(estimate, why)| ExtractedEstimateDecline {
                estimate: estimate.into(),
                why: why.into(),
                ..Default::default()
            })
            .collect(),
        overridden: overridden
            .iter()
            .map(|&(estimate, why, value)| ExtractedEstimateOverride {
                estimate: estimate.into(),
                why: why.into(),
                figures: vec![ExtractedEstimateFigure {
                    name: String::new(),
                    value,
                    ..Default::default()
                }],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    std::fs::write(&path, reasons.encode_to_vec()).unwrap();
    format!("--estimates=toy|{}", path.display())
}

/// A finding of the tap distance, over its figure where `over` is.
fn finding(item: &str, over: bool, estimate: &str) -> SignoffFinding {
    SignoffFinding {
        hazard: "tap_distance".into(),
        item: item.into(),
        value: if over { 7.0 } else { 5.0 },
        limit: 6.0,
        ratio: if over { 7.0 / 6.0 } else { 5.0 / 6.0 },
        unit: "um".into(),
        estimate: estimate.into(),
        ..Default::default()
    }
}

/// A report of the toy PDK, of `findings`, its checks of the tap distance,
/// with an estimate `e` that its check held where `estimated` is.
fn report_of(findings: Vec<SignoffFinding>, estimated: bool) -> SignoffReport {
    SignoffReport {
        cell: "cell".into(),
        pdk: "toy".into(),
        findings,
        checked: vec!["tap_distance".into()],
        estimated: if estimated {
            vec![EstimatedFigure {
                hazard: "tap_distance".into(),
                figure: "6 um".into(),
                estimate: "e".into(),
                held: 1,
                ..Default::default()
            }]
        } else {
            Vec::new()
        },
        ..Default::default()
    }
}

/// A finding over its figure fails the test, under its heading; one
/// within it passes; and the report written to the outputs is the
/// action's, before what the target takes is applied.
#[test]
fn a_finding_over_its_figure_fails() {
    let at = directory("signoff_fails");
    let (verdict, said, written) =
        judged(&at, &report_of(vec![finding("M1", true, "")], false), &[]);
    assert_eq!(verdict, Ok(false), "{said}");
    assert!(said.starts_with("Report: "), "{said}");
    assert!(said.contains("\nThe sign-off check fails:\n  "), "{said}");
    assert!(
        String::from_utf8(written.unwrap())
            .unwrap()
            .contains("item: \"M1\"")
    );
    let (verdict, said, _) = judged(&at, &report_of(vec![finding("M1", false, "")], false), &[]);
    assert_eq!(verdict, Ok(true), "{said}");
    assert!(!said.contains("check fails"), "{said}");
}

/// What the target takes of the estimates applied: a hazard whose estimate
/// it declines has its findings dropped, so a finding over its figure
/// fails nothing, and its estimate is printed with the decline; the report
/// written is still the action's, with the finding.
#[test]
fn a_declined_estimate_drops_its_findings() {
    let at = directory("signoff_declined");
    let report = report_of(vec![finding("M1", true, "e")], true);
    let declined = estimates(&at, "declined.binpb", &[("e", "the block's")], &[]);
    let (verdict, said, written) = judged(&at, &report, &[&declined]);
    assert_eq!(verdict, Ok(true), "{said}");
    // The summary's hazard declined, and the estimate's line with why.
    assert!(
        said.lines().any(|line| line == "  tap_distance: declined"),
        "{said}"
    );
    assert!(said.contains("; declined: the block's"), "{said}");
    assert!(
        String::from_utf8(written.unwrap())
            .unwrap()
            .contains("item: \"M1\"")
    );
    // Not declined, the same finding fails.
    let (verdict, said, _) = judged(&at, &report, &[]);
    assert_eq!(verdict, Ok(false), "{said}");
}

/// A decline of an estimate that no check held is refused, a problem of
/// what the target takes, before those of what it lists.
#[test]
fn a_decline_of_nothing_held_is_a_problem() {
    let at = directory("signoff_stale");
    let declined = estimates(&at, "stale.binpb", &[("nothing", "why")], &[]);
    let (verdict, said, _) = judged(&at, &report_of(Vec::new(), false), &[&declined]);
    assert_eq!(verdict, Ok(false), "{said}");
    assert!(said.contains("nothing"), "{said}");
}

/// An estimate that the target gives its own figure for: its findings held
/// to that figure, and its estimated figure printed with it, in the unit of
/// the estimate's findings.
#[test]
fn an_override_holds_to_its_own_figure_in_its_unit() {
    let at = directory("signoff_override");
    let report = report_of(vec![finding("M1", true, "e")], true);
    let overridden = estimates(&at, "overridden.binpb", &[], &[("e", "ours", 8.0)]);
    let (verdict, said, _) = judged(&at, &report, &[&overridden]);
    assert_eq!(verdict, Ok(true), "{said}");
    assert!(said.contains("; its own figure, 8 um: ours"), "{said}");
}

/// What the target lists under a hazard accepts its item's finding, so a
/// finding over its figure fails nothing.
#[test]
fn a_listed_finding_passes() {
    let at = directory("signoff_listed");
    let listing = CheckExceptions {
        check: "tap_distance".into(),
        items: vec![ExtractedItem {
            name: "M1".into(),
            why: "known".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    std::fs::write(at.join("_main-listing.binpb"), listing.encode_to_vec()).unwrap();
    let listed = format!(
        "--listed=tap_distance|{}",
        at.join("_main-listing.binpb").display()
    );
    let report = report_of(vec![finding("M1", true, "")], false);
    let (verdict, said, _) = judged(&at, &report, &[&listed]);
    assert_eq!(verdict, Ok(true), "{said}");
}

/// The whole report's test, which reads no PDK list, names the part of the
/// exceptions file that lists an unlisted item by whether the tool's
/// configuration states its hazard a guideline: `guideline_declines` of the
/// well bias, which it states one, and `known_violations` of the tap
/// distance, which it doesn't.
#[test]
fn the_whole_report_s_parts_are_the_configuration_s() {
    let at = directory("signoff_parts");
    let config = SignoffToolConfig {
        well_bias: buffa::MessageField::some(signoff_rust_proto::ledare::WellBias {
            source: "toy's rules".into(),
            guideline: true,
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut report = report_of(vec![finding("M1", true, "")], false);
    report.checked.push("well_bias".into());
    report.findings.push(SignoffFinding {
        hazard: "well_bias".into(),
        item: "M4".into(),
        ..Default::default()
    });
    let (verdict, said, _) = judged_by(&at, &report, &config, &[]);
    assert_eq!(verdict, Ok(false), "{said}");
    let (_, failures) = said
        .split_once("\nThe sign-off check fails:\n")
        .unwrap_or_else(|| panic!("{said}"));
    assert!(
        failures.contains(
            "tap_distance: M1: 7.000 um, 1.17 of 6 um, which known_violations doesn't list on toy"
        ),
        "{said}"
    );
    assert!(
        failures.contains(
            "well_bias: M4: breaks the rule, which guideline_declines doesn't list on toy"
        ),
        "{said}"
    );
}

/// The program runs the sign-off test of its `signoff` command, through its
/// command line, its stdout the test's.
#[test]
fn the_program_runs_the_signoff_test() {
    let at = directory("signoff_program");
    let report = report_of(vec![finding("M1", true, "")], false);
    // The runfiles of the test's manifest, as `judged` writes them.
    let _ = judged(&at, &report, &[]);
    let outputs = at.join("program_outputs");
    std::fs::create_dir_all(&outputs).unwrap();
    // SAFETY: the tests run on one thread, which alone reads the
    // environment.
    unsafe { std::env::set_var("TEST_UNDECLARED_OUTPUTS_DIR", &outputs) };
    let argv: Vec<std::ffi::OsString> = [
        "signoff",
        "--report=_main/report.binpb",
        "--config=_main/pdks/toy/signoff_tool_config.binpb",
    ]
    .iter()
    .map(Into::into)
    .collect();
    let ended = crate::run(&argv);
    let said = String::from_utf8(ended.stdout).unwrap();
    assert_eq!(ended.status, 1, "{said}");
    assert!(said.contains("\nSign-off of cell on toy:\n"), "{said}");
    assert!(outputs.join("signoff_report.txtpb").exists());
}

/// An override of the figure of nought: `apply_taken`'s ZeroDivisionError,
/// raised after the report is written to the outputs as the action wrote
/// it, its limit and ratio the action's, as the Python wrote it before it
/// raised.
#[test]
fn the_report_is_written_before_what_is_taken_raises() {
    let at = directory("signoff_zero");
    let report = report_of(vec![finding("M1", true, "e")], true);
    let overridden = estimates(&at, "zero.binpb", &[], &[("e", "ours", 0.0)]);
    let (verdict, said, written) = judged(&at, &report, &[&overridden]);
    assert_eq!(verdict.unwrap_err().class, "ZeroDivisionError", "{said}");
    let written = String::from_utf8(written.expect("written")).unwrap();
    assert!(written.contains("limit: 6"), "{written}");
    assert!(
        written.contains(&format!("ratio: {}", 7.0_f64 / 6.0)),
        "{written}"
    );
}
