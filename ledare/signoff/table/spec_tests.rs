// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The spec's line, as table_test.py holds it (LinesTest's cases of the
//! spec), on its toy block's reports: one expectation, `delay`, met before
//! and after layout, or after layout not.

use std::collections::BTreeSet;

use listing::{Dict, Entry};
use measurement_rust_proto::ledare::__buffa::oneof::limit::Kind as LimitKind;
use measurement_rust_proto::ledare::{Limit, Measurement};
use signoff_table_rust_proto::ledare::signoff::table::sentence::Of;
use spec_report_rust_proto::ledare::spec_report::Netlist;

use super::*;
use crate::heading::{heading, summary};
use crate::lines::Slot;
use crate::render::rated;

/// table_test.py's `_UNFINISHING`.
const UNFINISHING: [&str; 4] = ["antenna", "drc", "postlayout", "tap_distance"];

/// table_test.py's `_spec`: the toy block's spec report of `netlist`, its
/// one expectation met, or not.
fn spec(netlist: Netlist, passed: bool) -> SpecReport {
    SpecReport {
        block: "//blocks/toy:toy".to_string(),
        pdk: "sky130A".to_string(),
        module: "toy_0123".to_string(),
        netlist: netlist.into(),
        measurements: vec![Measurement {
            test: "test_delay".to_string(),
            label: "delay".to_string(),
            value: if passed { 1.0 } else { 3.0 },
            passed,
            relative_margin: if passed { 0.5 } else { -0.5 },
            limit: buffa::MessageField::some(Limit {
                kind: Some(LimitKind::AtMost(2.0)),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// table_test.py's `_reports()`' spec reports, before and after layout.
fn reports() -> (Vec<SpecReport>, Vec<SpecReport>) {
    (
        vec![spec(Netlist::SCHEMATIC, true)],
        vec![spec(Netlist::EXTRACTED, true)],
    )
}

/// table_test.py's `_listed`: each `<check>|<item>|<at_most>|<why>` of
/// `known`, the checks whose listing marks the block unfinished, its
/// `--unsimulated` lines and its reasons for Ledare's estimates.
fn listed(
    known: &[&str],
    unfinishing: &[&str],
    unsimulated: &[&str],
    estimates: &[(&str, &str)],
) -> Listed {
    let mut entries: Dict<Dict<Entry>> = Dict::new();
    for line in known {
        let [check, item, at_most, why] = line.splitn(4, '|').collect::<Vec<_>>()[..] else {
            panic!("{line}")
        };
        let entry = Entry {
            why: why.to_string(),
            at_most: (!at_most.is_empty()).then(|| at_most.parse().unwrap()),
        };
        entries.entry(check, Dict::new).set(item, entry);
    }
    let mut reasons = Dict::new();
    for (estimate, why) in estimates {
        reasons.set(estimate, (*why).to_string());
    }
    Listed {
        unfinishing: unfinishing
            .iter()
            .map(|c| c.to_string())
            .collect::<BTreeSet<_>>(),
        unsimulated: unsimulated.iter().map(|l| l.to_string()).collect(),
        estimates: reasons,
        listed_entries: entries,
        ..Listed::default()
    }
}

fn none() -> Listed {
    listed(&[], &[], &[], &[])
}

/// The resistor mismatch that Ledare estimates on gf180mcuD, and the MIM
/// capacitor's that it reads from the PDK's documented matching, each dealt
/// in `test_delay`, as table_test.py adds them.
fn mismatches() -> [ChosenMismatch; 2] {
    [
        ChosenMismatch {
            estimate: "estimated_resistor_mismatch".to_string(),
            phrase: "resistor mismatch".to_string(),
            firmness: "Ledare's estimate".to_string(),
            estimated: "Ledare's estimated".to_string(),
            basis: "another PDK's figure".to_string(),
            source: "SKY130's res_high_po".to_string(),
            missing: "GF publishes none".to_string(),
            device_class: "poly_high".to_string(),
            cell: "ppolyf_u_1k".to_string(),
            coefficient_percent_um: 3.47,
            tests: vec!["test_delay".to_string()],
            ..Default::default()
        },
        ChosenMismatch {
            device_class: "mim".to_string(),
            cell: "cap_mim_2f0fF".to_string(),
            coefficient_percent_um: 5.27,
            tests: vec!["test_delay".to_string()],
            ..Default::default()
        },
    ]
}

/// The heading of `lines` on sky130A, each taken as `lines` takes it.
fn heading_of(lines: &[Line]) -> String {
    let marked: Vec<Line> = lines
        .iter()
        .map(|line| Slot::line(line.clone()).listed().expect("listed").clone())
        .collect();
    heading("sky130A", "", &summary(&marked).0)
}

/// table_test.py's "a block without a layout": the spec's line before
/// layout alone, which says that the block has no layout.
#[test]
fn a_block_without_a_layout() {
    let (before, after) = reports();
    let line = spec_line(&before, &after, &none(), false).unwrap();
    assert_eq!(
        (
            line.check.as_str(),
            line.by.as_str(),
            line.result.as_str(),
            line.rating.as_known(),
            line.basis.as_known(),
        ),
        (
            "Spec",
            "Its requirements, before layout, at their conditions: it has no layout",
            "Its expectation met",
            Some(Rating::OK),
            Some(signoff_table_rust_proto::ledare::signoff::table::Basis::RULE),
        )
    );
    assert_eq!(
        (line.family.as_known(), line.key.as_str()),
        (Some(Family::SPEC), "spec")
    );
    assert!(line.joined && line.resting.is_empty() && line.items.is_empty());
}

/// A check that the spec's `run_only` marks narrow, a reading's, is Not OK
/// whatever its marked tests found, saying what the marks left out, of
/// either check.
#[test]
fn a_check_that_run_only_narrows_is_not_ok() {
    for narrowed_after in [false, true] {
        let (mut before, mut after) = reports();
        let narrowed = if narrowed_after {
            &mut after
        } else {
            &mut before
        };
        narrowed[0].run_only = buffa::MessageField::some(spec_report_rust_proto::ledare::RunOnly {
            kept: vec!["test_delay".to_string()],
            left_out: vec!["test_area".to_string()],
            ..Default::default()
        });
        let line = spec_line(&before, &after, &none(), true).unwrap();
        assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
        let when = if narrowed_after { "after" } else { "before" };
        assert!(
            line.result.contains(&format!(
                "{when} layout, run_only narrows the check to test_delay, 1 of its 2 tests; \
                 test_area isn't run"
            )),
            "{}",
            line.result
        );
    }
}

/// `test_area`, which the check before layout leaves out, as it needs the
/// drawn layout.
fn left_area() -> spec_report_rust_proto::ledare::LeftToLayout {
    spec_report_rust_proto::ledare::LeftToLayout {
        test: "test_area".to_string(),
        labels: vec!["area".to_string()],
        why: "it reads the drawn cell's size, layout().area or layout().width".to_string(),
        ..Default::default()
    }
}

/// The toy block's reports, the check before layout leaving `test_area`
/// out, which the check after layout measures beside `delay`, met or not.
fn reports_left_to_layout(area_passed: bool) -> (Vec<SpecReport>, Vec<SpecReport>) {
    let (mut before, mut after) = reports();
    before[0].left_to_layout = vec![left_area()];
    let mut area = spec(Netlist::EXTRACTED, area_passed).measurements[0].clone();
    area.test = "test_area".to_string();
    area.label = "area".to_string();
    after[0].measurements.push(area);
    (before, after)
}

/// A test that the check before layout leaves to the check after layout,
/// which judges it: the line says what each check judged, and that it
/// waits, its rating as the check after layout gives it; and a check
/// before layout that leaves every test so is no failure, nor said to meet
/// any before layout.
#[test]
fn a_test_left_to_the_check_after_layout() {
    let (mut before, after) = reports_left_to_layout(true);
    let line = spec_line(&before, &after, &none(), true).unwrap();
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert_eq!(
        line.result,
        "All 2 expectations met after layout, and before it the one that the check before \
         layout judges. Before layout, `area` waits for the check after layout, as it needs the \
         drawn layout"
    );
    // Every test left to it, as of `measured_signoff_table`.
    before[0].measurements.clear();
    let mut only_area = after.clone();
    only_area[0].measurements.remove(0);
    let line = spec_line(&before, &only_area, &none(), true).unwrap();
    assert_eq!(line.rating.as_known(), Some(Rating::OK), "{}", line.result);
    assert_eq!(
        line.result,
        "Its expectation met after layout. Before layout, `area` waits for the check after \
         layout, as it needs the drawn layout"
    );
    assert!(!line.result.contains("before and after"));
}

/// A block that lists a shortfall after layout, whose check before layout
/// leaves a test to the check after layout: what each check judged, not
/// "All 2 expectations met before layout".
#[test]
fn a_listed_shortfall_beside_a_test_left_to_the_check_after_layout() {
    let (before, after) = reports_left_to_layout(false);
    let line = spec_line(
        &before,
        &after,
        &listed(&["postlayout|area: area||larger"], &UNFINISHING, &[], &[]),
        true,
    )
    .unwrap();
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
    assert!(
        line.result.starts_with(
            "All 2 expectations met after layout but those that it accepts, and before it the \
             one that the check before layout judges. Accepts `area: area`: larger."
        ),
        "{}",
        line.result
    );
}

/// A target without a layout of a block that has one, a sweep's variant
/// that draws none: nothing judges the tests that its check before layout
/// leaves out, which leave the line Unchecked, saying so, whatever else it
/// meets, and neither promises a check after layout nor says "All 0
/// expectations met" where it judged none.
#[test]
fn a_test_that_needs_the_layout_of_a_target_without_one() {
    let (mut before, after) = reports_left_to_layout(true);
    let line = spec_line(&before, &after, &none(), false).unwrap();
    assert_eq!(line.rating.as_known(), Some(Rating::UNCHECKED));
    assert_eq!(
        line.result,
        "The one expectation that it checks met. `area` is unchecked, as it needs the drawn \
         layout, which this target doesn't draw"
    );
    assert!(!line.result.contains("check after layout"));
    assert!(heading_of(std::slice::from_ref(&line)).contains("1 Unchecked"));
    // Of every test, as of `kicked_circuit_base_signoff_table`.
    before[0].measurements.clear();
    let line = spec_line(&before, &after, &none(), false).unwrap();
    assert_eq!(line.rating.as_known(), Some(Rating::UNCHECKED));
    assert_eq!(
        line.result,
        "No expectation checked. `area` is unchecked, as it needs the drawn layout, which this \
         target doesn't draw"
    );
    // A failing expectation keeps it Not OK.
    let failed = vec![spec(Netlist::SCHEMATIC, false)];
    let mut failed_left = failed.clone();
    failed_left[0].left_to_layout = vec![left_area()];
    let line = spec_line(&failed_left, &after, &none(), false).unwrap();
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
}

/// table_test.py's "tests that the spec checks leave out": Unchecked, with
/// why, a reason a sentence, and that leaving them out marks the block
/// unfinished; Not OK where it lists a shortfall after layout too; and the
/// refusal of a kind that isn't one.
#[test]
fn tests_that_the_spec_checks_leave_out() {
    let (before, mut after) = reports();
    let line = spec_line(
        &before,
        &after,
        &listed(
            &[],
            &UNFINISHING,
            &["gradients|kept", "monte_carlo|kept"],
            &[],
        ),
        true,
    )
    .unwrap();
    assert_eq!(line.rating.as_known(), Some(Rating::UNCHECKED));
    assert_eq!(
        line.result,
        "Its expectation met, before and after layout. Its tests of Monte Carlo samples and \
         under the gradients across the die aren't simulated, as its BUILD.bazel lists: kept. \
         Leaving them out marks the block unfinished: no other block can use it"
    );
    assert!(heading_of(std::slice::from_ref(&line)).contains("1 Unchecked"));
    let left: Vec<&LeftOut> = line
        .sentences
        .iter()
        .filter_map(|s| match &s.of {
            Some(Of::LeftOut(left)) => Some(left.as_ref()),
            _ => None,
        })
        .collect();
    assert_eq!(left.len(), 1);
    assert_eq!(
        (left[0].what.clone(), left[0].why.as_str()),
        (
            vec!["monte_carlo".to_string(), "gradients".to_string()],
            "kept"
        )
    );
    assert!(line.sentences.iter().any(|s| matches!(
        &s.of,
        Some(Of::Unfinishing(u)) if u.check == UNSIMULATED_CHECK
    )));

    let apart = spec_line(
        &before,
        &after,
        &listed(&[], &[], &["gradients|why", "monte_carlo|another"], &[]),
        true,
    )
    .unwrap();
    assert_eq!(
        apart.result,
        "Its expectation met, before and after layout. Its tests of Monte Carlo samples aren't \
         simulated, as its BUILD.bazel lists: another. Its tests under the gradients across the \
         die aren't simulated, as its BUILD.bazel lists: why. Leaving them out marks the block \
         unfinished: no other block can use it"
    );

    after = vec![spec(Netlist::EXTRACTED, false)];
    let accepted = spec_line(
        &before,
        &after,
        &listed(
            &["postlayout|delay: delay||slower"],
            &UNFINISHING,
            &["monte_carlo|kept"],
            &[],
        ),
        true,
    )
    .unwrap();
    assert_eq!(accepted.rating.as_known(), Some(Rating::NOT_OK));
    assert!(
        accepted
            .result
            .starts_with("Its expectation met before layout, and after it all but those that it accepts. Accepts `delay: delay`: slower. Listing it marks the block unfinished")
    );
    let refused = listed(&[], &[], &["statistics|kept"], &[]).left_out();
    assert!(refused.unwrap_err().contains("isn't <kind>|<why>"));
}

/// table_test.py's "the spec line names what it rests on": Ledare's
/// estimates and readings that its Monte Carlo tests rest on follow its
/// rating, each once for the reports before and after layout, and its
/// result says what each varies, by how much, from what and in which
/// tests.
#[test]
fn the_spec_line_names_what_it_rests_on() {
    let (mut before, mut after) = reports();
    for report in before.iter_mut().chain(after.iter_mut()) {
        report.chosen.extend(mismatches());
    }
    let line = spec_line(&before, &after, &none(), true).unwrap();
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert_eq!(
        line.resting,
        "with the PDK package's estimated resistor mismatch and the `mim` mismatch that Ledare \
         reads from the PDK's documented matching"
    );
    assert_eq!(
        line.result,
        "Its expectation met, before and after layout. Its Monte Carlo tests vary `poly_high` by \
         the PDK package's estimate, 3.47 % µm, from another PDK's figure, SKY130's res_high_po, \
         as GF publishes none: `delay`. Its Monte Carlo tests vary `mim` by the mismatch that \
         Ledare reads from the PDK's documented matching, 5.27 % µm, as the PDK's models draw \
         none: `delay`"
    );
    assert_eq!(rated(&line).unwrap(), format!("Spec: OK, {}", line.resting));
    assert_eq!(
        (line.rests_on.len(), line.rests_on[0].kind.as_known()),
        (1, Some(Kind::MISMATCH))
    );
    // After layout in other tests, said in the result, but once after the
    // rating.
    for report in &mut after {
        report.chosen[0].tests = vec!["test_offset".to_string()];
    }
    let apart = spec_line(&before, &after, &none(), true).unwrap();
    assert_eq!(apart.resting, line.resting);
    assert!(apart.result.contains(": `offset`"));
    let (before, after) = reports();
    let plain = spec_line(&before, &after, &none(), true).unwrap();
    assert_eq!(
        (plain.resting.as_str(), rated(&plain).unwrap().as_str()),
        ("", "Spec: OK")
    );
}

/// table_test.py's "the spec line names what its netlists rest on": what
/// each run's netlist rests on or leaves out follows the rating after the
/// mismatches of Ledare's choosing, said of the run that it is of; none
/// where the reports record none; and the heading counts neither.
#[test]
fn the_spec_line_names_what_its_netlists_rest_on() {
    let (mut before, mut after) = reports();
    for report in &mut before {
        report
            .resting
            .push("without the PDK's stress from the diffusion's length".to_string());
    }
    for report in &mut after {
        report.resting.push(
            "with Ledare's rough estimate of the diffusion's resistance where a source's or a \
             drain's contacts don't span its width, in 4 of its 6 transistors, adding at most 52 \
             mΩ a terminal"
                .to_string(),
        );
        report.chosen.push(mismatches()[1].clone());
    }
    let line = spec_line(&before, &after, &none(), true).unwrap();
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert_eq!(
        rated(&line).unwrap(),
        "Spec: OK, with the `mim` mismatch that Ledare reads from the PDK's documented matching; \
         before layout, without the PDK's stress from the diffusion's length; after layout, with \
         Ledare's rough estimate of the diffusion's resistance where a source's or a drain's \
         contacts don't span its width, in 4 of its 6 transistors, adding at most 52 mΩ a \
         terminal"
    );
    assert_eq!(
        line.rests_on
            .iter()
            .map(|r| r.kind.as_known())
            .collect::<Vec<_>>(),
        [
            Some(Kind::MISMATCH),
            Some(Kind::NETLIST),
            Some(Kind::NETLIST)
        ]
    );
    assert_eq!(heading_of(&[line]), "## sky130A: 1 OK");
    for report in &mut after {
        report.resting.clear();
    }
    let unestimated = spec_line(&before, &after, &none(), true).unwrap();
    assert_eq!(
        unestimated.resting,
        "with the `mim` mismatch that Ledare reads from the PDK's documented matching; before \
         layout, without the PDK's stress from the diffusion's length"
    );
    let schematic_only = spec_line(&before, &after, &none(), false).unwrap();
    assert_eq!(
        schematic_only.resting,
        "before layout, without the PDK's stress from the diffusion's length"
    );
}

/// table_test.py's "a run's words follow its heading once": an extracted
/// run that rests on two of Ledare's estimates names both after "after
/// layout" once, joined by "and".
#[test]
fn a_runs_words_follow_its_heading_once() {
    let (mut before, mut after) = reports();
    for report in &mut before {
        report
            .resting
            .push("without Ledare's rough estimate of the diffusion's stress".to_string());
    }
    for report in &mut after {
        report.resting.extend([
            "with Ledare's rough estimate of the diffusion's resistance where a source's or a \
             drain's contacts don't span its width, in its transistor, adding at most 28 mΩ a \
             terminal"
                .to_string(),
            "with Ledare's rough estimate of the diffusion's stress, from SKY130's coefficients"
                .to_string(),
        ]);
    }
    let line = spec_line(&before, &after, &none(), true).unwrap();
    assert_eq!(
        line.resting,
        "before layout, without the PDK package's rough estimate of the diffusion's stress; after \
         layout, with Ledare's rough estimate of the diffusion's resistance where a source's or a \
         drain's contacts don't span its width, in its transistor, adding at most 28 mΩ a \
         terminal and with the PDK package's rough estimate of the diffusion's stress, from \
         SKY130's coefficients"
    );
}

/// table_test.py's "the spec line says why the block declines or scales
/// the stress": its result says what the block declines or scales of
/// Ledare's estimate of a finger's stress, with the block's reason; one
/// that nothing rests on, or a scale of 1, fails the line, as it fails the
/// spec test.
#[test]
fn the_spec_line_says_why_the_block_declines_or_scales_the_stress() {
    let (before, mut after) = reports();
    for report in &mut after {
        report
            .resting
            .push("without Ledare's roughly estimated diffusion's stress".to_string());
        report.stressed.push(ChosenStress {
            estimate: "estimated_diffusion_stress".to_string(),
            phrase: "diffusion's stress".to_string(),
            firmness: "Ledare's rough estimate".to_string(),
            estimated: "Ledare's roughly estimated".to_string(),
            basis: "another PDK's figure".to_string(),
            source: "SKY130's coefficients".to_string(),
            missing: "GF's cards set it to 0".to_string(),
            fingers: 6,
            declined: true,
            sessions: 1,
            instances: 6,
            scaled: 6,
            scales: vec![0.0],
            read_back_sessions: 1,
            read_back_instances: 6,
            read_back_fingers: 6,
            read_back_scales: vec![0.0],
            ..Default::default()
        });
    }
    let listed = listed(
        &[],
        &[],
        &[],
        &[("estimated_diffusion_stress", "why | not")],
    );
    let line = spec_line(&before, &after, &listed, true).unwrap();
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert_eq!(
        line.resting,
        "after layout, without the PDK package's roughly estimated diffusion's stress"
    );
    assert!(line.result.contains(
        "After layout its 6 extracted fingers are left without the PDK package's rough estimate \
         of the diffusion's stress, from another PDK's figure, SKY130's coefficients, as GF's \
         cards set it to 0. Its exceptions file declines it: why | not"
    ));
    assert!(line.sentences.iter().any(|s| matches!(
        &s.of,
        Some(Of::Estimate(e))
            if e.estimate == "estimated_diffusion_stress"
                && e.kind.as_known() == Some(estimate_note::Kind::DECLINED)
    )));
    let scaled = |scale: f64, declined: bool, fingers: i32, after: &mut Vec<SpecReport>| {
        for report in after.iter_mut() {
            let stress = &mut report.stressed[0];
            stress.declined = declined;
            stress.own_scale = scale;
            stress.scales = vec![scale];
            stress.read_back_scales = vec![scale];
            stress.fingers = fingers;
        }
    };
    scaled(0.5, false, 6, &mut after);
    let line = spec_line(&before, &after, &listed, true).unwrap();
    assert!(line.result.contains(
        "After layout its 6 extracted fingers take the block's own scale, 0.5 times the \
         coefficients of the PDK package's rough estimate of the diffusion's stress, from another \
         PDK's figure, SKY130's coefficients, as GF's cards set it to 0. Its exceptions file \
         gives that scale: why | not"
    ));
    scaled(1.0, false, 6, &mut after);
    let line = spec_line(&before, &after, &listed, true).unwrap();
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
    assert!(
        line.result
            .contains("which is the PDK package's rough estimate's own scale")
    );
    scaled(0.0, true, 0, &mut after);
    let line = spec_line(&before, &after, &listed, true).unwrap();
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
    assert!(
        line.result
            .contains("no extracted finger is of its classes")
    );
}

/// table_test.py's "the spec line names what the block declines or
/// overrides": Ledare's estimate that the block declines follows the
/// rating as what its results don't rest on, and its own figure as the
/// block's, each with the block's reason in its result; and a decline or
/// an override that nothing rests on fails the line, which says so after
/// the rating all the same.
#[test]
fn the_spec_line_names_what_the_block_declines_or_overrides() {
    let (mut before, mut after) = reports();
    for report in before.iter_mut().chain(after.iter_mut()) {
        let [mut resistor, mim] = mismatches();
        resistor.declined = true;
        report.chosen.extend([resistor, mim]);
    }
    let listed = listed(
        &[],
        &[],
        &[],
        &[("estimated_resistor_mismatch", "why | not")],
    );
    let line = spec_line(&before, &after, &listed, true).unwrap();
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert_eq!(
        line.resting,
        "with the `mim` mismatch that Ledare reads from the PDK's documented matching; without \
         the PDK package's estimated resistor mismatch"
    );
    assert!(line.result.contains(
        "Its Monte Carlo tests leave `poly_high` at nominal, declining the PDK package's \
         estimate, 3.47 % µm, from another PDK's figure, SKY130's res_high_po, as GF publishes \
         none: `delay`. Its exceptions file declines it: why | not. "
    ));
    assert_eq!(
        line.rests_on
            .iter()
            .map(|r| r.estimate.as_str())
            .collect::<Vec<_>>(),
        ["", "estimated_resistor_mismatch"]
    );
    for report in before.iter_mut().chain(after.iter_mut()) {
        report.chosen[0].declined = false;
        report.chosen[0].own_percent_um = 2.5;
    }
    let line = spec_line(&before, &after, &listed, true).unwrap();
    assert_eq!(
        line.resting,
        "with the `mim` mismatch that Ledare reads from the PDK's documented matching; with the \
         block's own resistor mismatch, in place of the PDK package's estimate"
    );
    assert!(line.result.contains(
        "Its Monte Carlo tests vary `poly_high` by the block's own figure, 2.5 % µm, in place of \
         the PDK package's estimate, 3.47 % µm, from another PDK's figure, SKY130's res_high_po, \
         as GF publishes none: `delay`. Its exceptions file gives that figure: why | not. "
    ));
    for report in before.iter_mut().chain(after.iter_mut()) {
        report.chosen[0].tests.clear();
    }
    let line = spec_line(&before, &after, &listed, true).unwrap();
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
    assert!(line.result.contains(
        "before layout, its exceptions file gives 2.5 % µm for estimated_resistor_mismatch \
         on sky130A (estimate_override), but nothing in the block rests on it on sky130A"
    ));
    assert!(line.resting.ends_with(
        "with the block's own resistor mismatch, in place of the PDK package's estimate"
    ));
}

/// table.py's refusals, in Python's words and its order: the block's
/// listed expectations before any report is read, then each check's
/// reports, a check's shards of no check or of two, then what the spec
/// checks leave out, read only where no check fails.
#[test]
fn its_refusals() {
    let (before, after) = reports();
    let bad = listed(&["postlayout|delay||slower"], &[], &[], &[]);
    assert_eq!(
        spec_line(&[], &[], &bad, true).unwrap_err(),
        "postlayout item 'delay' isn't a test and an expectation, \"delay: energy\""
    );
    // Without a layout, the listing isn't read as expectations.
    assert!(spec_line(&before, &after, &bad, false).is_ok());
    assert_eq!(
        spec_line(&[], &after, &none(), true).unwrap_err(),
        "the spec's reports before layout are of 0 checks, not one"
    );
    let mut other = spec(Netlist::EXTRACTED, true);
    other.module = "toy_4567".to_string();
    assert_eq!(
        spec_line(&before, &[after[0].clone(), other], &none(), true).unwrap_err(),
        "the spec's reports after layout are of 2 checks, not one"
    );
    let unsimulated = listed(&[], &[], &["statistics|kept"], &[]);
    let refused = spec_line(&before, &after, &unsimulated, true).unwrap_err();
    assert!(refused.starts_with("--unsimulated=statistics|kept isn't <kind>|<why>"));
    // A failing check's line reads none of it.
    let failed = [spec(Netlist::EXTRACTED, false)];
    let line = spec_line(&before, &failed, &unsimulated, true).unwrap();
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
    assert!(
        line.result
            .starts_with("Fails: after layout, test_delay delay = 3")
    );
    // A report of no evaluation fails its check.
    let empty = [SpecReport {
        netlist: Netlist::EXTRACTED.into(),
        ..Default::default()
    }];
    let line = spec_line(&before, &empty, &none(), true).unwrap();
    assert_eq!(
        line.result,
        "Fails: after layout, the reports record no evaluation"
    );
}

/// The supplies that the PDK's voltage figures cap, as the spec's first
/// report states them; refused, as Python's `max` refuses, where the
/// capped tests state no supply.
#[test]
fn the_capped_supplies() {
    let (mut before, after) = reports();
    before[0].supply_cap = buffa::MessageField::some(spec_report_rust_proto::ledare::SupplyCap {
        highest: 1.95,
        scale: 1.0833333,
        capped: vec![
            spec_report_rust_proto::ledare::CappedTest {
                test: "test_delay".to_string(),
                stated: vec![1.1, 1.2],
                ..Default::default()
            },
            spec_report_rust_proto::ledare::CappedTest {
                test: "test_static_levels".to_string(),
                stated: vec![1.1],
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    let line = spec_line(&before, &after, &none(), true).unwrap();
    assert!(line.result.ends_with(
        "`delay` and `static_levels` state up to 1.2 of the nominal supply, simulated at 1.083 \
         of it, 1.95 V, the highest that the PDK's voltage figures allow"
    ));
    for test in &mut before[0].supply_cap.get_or_insert_default().capped {
        test.stated.clear();
    }
    assert_eq!(
        spec_line(&before, &after, &none(), true).unwrap_err(),
        "max() iterable argument is empty"
    );
}

/// A test that the check before layout leaves out, capped only after
/// layout, which runs it: said with the tests that both checks cap, each
/// once; and alone where the check before layout caps none.
#[test]
fn a_test_capped_only_after_layout() {
    let (mut before, mut after) = reports_left_to_layout(true);
    let cap = |tests: &[(&str, f64)]| spec_report_rust_proto::ledare::SupplyCap {
        highest: 1.95,
        scale: 1.0833333,
        capped: tests
            .iter()
            .map(
                |(test, stated)| spec_report_rust_proto::ledare::CappedTest {
                    test: test.to_string(),
                    stated: vec![*stated],
                    ..Default::default()
                },
            )
            .collect(),
        ..Default::default()
    };
    before[0].supply_cap = buffa::MessageField::some(cap(&[("test_delay", 1.1)]));
    after[0].supply_cap =
        buffa::MessageField::some(cap(&[("test_delay", 1.1), ("test_area", 1.2)]));
    let line = spec_line(&before, &after, &none(), true).unwrap();
    assert!(
        line.result.ends_with(
            "`delay` and `area` state up to 1.2 of the nominal supply, simulated at 1.083 of it, \
             1.95 V, the highest that the PDK's voltage figures allow"
        ),
        "{}",
        line.result
    );
    before[0].supply_cap = buffa::MessageField::some(cap(&[]));
    after[0].supply_cap = buffa::MessageField::some(cap(&[("test_area", 1.2)]));
    let line = spec_line(&before, &after, &none(), true).unwrap();
    assert!(
        line.result
            .ends_with("`area` states up to 1.2 of the nominal supply, simulated at 1.083 of it, 1.95 V, the highest that the PDK's voltage figures allow"),
        "{}",
        line.result
    );
}

#[test]
fn capped_measurement_instances_appear_in_the_spec_line() {
    use spec_report_rust_proto::ledare::{CappedMeasurement, CappedTest, SupplyCap};
    let (mut before, mut after) = reports();
    let measurement = |instance: &str, tests: &[&str], stated: f64| CappedMeasurement {
        instance: instance.to_string(),
        tests: tests.iter().map(|t| (*t).to_string()).collect(),
        stated,
        ..Default::default()
    };
    before[0].supply_cap = buffa::MessageField::some(SupplyCap {
        highest: 1.95,
        scale: 1.0833333,
        capped_measurements: vec![measurement("gain_high", &["test_delay"], 1.2)],
        ..Default::default()
    });
    after[0].supply_cap = buffa::MessageField::some(SupplyCap {
        highest: 1.95,
        scale: 1.0833333,
        capped_measurements: vec![measurement(
            "gain_high",
            &["test_delay", "test_slopes"],
            1.2,
        )],
        ..Default::default()
    });
    let line = spec_line(&before, &after, &none(), true).unwrap();
    assert!(
        line.result.ends_with(
            "Measurement `gain_high` (in `delay` and `slopes`) states up to 1.2 of the nominal \
             supply, simulated at 1.083 of it, 1.95 V, the highest that the PDK's voltage \
             figures allow"
        ),
        "{}",
        line.result
    );
    before[0].supply_cap.as_option_mut().unwrap().capped = vec![CappedTest {
        test: "test_delay".to_string(),
        stated: vec![1.1],
        ..Default::default()
    }];
    let line = spec_line(&before, &after, &none(), true).unwrap();
    assert!(
        line.result.ends_with(
            "`delay` and measurement `gain_high` (in `delay` and `slopes`) state up to 1.2 of \
             the nominal supply, simulated at 1.083 of it, 1.95 V, the highest that the PDK's \
             voltage figures allow"
        ),
        "{}",
        line.result
    );
}

/// What MR 9 reads of the spec's reports: each check's merged and
/// summarized, and the block's listed expectations after layout.
#[test]
fn merged_and_known() {
    let (before, _) = reports();
    let mut shards = before.clone();
    shards.push(before[0].clone());
    let found = merged(&shards).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].expectations.len(), 1);
    assert_eq!(found[0].expectations[0].evaluations, 2);
    let known = known(&listed(&["postlayout|delay: delay||slower"], &[], &[], &[])).unwrap();
    assert_eq!(
        known.into_iter().collect::<Vec<_>>(),
        [(
            ("test_delay".to_string(), "delay".to_string()),
            "slower".to_string()
        )]
    );
}

/// The gate's reading of the spec's sentences of what its checks leave
/// out: the words again of their kinds and why.
#[test]
fn unsimulated_words_again() {
    assert_eq!(
        unsimulated_words(
            &["monte_carlo".to_string(), "gradients".to_string()],
            "kept"
        ),
        Some(
            "Its tests of Monte Carlo samples and under the gradients across the die aren't \
             simulated, as its BUILD.bazel lists: kept"
                .to_string()
        )
    );
    assert_eq!(unsimulated_words(&["statistics".to_string()], "kept"), None);
}

/// The gate holds the spec's line to its structure: its clauses after the
/// rating a mismatch's or a run's, what its checks leave out its kinds'
/// words, and no item.
#[test]
fn the_gate_holds_its_structure() {
    let (mut before, after) = reports();
    before[0]
        .resting
        .push("without the PDK's stress from the diffusion's length".to_string());
    before[0].chosen.push(mismatches()[1].clone());
    let line = spec_line(
        &before,
        &after,
        &listed(&[], &[], &["gradients|why", "monte_carlo|another"], &[]),
        true,
    )
    .unwrap();
    let table_of = |line: &Line| {
        let processes = vec![crate::table::process_table(
            "sky130A",
            &[Slot::line(line.clone())],
        )];
        let introduction = crate::render::introduction(&processes);
        signoff_table_rust_proto::ledare::signoff::table::SignoffTable {
            target: "//t:t".to_string(),
            block: "//t".to_string(),
            processes,
            introduction,
            ..Default::default()
        }
    };
    assert_eq!(
        crate::gate::consistent(&table_of(&line)),
        Vec::<String>::new()
    );
    let mut broken = line.clone();
    broken.rests_on[1].kind = Kind::UNITS.into();
    let left = broken
        .sentences
        .iter_mut()
        .find(|s| matches!(s.of, Some(Of::LeftOut(_))))
        .expect("a sentence of what is left out");
    if let Some(Of::LeftOut(left)) = &mut left.of {
        left.why = "another reason".to_string();
    }
    broken.items.push(Default::default());
    let found = crate::gate::consistent(&table_of(&broken));
    for problem in [
        "isn't a mismatch's or a run's netlist's",
        "isn't its kinds' and why",
        "it has items",
    ] {
        assert!(
            found.iter().any(|p| p.contains(problem)),
            "{problem}: {found:?}"
        );
    }
    assert_eq!(found.len(), 3, "{found:?}");
}

/// A change of the clauses after a line's rating.
type Mutation = dyn Fn(&mut Vec<Resting>);

/// The gate holds each clause after the spec's rating to its kind's words
/// and to their order: a run's netlist labelled a mismatch, the review's
/// reproduction, fails, as does a mismatch labelled a run's netlist, a
/// mismatch's clause in other words or after a run's, and a run's twice or
/// out of its order.
#[test]
fn the_gate_holds_each_clause_to_its_kind() {
    let (mut before, mut after) = reports();
    before[0]
        .resting
        .push("without the PDK's stress from the diffusion's length".to_string());
    after[0]
        .resting
        .push("with Ledare's rough estimate of the diffusion's stress".to_string());
    before[0].chosen.push(mismatches()[1].clone());
    let line = spec_line(&before, &after, &none(), true).unwrap();
    assert_eq!(
        line.rests_on
            .iter()
            .map(|r| r.kind.as_known())
            .collect::<Vec<_>>(),
        [
            Some(Kind::MISMATCH),
            Some(Kind::NETLIST),
            Some(Kind::NETLIST)
        ]
    );
    let problems = |line: &Line| {
        let processes = vec![crate::table::process_table(
            "sky130A",
            &[Slot::line(line.clone())],
        )];
        let introduction = crate::render::introduction(&processes);
        let table = signoff_table_rust_proto::ledare::signoff::table::SignoffTable {
            target: "//t:t".to_string(),
            block: "//t".to_string(),
            processes,
            introduction,
            ..Default::default()
        };
        crate::gate::consistent(&table)
    };
    assert_eq!(problems(&line), Vec::<String>::new());
    let changed = |change: &dyn Fn(&mut Vec<Resting>)| {
        let mut changed = line.clone();
        change(&mut changed.rests_on);
        changed.resting = changed
            .rests_on
            .iter()
            .map(|r| r.words.as_str())
            .collect::<Vec<_>>()
            .join("; ");
        problems(&changed)
    };
    let mutations: [(&str, &Mutation); 5] = [
        ("a netlist labelled a mismatch", &|r| {
            r[1].kind = Kind::MISMATCH.into()
        }),
        ("a mismatch labelled a netlist", &|r| {
            r[0].kind = Kind::NETLIST.into()
        }),
        ("a mismatch in other words", &|r| {
            r[0].words = "the `mim` mismatch".to_string()
        }),
        ("a mismatch after a run's", &|r| r.swap(0, 1)),
        ("the runs out of their order", &|r| r.swap(1, 2)),
    ];
    for (what, change) in mutations {
        let found = changed(change);
        assert!(
            found
                .iter()
                .any(|p| p.contains("isn't a mismatch's or a run's netlist's")),
            "{what}: {found:?}"
        );
    }
}

#[test]
fn the_spec_line_for_spliced_child_forms_attributes_stress_and_passes_consistency() {
    let (mut before, _) = reports();
    before[0].resting = vec![
        "with first as extracted from its layout; the wiring between buffer's children isn't drawn"
            .to_string(),
        "first: without Ledare's roughly estimated diffusion's stress".to_string(),
    ];
    before[0].stressed.push(ChosenStress {
        estimate: "estimated_diffusion_stress".to_string(),
        phrase: "diffusion's stress".to_string(),
        firmness: "Ledare's rough estimate".to_string(),
        estimated: "Ledare's roughly estimated".to_string(),
        basis: "another PDK's figure".to_string(),
        source: "SKY130's coefficients".to_string(),
        missing: "GF's cards set it to 0".to_string(),
        fingers: 4,
        declined: true,
        sessions: 1,
        instances: 4,
        scaled: 4,
        scales: vec![0.0],
        read_back_sessions: 1,
        read_back_instances: 4,
        read_back_fingers: 4,
        read_back_scales: vec![0.0],
        children: vec!["//blocks/inverter:inverter".to_string()],
        ..Default::default()
    });
    let line = spec_line(&before, &[], &none(), false).unwrap();
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert_eq!(
        line.resting,
        "before layout, with first as extracted from its layout; the wiring between buffer's \
         children isn't drawn and first: without the PDK package's roughly estimated diffusion's \
         stress"
    );
    assert!(line.result.contains(
        "In extracted child `//blocks/inverter:inverter`, its 4 extracted fingers are left without \
         the PDK package's rough estimate of the diffusion's stress, from another PDK's figure, \
         SKY130's coefficients, as GF's cards set it to 0. `//blocks/inverter:inverter`'s \
         exceptions file declines it"
    ));
    let processes = vec![crate::table::process_table(
        "gf180mcuD",
        &[Slot::line(line)],
    )];
    let introduction = crate::render::introduction(&processes);
    let table = signoff_table_rust_proto::ledare::signoff::table::SignoffTable {
        target: "//t:t".to_string(),
        block: "//t".to_string(),
        processes,
        introduction,
        ..Default::default()
    };
    assert_eq!(crate::gate::consistent(&table), Vec::<String>::new());
}

#[test]
fn the_spec_line_for_nested_schematic_child_forms_normalizes_resting_and_passes_consistency() {
    let (mut before, _) = reports();
    before[0].resting = vec![
        "with inverter as extracted from its layout, and buffer as its schematic with its \
         children's forms; the wiring between depth_parent's children isn't drawn"
            .to_string(),
        "buffer: with first and second as extracted from their layouts; the wiring between \
         buffer's children isn't drawn"
            .to_string(),
        "buffer: first: with Ledare's rough estimate of the diffusion's stress, from SKY130's \
         coefficients"
            .to_string(),
        "inverter: with Ledare's rough estimate of the diffusion's stress, from SKY130's \
         coefficients"
            .to_string(),
    ];
    before[0].stressed.push(ChosenStress {
        estimate: "estimated_diffusion_stress".to_string(),
        phrase: "diffusion's stress".to_string(),
        firmness: "Ledare's rough estimate".to_string(),
        estimated: "Ledare's roughly estimated".to_string(),
        basis: "another PDK's figure".to_string(),
        source: "SKY130's coefficients".to_string(),
        missing: "GF's cards set it to 0".to_string(),
        fingers: 10,
        own_scale: 0.5,
        sessions: 1,
        instances: 10,
        scaled: 10,
        scales: vec![0.5],
        read_back_sessions: 1,
        read_back_instances: 10,
        read_back_fingers: 10,
        read_back_scales: vec![0.5],
        children: vec![
            "//blocks/buffer:inverter_x3".to_string(),
            "//blocks/inverter:inverter".to_string(),
        ],
        ..Default::default()
    });
    let line = spec_line(&before, &[], &none(), false).unwrap();
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert!(line.resting.contains(
        "buffer: first: with the PDK package's rough estimate of the diffusion's stress, from \
         SKY130's coefficients"
    ));
    assert!(line.resting.contains(
        "inverter: with the PDK package's rough estimate of the diffusion's stress, from SKY130's \
         coefficients"
    ));
    assert!(line.result.contains(
        "In extracted children `//blocks/buffer:inverter_x3` and `//blocks/inverter:inverter`, \
         its 10 extracted fingers take the children's own scale, 0.5 times the coefficients of \
         the PDK package's rough estimate of the diffusion's stress"
    ));
    let processes = vec![crate::table::process_table(
        "gf180mcuD",
        &[Slot::line(line)],
    )];
    let introduction = crate::render::introduction(&processes);
    let table = signoff_table_rust_proto::ledare::signoff::table::SignoffTable {
        target: "//t:t".to_string(),
        block: "//t".to_string(),
        processes,
        introduction,
        ..Default::default()
    };
    assert_eq!(crate::gate::consistent(&table), Vec::<String>::new());
}

#[test]
fn the_spec_line_rates_postlayout_subsets_ok_with_resting_clause() {
    use spec_report_rust_proto::ledare::{PostlayoutSubset, SampleSubset};

    let (mut before, mut after) = reports();
    before[0]
        .resting
        .push("without the PDK's stress from the diffusion's length".to_string());
    after[0].postlayout_subsets.push(PostlayoutSubset {
        test: "test_slewing".to_string(),
        full_conditions: 225,
        subset_conditions: 25,
        why: "225 extracted corners exceed the budget".to_string(),
        ..Default::default()
    });
    after[0].postlayout_subsets.push(PostlayoutSubset {
        test: "test_common_mode_loop".to_string(),
        full_conditions: 225,
        subset_conditions: 25,
        why: "225 extracted corners exceed the budget".to_string(),
        ..Default::default()
    });
    let line = spec_line(&before, &after, &none(), true).unwrap();
    // Rating stays OK and no Unfinishing sentence is added.
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert!(
        !line
            .sentences
            .iter()
            .any(|s| matches!(s.of, Some(Of::Unfinishing(_))))
    );
    assert_eq!(
        line.rests_on
            .iter()
            .map(|r| (r.kind.as_known(), r.words.as_str()))
            .collect::<Vec<_>>(),
        [
            (
                Some(Kind::NETLIST),
                "before layout, without the PDK's stress from the diffusion's length"
            ),
            (
                Some(Kind::POSTLAYOUT_SUBSET),
                "after layout, 25 of 225 conditions"
            ),
        ]
    );
    assert_eq!(
        line.sentences[0].words,
        "Its expectation met before layout, and after it on the conditions checked"
    );
    assert!(line.result.contains(
        "After layout, `slewing` and `common_mode_loop` run a subset of 25 of 225 conditions, \
         leaving 200 unchecked: 225 extracted corners exceed the budget"
    ));
    let table_of = |line: &Line| {
        let processes = vec![crate::table::process_table(
            "sky130A",
            &[Slot::line(line.clone())],
        )];
        let introduction = crate::render::introduction(&processes);
        signoff_table_rust_proto::ledare::signoff::table::SignoffTable {
            target: "//t:t".to_string(),
            block: "//t".to_string(),
            processes,
            introduction,
            ..Default::default()
        }
    };
    assert_eq!(
        crate::gate::consistent(&table_of(&line)),
        Vec::<String>::new()
    );

    // Gate refuses POSTLAYOUT_SUBSET before NETLIST or duplicated or with "before layout, ".
    let mut swapped = line.clone();
    swapped.rests_on.swap(0, 1);
    swapped.resting = swapped
        .rests_on
        .iter()
        .map(|r| r.words.as_str())
        .collect::<Vec<_>>()
        .join("; ");
    assert!(!crate::gate::consistent(&table_of(&swapped)).is_empty());

    // Distinct subsets per test (conditions vs Monte Carlo samples) name each test in resting.
    after[0].postlayout_subsets[1] = PostlayoutSubset {
        test: "test_offset".to_string(),
        full_conditions: 1,
        subset_conditions: 1,
        samples: vec![SampleSubset {
            measure: "offset".to_string(),
            full_samples: 50,
            subset_samples: 20,
            ..Default::default()
        }],
        why: "50 extracted MC samples exceed the budget".to_string(),
        ..Default::default()
    };
    let mixed = spec_line(&before, &after, &none(), true).unwrap();
    assert_eq!(
        mixed.sentences[0].words,
        "Its expectation met before layout, and after it on the conditions and samples checked"
    );
    assert_eq!(
        mixed.rests_on.last().unwrap().words,
        "after layout, `slewing` 25 of 225 conditions, `offset` 20 of 50 Monte Carlo samples"
    );
    assert_eq!(
        crate::gate::consistent(&table_of(&mixed)),
        Vec::<String>::new()
    );

    // Sample-only subset qualifies the lead sentence by the samples checked.
    after[0].postlayout_subsets.remove(0);
    let sample_only = spec_line(&before, &after, &none(), true).unwrap();
    assert_eq!(
        sample_only.sentences[0].words,
        "Its expectation met before layout, and after it on the samples checked"
    );
    assert_eq!(
        crate::gate::consistent(&table_of(&sample_only)),
        Vec::<String>::new()
    );
}
