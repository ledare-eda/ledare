// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The reader's, the printer's and the checker's tests of reductions over a
//! test's conditions, `peak_to_peak(..., over = ..., per = ...)`
//! (proposals/done/spec_reductions.md, step 5): the proposal's worked examples,
//! the comparator's kickback and a spread over temperature, as fixtures,
//! and each rule's refusal at its place; and of a spread by ratio,
//! `greatest_to_least_ratio(...)` (proposals/done/decibels_and_ratios.md, step
//! 6), its kinds of member and what it refuses.

use bounds::arithmetic::Operand;

use crate::tests::{BENCH, SPEC, diagnostics, replaced, schema};
use crate::{File, check_derived, format, read_bench, read_spec};

/// `SPEC` with `test`, a test's entry, before its `area` test, and
/// `formulas` above it.
fn spec_with_test(formulas: &str, test: &str) -> String {
    let spec = replaced(
        SPEC,
        "        \"area\": test(",
        &format!("{test}\n        \"area\": test("),
    );
    if formulas.is_empty() {
        spec
    } else {
        format!("{formulas}\n\n{spec}")
    }
}

/// The supply current's test of the proposal's spread over temperature,
/// whose expectations are `expect`.
fn drift(conditions: &str, expect: &str) -> String {
    spec_with_test(
        "",
        &format!(
            "        \"drift\": test(\n            conditions = {conditions},\n            measures = [levels := bench().levels],\n            expect = [\n                {expect},\n            ],\n        ),"
        ),
    )
}

const PVT: &str = "corners(\"tt\", \"ss\") * temperatures(-40, 27, 125) * supplies(0.9, 1.1)";

#[test]
fn a_spread_over_temperature_reads_in_its_three_readings() {
    // The proposal's three readings of the Miller OTA's supply current:
    // a drift at a fixed supply, a variation over one part's operating
    // range and a total over parts.
    let spec = drift(
        PVT,
        "at_most(\n                    peak_to_peak(levels.currents[\"VDD\"], over = \"temperature\", per = [\"corner\", \"supply\"]),\n                    q(\"5 uA\"),\n                    label = \"drift\",\n                ),\n                at_most(\n                    peak_to_peak(levels.currents[\"VDD\"], over = [\"temperature\", \"supply\"], per = \"corner\"),\n                    q(\"10 uA\"),\n                    label = \"variation\",\n                ),\n                at_most(\n                    peak_to_peak(levels.currents[\"VDD\"], over = [\"corner\", \"temperature\", \"supply\"]),\n                    q(\"20 uA\"),\n                    label = \"total\",\n                )",
    );
    assert_eq!(diagnostics(BENCH, &spec), Vec::<String>::new());
    let model = read_spec(&spec).expect("reads");
    let test = model
        .tests
        .iter()
        .find(|test| test.name == "drift")
        .expect("drift");
    let names = |axes: &crate::model::AxisNames| -> Vec<String> {
        axes.names.iter().map(|name| name.name.clone()).collect()
    };
    let drift = &test.expectations[0];
    assert!(drift.peak_to_peak);
    assert_eq!(names(&drift.over), ["temperature"]);
    assert_eq!(names(&drift.per), ["corner", "supply"]);
    let total = &test.expectations[2];
    assert_eq!(names(&total.over), ["corner", "temperature", "supply"]);
    assert!(!total.per.is_set());
    // The canonical text writes one name as a string and several as a list,
    // `over` before `per`, and reads back to the same model.
    let printed = format(&spec, File::Spec).expect("formats");
    for written in [
        "over = \"temperature\",\n                        per = [\"corner\", \"supply\"],\n",
        "over = [\"temperature\", \"supply\"],\n                        per = \"corner\",\n",
    ] {
        assert!(printed.contains(written), "{printed}");
    }
    let listed_one = spec.replace("per = \"corner\"", "per = [\"corner\"]");
    assert_eq!(format(&listed_one, File::Spec).expect("formats"), printed);
}

#[test]
fn an_added_axis_is_an_error_until_a_list_names_it() {
    // At corners and temperatures, the nominal supply, a spread over the
    // temperature at each corner reads; adding supplies to the conditions
    // makes it an error that names the supply in neither list, until the
    // author states which list it is in.
    let expect = "at_most(peak_to_peak(levels.currents[\"VDD\"], over = \"temperature\", per = \"corner\"), q(\"5 uA\"), label = \"drift\")";
    let before = drift(
        "corners(\"tt\", \"ss\") * temperatures(-40, 27, 125)",
        expect,
    );
    assert_eq!(diagnostics(BENCH, &before), Vec::<String>::new());
    let added = drift(PVT, expect);
    assert_eq!(
        diagnostics(BENCH, &added),
        [
            "spec:45:38: peak_to_peak(...)'s argument varies over supply, which neither over nor per names: name each axis that it varies over in one of them, those that it collapses in over and those that it keeps in per"
        ]
    );
    for (over, per) in [
        ("\"temperature\"", "[\"corner\", \"supply\"]"),
        ("[\"temperature\", \"supply\"]", "\"corner\""),
    ] {
        let named = drift(
            PVT,
            &format!(
                "at_most(peak_to_peak(levels.currents[\"VDD\"], over = {over}, per = {per}), q(\"5 uA\"), label = \"drift\")"
            ),
        );
        assert_eq!(
            diagnostics(BENCH, &named),
            Vec::<String>::new(),
            "{over} {per}"
        );
    }
}

