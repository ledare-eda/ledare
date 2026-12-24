// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The summary: each limit, each measurement and a check's lines.

use spec_report_rust_proto::ledare::spec_report::Netlist;

use crate::summary;
use crate::testing::*;

#[test]
fn the_summary_states_each_limit_and_each_measurement() {
    let text = summary::render(&made());
    for line in [
        "Bench view: amp on test (test.bench, test.spec)",
        "    gain: amplitude_db(gain.gain) at least r().min_gain = 30 dB",
        "  gain: probe on follower",
        "    roles: output -> net out; source -> source VIN",
        "    read by no test of this spec",
        "    CL capacitor: value r().load = 1 pF",
        "no_activity: biased at DC",
    ] {
        assert!(text.contains(line), "{line:?} not in\n{text}");
    }
}

#[test]
fn a_checks_measurements_are_laid_out_by_their_tests_conditions() {
    let view = made_with(
        Some(check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0])),
        None,
    );
    let results = view.schematic.as_option().expect("results");
    assert_eq!(results.netlist, "schematic");
    let gain = results
        .lines
        .iter()
        .find(|l| l.test == "response" && l.label == "gain")
        .expect("response/gain");
    assert_eq!(gain.limit, "≥ 30 dB");
    assert_eq!(gain.unit, "dB");
    // The test's conditions: tt and ss at -40 and 125 degC, in that order.
    let texts: Vec<&str> = gain.cells.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(texts, ["34", "31", "33", ""]);
    assert_eq!(gain.worst, 1);
    assert_eq!(gain.cells[1].margin_text, "+1 dB");
    // A margin in plain dB, which says no ratio, ranks as an amplitude's,
    // 20 log10, less 1, and has no percentage written.
    assert!(gain.cells[1].ranked && !gain.cells[1].from_decibels);
    assert!((gain.cells[1].tightness - (10f64.powf(1.0 / 20.0) - 1.0)).abs() < 1e-12);
    // The fourth condition's error stands in its cell.
    assert!(!gain.cells[3].measured);
    assert_eq!(gain.cells[3].error, "the solver didn't converge");
    assert_eq!(results.errors.len(), 1);
    // Every measured cell is its measurement.
    let report = &check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0]).reports[0];
    for measurement in &report.measurements {
        let cell = gain
            .cells
            .iter()
            .find(|c| c.measured && c.value == measurement.value)
            .expect("a cell of each measurement");
        assert_eq!(cell.passed, measurement.passed);
        assert_eq!(cell.margin, measurement.margin);
    }
    let text = summary::render(&view);
    // Its test erred at its fourth condition, which measured nothing: no
    // pass, in its line and in the headline alike, and where; and its high
    // level, which no condition measured but the error errs too, as the
    // page shows it, counted and failed, never unchecked.
    assert!(text.contains(
        "Results before layout, schematic (amp_0): 0 of 2 expectations pass; 3 not checked"
    ));
    assert!(text.contains(
        "response/high: limit unavailable; worst no value at ; margin ; ERROR at ss, 125 °C, vdd 1.8 V: the solver didn't converge"
    ));
    assert!(text.contains(
        "response/gain: limit ≥ 30 dB; worst 31 dB at tt, 125 °C; margin +1 dB; ERROR at ss, 125 °C, vdd 1.8 V: the solver didn't converge"
    ));
    assert!(text.contains("      gain [dB]: 34 31 33 -"));
}

// A line's limit and verdict in the summary's words.
mod words {
    use crate::proto;
    use crate::summary::line_words;

    fn cell(limit: &str, measured: bool) -> proto::Cell {
        proto::Cell {
            measured,
            limit: limit.into(),
            ..Default::default()
        }
    }

    fn line(limit: &str, cells: Vec<proto::Cell>, passed: bool) -> proto::Line {
        proto::Line {
            limit: limit.into(),
            cells,
            passed,
            checked: true,
            failures: u8::from(!passed).into(),
            evaluations: 3,
            ..Default::default()
        }
    }

