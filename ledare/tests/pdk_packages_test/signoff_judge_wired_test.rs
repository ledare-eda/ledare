// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! End-to-end test (step 2.8) of the wired `<block>_<pdk>_signoff` judge on
//! `omitted_hazard_block` (whose `PdkList` omits `tap_distance` and
//! `routing_over_resistors`, and has 9 unimplemented entries and 9 opted-out
//! pool checks): verifies JUnit XML outcomes (including Decision 27 for
//! unimplemented entries) and `--test_filter` (`drc`, `-drc`, and `nonesuch`
//! per Decision 22).

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use buffa::Message;
use exceptions_rust_proto::ledare::{ExtractedGuideline, GuidelineDeclines, GuidelineOutput};
use runfiles::{Runfiles, rlocation};

fn runfile_path(rlocation_path: &str) -> PathBuf {
    let rf = Runfiles::create().expect("create runfiles");
    rlocation!(rf, rlocation_path).expect("resolve runfile path")
}

type Outcomes = BTreeMap<String, (&'static str, Option<String>)>;

fn run_judge_with_args(
    tag: &str,
    args_arg: &str,
    filter: Option<&str>,
) -> (i32, String, String, Outcomes) {
    let judge_rloc = std::env::var("JUDGE_BIN").expect("missing JUDGE_BIN");
    let judge_bin = runfile_path(&judge_rloc);
    let root = std::env::var("RUNFILES_DIR")
        .or_else(|_| std::env::var("TEST_SRCDIR"))
        .expect("runfiles root");
    let tmp = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let work = tmp.join(format!("signoff_judge_wired_{tag}"));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).unwrap();
    let xml_path = work.join("test.xml");
    let outputs_dir = work.join("outputs");
    fs::create_dir_all(&outputs_dir).unwrap();

    let mut cmd = Command::new(&judge_bin);
    cmd.arg(args_arg)
        .env("RUNFILES_DIR", &root)
        .env("XML_OUTPUT_FILE", &xml_path)
        .env("TEST_UNDECLARED_OUTPUTS_DIR", &outputs_dir);
    match filter {
        Some(expr) => {
            cmd.env("TESTBRIDGE_TEST_ONLY", expr);
        }
        None => {
            cmd.env_remove("TESTBRIDGE_TEST_ONLY");
        }
    }
    let out = cmd.output().expect("run signoff judge");
    let code = out.status.code().unwrap_or(-1);
    let stdout = String::from_utf8(out.stdout).expect("UTF-8 stdout");
    let stderr = String::from_utf8(out.stderr).expect("UTF-8 stderr");

    let xml = fs::read_to_string(&xml_path).expect("read test.xml");
    let doc = roxmltree::Document::parse(&xml).expect("parse JUnit XML");
    let suite = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name("testsuite"))
        .expect("testsuite");
    let mut outcomes = BTreeMap::new();
    for tc in suite.children().filter(|n| n.has_tag_name("testcase")) {
        let name = tc.attribute("name").unwrap().to_owned();
        let entry = if let Some(f) = tc.children().find(|n| n.has_tag_name("failure")) {
            ("failure", f.attribute("message").map(str::to_owned))
        } else if let Some(e) = tc.children().find(|n| n.has_tag_name("error")) {
            ("error", e.attribute("message").map(str::to_owned))
        } else if let Some(s) = tc.children().find(|n| n.has_tag_name("skipped")) {
            ("skipped", s.attribute("message").map(str::to_owned))
        } else {
            ("passed", None)
        };
        assert!(
            outcomes.insert(name.clone(), entry).is_none(),
            "duplicate {name}"
        );
    }
    (code, stdout, stderr, outcomes)
}