#[test]
fn the_comparator_s_kickback_reduces_over_its_input_axis() {
    // The comparator's stimulus, a gain code and an input together, is one
    // axis of points, over which its kickback's spread is one value of the
    // whole test; a derived value reduces each run's comparisons first, as
    // an expression holds one reduction, and the threshold, one value a
    // run, is reduced in place.
    let test = |over: &str| {
        format!(
            "        \"kickback\": test(\n            conditions = points(\n                \"input\",\n                columns = [\"g2\", \"common_mode\"],\n                rows = [[q(\"0 1\"), q(\"0 1\")], [q(\"0 1\"), q(\"0.5 1\")], [q(\"1 1\"), q(\"0 1\")], [q(\"1 1\"), q(\"0.5 1\")]],\n            ),\n            measures = [run := bench().settling],\n            derived = [kick := greatest(abs(run.levels))],\n            expect = [\n                at_most(peak_to_peak(kick, over = {over}), q(\"200 uV\"), label = \"kickback_variation\"),\n                at_most(peak_to_peak(run.kick, over = {over}), q(\"200 uV\"), label = \"offset_variation\"),\n            ],\n        ),"
        )
    };
    let spec = spec_with_test("", &test("\"input\""));
    assert_eq!(diagnostics(BENCH, &spec), Vec::<String>::new());
    // The request's own reading, over the common mode, names a column of
    // the axis, which is read and is no axis.
    let column = spec_with_test("", &test("\"common_mode\""));
    assert_eq!(
        diagnostics(BENCH, &column),
        [
            "spec:50:51: \"common_mode\" is a column of the points axis \"input\", which is read and is no axis: name the axis, \"input\"",
            "spec:51:55: \"common_mode\" is a column of the points axis \"input\", which is read and is no axis: name the axis, \"input\"",
        ]
    );
    // Of four sweeps, over the common mode alone names the gain's axes in
    // neither list; with them in per, the checker takes it, and the runner
    // holds its groups to cover the same points where it plans.
    let swept = |over: &str, per: &str| {
        spec_with_test(
            "",
            &format!(
                "        \"kickback\": test(\n            conditions = sweep(\"g2\", q(\"0 1\"), q(\"1 1\")) * sweep(\"common_mode\", q(\"0 1\"), q(\"0.5 1\")),\n            measures = [run := bench().settling],\n            expect = [at_most(peak_to_peak(run.kick, over = {over}{per}), q(\"200 uV\"), label = \"offset_variation\")],\n        ),"
            ),
        )
    };
    assert_eq!(
        diagnostics(BENCH, &swept("\"common_mode\"", "")),
        [
            "spec:44:44: peak_to_peak(...)'s argument varies over g2, which neither over nor per names: name each axis that it varies over in one of them, those that it collapses in over and those that it keeps in per"
        ]
    );
    assert_eq!(
        diagnostics(BENCH, &swept("\"common_mode\"", ", per = \"g2\"")),
        Vec::<String>::new()
    );
}

#[test]
fn a_formula_of_axes_names_is_read_by_over_and_per_alone() {
    let spec = |expect: &str| {
        spec_with_test(
            "kept = [\"corner\", \"supply\"]",
            &format!(
                "        \"drift\": test(\n            conditions = {PVT},\n            measures = [levels := bench().levels],\n            expect = [{expect}],\n        ),"
            ),
        )
    };
    let read = spec(
        "at_most(peak_to_peak(levels.currents[\"VDD\"], over = \"temperature\", per = kept), q(\"5 uA\"), label = \"drift\")",
    );
    assert_eq!(diagnostics(BENCH, &read), Vec::<String>::new());
    let printed = format(&read, File::Spec).expect("formats");
    assert!(
        printed.starts_with("kept = [\"corner\", \"supply\"]\n"),
        "{printed}"
    );
    assert!(printed.contains("per = kept)"), "{printed}");
    assert_eq!(
        diagnostics(
            BENCH,
            &spec("at_most(levels.currents[\"VDD\"], q(\"5 uA\"), label = \"drift\")")
        ),
        ["spec:1:1: the formula kept is read nowhere: read it, or remove it"]
    );
    assert_eq!(
        diagnostics(
            BENCH,
            &spec("at_most(levels.currents[\"VDD\"] * kept, q(\"5 uA\"), label = \"drift\")")
        ),
        [
            "spec:46:56: kept is a list of axes' names, which a reduction over conditions reads as its over or per, as peak_to_peak(op.currents[\"VDD\"], over = \"temperature\", per = kept), and no expression"
        ]
    );
    let other = spec_with_test(
        "kept = q(\"1 V\")",
        &format!(
            "        \"drift\": test(\n            conditions = {PVT},\n            measures = [levels := bench().levels],\n            expect = [at_most(peak_to_peak(levels.currents[\"VDD\"], over = \"temperature\", per = kept), q(\"5 uA\") * kept / q(\"1 V\"), label = \"drift\")],\n        ),"
        ),
    );
    assert_eq!(
        diagnostics(BENCH, &other),
        [
            "spec:46:96: kept is no formula of a list of axes' names, which per reads by its name, as kept = [\"corner\", \"temperature\"]"
        ]
    );
    // A bench binds none, and a list is of names alone, one or more.
    let refused = [
        (
            "kept = [\"corner\", 3]",
            "spec:1:19: a formula of a list is of axes' names, each a string, as kept = [\"corner\", \"temperature\"], which a reduction's over and per read",
        ),
        (
            "kept = []",
            "spec:1:8: a formula of a list of axes' names names one or more, as kept = [\"corner\", \"temperature\"]: it is empty",
        ),
    ];
    for (formula, why) in refused {
        let text = format!("{formula}\n\n{SPEC}");
        assert_eq!(diagnostics(BENCH, &text), [why], "{formula}");
    }
    let bench = format!("kept = [\"corner\"]\n\n{BENCH}");
    assert_eq!(
        diagnostics(&bench, SPEC),
        [
            "bench:1:8: kept binds a list of axes' names, which a spec's reductions over conditions read: a bench has no expectations"
        ]
    );
}