    #[test]
    fn one_limit_is_the_lines_and_one_by_condition_is_the_worst_cells() {
        let one = line(
            "≥ 40 dB",
            vec![cell("≥ 40 dB", true), cell("≥ 40 dB", true)],
            true,
        );
        assert_eq!(
            line_words(&one, &[], &[]),
            ("limit ≥ 40 dB".to_string(), "pass".to_string())
        );
        let varies = line(
            "≥ 41 dB",
            vec![cell("≥ 40 dB", true), cell("≥ 41 dB", true)],
            true,
        );
        assert_eq!(
            line_words(&varies, &[], &[]).0,
            "limit by condition, ≥ 41 dB at the worst"
        );
        let none = line("", vec![cell("", true)], true);
        assert_eq!(line_words(&none, &[], &[]).0, "limit unavailable");
    }

    #[test]
    fn a_partly_measured_line_is_told_from_a_passing_one() {
        let partly = line(
            "≥ 40 dB",
            vec![
                cell("≥ 40 dB", true),
                cell("", false),
                cell("≥ 40 dB", true),
            ],
            true,
        );
        assert_eq!(
            line_words(&partly, &[], &[]).1,
            "partly measured, 2 of 3 conditions; those pass"
        );
        let failing = line(
            "≥ 40 dB",
            vec![cell("≥ 40 dB", true), cell("", false)],
            false,
        );
        assert_eq!(
            line_words(&failing, &[], &[]).1,
            "partly measured, 1 of 2 conditions; FAIL at 1 of 3"
        );
        let unchecked = proto::Line {
            checked: false,
            ..line("", vec![cell("", false)], false)
        };
        assert_eq!(line_words(&unchecked, &[], &[]).1, "not checked");
    }

    #[test]
    fn a_line_whose_test_erred_is_no_pass_and_says_where() {
        let whole = line(
            "≥ 40 dB",
            vec![cell("≥ 40 dB", true), cell("≥ 40 dB", true)],
            true,
        );
        let error = proto::Problem {
            test: "test_response".into(),
            condition: "ss, 125 °C".into(),
            message: "the solver didn't converge".into(),
            ..Default::default()
        };
        assert_eq!(
            line_words(&whole, &[&error], &[]).1,
            "ERROR at ss, 125 °C: the solver didn't converge"
        );
        let two = proto::Problem {
            condition: "ff, -40 °C".into(),
            ..error.clone()
        };
        assert_eq!(
            line_words(&whole, &[&error, &two], &[]).1,
            "ERROR at ss, 125 °C: the solver didn't converge; and 1 more error"
        );
    }
}

