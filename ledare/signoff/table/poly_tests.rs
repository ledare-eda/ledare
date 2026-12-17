// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The poly checks' lines, ported from table_test.py's cases of them
//! (PolyLinesTest's, and LinesTest's of a check with nothing that it
//! holds), on reports made up for them as `_poly_report` makes them; then
//! what their structure holds, of known reports and of mutations of a
//! composed line.

use listing::Taken;
use poly_currents_report_rust_proto::ledare::PolyRun;
use signoff_table_rust_proto::ledare::signoff::table::{Rating, estimate_note, resting};

use super::*;
use crate::electromigration::tests::{block, listed, taking};

/// A poly check's report on gf180mcuD of one net, vdd, whose worst run is
/// at `ratio` of `limit`, by Ledare's estimates where `estimated`, of
/// narrow poly's width and drop, 1 mV, along which its run drops `drop_mv`
/// (`_poly_report`).
fn poly_report(
    hazard: &str,
    ratio: f64,
    over: bool,
    limit: f64,
    estimated: bool,
    drop_mv: f64,
) -> PolyCurrentsReport {
    let narrow = hazard == NARROW;
    let mut run = PolyRun {
        ma: 0.1,
        ma_per_um: 0.5,
        width_um: 0.2,
        narrowest_um: 0.2,
        ratio,
        over,
        ..PolyRun::default()
    };
    if narrow {
        run.drop_mv = drop_mv;
        run.critical = drop_mv >= 1.0;
    }
    let critical = run.critical;
    let mut found = PolyCurrentsReport {
        cell: "toy".into(),
        pdk: "gf180mcuD".into(),
        poly_shapes: 4,
        declared: vec!["the DC state midway".into()],
        source: "GF180MCU design manual".into(),
        guideline: estimated,
        conditions: "tt, 90 °C, vdd 1.62, 1.8 and 1.949 V".into(),
        states: vec!["midway".into()],
        least_um: if narrow { 0.18 } else { 0.0 },
        drop_limit_mv: if narrow { 1.0 } else { 0.0 },
        nets: vec![PolyNet {
            item: "vdd".into(),
            runs: vec![run],
            limit,
            ratio: if critical || !narrow { ratio } else { 0.0 },
            over,
            ..PolyNet::default()
        }],
        ..PolyCurrentsReport::default()
    };
    if estimated {
        let figure = |field: &str, estimate: &str, basis: &str, source: &str, missing: &str| {
            EstimatedFigure {
                hazard: hazard.into(),
                field: field.into(),
                estimate: estimate.into(),
                firmness: "Ledare's rough estimate".into(),
                basis: basis.into(),
                source: source.into(),
                missing: missing.into(),
                held: 1,
                ..EstimatedFigure::default()
            }
        };
        found.estimated = vec![
            figure(
                "figure",
                "estimated_narrow_poly",
                "the same PDK's figure",
                "GF180MCU's MP.9",
                "it gives no width",
            ),
            figure(
                "drop",
                "estimated_narrow_poly_drop",
                "a rule of thumb",
                "a tenth of a small matched pair's offset",
                "it gives no drop",
            ),
        ];
    }
    found
}

fn line_of(found: &PolyCurrentsReport, listed: &Listed, check: &str) -> Line {
    poly_currents_line(found, listed, &block("//t"), check).expect("a line")
}