#[test]
fn what_reads_a_reductions_result_varies_over_no_axis_that_it_collapsed() {
    let spec = |derived: &str, expect: &str| {
        spec_with_test(
            "",
            &format!(
                "        \"drift\": test(\n            conditions = {PVT},\n            measures = [levels := bench().levels],\n            derived = [\n                spread := peak_to_peak(levels.currents[\"VDD\"], over = \"supply\", per = [\"corner\", \"temperature\"]),\n                {derived}\n            ],\n            expect = [{expect}],\n        ),"
            ),
        )
    };
    // A bound may read the result as a value may, and what reads a kept
    // axis reads it as today; a second reduction reads the first's groups.
    for (derived, expect) in [
        (
            "",
            "at_most(spread, q(\"1 uA\") + q(\"1 nA/K\") * (condition().temperature - q(\"-50 degC\")), label = \"drift\")",
        ),
        ("", "at_most(q(\"1 uA\"), spread, label = \"floor\")"),
        (
            "total := peak_to_peak(spread, over = \"temperature\", per = \"corner\"),",
            "at_most(total, q(\"5 uA\"), label = \"drift\")",
        ),
        (
            "scaled := spread / q(\"1 A\"),",
            "at_most(peak_to_peak(scaled, over = [\"corner\", \"temperature\"]), q(\"0.1 A/A\"), label = \"drift\")",
        ),
    ] {
        assert_eq!(
            diagnostics(BENCH, &spec(derived, expect)),
            Vec::<String>::new(),
            "{derived} {expect}"
        );
    }
    let refused = [
        (
            "",
            "at_most(spread, condition().vdd * q(\"1 uA/V\"), label = \"drift\")",
            "spec:48:39: condition().vdd varies over supply, which a reduction over conditions read beside it collapsed: what reads a reduction's result reads nothing that varies over an axis that it collapsed, itself or through a formula or a derived value, as the result has one value across that axis",
        ),
        (
            "",
            "at_most(spread - levels.currents[\"VIN\"], q(\"1 uA\"), label = \"drift\")",
            "spec:48:40: levels.currents[\"VIN\"] varies over supply, which a reduction over conditions read beside it collapsed: what reads a reduction's result reads nothing that varies over an axis that it collapsed, itself or through a formula or a derived value, as the result has one value across that axis",
        ),
        (
            "per_volt := spread / condition().vdd,",
            "at_most(per_volt, q(\"1 uA/V\"), label = \"drift\")",
            "spec:46:38: condition().vdd varies over supply, which a reduction over conditions read beside it collapsed: what reads a reduction's result reads nothing that varies over an axis that it collapsed, itself or through a formula or a derived value, as the result has one value across that axis",
        ),
        (
            "total := peak_to_peak(spread, over = \"supply\", per = \"corner\"),",
            "at_most(total, q(\"5 uA\"), label = \"drift\")",
            "spec:46:54: peak_to_peak(...)'s argument doesn't vary over \"supply\": over and per name the axes that it varies over, corner and temperature",
        ),
        // A derived value refused for its axes, reduced again, is refused
        // where it stands alone.
        (
            "scaled := spread * condition().supply_scale, total := peak_to_peak(scaled, over = \"temperature\", per = \"corner\"),",
            "at_most(total, q(\"5 uA\"), label = \"drift\")",
            "spec:46:36: condition().supply_scale varies over supply, which a reduction over conditions read beside it collapsed: what reads a reduction's result reads nothing that varies over an axis that it collapsed, itself or through a formula or a derived value, as the result has one value across that axis",
        ),
    ];
    let got: Vec<Vec<String>> = refused
        .iter()
        .map(|(derived, expect, _)| diagnostics(BENCH, &spec(derived, expect)))
        .collect();
    let want: Vec<Vec<String>> = refused
        .iter()
        .map(|(_, _, why)| vec![why.to_string()])
        .collect();
    assert_eq!(got, want);
}

#[test]
fn a_tables_case_that_no_condition_reaches_varies_its_reader_over_nothing() {
    // A limit chosen by the common mode, whose case of 0.8 drifts with
    // temperature: of a test that sweeps the common mode to 0.5 alone,
    // the limit is constant over temperature at every condition that it
    // reaches, and a spread over temperature may read it; of one that
    // sweeps it to 0.8 too, it varies over temperature there.
    let spec = |modes: &str| {
        spec_with_test(
            "limit = {0.5: q(\"1 uA\"), 0.8: q(\"1 uA\") + q(\"1 nA/K\") * (condition().temperature - q(\"27 degC\"))}[condition()[\"common_mode\"]]",
            &format!(
                "        \"drift\": test(\n            conditions = temperatures(-40, 125) * sweep(\"common_mode\", {modes}),\n            measures = [levels := bench().levels],\n            expect = [at_most(peak_to_peak(levels.currents[\"VDD\"], over = \"temperature\", per = \"common_mode\"), limit, label = \"drift\")],\n        ),"
            ),
        )
    };
    assert_eq!(
        diagnostics(BENCH, &spec("q(\"0.5 1\")")),
        Vec::<String>::new()
    );
    let refused = diagnostics(BENCH, &spec("q(\"0.5 1\"), q(\"0.8 1\")"));
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains("limit varies over temperature, which a reduction over conditions read beside it collapsed"),
        "{refused:?}"
    );
}