#[test]
fn the_summary_states_unsimulated_reasons_and_marks_matching_unchecked_lines() {
    // Bench-only summary with shared reason groups both kinds into one sentence.
    let shared_bench = made_of_unsimulated(
        SPEC,
        None,
        None,
        vec![
            ("gradients".to_string(), "kept as example".to_string()),
            ("monte_carlo".to_string(), "kept as example".to_string()),
        ],
    )
    .expect("bench view with shared unsimulated");
    let shared_text = summary::render(&shared_bench);
    assert!(
        shared_text.contains(
            "  Unsimulated: Its tests of Monte Carlo samples and under the gradients across \
             the die aren't simulated, as its BUILD.bazel lists: kept as example\n"
        ),
        "{shared_text}"
    );
    assert!(
        shared_text.contains(
            "    unsimulated: Its tests of Monte Carlo samples aren't simulated, \
             as its BUILD.bazel lists: kept as example\n"
        ),
        "{shared_text}"
    );

    // Spec-view summary with distinct reasons: Monte Carlo comes before gradients;
    // `mismatch/spread` shows `unsimulated: ...` while `nominal/level` stays `not checked`.
    let distinct = made_of_unsimulated(
        SPEC,
        Some(check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0])),
        None,
        vec![
            ("gradients".to_string(), "no gradient check".to_string()),
            ("monte_carlo".to_string(), "too slow".to_string()),
        ],
    )
    .expect("spec view with distinct unsimulated");
    let text = summary::render(&distinct);
    let mc_line = "  Unsimulated: Its tests of Monte Carlo samples aren't simulated, \
                   as its BUILD.bazel lists: too slow\n";
    let grad_line = "  Unsimulated: Its tests under the gradients across the die aren't simulated, \
                     as its BUILD.bazel lists: no gradient check\n";
    let mc_at = text
        .find(mc_line)
        .unwrap_or_else(|| panic!("no {mc_line:?} in\n{text}"));
    let grad_at = text
        .find(grad_line)
        .unwrap_or_else(|| panic!("no {grad_line:?} in\n{text}"));
    assert!(
        mc_at < grad_at,
        "monte_carlo must precede gradients:\n{text}"
    );
    assert_eq!(text.matches("  Unsimulated:").count(), 2, "{text}");
    assert!(
        text.contains(
            "  mismatch/spread: limit ≤ 0.1 V/V; worst no value at ; margin ; \
             unsimulated: Its tests of Monte Carlo samples aren't simulated, as its BUILD.bazel lists: too slow\n"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "  nominal/level: limit 890 mV to 910 mV; worst no value at ; margin ; not checked\n"
        ),
        "{text}"
    );

    // An unchecked line whose test recorded a real error is not labeled
    // `unsimulated` (it keeps the plain `not checked` verdict beside the
    // report's `Error in ...` line, preserving plain-view summary invariance).
    let mut errored = distinct.clone();
    errored
        .schematic
        .as_option_mut()
        .expect("schematic")
        .errors
        .push(crate::proto::Problem {
            test: "test_mismatch".into(),
            condition: "tt, 27 °C".into(),
            message: "the solver didn't converge".into(),
            ..Default::default()
        });
    let errored_text = summary::render(&errored);
    assert!(
        errored_text
            .contains("  Error in test_mismatch at tt, 27 °C: the solver didn't converge\n"),
        "{errored_text}"
    );
    // The error is added to the built results, after the line took its
    // spec's limit, which a check that records the error gives it none of.
    assert!(
        errored_text.contains(
            "  mismatch/spread: limit ≤ 0.1 V/V; worst no value at ; margin ; not checked\n"
        ),
        "{errored_text}"
    );
    assert!(
        !errored_text.contains("    unsimulated:"),
        "spec summary's Tests section should let stage results explain the outcome:\n{errored_text}"
    );
}

/// A line whose test the check before layout leaves out, as it needs the
/// drawn layout: the summary says so in place of "not checked", left to the
/// check after layout where the view holds one, else that it needs the
/// drawn layout, promising no check after layout.
#[test]
fn the_summary_says_why_a_test_left_out_before_layout_is_unchecked() {
    let alone = summary::render(&made_with(Some(check_leaving_nominal()), None));
    assert!(
        alone.contains(
            "  nominal/level: limit 890 mV to 910 mV; worst no value at ; margin ; needs the \
             drawn layout, which a check before layout doesn't read\n"
        ),
        "{alone}"
    );
    let beside = summary::render(&made_with(
        Some(check_leaving_nominal()),
        Some(check(
            Netlist::EXTRACTED,
            "amp_0_extracted",
            [33.5, 29.0, 32.0],
        )),
    ));
    assert!(
        beside.contains(
            "  nominal/level: limit 890 mV to 910 mV; worst no value at ; margin ; left to the \
             check after layout, as it needs the drawn layout\n"
        ),
        "{beside}"
    );
}