fn run_wired_judge(tag: &str, filter: Option<&str>) -> (i32, String, Outcomes) {
    let args_rloc = std::env::var("SIGNOFF_ARGS").expect("missing SIGNOFF_ARGS");
    let (code, stdout, stderr, outcomes) =
        run_judge_with_args(tag, &format!("@{args_rloc}"), filter);
    assert_eq!(
        code, 0,
        "{tag} failed ({code}):\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    (code, stdout, outcomes)
}

#[test]
fn wired_judge_matches_omitted_pdk_list_and_filters() {
    let (_, _, full) = run_wired_judge("full", None);
    assert_eq!(full.len(), 28, "omitted_hazard_pdk lists 28 entries");
    assert!(
        !full.contains_key("tap_distance"),
        "omitted key must be absent"
    );
    assert!(
        !full.contains_key("routing_over_resistors"),
        "omitted key must be absent"
    );

    // Implemented non-pool entries pass.
    for key in [
        "drc",
        "antenna",
        "well_bias",
        "tap_contacts",
        "contact_coverage",
        "redundant_cuts",
        "matched_cuts",
        "device_sizes",
        "mos_capacitor_area",
        "speed_critical_fanout",
    ] {
        assert_eq!(
            full[key].0, "passed",
            "expected {key} to pass: {:?}",
            full[key]
        );
    }

    // Opted-out pool entries are skipped with opt-out reason.
    for key in [
        "voltages",
        "resistor_currents",
        "preferred_resistor_currents",
        "poly_currents",
        "narrow_poly",
        "high_voltage_wells",
        "electromigration",
        "hot_carriers",
        "diode_bias",
    ] {
        assert_eq!(
            full[key].0, "skipped",
            "expected {key} skipped: {:?}",
            full[key]
        );
        assert!(
            full[key]
                .1
                .as_deref()
                .unwrap_or("")
                .starts_with("opted out:"),
            "expected opt-out skip reason on {key}: {:?}",
            full[key]
        );
    }

    // Unimplemented entries are skipped with reason and never fail (Decision 27).
    for key in [
        "butted_taps",
        "guard_rings",
        "source_tap_distance",
        "u_shaped_diffusion",
        "aging",
        "stress_migration",
        "density_gradients",
        "self_heating",
        "substrate_injection",
    ] {
        assert_eq!(
            full[key].0, "skipped",
            "expected {key} skipped: {:?}",
            full[key]
        );
        assert!(
            full[key]
                .1
                .as_deref()
                .unwrap_or("")
                .starts_with("unimplemented:"),
            "expected unimplemented skip reason on {key}: {:?}",
            full[key]
        );
    }

    // --test_filter=drc judges only `drc`.
    let (_, _, only_drc) = run_wired_judge("only_drc", Some("drc"));
    assert_eq!(only_drc["drc"].0, "passed");
    for (key, (kind, msg)) in &only_drc {
        if key != "drc" {
            assert_eq!(*kind, "skipped", "expected {key} filtered out");
            assert!(
                msg.as_deref().unwrap_or("").contains("filtered out"),
                "expected filter skip reason on {key}: {msg:?}"
            );
        }
    }

    // --test_filter=-drc skips `drc` and judges the rest.
    let (_, _, minus_drc) = run_wired_judge("minus_drc", Some("-drc"));
    assert_eq!(minus_drc["drc"].0, "skipped");
    assert!(
        minus_drc["drc"]
            .1
            .as_deref()
            .unwrap_or("")
            .contains("filtered out")
    );
    assert_eq!(minus_drc["antenna"].0, "passed");
    assert_eq!(minus_drc["well_bias"].0, "passed");

    // --test_filter=nonesuch passes and states it judged none (Decision 22).
    let (_, nonesuch_out, nonesuch) = run_wired_judge("nonesuch", Some("nonesuch"));
    assert!(nonesuch.values().all(|(kind, _)| *kind == "skipped"));
    let last_line = nonesuch_out.lines().last().unwrap_or("");
    assert!(
        last_line.contains("judged none of the 28 entries"),
        "expected none-judged log line, got:\n{nonesuch_out}"
    );
}

/// A PDK that lists DRC and no geometric sign-off tool has no sign-off run,
/// so its `drc` entry is given no sign-off report, and the DRC judge fails a
/// G13 decline, which needs one, saying so rather than passing it.
#[test]
fn drc_only_pdk_fails_g13_without_a_signoff_report() {
    let args_rloc = std::env::var("DRC_ONLY_SIGNOFF_ARGS").expect("missing DRC_ONLY_SIGNOFF_ARGS");
    let orig_args = fs::read_to_string(runfile_path(&args_rloc)).expect("read drc_only args");
    assert!(
        !orig_args.contains("--signoff-report="),
        "a PDK without a sign-off tool gives `drc` no sign-off report:\n{orig_args}"
    );

    let tmp = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let work = tmp.join("drc_only_g13");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).unwrap();

    // Inject a bogus G13 decline pinned to 99 findings into `--entry=drc`.
    let g13_path = work.join("g13_decline.binpb");
    let g13_declines = GuidelineDeclines {
        declines: vec![ExtractedGuideline {
            guideline: "G13".into(),
            why: "synthetic bogus G13 decline".into(),
            outputs: vec![GuidelineOutput {
                name: Some("G13_m1".into()),
                count: Some(99),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    fs::write(&g13_path, g13_declines.encode_to_vec()).unwrap();

    let mut rewritten = Vec::new();
    let mut replaced_guidelines = false;
    for line in orig_args.lines() {
        if line.starts_with("--listed-guidelines=") {
            rewritten.push(format!("--listed-guidelines={}", g13_path.display()));
            replaced_guidelines = true;
        } else {
            rewritten.push(line.to_owned());
        }
    }
    assert!(
        replaced_guidelines,
        "expected --listed-guidelines in drc_only args:\n{orig_args}"
    );
    let args_file = work.join("drc_only_g13.args");
    fs::write(&args_file, format!("{}\n", rewritten.join("\n"))).unwrap();

    let (code, stdout, stderr, outcomes) = run_judge_with_args(
        "drc_only_g13",
        &format!("@{}", args_file.display()),
        Some("drc"),
    );
    assert_eq!(
        code, 1,
        "drc_only PDK must fail a G13 decline without a SignoffReport\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert_eq!(outcomes["drc"].0, "failure", "outcomes={outcomes:?}");
    let msg = outcomes["drc"].1.as_deref().unwrap_or("");
    assert!(
        msg.contains("G13: the geometric sign-off it needs has no report"),
        "expected the missing sign-off report's failure, got {msg:?}\nstdout:\n{stdout}"
    );
}