#[test]
fn a_reduction_over_conditions_names_each_axis_of_its_argument_once() {
    let one = |conditions: &str, expect: &str| drift(conditions, expect);
    let refused = [
        (
            PVT,
            "at_most(peak_to_peak(levels.currents[\"VDD\"], over = \"temperature\", per = [\"corner\", \"supply\", \"temperature\"]), q(\"5 uA\"), label = \"drift\")",
            "spec:45:111: \"temperature\" is named twice: over and per name each axis that peak_to_peak(...)'s argument varies over once, in one of them",
        ),
        (
            PVT,
            "at_most(peak_to_peak(levels.currents[\"VDD\"], over = [\"temperature\", \"voltage\"], per = [\"corner\", \"supply\"]), q(\"5 uA\"), label = \"drift\")",
            "spec:45:85: test drift's conditions have no axis \"voltage\": over and per name the axes that peak_to_peak(...)'s argument varies over, corner, temperature and supply",
        ),
        (
            PVT,
            "at_most(least(levels.currents[\"VDD\"], over = \"temperature\", per = [\"corner\", \"supply\"]), q(\"5 uA\"), label = \"drift_{}\")",
            "spec:45:125: drift_{}: least(...)'s expectation over the test's conditions is one measurement a group, which records the group's condition beside its label: a label without {}, as \"spread\"",
        ),
        (
            "corners(\"tt\", \"ss\") * sweep(\"iin\", q(\"1 uA\"), q(\"2 uA\")) + corners(\"ff\")",
            "at_most(peak_to_peak(levels.currents[\"VDD\"], over = \"corner\", per = \"iin\"), q(\"5 uA\"), label = \"drift\")",
            "spec:45:112: test drift's products of conditions sweep iin in some and not in others, and a test in which only some products sweep an axis of the block's own holds no reduction over conditions: sweep it in every product, or give the others a test of their own",
        ),
    ];
    let got: Vec<Vec<String>> = refused
        .iter()
        .map(|(conditions, expect, _)| diagnostics(BENCH, &one(conditions, expect)))
        .collect();
    let want: Vec<Vec<String>> = refused
        .iter()
        .map(|(_, _, why)| vec![why.to_string()])
        .collect();
    assert_eq!(got, want);
    // Each axis named that the argument doesn't vary over is refused, as
    // condition().vdd varies over the supply alone.
    assert_eq!(
        diagnostics(
            BENCH,
            &one(
                PVT,
                "at_most(greatest(condition().vdd, over = \"temperature\", per = \"corner\"), q(\"5 V\"), label = \"drift\")"
            )
        ),
        [
            "spec:45:58: greatest(...)'s argument doesn't vary over \"temperature\": over and per name the axes that it varies over, supply",
            "spec:45:79: greatest(...)'s argument doesn't vary over \"corner\": over and per name the axes that it varies over, supply",
        ]
    );
    // A figure that varies over no condition, of a test without conditions,
    // has no axis to name.
    let settled = replaced(
        SPEC,
        "expect = [at_most(step.kick, r().max_offset, label = \"kick\")],",
        "expect = [at_most(peak_to_peak(step.kick, over = \"temperature\"), r().max_offset, label = \"kick\")],",
    );
    assert_eq!(
        diagnostics(BENCH, &settled),
        [
            "spec:48:44: peak_to_peak(...) over the test's conditions reduces a figure that varies over them, and this varies over none of test settled's axes: a value that varies over no condition has no axis to name"
        ]
    );
    // Of Monte Carlo samples, or of the gradients' cases, a reduction over
    // conditions takes no statistic, itself or through a derived value:
    // nothing reduces an estimate, and a reduction of each sample comes
    // before its statistic, in a derived value.
    let offset = |expect: &str| {
        replaced(
            SPEC,
            "at_most(3 * sigma(offsets.offset), r().max_offset, label = \"offset_3sigma\"),",
            expect,
        )
    };
    assert_eq!(
        diagnostics(
            BENCH,
            &offset(
                "at_most(peak_to_peak(3 * sigma(offsets.offset), over = \"temperature\"), r().max_offset, label = \"offset_3sigma\"),"
            )
        ),
        [
            "spec:32:42: peak_to_peak(...) over the test's conditions reduces one figure at each condition, and this reads a statistic of Monte Carlo samples, an estimate, which nothing reduces: reduce each sample's figure over the conditions in a derived value, as drift := peak_to_peak(offsets.offset, over = ...), and hold a statistic of that, sigma(drift)"
        ]
    );
    assert_eq!(
        diagnostics(
            BENCH,
            &offset(
                "at_most(greatest(threshold_sensitivity(cases.offset), over = \"temperature\"), r().max_offset, label = \"offset_3sigma\"),"
            )
        ),
        [
            "spec:32:34: greatest(...) over the test's conditions reduces one figure at each condition, and this reads a statistic of the gradients' cases, which a reduction over conditions doesn't reduce: hold the sensitivity at each condition apart"
        ]
    );
    // The supply is the condition's own, which no axis of the block's is
    // named.
    let supply = drift(
        "sweep(\"supply\", q(\"1 V\"), q(\"2 V\"))",
        "at_most(levels.currents[\"VDD\"], q(\"5 uA\"), label = \"current\")",
    );
    assert_eq!(
        diagnostics(BENCH, &supply),
        [
            "spec:42:32: \"supply\" is the condition's own: an axis of the block's is named apart from the condition's dimensions and fields, corner, passive_corner, temperature_c, supply_scale, use_supply_scale, sample, mismatch, process, vdd, temperature and supply"
        ]
    );
    // So is a points table, an axis by its own name; but a column, which no
    // reduction names, takes the name as it did before reductions named the
    // supply, and condition()["supply"] reads it.
    let table = |name: &str| {
        spec_with_test(
            "",
            &format!(
                "        \"rails\": test(\n            conditions = points(\"{name}\", columns = [\"supply\"], rows = [[q(\"1.1 V\")], [q(\"1.2 V\")]]),\n            expect = [at_most(condition()[\"supply\"], q(\"1.3 V\"), label = \"rail_max\")],\n        ),"
            ),
        )
    };
    assert_eq!(
        diagnostics(BENCH, &table("rail_state")),
        Vec::<String>::new()
    );
    // Beside the condition's own supply, of supplies(...), the column and
    // the axis of one name are each read as itself: condition()["supply"]
    // the column, over or per = "supply" the axis.
    let both = spec_with_test(
        "",
        "        \"rails\": test(\n            conditions = supplies(0.9, 1.1) * points(\"rail_state\", columns = [\"supply\"], rows = [[q(\"1.1 V\")], [q(\"1.2 V\")]]),\n            expect = [\n                at_most(peak_to_peak(condition()[\"supply\"] - condition().vdd, over = \"rail_state\", per = \"supply\"), q(\"0.2 V\"), label = \"rail_span\"),\n                at_most(peak_to_peak(condition()[\"supply\"] - condition().vdd, over = \"supply\", per = \"rail_state\"), q(\"0.5 V\"), label = \"vdd_span\"),\n                at_most(condition()[\"supply\"], q(\"1.3 V\"), label = \"rail_max\"),\n            ],\n        ),",
    );
    assert_eq!(diagnostics(BENCH, &both), Vec::<String>::new());
    let refused = diagnostics(BENCH, &table("supply"));
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0]
            .contains("\"supply\" is the condition's own: an axis of the block's is named apart"),
        "{refused:?}"
    );
}