#[test]
fn plain_target_summary_has_no_children_section() {
    let view = made_with(
        Some(check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0])),
        None,
    );
    let text = summary::render(&view);
    assert!(!text.contains("\nChildren"), "{text}");
    assert!(
        text.starts_with(
            "Bench view: amp on test (test.bench, test.spec)\nNominal supply: 1.8 V\n\nResults before layout"
        ),
        "{text}"
    );
}

#[test]
fn spliced_summary_starts_with_child_forms_tree_including_unplaced_and_nested() {
    use spec_report_rust_proto::ledare::{ChildForm, child_form};

    // Single-level extracted children + unplaced child.
    let mut single = check(
        Netlist::SCHEMATIC,
        "buffer_0123456789ab",
        [34.0, 31.0, 33.0],
    );
    single.reports[0].child_forms = vec![
        ChildForm {
            field: "first".into(),
            target: "//blocks/inverter:inverter".into(),
            form: child_form::Form::EXTRACTED.into(),
            module: "inverter_aaaabbbbcccc_extracted".into(),
            lvs_cell: "inverter".into(),
            lvs_gds_sha256: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
                .into(),
            resting: vec!["without the PDK's stress".into()],
            ..Default::default()
        },
        ChildForm {
            field: "second".into(),
            target: "//blocks/buffer:inverter_x3".into(),
            form: child_form::Form::EXTRACTED.into(),
            module: "inverter_x3_ddddeeeeffff_extracted".into(),
            lvs_cell: "inverter_x3".into(),
            lvs_gds_sha256: "fedcba9876543210".into(),
            ..Default::default()
        },
        ChildForm {
            field: "spare".into(),
            target: "//blocks/spare:spare".into(),
            form: child_form::Form::EXTRACTED.into(),
            unplaced: true,
            ..Default::default()
        },
    ];
    single.reports[0].resting = vec![
        "with first and second as extracted from their layouts (spare not placed); the wiring between buffer's children isn't drawn".into(),
        "first: without the PDK's stress".into(),
    ];
    let single_view = made_with(Some(single), None);
    let single_text = summary::render(&single_view);
    let expected_prefix = "\
Bench view: amp on test (test.bench, test.spec)
Nominal supply: 1.8 V

Children (2 extracted, 1 unplaced)
  first: extracted, //blocks/inverter:inverter, LVS passes (cell inverter, GDS 0123456789ab)
  second: extracted, //blocks/buffer:inverter_x3, LVS passes (cell inverter_x3, GDS fedcba987654)
  spare: extracted, //blocks/spare:spare, not placed on test
  the wiring between buffer's children isn't drawn

Results before layout, schematic (buffer_0123456789ab):";
    assert!(
        single_text.starts_with(expected_prefix),
        "expected prefix:\n{expected_prefix}\n\ngot:\n{single_text}"
    );
    assert!(
        single_text.contains("  Note: first: without the PDK's stress\n"),
        "{single_text}"
    );

    // Nested grandchildren under a schematic child (Step 6 readiness).
    let mut nested = check(Netlist::SCHEMATIC, "top_112233445566", [34.0, 31.0, 33.0]);
    nested.reports[0].child_forms = vec![
        ChildForm {
            field: "stage".into(),
            target: "//pkg:buffer_stages_extracted".into(),
            form: child_form::Form::SCHEMATIC.into(),
            module: "buffer_0123456789ab".into(),
            resting: vec![
                "with first and second as extracted from their layouts; the wiring between buffer's children isn't drawn".into(),
            ],
            children: vec![
                ChildForm {
                    field: "first".into(),
                    target: "//blocks/inverter:inverter".into(),
                    form: child_form::Form::EXTRACTED.into(),
                    lvs_cell: "inverter".into(),
                    lvs_gds_sha256: "aabbccddeeff0011".into(),
                    ..Default::default()
                },
                ChildForm {
                    field: "second".into(),
                    target: "//blocks/buffer:inverter_x3".into(),
                    form: child_form::Form::EXTRACTED.into(),
                    lvs_cell: "inverter_x3".into(),
                    lvs_gds_sha256: "1122334455667788".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        ChildForm {
            field: "dac".into(),
            target: "//blocks/cdac:cdac".into(),
            form: child_form::Form::EXTRACTED.into(),
            lvs_cell: "cdac".into(),
            lvs_gds_sha256: "9988776655443322".into(),
            ..Default::default()
        },
    ];
    nested.reports[0].resting = vec![
        "with dac as extracted from its layout; the wiring between top's children isn't drawn"
            .into(),
    ];
    let nested_view = made_with(Some(nested), None);
    let nested_text = summary::render(&nested_view);
    let expected_nested = "\
Bench view: amp on test (test.bench, test.spec)
Nominal supply: 1.8 V

Children (1 schematic, 1 extracted)
  stage: schematic, //pkg:buffer_stages_extracted
    first: extracted, //blocks/inverter:inverter, LVS passes (cell inverter, GDS aabbccddeeff)
    second: extracted, //blocks/buffer:inverter_x3, LVS passes (cell inverter_x3, GDS 112233445566)
    the wiring between buffer's children isn't drawn
  dac: extracted, //blocks/cdac:cdac, LVS passes (cell cdac, GDS 998877665544)
  the wiring between top's children isn't drawn

Results before layout, schematic (top_112233445566):";
    assert!(
        nested_text.starts_with(expected_nested),
        "expected nested prefix:\n{expected_nested}\n\ngot:\n{nested_text}"
    );
}

#[test]
fn summary_notes_port_group_binding_and_member_errors() {
    let mut view = made();
    let gain = view
        .measurements
        .iter_mut()
        .find(|m| m.name == "gain")
        .expect("gain");
    let source = gain
        .roles
        .iter_mut()
        .find(|r| r.field == "source")
        .expect("source");
    source.names = vec!["VIN0".to_string(), "VIN1".to_string()];
    source.port_group = buffa::MessageField::some(crate::proto::PortGroupBinding {
        group: "inputs".to_string(),
        terminal: "p".to_string(),
        members: vec![
            crate::proto::PortGroupMember {
                port: "inp0".to_string(),
                dut_port: "DUT.inp0".to_string(),
                source: "VIN0".to_string(),
                source_terminal: "VIN0.p".to_string(),
                net: "drive0".to_string(),
                ..Default::default()
            },
            crate::proto::PortGroupMember {
                port: "inp1".to_string(),
                dut_port: "DUT.inp1".to_string(),
                source: "VIN1".to_string(),
                source_terminal: "VIN1.p".to_string(),
                net: "drive1".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    let clean = summary::render(&view);
    assert!(
        clean.contains("source -> source VIN0, VIN1 [port group inputs (2), terminal p]"),
        "{clean}"
    );
    assert!(
        clean.contains("      inp0 -> DUT.inp0 -> VIN0.p on drive0\n"),
        "{clean}"
    );
    assert!(
        clean.contains("      inp1 -> DUT.inp1 -> VIN1.p on drive1\n"),
        "{clean}"
    );
    assert!(!clean.contains("ERROR inp1"), "{clean}");

    view.measurements
        .iter_mut()
        .find(|m| m.name == "gain")
        .unwrap()
        .roles
        .iter_mut()
        .find(|r| r.field == "source")
        .unwrap()
        .port_group
        .as_option_mut()
        .unwrap()
        .members[1]
        .error = "open terminal".to_string();
    let erred = summary::render(&view);
    assert!(
        erred.contains(
            "source -> source VIN0, VIN1 [port group inputs (2), terminal p]; ERROR inp1: open terminal"
        ),
        "{erred}"
    );
    assert!(
        erred.contains("      inp1 -> DUT.inp1 -> VIN1.p on drive1 [ERROR: open terminal]\n"),
        "{erred}"
    );
}