/// The current against the PDK's figure
/// (`test_the_current_against_the_pdk_s_figure`).
#[test]
fn the_current_against_the_pdk_s_figure() {
    let line = line_of(
        &poly_report(CHECK, 0.3, false, 1.0, false, 2.0),
        &listed(&[], &[], Default::default()),
        CHECK,
    );
    assert_eq!(
        (line.check.as_str(), line.rating.as_known()),
        ("Poly currents", Some(Rating::OK))
    );
    assert!(
        line.result.contains("Worst 0.30 of 1 mA per µm, `vdd`"),
        "{}",
        line.result
    );
    assert!(
        line.by
            .contains("each run of poly's current per µm of its width"),
        "{}",
        line.by
    );
    assert_eq!(line.resting, "");
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// A run over the figure that the block doesn't list fails
/// (`test_a_run_over_the_figure_unlisted_fails`).
#[test]
fn a_run_over_the_figure_unlisted_fails() {
    let line = line_of(
        &poly_report(CHECK, 1.5, true, 1.0, false, 2.0),
        &listed(&[], &[], Default::default()),
        CHECK,
    );
    assert_eq!(line.rating.as_known(), Some(Rating::NOT_OK));
    assert!(
        line.result.contains("vdd's poly is over its figure"),
        "{}",
        line.result
    );
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// A least, its ratio the width's to the figure, below 1 where it falls
/// short, against Ledare's estimates of the width and of the drop, each
/// named for what it holds
/// (`test_the_narrowest_width_against_ledare_s_estimates`).
#[test]
fn the_narrowest_width_against_ledare_s_estimates() {
    let line = line_of(
        &poly_report(NARROW, 1.8, true, 0.36, true, 2.0),
        &listed(&["narrow_poly|vdd|2|w"], &[], Default::default()),
        NARROW,
    );
    assert_eq!(
        (line.check.as_str(), line.rating.as_known()),
        ("Narrow poly", Some(Rating::NOT_OK))
    );
    assert!(
        line.result
            .contains("Worst 0.56 of at least 0.36 µm, `vdd`"),
        "{}",
        line.result
    );
    assert!(line.result.contains("Accepts `vdd`"), "{}", line.result);
    assert_eq!(
        line.resting,
        "the width against the PDK package's rough estimate; the drop against the PDK package's \
         rough estimate"
    );
    assert!(
        line.by.contains(
            "The PDK package's rough estimate, from the same PDK's figure, GF180MCU's MP.9, as it \
             gives no width; the PDK package's rough estimate, from a rule of thumb"
        ),
        "{}",
        line.by
    );
    assert!(
        line.by
            .contains("by its narrowest width where its DC drop is 1 mV or more"),
        "{}",
        line.by
    );
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// A narrow run whose drop is below the figure is no shortfall
/// (`test_no_run_whose_drop_is_critical`).
#[test]
fn no_run_whose_drop_is_critical() {
    let line = line_of(
        &poly_report(NARROW, 1.8, false, 0.36, true, 0.5),
        &listed(&[], &[], Default::default()),
        NARROW,
    );
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert!(
        line.result
            .contains("No run of poly whose DC drop is 1 mV or more"),
        "{}",
        line.result
    );
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// The block's own drop, 3 mV, in place of the estimate's, leaves the run
/// that drops 2 mV uncritical, and the line says what it gives
/// (`test_the_block_s_own_drop`).
#[test]
fn the_block_s_own_drop() {
    let line = line_of(
        &poly_report(NARROW, 1.8, true, 0.36, true, 2.0),
        &listed(
            &[],
            &[],
            taking(&[], &[("estimated_narrow_poly_drop", "why", 3.0)]),
        ),
        NARROW,
    );
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert!(
        line.result
            .contains("No run of poly whose DC drop is 3 mV or more"),
        "{}",
        line.result
    );
    assert!(
        line.result.contains(
            "Its exceptions file gives 3 mV in place of the PDK package's rough estimate, 1 mV: why"
        ),
        "{}",
        line.result
    );
    assert!(line.resting.contains(
        "the drop against the block's own figure, in place of the PDK package's estimate"
    ));
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// A declined estimate, of the width or of the drop, leaves the line
/// Unchecked (`test_a_declined_estimate_leaves_the_line_unchecked`).
#[test]
fn a_declined_estimate_leaves_the_line_unchecked() {
    for estimate in ["estimated_narrow_poly", "estimated_narrow_poly_drop"] {
        let line = line_of(
            &poly_report(NARROW, 0.5, false, 0.36, true, 2.0),
            &listed(&[], &[], taking(&[(estimate, "why")], &[])),
            NARROW,
        );
        assert_eq!(
            line.rating.as_known(),
            Some(Rating::UNCHECKED),
            "{estimate}"
        );
        assert!(
            line.result
                .contains("declined, as its exceptions file lists: why"),
            "{}",
            line.result
        );
        assert_eq!(problems(&line), Vec::<String>::new());
    }
}

/// A block without poly: OK, as nothing is at risk, saying so, by the
/// count that found it; and so where its exceptions file names the check
/// in `unchecked` (`test_a_check_with_nothing_that_it_holds`, its poly
/// line).
#[test]
fn a_check_with_nothing_that_it_holds() {
    for why in ["", "capacitors only"] {
        let unchecked = format!("poly_currents|{why}");
        let unchecked: Vec<&str> = if why.is_empty() {
            Vec::new()
        } else {
            vec![unchecked.as_str()]
        };
        let found = PolyCurrentsReport {
            cell: "toy".into(),
            pdk: "sky130A".into(),
            source: "a source".into(),
            ..PolyCurrentsReport::default()
        };
        let line = line_of(&found, &listed(&[], &unchecked, Default::default()), CHECK);
        assert_eq!(
            (
                line.result.as_str(),
                line.rating.as_known(),
                line.by.as_str()
            ),
            ("No poly", Some(Rating::OK), "Flattened layout: no poly")
        );
        assert_eq!(problems(&line), Vec::<String>::new());
    }
}

/// What only the report decides, held from a known report: each net by
/// its worst run, its figures, of narrow poly a least's in µm, the run's
/// point and instance, state and condition, and what the block lists.
#[test]
fn each_item_is_its_net() {
    let mut found = poly_report(NARROW, 1.8, true, 0.36, true, 2.0);
    let run = &mut found.nets[0].runs[0];
    run.x_um = 1.25;
    run.y_um = -4.5;
    run.instance = "X1".into();
    run.state = "midway".into();
    run.condition = "ss, 125 °C".into();
    let line = line_of(
        &found,
        &listed(&["narrow_poly|vdd|2|w"], &[], Default::default()),
        NARROW,
    );
    let item = &line.items[0];
    assert_eq!(
        (
            item.item.as_str(),
            item.held,
            item.value,
            item.limit,
            item.ratio,
            item.unit.as_str(),
            item.least,
            item.over,
            item.state.as_str(),
            item.condition.as_str(),
            item.accepted.as_str(),
            item.at_most,
        ),
        (
            "vdd",
            true,
            0.2,
            0.36,
            1.8,
            "um",
            true,
            true,
            "midway",
            "ss, 125 °C",
            "w",
            Some(2.0),
        )
    );
    assert_eq!(item.estimate, "estimated_narrow_poly");
    let place = &item.places[0];
    assert_eq!(
        (
            place.nets.as_slice(),
            place.cell.as_str(),
            place.x_um,
            place.y_um
        ),
        (["vdd".to_string()].as_slice(), "X1", Some(1.25), Some(-4.5))
    );
    assert!(
        item.detail.contains("at (1.25, -4.5) um, in X1"),
        "{}",
        item.detail
    );
    let current = line_of(
        &poly_report(CHECK, 0.3, false, 1.0, false, 2.0),
        &listed(&[], &[], Default::default()),
        CHECK,
    );
    let item = &current.items[0];
    assert_eq!(
        (item.held, item.value, item.unit.as_str(), item.least),
        (true, 0.5, "mA per um", false)
    );
}

/// Ties for the worst, several figures, and more than four items at it.
#[test]
fn the_items_at_the_worst() {
    let mut found = poly_report(CHECK, 0.3, false, 1.0, false, 2.0);
    let net = found.nets[0].clone();
    found.nets = (1..=6)
        .map(|n| PolyNet {
            item: format!("n{n}"),
            limit: if n == 6 { 2.0 } else { 1.0 },
            ..net.clone()
        })
        .collect();
    let line = line_of(&found, &listed(&[], &[], Default::default()), CHECK);
    assert!(
        line.result
            .starts_with("Worst 0.30 of their figures, 6 items, `n1`, `n2`, `n3` and 3 more"),
        "{}",
        line.result
    );
    assert_eq!(problems(&line), Vec::<String>::new());
    let mut found = poly_report(NARROW, 1.8, true, 0.36, true, 2.0);
    let net = found.nets[0].clone();
    found.nets.push(PolyNet {
        item: "vss".into(),
        limit: 0.5,
        ..net
    });
    let line = line_of(
        &found,
        &listed(
            &["narrow_poly|vdd|2|w", "narrow_poly|vss|2|w"],
            &[],
            Default::default(),
        ),
        NARROW,
    );
    assert!(
        line.result
            .starts_with("Worst 0.56 of their figures, `vdd` and `vss`"),
        "{}",
        line.result
    );
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// Each mutation of a composed line's structure that leaves its words is a
/// problem of `problems`, named by `problem`.
fn caught(line: &Line, problem: &str, mutate: impl Fn(&mut Line)) {
    assert_eq!(problems(line), Vec::<String>::new(), "{line:?}");
    let mut changed = line.clone();
    mutate(&mut changed);
    let words = (
        &changed.check,
        &changed.by,
        &changed.result,
        &changed.resting,
    );
    assert_eq!(
        words,
        (&line.check, &line.by, &line.result, &line.resting),
        "{problem}"
    );
    let found = problems(&changed);
    assert!(found.iter().any(|p| p == problem), "{problem}: {found:?}");
}

/// A line's structure as its words and its other structure say it.
#[test]
fn a_lines_structure_is_its_words() {
    let narrow = line_of(
        &poly_report(NARROW, 1.8, true, 0.36, true, 2.0),
        &listed(&["narrow_poly|vdd|2|w"], &[], Default::default()),
        NARROW,
    );
    caught(&narrow, "an item isn't a net's", |l| {
        l.items[0].least = false
    });
    caught(&narrow, "an item isn't a net's", |l| {
        l.items[0].held = false
    });
    // The words' unit isn't the report's, which the structure keeps.
    caught(&narrow, "an item isn't a net's", |l| {
        l.items[0].unit = "µm".into()
    });
    caught(&narrow, "an item's place isn't its net's", |l| {
        l.items[0].places[0].nets = vec!["vss".into()];
    });
    caught(&narrow, "an item's place isn't its net's", |l| {
        l.items[0].places[0].y_um = None;
    });
    caught(&narrow, "its worst isn't its items'", |l| {
        l.items[0].ratio = 1.5
    });
    caught(&narrow, "its worst isn't its items'", |l| {
        l.items[0].limit = 0.5
    });
    caught(
        &narrow,
        "an accepted item doesn't carry its acceptance's reason and bound",
        |l| l.items[0].at_most = Some(1.0),
    );
    caught(&narrow, "an estimate's shortfall isn't its items'", |l| {
        l.checked_by.get_or_insert_default().estimates[1].short = false;
    });
    caught(&narrow, "a clause isn't its estimate's", |l| {
        l.rests_on[1].kind = resting::Kind::AGAINST_OWN_FIGURE.into();
    });
    caught(
        &narrow,
        "what checked it isn't its source's or estimates', states' and conditions'",
        |l| l.checked_by.get_or_insert_default().measured = "each run".into(),
    );
    caught(
        &narrow,
        "what checked it isn't its source's or estimates', states' and conditions'",
        |l| l.checked_by.get_or_insert_default().estimates[0].firmness = "Ledare's".into(),
    );
    let mut with_activity = poly_report(CHECK, 0.3, false, 1.0, false, 2.0);
    with_activity.activities = vec!["cycling".into()];
    with_activity.activities_unchecked = "no figure holds them".into();
    let current = line_of(&with_activity, &listed(&[], &[], Default::default()), CHECK);
    assert!(
        current
            .result
            .contains("Over the activity cycling, unchecked: no figure holds them"),
        "{}",
        current.result
    );
    caught(
        &current,
        "what it leaves out of the activities isn't its words",
        |l| {
            for s in &mut l.sentences {
                if let Some(Says::LeftOut(left_out)) = &mut s.of
                    && left_out.whose.as_known() == Some(Whose::REPORT)
                {
                    left_out.what.push("settling".into());
                }
            }
        },
    );
    caught(&current, "an item isn't a net's", |l| {
        l.items[0].held = false
    });
    caught(&current, "its worst isn't its items'", |l| {
        l.items[0].ratio = 0.4
    });
    let given = line_of(
        &poly_report(NARROW, 1.8, true, 0.36, true, 2.0),
        &listed(
            &[],
            &[],
            taking(&[], &[("estimated_narrow_poly_drop", "why", 3.0)]),
        ),
        NARROW,
    );
    caught(&given, "a note isn't its estimate's", |l| {
        l.checked_by.get_or_insert_default().estimates[1].ledares[0].value = 2.0;
    });
    let declined = line_of(
        &poly_report(NARROW, 0.5, false, 0.36, true, 2.0),
        &listed(&[], &[], taking(&[("estimated_narrow_poly", "why")], &[])),
        NARROW,
    );
    caught(&declined, "a note isn't its estimate's", |l| {
        l.checked_by.get_or_insert_default().estimates[0].why = "another".into();
    });
    let note = declined.sentences.iter().any(|s| {
        matches!(&s.of, Some(Says::Estimate(n)) if n.kind.as_known() == Some(estimate_note::Kind::DECLINED))
    });
    assert!(note);
}

/// What table.py raises is refused in its words: a run of no width that
/// the block's own figure holds, as the test's verdict raises it; an
/// override without a figure; a declined estimate of no firmness.
#[test]
fn what_table_py_raises_is_refused() {
    let mut found = poly_report(NARROW, 1.8, true, 0.36, true, 2.0);
    found.nets[0].runs[0].narrowest_um = 0.0;
    let refused = |found: &PolyCurrentsReport, taken: Taken| {
        poly_currents_line(found, &listed(&[], &[], taken), &block("//t"), NARROW)
            .expect_err("refused")
    };
    assert_eq!(
        refused(
            &found,
            taking(&[], &[("estimated_narrow_poly", "why", 2.5)])
        ),
        "float division by zero"
    );
    let mut taken = taking(&[], &[("estimated_narrow_poly_drop", "why", 3.0)]);
    taken.figures = Default::default();
    let found = poly_report(NARROW, 1.8, true, 0.36, true, 2.0);
    assert_eq!(refused(&found, taken), "'estimated_narrow_poly_drop'");
    let mut found = poly_report(NARROW, 0.5, false, 0.36, true, 2.0);
    found.estimated[0].firmness = String::new();
    assert_eq!(
        refused(&found, taking(&[("estimated_narrow_poly", "why")], &[])),
        "string index out of range"
    );
}

/// A guideline's line, as the hazard loop makes it one, its purposes after
/// what checked it, "For <purposes>" where that is all of it: consistent,
/// and a purpose that its words don't say a problem.
#[test]
fn a_guidelines_line_names_its_purposes() {
    let answers = signoff_tool_rust_proto::ledare::SignoffToolConfig::default();
    let narrow_entry = crate::pool_shared::testing::entry("sky130A", NARROW);
    let made = |found: &PolyCurrentsReport| {
        crate::lines::as_guideline(
            &narrow_entry,
            &answers,
            line_of(
                found,
                &listed(&["narrow_poly|vdd|2|w"], &[], Default::default()),
                NARROW,
            ),
        )
        .expect("a guideline's")
    };
    let line = made(&poly_report(NARROW, 1.8, true, 0.36, true, 2.0));
    assert!(
        line.by.ends_with("; for electrical performance"),
        "{}",
        line.by
    );
    caught(
        &line,
        "what checked it isn't its source's or estimates', states' and conditions'",
        |l| l.checked_by.get_or_insert_default().purposes[0].words = "reliability".into(),
    );
    let mut sourceless = poly_report(NARROW, 1.8, true, 0.36, false, 2.0);
    sourceless.source = String::new();
    let line = made(&sourceless);
    assert_eq!(line.by, "For electrical performance");
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// A report that names an estimate twice, each its own clause, in the
/// estimates' order, and a net whose figure is NaN, whose worst's figure
/// is no figure's equal: both consistent, as the probe found them.
#[test]
fn twice_an_estimate_and_a_nan_figure() {
    let mut found = poly_report(NARROW, 1.8, true, 0.36, true, 2.0);
    let mut twice = found.estimated[1].clone();
    twice.firmness = "Ledare's estimate".into();
    found.estimated.push(twice);
    let line = line_of(
        &found,
        &listed(&["narrow_poly|vdd|2|w"], &[], Default::default()),
        NARROW,
    );
    assert!(
        line.resting.ends_with(
            "the drop against the PDK package's rough estimate; the drop against the PDK \
             package's estimate"
        ),
        "{}",
        line.resting
    );
    assert_eq!(problems(&line), Vec::<String>::new());
    let mut found = poly_report(CHECK, 0.0, false, 1.0, false, 2.0);
    found.nets[0].limit = f64::NAN;
    let line = line_of(&found, &listed(&[], &[], Default::default()), CHECK);
    assert!(
        line.result.starts_with("Worst 0 of nan mA per µm, `vdd`"),
        "{}",
        line.result
    );
    assert_eq!(problems(&line), Vec::<String>::new());
}

/// The review's must-fixes, each a mutation of a composed line that leaves
/// its words: a bound on an item that no acceptance names; a net over its
/// figure on a line rated OK; and a line of seven held copies of an
/// overridden estimate, which table.py composes and the gate takes, each
/// matched clause by clause. And nothing of another family's line.
#[test]
fn the_reviews_mutations() {
    let current = line_of(
        &poly_report(CHECK, 0.5, false, 1.0, false, 2.0),
        &listed(&[], &[], Default::default()),
        CHECK,
    );
    caught(
        &current,
        "an item's reason is named by no acceptance",
        |l| {
            l.items[0].at_most = Some(2.0);
        },
    );
    caught(&current, "its rating isn't its items' over", |l| {
        l.items[0].over = true;
    });
    let mut found = poly_report(CHECK, 0.5, false, 1.0, false, 2.0);
    found.estimated = vec![
        EstimatedFigure {
            estimate: "estimated_poly_currents".into(),
            field: "figure".into(),
            firmness: "rough".into(),
            held: 1,
            ..EstimatedFigure::default()
        };
        7
    ];
    found.pdk = "sky130A".into();
    let line = line_of(
        &found,
        &listed(
            &[],
            &[],
            taking(&[], &[("estimated_poly_currents", "why", 2.0)]),
        ),
        CHECK,
    );
    assert!(
        line.by.starts_with(
            "The block's own figure, in place of rough, from , , as ; the block's own"
        ),
        "{}",
        line.by
    );
    assert_eq!(line.by.matches("the block's own figure").count(), 6);
    assert_eq!(problems(&line), Vec::<String>::new());
    let other = crate::words::single("LVS", "", crate::words::note("Matches"), Rating::OK);
    assert_eq!(problems(&other), Vec::<String>::new());
}
/// Words for every position that a kept rule reads past: `gate::HOSTILE`
/// and the gate-words review's ("; at ", "its limits at", a column's " °C",
/// leading and trailing spaces, letters beyond ASCII).
fn kept_words() -> Vec<String> {
    crate::gate::HOSTILE
        .iter()
        .map(|w| w.to_string())
        .chain(
            [
                "; at ",
                "with after layout, ; at ",
                "its limits at",
                ", its limits at 90 °C",
                " leading",
                "trailing ",
                "åäö 漢字",
            ]
            .map(String::from),
        )
        .collect()
}

/// The poly lines' "What checked it", whose rebuilt tail and estimates'
/// forms the gate strips (`problems`), of a source and conditions of any
/// words, with Ledare's estimates and without, with states and without
/// (the gate-words review's, of every word): each composed line passes the
/// whole gate.
#[test]
fn what_checked_it_of_any_words() {
    for w in kept_words() {
        for estimated in [false, true] {
            for states in [true, false] {
                let mut report = poly_report(NARROW, 0.5, false, 0.36, estimated, 2.0);
                report.source = w.clone();
                report.conditions = w.clone();
                if !states {
                    report.states.clear();
                }
                let line = line_of(&report, &listed(&[], &[], Taken::default()), NARROW);
                assert_eq!(
                    crate::gate::consistent_line(&line),
                    Vec::<String>::new(),
                    "{w:?} {estimated} {states}: {}",
                    line.by
                );
            }
        }
    }
}

/// The kept rules of this family's "What checked it" (decision 9 of the
/// proposal's items' contract), field by field: each report text field
/// that lands in or before what they read, the source, the conditions, a state and the estimates' text, set to every word of
/// `gate::hostile_text`, through the whole gate.
#[test]
fn the_kept_rules_of_every_field() {
    use crate::gate::{Field, estimate_fields, holds_of_every_field};
    type R = PolyCurrentsReport;
    let mut fields: Vec<Field<R>> = vec![
        (
            "the source",
            Box::new(|r: &mut R, w: &str| r.source = w.into()),
        ),
        (
            "the conditions",
            Box::new(|r: &mut R, w: &str| r.conditions = w.into()),
        ),
        (
            "a state",
            Box::new(|r: &mut R, w: &str| r.states = vec![w.into()]),
        ),
    ];
    fields.extend(estimate_fields(|r: &mut R| &mut r.estimated));
    for check in [NARROW, CHECK] {
        let base = poly_report(check, 0.5, false, 0.36, true, 2.0);
        holds_of_every_field(&base, &fields, |report| {
            Ok(vec![poly_currents_line(
                report,
                &listed(&[], &[], Taken::default()),
                &block("//t"),
                check,
            )?])
        });
    }
}

/// The first bounded item of `line` as the dispatcher takes it: what its
/// bound bounds, its words and what it counts.
fn bounded_item(
    line: &Line,
) -> (
    Option<signoff_table_rust_proto::ledare::signoff::table::Bound>,
    String,
    String,
) {
    let linked = crate::accepts::link(line.clone());
    let item = linked
        .items
        .iter()
        .find(|i| i.at_most.is_some())
        .expect("a bounded item");
    eprintln!(
        "BOUNDEX {} `{}`: {:?} {:?} {:?} {:?}",
        line.check, item.item, item.at_most, item.bound, item.bound_words, item.counts
    );
    (
        item.bound.as_known(),
        item.bound_words.clone(),
        item.counts.clone(),
    )
}

/// What a narrow poly entry's bound bounds (`Item.bound`): the ratio, of
/// every bound, the gate holding each of its bound's fields.
#[test]
fn what_a_bound_bounds() {
    for bound in ["nan", "-0", "0", "inf", "-inf", "1", "2"] {
        let entry = format!("narrow_poly|vdd|{bound}|w");
        // A bound whose words table.py refuses, a NaN's count, refuses
        // the line.
        let Ok(line) = poly_currents_line(
            &poly_report(NARROW, 1.8, true, 0.36, true, 2.0),
            &listed(&[entry.as_str()], &[], Default::default()),
            &block("//t"),
            NARROW,
        ) else {
            continue;
        };
        assert!(crate::gate::bounds_are_held(&line) > 0, "{bound}");
        bounded_item(&line);
    }
}

/// A narrow poly entry's bound of 2: a share of the figure, the ratio of
/// the figure to the narrowest width, which its words turn over.
#[test]
fn a_narrow_runs_bound_in_words() {
    let line = line_of(
        &poly_report(NARROW, 1.8, true, 0.36, true, 2.0),
        &listed(&["narrow_poly|vdd|2|w"], &[], Default::default()),
        NARROW,
    );
    assert_eq!(
        bounded_item(&line),
        (
            Some(signoff_table_rust_proto::ledare::signoff::table::Bound::RATIO),
            "at least 0.50 of the figure".to_string(),
            String::new()
        )
    );
}

/// Every double of the poly report's nets and runs that the gate reads, each set alone to NaN, -0, 0
/// and both infinities (`gate::SPECIAL`): each line that the composer makes
/// passes the whole gate.
#[test]
fn the_lines_of_every_double() {
    use crate::gate::{Double, holds_of_every_double};
    type R = PolyCurrentsReport;
    fn net(r: &mut R, set: impl Fn(&mut PolyNet)) {
        for n in &mut r.nets {
            set(n);
        }
    }
    fn run(r: &mut R, set: impl Fn(&mut PolyRun)) {
        for n in &mut r.nets {
            for run in &mut n.runs {
                set(run);
            }
        }
    }
    let fields: Vec<Double<R>> = vec![
        (
            "a net's figure",
            Box::new(|r: &mut R, v: f64| net(r, |n| n.limit = v)),
        ),
        (
            "a net's ratio",
            Box::new(|r: &mut R, v: f64| net(r, |n| n.ratio = v)),
        ),
        (
            "a net's mark",
            Box::new(|r: &mut R, v: f64| net(r, |n| n.at_most = v)),
        ),
        (
            "a run's current",
            Box::new(|r: &mut R, v: f64| run(r, |x| x.ma = v)),
        ),
        (
            "a run's current per um",
            Box::new(|r: &mut R, v: f64| run(r, |x| x.ma_per_um = v)),
        ),
        (
            "a run's width",
            Box::new(|r: &mut R, v: f64| run(r, |x| x.width_um = v)),
        ),
        (
            "a run's narrowest",
            Box::new(|r: &mut R, v: f64| run(r, |x| x.narrowest_um = v)),
        ),
        (
            "a run's x",
            Box::new(|r: &mut R, v: f64| run(r, |x| x.x_um = v)),
        ),
        (
            "a run's y",
            Box::new(|r: &mut R, v: f64| run(r, |x| x.y_um = v)),
        ),
        (
            "a run's ratio",
            Box::new(|r: &mut R, v: f64| run(r, |x| x.ratio = v)),
        ),
        (
            "a run's drop",
            Box::new(|r: &mut R, v: f64| run(r, |x| x.drop_mv = v)),
        ),
        (
            "a run's judged current",
            Box::new(|r: &mut R, v: f64| run(r, |x| x.judged_ma_per_um = Some(v))),
        ),
    ];
    for (check, estimated) in [(NARROW, true), (CHECK, false), (CHECK, true)] {
        let base = poly_report(check, 1.8, true, 0.36, estimated, 2.0);
        let composed = holds_of_every_double(&base, &fields, |report| {
            Ok(vec![poly_currents_line(
                report,
                &listed(&[&format!("{check}|vdd|2|w")], &[], Default::default()),
                &block("//t"),
                check,
            )?])
        });
        assert!(composed.iter().any(|(_, n)| *n > 0), "{composed:?}");
    }
}