#[test]
fn the_reader_reads_over_and_per_on_the_three_words_alone() {
    let refused = [
        (
            "at_most(peak_to_peak(levels.currents[\"VDD\"], per = \"corner\"), q(\"5 uA\"), label = \"drift\")",
            "spec:45:25: per names the axes that a reduction over the test's conditions keeps, beside over, which names those that it collapses: write over too, as peak_to_peak(op.currents[\"VDD\"], over = \"temperature\", per = \"corner\")",
        ),
        (
            "at_most(sum(levels.currents, over = \"temperature\"), q(\"5 uA\"), label = \"drift\")",
            "spec:45:46: sum(...) adds a collection's figures, and takes no over or per: a sum over the test's conditions is refused, as its corners are no population; over them a spec reduces with greatest(...), least(...), peak_to_peak(...) or greatest_to_least_ratio(...)",
        ),
        (
            "at_most(peak_to_peak(levels.currents[\"VDD\"], over = []), q(\"5 uA\"), label = \"drift\")",
            "spec:45:69: over = [] collapses no axis: a reduction over conditions collapses one or more",
        ),
        (
            "at_most(peak_to_peak(levels.currents[\"VDD\"], over = \"temperature\", per = []), q(\"5 uA\"), label = \"drift\")",
            "spec:45:90: per = [] keeps no axis: leave per out where a reduction keeps none",
        ),
        (
            "at_most(peak_to_peak(levels.currents[\"VDD\"], over = 3), q(\"5 uA\"), label = \"drift\")",
            "spec:45:69: over names the axes of the test's conditions that a reduction collapses: an axis's name, \"temperature\", a list of them, [\"corner\", \"supply\"], or a formula of a list of them by its name",
        ),
        (
            "at_most(peak_to_peak(levels.currents[\"VDD\"], over = \"temperature\", by = \"corner\"), q(\"5 uA\"), label = \"drift\")",
            "spec:45:84: peak_to_peak has no keyword by: its keywords are over and per, of a reduction over the test's conditions, as peak_to_peak(op.currents[\"VDD\"], over = \"temperature\", per = [\"corner\", \"supply\"])",
        ),
        (
            "at_most(peak_to_peak(levels.currents[\"VDD\"], over = \"temperature\", over = \"corner\"), q(\"5 uA\"), label = \"drift\")",
            "spec:45:84: over is given twice",
        ),
        (
            "at_most(peak_to_peak(levels.currents[\"VDD\"], over = \"temp erature\"), q(\"5 uA\"), label = \"drift\")",
            "spec:45:69: \"temp erature\" is no name of an axis: a name is a lower-case letter, then lower-case letters, digits and underscores, as \"follower\"",
        ),
    ];
    let got: Vec<Vec<String>> = refused
        .iter()
        .map(|(expect, _)| diagnostics(BENCH, &drift(PVT, expect)))
        .collect();
    let want: Vec<Vec<String>> = refused
        .iter()
        .map(|(_, why)| vec![why.to_string()])
        .collect();
    assert_eq!(got, want);
    // In a derived value as in an expectation, and of a reduction across a
    // collection none.
    let derived = spec_with_test(
        "",
        &format!(
            "        \"drift\": test(\n            conditions = {PVT},\n            measures = [levels := bench().levels],\n            derived = [spread := least(levels.currents[\"VDD\"], over = [\"corner\", \"temperature\", \"supply\"])],\n            expect = [at_most(spread, q(\"5 uA\"), label = \"drift\")],\n        ),"
        ),
    );
    assert_eq!(diagnostics(BENCH, &derived), Vec::<String>::new());
    let model = read_spec(&derived).expect("reads");
    let entry = &model
        .tests
        .iter()
        .find(|t| t.name == "drift")
        .expect("drift")
        .derived[0];
    assert!(entry.least && entry.over.is_set() && !entry.per.is_set());
}

#[test]
fn a_label_is_held_at_conditions_or_at_groups_never_both() {
    // The supply current's bound at each condition and its drift at each
    // corner and supply, under one label: the report would count two
    // conditions' evaluations and a group's as one label's, which a reader
    // can't count or show as either; two of one kind keep sharing it.
    let bound = "at_most(levels.currents[\"VDD\"], q(\"600 uA\"), label = \"current\")";
    let drift_bound = "at_most(peak_to_peak(levels.currents[\"VDD\"], over = \"temperature\", per = [\"corner\", \"supply\"]), q(\"5 uA\"), label = \"current\")";
    let mixed = drift(PVT, &format!("{bound},\n                {drift_bound}"));
    assert_eq!(
        diagnostics(BENCH, &mixed),
        [
            "spec:46:132: current labels an expectation of test drift held at each of its conditions and one held at groups of them, of a reduction over conditions: a label's evaluations are of one kind, which a report counts and a view shows as one, so give each kind a label of its own"
        ]
    );
    let conditions = drift(
        PVT,
        &format!("{bound},\n                {}", bound.replace("600", "700")),
    );
    assert_eq!(diagnostics(BENCH, &conditions), Vec::<String>::new());
    let groups = drift(
        PVT,
        &format!(
            "{drift_bound},\n                {}",
            drift_bound.replace(
                "over = \"temperature\", per = [\"corner\", \"supply\"]",
                "over = [\"temperature\", \"supply\"], per = \"corner\""
            )
        ),
    );
    assert_eq!(diagnostics(BENCH, &groups), Vec::<String>::new());
    // An each(...)'s labels are its keys in its label's {}: of a dict that
    // it writes, or of a dict by key that it reads, whose keys are the
    // collection's, known before a run, and held so too.
    let refused = |label: &str| {
        format!(
            "{label} labels an expectation of test drift held at each of its conditions and one held at groups of them, of a reduction over conditions: a label's evaluations are of one kind, which a report counts and a view shows as one, so give each kind a label of its own"
        )
    };
    let spread =
        |label: &str| drift_bound.replace("label = \"current\"", &format!("label = \"{label}\""));
    let written = drift(
        PVT,
        &format!(
            "{},\n                at_most(each({{\"vdd\": levels.currents[\"VDD\"]}}), q(\"600 uA\"), label = \"{{}}\")",
            spread("vdd")
        ),
    );
    let found = diagnostics(BENCH, &written);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].ends_with(&refused("vdd")), "{found:?}");
    let keyed = |each: &str| {
        let spec = drift(PVT, &format!("{},\n                {each}", spread("VDD")));
        format!("scales = {{\"VDD\": q(\"1 1\")}}\n\n{spec}")
    };
    let found = diagnostics(
        BENCH,
        &keyed("at_most(each(levels.currents * scales), q(\"600 uA\"), label = \"{}\")"),
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].ends_with(&refused("VDD")), "{found:?}");
    // Of keys that only the run knows, the checker can't tell; the run
    // refuses the label (summaries::unit_problems).
    let found = diagnostics(
        BENCH,
        &drift(
            PVT,
            &format!(
                "{},\n                at_most(each(levels.currents), q(\"600 uA\"), label = \"{{}}\")",
                spread("VDD")
            ),
        ),
    );
    assert_eq!(found, Vec::<String>::new());
}

/// A test of the offset's samples at two corners and three temperatures,
/// of `measures`, `derived` and `expect`, each its entries' text.
fn of_each_sample(measures: &str, derived: &str, expect: &str) -> String {
    spec_with_test(
        "",
        &format!(
            "        \"offset_drift\": test(\n            conditions = corners(\"tt\", \"ss\") * temperatures(-40, 27, 125),\n            measures = [{measures}],\n            derived = [{derived}],\n            expect = [{expect}],\n        ),"
        ),
    )
}

const OFFSETS: &str = "offsets := monte_carlo(bench().offset, samples = 30)";
const DRIFT: &str =
    "drift := peak_to_peak(offsets.offset, over = \"temperature\", per = \"corner\")";

#[test]
fn a_statistic_reads_a_reduction_over_conditions_of_each_sample() {
    // The proposal's offset drift of each part (proposals/done/spec_reductions.md,
    // "Rules", "One reduction an expression"): the spread over temperature
    // of each sample's offset, at each corner, and its statistic.
    let accepted = [
        "at_most(3 * sigma(drift), r().max_offset, label = \"offset_drift_3sigma\")",
        "at_most(abs(mean(drift)), r().max_offset, label = \"offset_drift_mean\")",
        "at_most(each({\"three\": 3 * sigma(drift), \"mean\": mean(drift)}), r().max_offset, label = \"offset_drift_{}\")",
    ];
    for expect in accepted {
        assert_eq!(
            diagnostics(BENCH, &of_each_sample(OFFSETS, DRIFT, expect)),
            Vec::<String>::new(),
            "{expect}"
        );
    }
    // A statistic in a derived value reads it too, and what reads that
    // reads its groups.
    assert_eq!(
        diagnostics(
            BENCH,
            &of_each_sample(
                OFFSETS,
                &format!("{DRIFT}, spread := sigma(drift)"),
                "at_most(3 * spread, r().max_offset, label = \"offset_drift_3sigma\")"
            )
        ),
        Vec::<String>::new()
    );
    // Two values of each sample of one population are paired by their
    // samples.
    assert_eq!(
        diagnostics(
            BENCH,
            &of_each_sample(
                OFFSETS,
                &format!(
                    "{DRIFT}, highest := greatest(offsets.offset, over = \"temperature\", per = \"corner\")"
                ),
                "at_most(3 * sigma(highest - drift), r().max_offset, label = \"offset_drift_3sigma\")"
            )
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_value_of_each_sample_is_read_through_a_statistic_alone() {
    let refused = |measures: &str, derived: &str, expect: &str| {
        diagnostics(BENCH, &of_each_sample(measures, derived, expect))
    };
    let all = [
        // Held without a statistic, as a value or as a bound.
        refused(
            OFFSETS,
            DRIFT,
            "at_most(drift, r().max_offset, label = \"offset_drift\")",
        ),
        refused(
            OFFSETS,
            DRIFT,
            "at_most(3 * sigma(drift), drift, label = \"offset_drift\")",
        ),
        // Reduced again, over the corners.
        refused(
            OFFSETS,
            &format!("{DRIFT}, widest := greatest(drift, over = \"corner\")"),
            "at_most(widest, r().max_offset, label = \"offset_drift\")",
        ),
        // By a statistic of the gradients' cases.
        refused(
            &format!("{OFFSETS}, cases := gradients(bench().offset)"),
            DRIFT,
            "at_most(threshold_sensitivity(drift), r().max_offset / process().threshold_gradient, label = \"offset_drift\"), at_most(threshold_sensitivity(cases.offset), r().max_offset / process().threshold_gradient, label = \"threshold\")",
        ),
        // Of an expectation's own value, which a statistic can't read.
        refused(
            OFFSETS,
            "",
            "at_most(peak_to_peak(offsets.offset, over = \"temperature\", per = \"corner\"), r().max_offset, label = \"offset_drift\")",
        ),
        // Of two populations, or of another measure beside its one.
        refused(
            &format!("{OFFSETS}, more := monte_carlo(bench().offset, samples = 30)"),
            "drift := peak_to_peak(offsets.offset - more.offset, over = \"temperature\", per = \"corner\")",
            "at_most(3 * sigma(drift), r().max_offset, label = \"offset_drift\")",
        ),
        refused(
            &format!("{OFFSETS}, levels := bench().levels"),
            "drift := peak_to_peak(offsets.offset - levels.voltages[\"out\"], over = \"temperature\", per = \"corner\")",
            "at_most(3 * sigma(drift), r().max_offset, label = \"offset_drift\")",
        ),
        // Through a derived value, too.
        refused(
            &format!("{OFFSETS}, levels := bench().levels"),
            "reference := levels.voltages[\"out\"], drift := peak_to_peak(offsets.offset - reference, over = \"temperature\", per = \"corner\")",
            "at_most(3 * sigma(drift), r().max_offset, label = \"offset_drift\")",
        ),
        refused(
            &format!("{OFFSETS}, more := monte_carlo(bench().offset, samples = 30)"),
            &format!(
                "{DRIFT}, other := peak_to_peak(more.offset, over = \"temperature\", per = \"corner\")"
            ),
            "at_most(3 * sigma(drift - other), r().max_offset, label = \"offset_drift\")",
        ),
        // Beside its population's figure, which varies over what it
        // collapsed.
        refused(
            OFFSETS,
            DRIFT,
            "at_most(3 * sigma(drift + offsets.offset), r().max_offset, label = \"offset_drift\")",
        ),
    ];
    let reads = "which an expression reads through a statistic, as sigma(drift) or mean(drift)";
    assert_eq!(
        all.to_vec(),
        [
            format!("spec:45:31: drift is a value of each Monte Carlo sample of offsets, {reads}"),
            format!("spec:45:49: drift is a value of each Monte Carlo sample of offsets, {reads}"),
            format!("spec:44:120: drift is a value of each Monte Carlo sample of offsets, {reads}"),
            "spec:45:53: threshold_sensitivity reads a population of gradients' cases, and drift is a value of each Monte Carlo sample of offsets".to_string(),
            "spec:45:44: peak_to_peak(...) over the test's conditions of a figure of offsets, a population of Monte Carlo samples, is a value of each sample, which a statistic reads: derive it, as drift := peak_to_peak(...), and hold a statistic of it, as 3 * sigma(drift), one reduction an expression".to_string(),
            "spec:44:46: peak_to_peak(...) over the test's conditions of each Monte Carlo sample reads the figures of one population, and offsets and more are two".to_string(),
            "spec:44:63: peak_to_peak(...) over the test's conditions of each sample of offsets reads that population's figures and no other measure of its test, itself or through a derived value, as a statistic does, and levels is another".to_string(),
            "spec:44:100: peak_to_peak(...) over the test's conditions of each sample of offsets reads that population's figures and no other measure of its test, itself or through a derived value, as a statistic does, and reference reads levels, another".to_string(),
            "spec:45:49: sigma reads the figures of one population, each sample's or case's, and offsets and more, of which other is, are two".to_string(),
            "spec:45:49: offsets.offset varies over temperature, which a reduction over conditions read beside it collapsed: what reads a reduction's result reads nothing that varies over an axis that it collapsed, itself or through a formula or a derived value, as the result has one value across that axis".to_string(),
        ]
        .map(|why| vec![why])
    );
}

/// A test of the response's and the levels' measures at `PVT`, whose derived
/// values are `derived` and expectations `expect`.
fn ratio(derived: &str, expect: &str) -> String {
    spec_with_test(
        "",
        &format!(
            "        \"ratio\": test(\n            conditions = {PVT},\n            measures = [response := bench().response, levels := bench().levels],\n            derived = [{derived}],\n            expect = [\n                {expect},\n            ],\n        ),"
        ),
    )
}

#[test]
fn a_spread_by_ratio_reads_and_types_by_its_members_kind() {
    // The proposal's gain over temperature, in dB, and spreads by ratio of
    // currents across a collection, of one value of each condition and of a
    // level: of linear figures in the quotient of their unit by itself, A/A
    // of currents and 1 of a ratio of ratios, and of figures in dB or of
    // levels in dB.
    let spec = ratio(
        "matched := greatest_to_least_ratio(levels.currents)",
        "at_most(\n                    greatest_to_least_ratio(\n                        amplitude_db(response.dc_gain),\n                        over = \"temperature\",\n                        per = [\"corner\", \"supply\"],\n                    ),\n                    q(\"0.1 dB\"),\n                    label = \"gain_variation\",\n                ),\n                at_most(greatest_to_least_ratio(levels.currents), q(\"1.5 A/A\"), label = \"current_match\"),\n                at_most(greatest_to_least_ratio(matched, over = [\"corner\", \"temperature\", \"supply\"]), q(\"2 1\"), label = \"match_spread\"),\n                at_most(greatest_to_least_ratio(to(levels.voltages, \"dBV\")), q(\"1 dB\"), label = \"level_spread\")",
    );
    assert_eq!(diagnostics(BENCH, &spec), Vec::<String>::new());
    let model = read_spec(&spec).expect("reads");
    let test = model
        .tests
        .iter()
        .find(|test| test.name == "ratio")
        .expect("ratio");
    assert!(test.derived[0].greatest_to_least_ratio && !test.derived[0].over.is_set());
    let variation = &test.expectations[0];
    assert!(variation.greatest_to_least_ratio && !variation.peak_to_peak);
    assert_eq!(variation.over.names[0].name, "temperature");
    assert!(test.expectations[1].greatest_to_least_ratio && !test.expectations[1].over.is_set());
    // Its canonical text is its word's call, as peak_to_peak's.
    let printed = format(&spec, File::Spec).expect("formats");
    assert!(
        printed.contains("greatest_to_least_ratio(levels.currents)"),
        "{printed}"
    );
    // Held to a limit of another dimension, each says the unit that it is
    // typed in.
    for (expect, said) in [
        (
            "at_most(greatest_to_least_ratio(levels.currents), q(\"1.5 A\"), label = \"current_match\")",
            "current_match's value is in A/A and its limit in A",
        ),
        (
            "at_most(greatest_to_least_ratio(amplitude_db(response.dc_gain), over = \"temperature\", per = [\"corner\", \"supply\"]), q(\"1 V\"), label = \"gain_variation\")",
            "gain_variation's value is in dB and its limit in V",
        ),
    ] {
        let found = diagnostics(BENCH, &ratio("", expect));
        assert!(
            found.len() == 1 && found[0].contains(said),
            "{expect}: {found:?}"
        );
    }
}

#[test]
fn a_spread_by_ratio_refuses_what_it_takes_no_ratio_of() {
    for (expect, refused) in [
        // A ratio of temperatures in degC depends on where their zero is.
        (
            "at_most(greatest_to_least_ratio(condition().temperature, over = \"temperature\"), q(\"2 1\"), label = \"t\")",
            "spec:46:49: greatest_to_least_ratio(...) takes no temperature in degC, as a ratio of temperatures in degC depends on where their zero is: their spread is peak_to_peak(...), in K",
        ),
        // A slope and a density take no arithmetic, and no arithmetic makes
        // a slope, which so reaches no spread.
        (
            "at_most(greatest_to_least_ratio(amplitude_db(response.dc_gain) / q(\"100 K\"), over = \"temperature\", per = [\"corner\", \"supply\"]), q(\"1 dB/K\"), label = \"t\")",
            "spec:46:49: can't divide dB (at 46:49) by K (at 46:82): dB over K would be a compound unit with a logarithmic part, a slope or a density, which no arithmetic makes",
        ),
        (
            "at_most(greatest_to_least_ratio(to(levels.currents * q(\"1 V\") / q(\"1 Hz\"), \"dBm/Hz\")), q(\"1 dB\"), label = \"t\")",
            "spec:46:49: greatest_to_least_ratio(...) takes no figure in dBm/Hz, a unit with a logarithmic part, which takes no arithmetic: greatest(...) and least(...), which only order, take one",
        ),
        // It is an expectation's whole value, so a conversion goes inside.
        (
            "at_most(amplitude_db(greatest_to_least_ratio(levels.currents)), q(\"1 dB\"), label = \"t\")",
            "spec:46:38: greatest_to_least_ratio(...) reduces a collection to one figure and stands as an expectation's or derived value's whole value, not inside arithmetic, another reduction, a statistic, a limit or a formula",
        ),
        // One path across a collection, by position.
        (
            "at_most(greatest_to_least_ratio(levels.currents, levels.voltages), q(\"2 1\"), label = \"t\")",
            "spec:46:25: greatest_to_least_ratio(...) takes the greatest over the least of the figures of one path across a collection's elements, or of an expression of it, as greatest_to_least_ratio(each_output.currents) or greatest_to_least_ratio(abs(curve.current_budget))",
        ),
        // One measurement, whose label holds no key.
        (
            "at_most(greatest_to_least_ratio(levels.currents), q(\"2 A/A\"), label = \"{}_t\")",
            "spec:46:87: {}_t: greatest_to_least_ratio(...)'s expectation is one measurement, of its figures' greatest-to-least ratio: a label without {}, as \"spread\"",
        ),
        // A holds-true reads no reduction of figures.
        (
            "is_true(greatest_to_least_ratio(levels.currents), label = \"t\")",
            "spec:46:75: t: is_true holds every condition true, worst(...), not a reduction of figures, greatest_to_least_ratio(...): as is_true(worst(cycles.cycles.decided), label = \"correct_decisions\")",
        ),
    ] {
        assert_eq!(
            diagnostics(BENCH, &ratio("", expect)),
            [refused],
            "{expect}"
        );
    }
}

/// What the checker types a derived reduction as, `check_derived`: of
/// numbers, over a test's conditions or across a collection, a number, as
/// the run reduces numbers to a number; of quantities, a quantity in the
/// reduction's unit.
#[test]
fn a_reduction_of_numbers_is_a_number_to_the_checker() {
    let spec = spec_with_test(
        "",
        "        \"drift\": test(\n            conditions = corners(\"tt\", \"ss\") * supplies(0.9, 1.1),\n            measures = [levels := bench().levels],\n            derived = [\n                scale := greatest(condition().supply_scale, over = \"supply\"),\n                swing := peak_to_peak(condition().supply_scale, over = \"supply\"),\n                current := greatest(levels.currents[\"VDD\"], over = \"supply\", per = \"corner\"),\n            ],\n            expect = [\n                at_most(scale, 2, label = \"scale\"),\n                at_most(swing, 1, label = \"swing\"),\n                at_most(current, q(\"1 mA\"), label = \"current\"),\n            ],\n        ),",
    );
    assert_eq!(diagnostics(BENCH, &spec), Vec::<String>::new());
    let bench = read_bench(BENCH).expect("the bench reads");
    let model = read_spec(&spec).expect("the spec reads");
    let (found, derived) = check_derived(&bench, &model, &schema());
    assert!(found.is_empty(), "{found:?}");
    let of = |name: &str| {
        let found = &derived[&("drift".to_string(), name.to_string())];
        (found.typed.operand, found.typed.unit.as_str())
    };
    assert_eq!(of("scale"), (Operand::Number, "1"));
    assert_eq!(of("swing"), (Operand::Number, "1"));
    assert_eq!(of("current").0, Operand::Quantity);
}
