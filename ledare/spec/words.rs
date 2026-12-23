// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The words in which the spec test and the tables describe a report
//! (proposals/done/measurements.md, step 3, the seventh slice): a measurement's
//! value, margin and limit, a condition, the cap on the supplies, the
//! mismatches and the stress of Ledare's choosing that a report rests on,
//! what fails a report, and the summary that the spec test prints, as
//! reading.py wrote them, to the byte: Python's formats (the crate
//! `python_format`), its orders of dicts, of sorted strs and of tuples of
//! strs, its comparisons of floats, and where reading.py raised, its error,
//! a quantity's that doesn't convert, or an `IndexError` of an empty list.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};

use estimates::Resting;
use measurement_rust_proto::ledare::__buffa::oneof::limit::Kind;
use measurement_rust_proto::ledare::{
    CollectionReduction, Condition, ConditionReduction, Group, Limit, Measurement, ReductionKind,
};
use pdk_rust_proto::ledare::voltage_figures;
use python_format::{format_g, format_general, format_percent, signed, splitlines};
use spec_report_rust_proto::ledare::spec_report::Netlist;
use spec_report_rust_proto::ledare::{
    ChildForm, ChosenMismatch, ExpectationSummary, Pex, RunOnly, SpecReport, SupplyCap, TestError,
    child_form, pex,
};

/// The key of the spec after layout in an exceptions file's `known_violation`.
pub const POSTLAYOUT: &str = "postlayout";

/// What the target lists for `postlayout`: why it accepts each
/// expectation's shortfall, by the spec's method and the expectation's
/// label, in their order, as Python sorts tuples of strs.
pub type Listed = BTreeMap<(String, String), String>;

/// What a target's spec checks leave out, by the key of its `unsimulated`
/// (ledare/listing.bzl's UNSIMULATED, as :unsimulated_kinds_test checks of
/// reading.py's, and the runner's), as the tables name the tests that
/// declare a measurement of that kind, in the order of their keys.
pub const UNSIMULATED: [(&str, &str); 2] = [
    ("gradients", "under the gradients across the die"),
    ("monte_carlo", "of Monte Carlo samples"),
];

/// Why words can't be written, where reading.py raised: a quantity that
/// doesn't convert, which it raised as quantity.py's `QuantityError`, the
/// last item of an empty list, its `IndexError`, or a kind that
/// `UNSIMULATED` doesn't name, its `KeyError` of the kind.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Fault {
    Quantity(quantity::Error),
    Index,
    Key(String),
}

impl From<quantity::Error> for Fault {
    fn from(error: quantity::Error) -> Self {
        Fault::Quantity(error)
    }
}

/// A figure's `text` and its `unit`, as reports join them
/// (prefixes.py's `joined`): the text alone where the unit is none or a
/// number's, "1", else a space between them.
fn joined(text: String, unit: &str) -> String {
    if unit.is_empty() || unit == "1" {
        text
    } else {
        format!("{text} {unit}")
    }
}

/// "a", "a and b", "a, b and c"; the last item of none is Python's
/// `IndexError`.
fn listed<S: AsRef<str>>(items: &[S]) -> Result<String, Fault> {
    match items {
        [] => Err(Fault::Index),
        [one] => Ok(one.as_ref().to_owned()),
        [rest @ .., last] => {
            let rest: Vec<&str> = rest.iter().map(AsRef::as_ref).collect();
            Ok(format!("{} and {}", rest.join(", "), last.as_ref()))
        }
    }
}

/// A measurement's value with its unit; of a statistic of samples, that it
/// is a bound and what the estimate is, a geometric one's said so; and of
/// several values, which one it is: "0.0169 V (the 95% bound of 50 samples'
/// estimate 0.01407 V; the worst of 8, at [3])", "1.05 (the 95% bound of 30
/// samples' geometric estimate 1.02)".
pub fn describe_value(measurement: &Measurement) -> String {
    let unit = &measurement.unit;
    let mut notes = Vec::new();
    if let Some(sampled) = measurement.sampled.as_option() {
        let estimate = joined(format_general(sampled.estimate, 6), unit);
        // A geometric statistic's, of the samples' logarithms, says so, as
        // its figure, a factor or a mean of logarithms, would read as an
        // arithmetic one's (`Sampled.geometric`).
        let geometric = if sampled.geometric { "geometric " } else { "" };
        notes.push(format!(
            "the {} bound of {} samples' {geometric}estimate {estimate}",
            format_percent(sampled.confidence, 0),
            sampled.samples
        ));
    }
    if let Some(every) = measurement.every.as_option() {
        notes.push(format!("the worst of {}, at [{}]", every.count, every.key));
    }
    if let Some(reduction) = measurement.collection_reduction.as_option() {
        notes.push(describe_collection_reduction(reduction));
    }
    let text = joined(format_general(measurement.value, 6), unit);
    if notes.is_empty() {
        text
    } else {
        format!("{text} ({})", notes.join("; "))
    }
}

/// Which member or members of a collection set a measurement's value for
/// `greatest`, `least`, `peak_to_peak` or `greatest_to_least_ratio`: "the
/// greatest of 8, at [3]", "the peak-to-peak of 8, [outa] to [outb]", "the
/// greatest-to-least ratio of 4, [outc] to [outa]", or "the greatest of 8,
/// NaN at [2]".
pub fn describe_collection_reduction(reduction: &CollectionReduction) -> String {
    let kind = match reduction.kind.as_known() {
        Some(ReductionKind::GREATEST) => "greatest",
        Some(ReductionKind::LEAST) => "least",
        Some(ReductionKind::PEAK_TO_PEAK) => "peak-to-peak",
        Some(ReductionKind::GREATEST_TO_LEAST_RATIO) => "greatest-to-least ratio",
        _ => "reduction",
    };
    let count = reduction.count;
    if let Some(nan) = reduction.nan.as_deref() {
        return format!("the {kind} of {count}, NaN at [{nan}]");
    }
    match (reduction.least.as_deref(), reduction.greatest.as_deref()) {
        (Some(least), Some(greatest)) => {
            format!("the {kind} of {count}, [{least}] to [{greatest}]")
        }
        (None, Some(key)) | (Some(key), None) => format!("the {kind} of {count}, at [{key}]"),
        (None, None) => format!("the {kind} of {count}"),
    }
}

/// A measurement's margin, as the spec test prints the worst's: its
/// relative margin, "+12.5%", or, where it records none, as of a level or
/// degC, its margin in the unit of its limit's differences, "+3.2 dB".
pub fn describe_margin(measurement: &Measurement) -> Result<String, Fault> {
    if !measurement.no_relative_margin {
        return Ok(signed(&format_percent(measurement.relative_margin, 1)));
    }
    let margin = signed(&format_general(measurement.margin, 6));
    Ok(format!(
        "{margin} {}",
        quantity::difference_unit(&measurement.unit)?
    ))
}

/// A limit: ">= 1", "<= 2", "in [1, 2]", and of no bound "in [0, 0]", as
/// an unset range's bounds read.
pub fn describe_limit(limit: &Limit) -> String {
    match &limit.kind {
        Some(Kind::AtLeast(bound)) => format!(">= {}", format_general(*bound, 6)),
        Some(Kind::AtMost(bound)) => format!("<= {}", format_general(*bound, 6)),
        Some(Kind::Between(range)) => format!(
            "in [{}, {}]",
            format_general(range.low, 6),
            format_general(range.high, 6)
        ),
        None => format!("in [{0}, {0}]", format_general(0.0, 6)),
    }
}

/// A condition as a report records it: "ss, 125 °C, vdd 1.62 V,
/// iin=2e-05 A", its swept dimensions each in its recorded unit, no unit of
/// a number's, with its passive corner where it isn't the typical one, and
/// its Monte Carlo sample's number, if any; refused where its temperature
/// or its supply lacks its value or its unit, or doesn't convert. A group's
/// condition of a reduction over conditions lacks the axes that it
/// collapsed, of which its corner, its temperature and its supply are said
/// after the rest, "ss, vdd 1.62 V, over temperature", "over corner,
/// temperature and supply".
pub fn describe_condition(condition: &Condition) -> Result<String, Fault> {
    let mut parts = Vec::new();
    let mut over = Vec::new();
    if condition.corner.is_empty() {
        over.push("corner");
    } else {
        parts.push(condition.corner.clone());
    }
    if !condition.passive_corner.is_empty() {
        parts.push(format!("passives {}", condition.passive_corner));
    }
    if condition.temperature.is_set() {
        let temperature = quantity::value_in(&condition.temperature, "degC")?;
        parts.push(format!("{} °C", format_g(temperature)));
    } else {
        over.push("temperature");
    }
    if condition.vdd.is_set() {
        let vdd = quantity::value_in(&condition.vdd, "V")?;
        parts.push(format!("vdd {} V", format_general(vdd, 4)));
    } else {
        over.push("supply");
    }
    for swept in &condition.swept {
        let quantity = &*swept.quantity;
        let value = format_g(quantity.value.unwrap_or(0.0));
        let unit = quantity.unit.as_deref().unwrap_or_default();
        parts.push(format!("{}={}", swept.name, joined(value, unit)));
    }
    if condition.sample != 0 {
        parts.push(format!("sample {}", condition.sample));
    }
    match over.as_slice() {
        [] => {}
        [one] => parts.push(format!("over {one}")),
        [rest @ .., last] => parts.push(format!("over {} and {last}", rest.join(", "))),
    }
    Ok(parts.join(", "))
}

/// A group's condition of a reduction over conditions, `condition`, as its
/// record `group` says it: the axes that it keeps, by their values, as
/// `describe_condition` writes them, then every axis that its reductions
/// collapse, "ss, vdd 1.98 V, over temperature", "over input", the
/// condition's own first; and nothing of the nominal values of the axes
/// that its test doesn't state, which every condition of the test has.
pub fn describe_group_condition(condition: &Condition, group: &Group) -> Result<String, Fault> {
    let mut parts = Vec::new();
    let mut swept = false;
    for axis in &group.kept {
        match axis.as_str() {
            "corner" => parts.push(condition.corner.clone()),
            "passive_corner" => parts.push(format!("passives {}", condition.passive_corner)),
            "temperature" => {
                let temperature = quantity::value_in(&condition.temperature, "degC")?;
                parts.push(format!("{} °C", format_g(temperature)));
            }
            "supply" => {
                let vdd = quantity::value_in(&condition.vdd, "V")?;
                parts.push(format!("vdd {} V", format_general(vdd, 4)));
            }
            // The block's own axes that it keeps are its condition's swept
            // values alone, a table of points' each column.
            _ => swept = true,
        }
    }
    if swept {
        for named in &condition.swept {
            let quantity = &*named.quantity;
            let value = format_g(quantity.value.unwrap_or(0.0));
            let unit = quantity.unit.as_deref().unwrap_or_default();
            parts.push(format!("{}={}", named.name, joined(value, unit)));
        }
    }
    let own = ["corner", "passive_corner", "temperature", "supply"];
    let mut collapsed: Vec<&str> = Vec::new();
    for reduction in &group.reductions {
        for axis in &reduction.over {
            if !collapsed.contains(&axis.as_str()) {
                collapsed.push(axis);
            }
        }
    }
    collapsed.sort_by_key(|axis| own.iter().position(|o| o == axis).unwrap_or(own.len()));
    let collapsed: Vec<String> = collapsed
        .iter()
        .map(|axis| axis.replace('_', " "))
        .collect();
    match collapsed.as_slice() {
        [] => {}
        [one] => parts.push(format!("over {one}")),
        [rest @ .., last] => parts.push(format!("over {} and {last}", rest.join(", "))),
    }
    Ok(parts.join(", "))
}

/// What an expectation held at groups of its test's conditions reduces, of
/// its measurement's `group`, of `groups` groups, said back in words: the
/// axes that it keeps, "at each corner and supply (15 groups)", "of the
/// whole test (1 group)", then each reduction over conditions that the
/// expectation reads itself, "spread, the peak-to-peak over 3 points of
/// temperature", "the greatest over 4 points of corner and supply", "the
/// greatest-to-least ratio over 2 points of temperature", and of
/// each sample, whose record keeps no member, "drift, of each sample the
/// peak-to-peak over temperature".
pub fn describe_group(group: &Group, groups: i32) -> Vec<String> {
    let counted = if groups == 1 {
        "1 group".to_owned()
    } else {
        format!("{groups} groups")
    };
    let axis = |name: &str| name.replace('_', " ");
    let listed = |names: &[String]| -> String {
        let names: Vec<String> = names.iter().map(|name| axis(name)).collect();
        match names.as_slice() {
            [] => String::new(),
            [one] => one.clone(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        }
    };
    let mut found = vec![if group.kept.is_empty() {
        format!("of the whole test ({counted})")
    } else {
        format!("at each {} ({counted})", listed(&group.kept))
    }];
    // The reductions that it reads itself: those that no member reads.
    let read: HashSet<i32> = group
        .reductions
        .iter()
        .flat_map(|reduction| {
            reduction
                .members
                .iter()
                .flat_map(|m| m.reads.iter().copied())
        })
        .collect();
    // A reduction in words, by its derived value's name where it gave one.
    let said = |reduction: &ConditionReduction| -> String {
        let kind = match reduction.kind.as_known() {
            Some(ReductionKind::GREATEST) => "greatest",
            Some(ReductionKind::LEAST) => "least",
            Some(ReductionKind::GREATEST_TO_LEAST_RATIO) => "greatest-to-least ratio",
            _ => "peak-to-peak",
        };
        let points = reduction.members.len();
        let said = if reduction.each_sample {
            format!("of each sample the {kind} over {}", listed(&reduction.over))
        } else {
            format!(
                "the {kind} over {points} point{} of {}",
                if points == 1 { "" } else { "s" },
                listed(&reduction.over)
            )
        };
        if reduction.derived.is_empty() {
            said
        } else {
            format!("{}, {said}", reduction.derived)
        }
    };
    for (position, reduction) in group.reductions.iter().enumerate() {
        if i32::try_from(position).is_ok_and(|position| read.contains(&position)) {
            continue;
        }
        // Of a reduction of earlier reductions, the earlier one too, of its
        // first member's.
        let earlier = reduction
            .members
            .first()
            .and_then(|member| member.reads.first())
            .and_then(|at| usize::try_from(*at).ok())
            .and_then(|at| group.reductions.get(at));
        found.push(match earlier {
            Some(earlier) => format!("{}, of {}", said(reduction), said(earlier)),
            None => said(reduction),
        });
    }
    found
}

/// The cap on the supplies that `report`'s tests and bench measurement
/// instances state, and the tests and instances whose supplies it lowered:
/// tests grouped by the scales that they state, as a dict of tuples of
/// floats groups them, -0.0 with 0.0 and no NaN with another, in the order
/// that first names them, followed by each capped bench measurement
/// instance with the tests that measure it and its stated scale: "On
/// sky130A, a supply above 1.95 V, 1.083 of the core devices' nominal
/// 1.8 V, is capped there, ...: delay and static_levels state 1.1 of
/// nominal; measurement gain_high (in response) states 1.2 of nominal.";
/// None where the cap lowers neither any test's nor any measurement
/// instance's supply.
pub fn describe_supply_cap(report: &SpecReport) -> Result<Option<String>, Fault> {
    let cap = &*report.supply_cap;
    if cap.capped.is_empty() && cap.capped_measurements.is_empty() {
        return Ok(None);
    }
    let mut stated: Vec<(&[f64], Vec<&str>)> = Vec::new();
    for test in &cap.capped {
        let name = test.test.strip_prefix("test_").unwrap_or(&test.test);
        let same = |scales: &[f64]| {
            scales.len() == test.stated.len()
                && scales.iter().zip(&test.stated).all(|(a, b)| a == b)
        };
        match stated.iter_mut().find(|(scales, _)| same(scales)) {
            Some((_, tests)) => tests.push(name),
            None => stated.push((&test.stated, vec![name])),
        }
    }
    let mut parts: Vec<String> = stated
        .iter()
        .map(|(scales, tests)| {
            let scales: Vec<String> = scales.iter().map(|scale| format_g(*scale)).collect();
            Ok(format!(
                "{} {} {} of nominal",
                listed(tests)?,
                if tests.len() > 1 { "state" } else { "states" },
                listed(&scales)?
            ))
        })
        .collect::<Result<Vec<_>, Fault>>()?;
    for measurement in &cap.capped_measurements {
        let tests: Vec<&str> = measurement
            .tests
            .iter()
            .map(|test| test.strip_prefix("test_").unwrap_or(test))
            .collect();
        // Recorded only of a test that measures it, so `tests` is never empty.
        parts.push(format!(
            "measurement {} (in {}) states {} of nominal",
            measurement.instance,
            listed(&tests)?,
            format_g(measurement.stated)
        ));
    }
    let which = parts.join("; ");
    let kind = match cap.kind.as_known() {
        Some(voltage_figures::Kind::RELIABILITY) => "its limits for their life",
        Some(voltage_figures::Kind::MODEL_VALIDITY) => "where its models of them are valid",
        _ => "its figures for them",
    };
    Ok(Some(format!(
        "On {pdk}, a supply above {} V, {} of the {} devices' nominal {} V, is capped there, \
         the highest that {pdk}'s voltage figures allow them, {kind} ({}): {which}.",
        format_general(cap.highest, 4),
        format_general(cap.scale, 4),
        cap.device_class,
        format_general(cap.nominal, 4),
        cap.source,
        pdk = report.pdk,
    )))
}

/// The cap on the supplies of `reports`, of one block on one PDK, with the
/// tests and bench measurement instances that it lowers in any of them,
/// each once, where first named, in their order; None where none records a
/// cap. A check before layout records the tests and instances that it runs,
/// and the check after layout those that the check before layout leaves to
/// it too (decisions/specs.md, "A spec check before layout reads none of
/// the block's layout, ..."), so that the tables say every capped test and
/// measurement instance once.
pub fn merged_supply_cap<'a>(
    reports: impl IntoIterator<Item = &'a SpecReport>,
) -> Option<SupplyCap> {
    let mut merged: Option<SupplyCap> = None;
    for report in reports {
        let Some(cap) = report.supply_cap.as_option() else {
            continue;
        };
        let into = merged.get_or_insert_with(|| SupplyCap {
            capped: Vec::new(),
            capped_measurements: Vec::new(),
            ..cap.clone()
        });
        for test in &cap.capped {
            if !into.capped.iter().any(|known| known.test == test.test) {
                into.capped.push(test.clone());
            }
        }
        for measurement in &cap.capped_measurements {
            match into
                .capped_measurements
                .iter_mut()
                .find(|known| known.instance == measurement.instance)
            {
                Some(known) => {
                    for test in &measurement.tests {
                        if !known.tests.contains(test) {
                            known.tests.push(test.clone());
                        }
                    }
                }
                None => into.capped_measurements.push(measurement.clone()),
            }
        }
    }
    merged
}

/// The cap on the supplies of each PDK of `reports`, in the order that
/// first names them, of its reports merged (`merged_supply_cap`), as
/// `describe_supply_cap` says it: one sentence a PDK, None where the cap
/// lowers no test's supply and no measurement's own.
pub fn describe_supply_caps(reports: &[SpecReport]) -> Result<Vec<String>, Fault> {
    let mut pdks: Vec<&str> = Vec::new();
    for report in reports {
        if !pdks.contains(&report.pdk.as_str()) {
            pdks.push(&report.pdk);
        }
    }
    let mut said = Vec::new();
    for pdk in pdks {
        let Some(cap) = merged_supply_cap(reports.iter().filter(|r| r.pdk == pdk)) else {
            continue;
        };
        let of = SpecReport {
            pdk: pdk.to_string(),
            supply_cap: buffa::MessageField::some(cap),
            ..Default::default()
        };
        said.extend(describe_supply_cap(&of)?);
    }
    Ok(said)
}

/// Normalizes a legacy firmness string stored in a report (`"Ledare's [rough]
/// estimate"`) to the PDK package's wording (`"the PDK package's [rough]
/// estimate"`), leaving any other text untouched.
pub fn firmness_words(raw: &str) -> &str {
    match raw {
        "Ledare's estimate" => "the PDK package's estimate",
        "Ledare's rough estimate" => "the PDK package's rough estimate",
        other => other,
    }
}

/// Normalizes a legacy estimated-modifier string stored in a report
/// (`"Ledare's [roughly] estimated"`) to the PDK package's wording (`"the PDK
/// package's [roughly] estimated"`), leaving any other text untouched.
fn estimated_words(raw: &str) -> &str {
    match raw {
        "Ledare's estimated" => "the PDK package's estimated",
        "Ledare's roughly estimated" => "the PDK package's roughly estimated",
        other => other,
    }
}

/// A mismatch that a result rests on, in the words of how far to trust it,
/// as the sign-off table's spec line says it: "with the PDK package's
/// estimated resistor mismatch", "with the block's own resistor mismatch,
/// in place of the PDK package's estimate", "without the PDK package's
/// estimated resistor mismatch", or of Ledare's reading of the PDK's
/// documented matching, "with the `mim` mismatch that Ledare reads from
/// the PDK's documented matching": the phrases of the crate `estimates`,
/// which the symmetry check's passive units give too.
pub fn resting(chosen: &ChosenMismatch) -> String {
    estimates::resting_words(if chosen.estimate.is_empty() {
        Resting::Documented {
            device_class: &chosen.device_class,
        }
    } else if chosen.declined {
        Resting::Declined {
            estimated: estimated_words(&chosen.estimated),
            phrase: &chosen.phrase,
        }
    } else if chosen.own_percent_um != 0.0 {
        Resting::Own {
            phrase: &chosen.phrase,
            firmness: firmness_words(&chosen.firmness),
        }
    } else {
        Resting::Dealt {
            estimated: estimated_words(&chosen.estimated),
            phrase: &chosen.phrase,
        }
    })
}

/// Whose call an estimate's decline or override is, a sweep's file's or
/// the block's exceptions file's, as a sentence starts it and within one.
struct Whose {
    starting: &'static str,
    within: &'static str,
    own: &'static str,
}

fn whose(swept: bool) -> Whose {
    if swept {
        Whose {
            starting: "The sweep's file",
            within: "the sweep's file",
            own: "the sweep's own",
        }
    } else {
        Whose {
            starting: "Its exceptions file",
            within: "its exceptions file",
            own: "the block's own",
        }
    }
}

/// `sentence`, then whose call it is, with why where it is given.
fn called(sentence: &str, call: &str, why: &str) -> String {
    if why.is_empty() {
        format!("{sentence} {call}.")
    } else {
        format!("{sentence} {call}: {why}.")
    }
}

/// Each mismatch of Ledare's choosing that `report`'s Monte Carlo tests
/// rest on, a sentence each, with the tests, as the spec test, the
/// qualification table and a sweep's table say it; of an estimate that the
/// block declines or gives its own figure for, whose call it is, a
/// sweep's file's for those of `swept`, else its exceptions file's, with its
/// reason where `reasons` gives it, by the estimate's name.
pub fn describe_chosen(
    report: &SpecReport,
    reasons: &HashMap<String, String>,
    swept: &HashSet<String>,
) -> Vec<String> {
    let mut found = Vec::new();
    for chosen in &report.chosen {
        let names: Vec<&str> = chosen
            .tests
            .iter()
            .map(|test| test.strip_prefix("test_").unwrap_or(test))
            .collect();
        let tests = listed(&names).unwrap_or_default();
        let figure = format!("{} % µm", format_g(chosen.coefficient_percent_um));
        if chosen.estimate.is_empty() {
            found.push(format!(
                "On {}, the Monte Carlo tests' samples vary `{}` by the mismatch that Ledare \
                 reads from the PDK's documented matching, {figure}, as the PDK's models draw \
                 none: {tests}.",
                report.pdk, chosen.device_class
            ));
            continue;
        }
        let basis = format!("({}: {})", chosen.basis, chosen.source);
        let estimate = format!("{} {}", estimated_words(&chosen.estimated), chosen.phrase);
        let swept_one = swept.contains(&chosen.estimate);
        let whose = whose(swept_one);
        let why = if swept_one {
            ""
        } else {
            reasons.get(&chosen.estimate).map_or("", String::as_str)
        };
        let (lead, call, missed);
        if chosen.declined {
            lead = format!(
                "leave `{}` at nominal, declining {estimate}, {figure} {basis}",
                chosen.device_class
            );
            call = format!("{} declines it", whose.starting);
            missed = format!("{estimate}, which {} declines", whose.within);
        } else if chosen.own_percent_um != 0.0 {
            let own = format_g(chosen.own_percent_um);
            lead = format!(
                "vary `{}` by {} {}, {own} % µm, in place of {}, {figure} {basis}",
                chosen.device_class,
                whose.own,
                chosen.phrase,
                firmness_words(&chosen.firmness)
            );
            call = format!("{} gives that figure", whose.starting);
            missed = format!(
                "{estimate}, in place of which {} gives {own} % µm",
                whose.within
            );
        } else {
            found.push(format!(
                "On {}, the Monte Carlo tests' samples vary `{}` by {estimate}, {figure} \
                 {basis}, as {}: {tests}.",
                report.pdk, chosen.device_class, chosen.missing
            ));
            continue;
        }
        let sentence = if chosen.tests.is_empty() {
            format!(
                "On {}, nothing rests on {missed}: no Monte Carlo test's samples have a unit \
                 of `{}`.",
                report.pdk, chosen.device_class
            )
        } else {
            format!(
                "On {}, the Monte Carlo tests' samples {lead}: {tests}.",
                report.pdk
            )
        };
        found.push(called(&sentence, &call, why));
    }
    found
}

/// Each of Ledare's estimates of a finger's stress that `report`'s
/// extracted fingers take, a sentence each, as the spec test and a sweep's
/// table say it, with whose call it is, as `describe_chosen` says it;
/// without `counted`, "its extracted fingers" in place of how many. Where
/// `chosen.children` names extracted children of a spliced check, attributes
/// the fingers and any decline or scale to those children's exceptions files
/// rather than the parent's.
pub fn describe_stressed(
    report: &SpecReport,
    reasons: &HashMap<String, String>,
    swept: &HashSet<String>,
    counted: bool,
) -> Vec<String> {
    let mut found = Vec::new();
    for chosen in &report.stressed {
        let basis = format!("({}: {})", chosen.basis, chosen.source);
        let estimate = format!("{} {}", estimated_words(&chosen.estimated), chosen.phrase);
        let one = counted && chosen.fingers == 1;
        let fingers = if counted {
            format!(
                "{} extracted finger{}",
                chosen.fingers,
                if one { "" } else { "s" }
            )
        } else {
            "its extracted fingers".to_owned()
        };
        let take = if one { "takes" } else { "take" };
        if !chosen.children.is_empty() {
            let targets = listed(&chosen.children).unwrap_or_default();
            let many = chosen.children.len() > 1;
            let place = if many {
                format!("in extracted children {targets}")
            } else {
                format!("in extracted child {targets}")
            };
            let own = if many {
                "the children's own"
            } else {
                "the child's own"
            };
            let owners = if many {
                format!("The exceptions files of {targets}")
            } else {
                format!("{targets}'s exceptions file")
            };
            let owners_within = if many {
                format!("the exceptions files of {targets}")
            } else {
                format!("{targets}'s exceptions file")
            };
            let declines = if many { "decline" } else { "declines" };
            let gives = if many { "give" } else { "gives" };
            let (lead, call, missed);
            if chosen.declined {
                lead = format!(
                    "{fingers} {} left without {estimate} {basis}",
                    if one { "is" } else { "are" }
                );
                call = format!("{owners} {declines} it");
                missed = format!("{estimate}, which {owners_within} {declines}");
            } else if chosen.own_scale != 0.0 {
                let scale = format_g(chosen.own_scale);
                lead = format!(
                    "{fingers} {take} {own} {}, {scale} times the coefficients of {} {basis}",
                    chosen.phrase,
                    firmness_words(&chosen.firmness)
                );
                call = format!("{owners} {gives} that scale");
                missed = format!("{estimate}, of which {owners_within} {gives} the scale {scale}");
            } else {
                found.push(format!(
                    "On {}, {place}, {fingers} {take} {} of the {} {basis}, as {}.",
                    report.pdk,
                    firmness_words(&chosen.firmness),
                    chosen.phrase,
                    chosen.missing
                ));
                continue;
            }
            let sentence = if chosen.fingers != 0 {
                format!("On {}, {place}, {lead}.", report.pdk)
            } else {
                format!(
                    "On {}, nothing rests on {missed}: no extracted finger is of its classes.",
                    report.pdk
                )
            };
            found.push(called(&sentence, &call, ""));
            continue;
        }
        let swept_one = swept.contains(&chosen.estimate);
        let whose = whose(swept_one);
        let why = if swept_one {
            ""
        } else {
            reasons.get(&chosen.estimate).map_or("", String::as_str)
        };
        let (lead, call, missed);
        if chosen.declined {
            lead = format!(
                "{fingers} {} left without {estimate} {basis}",
                if one { "is" } else { "are" }
            );
            call = format!("{} declines it", whose.starting);
            missed = format!("{estimate}, which {} declines", whose.within);
        } else if chosen.own_scale != 0.0 {
            let scale = format_g(chosen.own_scale);
            lead = format!(
                "{fingers} {take} {} {}, {scale} times the coefficients of {} {basis}",
                whose.own,
                chosen.phrase,
                firmness_words(&chosen.firmness)
            );
            call = format!("{} gives that scale", whose.starting);
            missed = format!(
                "{estimate}, of which {} gives the scale {scale}",
                whose.within
            );
        } else {
            found.push(format!(
                "On {}, after layout, {fingers} {take} {} of the {} {basis}, as {}.",
                report.pdk,
                firmness_words(&chosen.firmness),
                chosen.phrase,
                chosen.missing
            ));
            continue;
        }
        let sentence = if chosen.fingers != 0 {
            format!("On {}, after layout, {lead}.", report.pdk)
        } else {
            format!(
                "On {}, nothing rests on {missed}: no extracted finger is of its classes.",
                report.pdk
            )
        };
        found.push(called(&sentence, &call, why));
    }
    found
}

/// Floats as Python's ", ".join of their "g" writes them.
fn scales(values: &[f64]) -> String {
    values
        .iter()
        .map(|value| format_g(*value))
        .collect::<Vec<_>>()
        .join(", ")
}

/// What fails `report` of what its target takes of Ledare's estimates, as
/// the report records it, as reading.py's `estimate_problems` says it: of
/// each estimate of a finger's stress, a session that simulates at
/// another scale than the block's choice, sessions that read nothing back,
/// each problem that the read-backs found, a scale that ngspice showed
/// other than the choice's, extracted fingers that it shifted none of, and
/// instances without a scale; then of each that the block declines or
/// scales, that nothing rests on it or that its scale is the estimate's
/// own; and of each mismatch's estimate that the block declines or
/// overrides, that nothing rests on it, but of a check whose tests the
/// spec's `run_only` marks leave some out, or that its figure is the
/// estimate's own.
pub fn estimate_problems(report: &SpecReport) -> Vec<String> {
    let mut found = Vec::new();
    let pdk = &report.pdk;
    let narrowed = report
        .run_only
        .as_option()
        .is_some_and(|narrowed| !narrowed.left_out.is_empty());
    for stressed in &report.stressed {
        // Python's `own_scale or 1.0`: a scale of either zero is none.
        let given = if stressed.declined {
            0.0
        } else if stressed.own_scale == 0.0 {
            1.0
        } else {
            stressed.own_scale
        };
        let choice = if stressed.children.is_empty() {
            "the block's choice".to_owned()
        } else if stressed.children.len() == 1 {
            format!("{}'s choice", stressed.children[0])
        } else {
            format!(
                "the extracted children's ({}) choice",
                listed(&stressed.children).unwrap_or_default()
            )
        };
        let other: Vec<f64> = stressed
            .scales
            .iter()
            .copied()
            .filter(|scale| *scale != given)
            .collect();
        if !other.is_empty() {
            found.push(format!(
                "the check's sessions on {pdk} simulate extracted MOSFETs at {}'s scale {}, \
                 where {choice} gives {}",
                stressed.estimate,
                scales(&other),
                format_g(given)
            ));
        }
        let unread = i64::from(stressed.sessions) - i64::from(stressed.read_back_sessions);
        if unread != 0 {
            found.push(format!(
                "{unread} of the check's {} sessions on {pdk} that simulate extracted MOSFETs \
                 read nothing back of what ngspice simulated of {}, which is what holds it \
                 (ledare/sim/readback.py)",
                stressed.sessions, stressed.estimate
            ));
        }
        found.extend(stressed.read_back_problems.iter().map(|problem| {
            format!(
                "ngspice didn't simulate {} as the check's netlist on {pdk} states it: {problem}",
                stressed.estimate
            )
        }));
        let shown: Vec<f64> = stressed
            .read_back_scales
            .iter()
            .copied()
            .filter(|scale| *scale != given)
            .collect();
        if !shown.is_empty() {
            found.push(format!(
                "ngspice simulated the check's extracted fingers on {pdk} at {}'s scale {}, \
                 where {choice} gives {}",
                stressed.estimate,
                scales(&shown),
                format_g(given)
            ));
        }
        if stressed.read_back_sessions != 0
            && stressed.fingers != 0
            && stressed.read_back_fingers == 0
        {
            found.push(format!(
                "ngspice shifted none of the check's {} extracted fingers on {pdk} by {}: none \
                 has sa and sb as ngspice has them",
                stressed.fingers, stressed.estimate
            ));
        }
        if stressed.scaled != stressed.instances {
            found.push(format!(
                "{} of the extracted MOSFET instances that the check's {} sessions on {pdk} \
                 simulate carry no scale of {}, which the PDK's subcircuits take as 0",
                i64::from(stressed.instances) - i64::from(stressed.scaled),
                stressed.sessions,
                stressed.estimate
            ));
        }
    }
    for stressed in &report.stressed {
        // A spliced check carries its extracted children's own stress choice;
        // whether that choice has anything to rest on is judged by each
        // child's own check, not the parent's exceptions file.
        if !stressed.children.is_empty() {
            continue;
        }
        let taken = if stressed.declined {
            format!(
                "its exceptions file declines {} (estimate_decline)",
                stressed.estimate
            )
        } else if stressed.own_scale != 0.0 {
            format!(
                "its exceptions file gives {} times the coefficients for {} on {pdk} \
                 (estimate_override)",
                format_g(stressed.own_scale),
                stressed.estimate
            )
        } else {
            continue;
        };
        if stressed.fingers == 0 {
            found.push(format!(
                "{taken}, but nothing in the block rests on it on {pdk}: no extracted finger is \
                 of its classes; remove it"
            ));
        }
        if stressed.own_scale == 1.0 {
            found.push(format!(
                "{taken}, which is {}'s own scale; remove it",
                firmness_words(&stressed.firmness)
            ));
        }
    }
    for chosen in &report.chosen {
        if chosen.estimate.is_empty() {
            continue;
        }
        let taken = if chosen.declined {
            format!(
                "its exceptions file declines {} (estimate_decline)",
                chosen.estimate
            )
        } else if chosen.own_percent_um != 0.0 {
            format!(
                "its exceptions file gives {} % µm for {} on {pdk} (estimate_override)",
                format_g(chosen.own_percent_um),
                chosen.estimate
            )
        } else {
            continue;
        };
        // Of a check that the spec's `run_only` marks narrow, the tests that
        // rest on it may be those that they leave out, so it can't say.
        if chosen.tests.is_empty() && !narrowed {
            found.push(format!(
                "{taken}, but nothing in the block rests on it on {pdk}: no Monte Carlo test's \
                 samples have a unit of `{}` ({}); remove it",
                chosen.device_class, chosen.cell
            ));
        }
        if chosen.own_percent_um != 0.0 && chosen.own_percent_um == chosen.coefficient_percent_um {
            found.push(format!(
                "{taken}, which is {}'s own figure; remove it",
                firmness_words(&chosen.firmness)
            ));
        }
    }
    found
}

/// What the spec checks leave out, `left_out`, by kind, why each, a
/// sentence a reason, its kinds in the reverse order of their keys, as the
/// qualification and sign-off tables say it: "Its tests of Monte Carlo
/// samples and under the gradients across the die aren't simulated, as its
/// BUILD.bazel lists: <why>"; refused of a kind that `UNSIMULATED` doesn't
/// name.
pub fn describe_unsimulated(left_out: &[(String, String)]) -> Result<Vec<String>, Fault> {
    let mut kinds: Vec<&(String, String)> = left_out.iter().collect();
    kinds.sort_by(|(a, _), (b, _)| b.cmp(a));
    let mut by_why: Vec<(&str, Vec<&str>)> = Vec::new();
    for (kind, why) in kinds {
        let words = UNSIMULATED
            .iter()
            .find(|(key, _)| key == kind)
            .map(|(_, words)| *words)
            .ok_or_else(|| Fault::Key(kind.clone()))?;
        match by_why.iter_mut().find(|(given, _)| given == why) {
            Some((_, kinds)) => kinds.push(words),
            None => by_why.push((why, vec![words])),
        }
    }
    by_why
        .iter()
        .map(|(why, kinds)| {
            Ok(format!(
                "Its tests {} aren't simulated, as its BUILD.bazel lists: {why}",
                listed(kinds)?
            ))
        })
        .collect()
}

/// Each test that `report`, of a check before layout, leaves out, as it
/// needs the drawn layout, a line each, as the spec test prints it and the
/// tables say it: "test_area needs the drawn layout, which a check before
/// layout doesn't read: it reads the drawn cell's size, layout().area or
/// layout().width". It promises no check after layout, which a target
/// that draws no layout, a sweep's variant without layout, lacks: a
/// reader that knows the target's checks says which judges it.
pub fn describe_left_to_layout(report: &SpecReport) -> Vec<String> {
    report
        .left_to_layout
        .iter()
        .map(|left| {
            format!(
                "{} needs the drawn layout, which a check before layout doesn't read: {}",
                left.test, left.why
            )
        })
        .collect()
}

/// What the spec's `run_only` marks narrowed `report`'s check to, as the
/// spec test prints it and the sign-off table says it, or None where the
/// spec marks none: "run_only narrows the check to test_rate and
/// test_rungs, 2 of its 5 tests; test_lead, test_levels and test_start
/// aren't run; it runs test_rate at 6 of its 30 conditions", the last of
/// each marked test whose mark's conditions leave out some of the check's.
pub fn describe_run_only(report: &SpecReport) -> Option<String> {
    let narrowed = report.run_only.as_option()?;
    let kept = listed(&narrowed.kept).unwrap_or_else(|_| "no test".to_owned());
    let all = narrowed.kept.len() + narrowed.left_out.len();
    let said = match listed(&narrowed.left_out) {
        Ok(left_out) => format!(
            "run_only narrows the check to {kept}, {} of its {all} tests; {left_out} {} run",
            narrowed.kept.len(),
            if narrowed.left_out.len() == 1 {
                "isn't"
            } else {
                "aren't"
            }
        ),
        // Marks of every test leave none out, but still mark a reading.
        Err(_) if all == 1 => format!("run_only marks the check's one test, {kept}"),
        Err(_) => format!("run_only marks all {all} of the check's tests, {kept}"),
    };
    // Of each marked test that its mark's conditions narrow, how many of
    // them it ran.
    let narrowing: Vec<String> = narrowed
        .conditions
        .iter()
        .filter(|test| test.ran < test.conditions)
        .map(|test| {
            format!(
                "{} at {} of its {} conditions",
                test.test, test.ran, test.conditions
            )
        })
        .collect();
    Some(match listed(&narrowing) {
        Ok(narrowing) => format!("{said}; it runs {narrowing}"),
        Err(_) => said,
    })
}

/// Of the tests `ran`, those that `narrowed` records, how many conditions
/// they ran and would run but for their marks' conditions, where those
/// leave out any: ", at 6 of their 30 conditions".
fn conditions_ran(narrowed: &RunOnly, ran: &[&String]) -> String {
    let (conditions, done) = narrowed
        .conditions
        .iter()
        .filter(|test| ran.contains(&&test.test))
        .fold((0u32, 0u32), |(conditions, done), test| {
            (conditions + test.conditions, done + test.ran)
        });
    if done < conditions {
        format!(
            ", at {done} of {} {conditions} conditions",
            if ran.len() == 1 { "its" } else { "their" }
        )
    } else {
        String::new()
    }
}

/// The spec test's last line of a check that the spec's `run_only` marks
/// narrow, which fails it whatever the marked tests found, or None where
/// the spec marks none: how many of the check's tests ran, and where their
/// marks' conditions leave out some, at how many of their conditions;
/// whether those that ran `passed`, of them only those that the test's
/// `--test` selects where it selects any; the marked tests that a check
/// before layout leaves out, as they need the drawn layout
/// (`left_to_layout`); then that the check fails until the marks are
/// removed, so that no reading is taken for the whole spec's verdict.
/// `report` is the check's whole, before the test selects any of it.
pub fn run_only_verdict(report: &SpecReport, passed: bool, selected: &[String]) -> Option<String> {
    let narrowed = report.run_only.as_option()?;
    let all = narrowed.kept.len() + narrowed.left_out.len();
    let (waiting, ran): (Vec<&String>, Vec<&String>) = narrowed
        .kept
        .iter()
        .partition(|test| report.left_to_layout.iter().any(|left| &left.test == *test));
    let mut said = match (
        ran.len(),
        narrowed.left_out.is_empty() && waiting.is_empty(),
    ) {
        (1, true) => "the check's one test ran".to_owned(),
        (count, true) => format!("all {count} of the check's tests ran"),
        (0, false) if all == 1 => "the check's one test didn't run".to_owned(),
        (0, false) => format!("none of the check's {all} tests ran"),
        (count, false) => format!("{count} of the check's {all} tests ran"),
    };
    said.push_str(&conditions_ran(narrowed, &ran));
    let judged: Vec<&String> = ran
        .iter()
        .copied()
        .filter(|test| selected.is_empty() || selected.contains(test))
        .collect();
    if let Ok(names) = listed(&judged) {
        let found = match (judged.len(), passed) {
            (1, true) => "it passes",
            (1, false) => "it fails, as above",
            (_, true) => "they pass",
            (_, false) => "they fail, as above",
        };
        if judged.len() < ran.len() {
            said.push_str(&format!(", and of them --test judges {names}: {found}"));
        } else {
            said.push_str(&format!(", and {found}"));
        }
    }
    // In the words that every reader shares, which promise no check after
    // layout, as a target without a layout has none
    // (`describe_left_to_layout`).
    if let Ok(names) = listed(&waiting) {
        said.push_str(&format!(
            "; {names} {} the drawn layout, which a check before layout doesn't read",
            if waiting.len() == 1 { "needs" } else { "need" }
        ));
    }
    Some(format!(
        "Narrowed by run_only: {said}; the check fails while the spec marks run_only: remove it \
         to check the whole spec"
    ))
}

/// The words for a reduction to `level`, or None of the full extraction.
fn reduction(level: buffa::EnumValue<pex::Level>) -> Option<&'static str> {
    match level.as_known() {
        Some(pex::Level::REDUCED) => Some("reduced"),
        Some(pex::Level::AGGRESSIVELY_REDUCED) => Some("aggressively reduced"),
        Some(pex::Level::CAPACITANCE_ONLY) => Some("reduced to capacitance alone"),
        Some(pex::Level::FULL | pex::Level::LEVEL_UNSPECIFIED) | None => None,
    }
}

/// The extracted wiring that `report`'s simulations had in place of the
/// whole extraction, or None where they had all of it: "extracted wiring
/// reduced, from 176 nodes to 35".
pub fn reduced_wiring(report: &SpecReport) -> Option<String> {
    simulated_wiring(report.pex.as_option()?)
}

/// The extracted wiring that simulations had by `pex`, as [`reduced_wiring`]
/// says it.
pub fn simulated_wiring(pex: &Pex) -> Option<String> {
    let used = reduction(pex.used)?;
    Some(format!(
        "extracted wiring {used}, from {} nodes to {}",
        pex.extracted_nodes, pex.simulated_nodes
    ))
}

/// What `report`'s simulations had of the block's extracted wiring, where
/// the target's `pex` states a reduction: how far it went, or that the full
/// extraction stayed.
pub fn describe_pex(report: &SpecReport) -> Option<String> {
    let pex = report.pex.as_option()?;
    let stated = match pex.stated.as_known()? {
        pex::Level::REDUCED => "reduced",
        pex::Level::AGGRESSIVELY_REDUCED => "aggressively_reduced",
        pex::Level::CAPACITANCE_ONLY => "capacitance_only",
        pex::Level::FULL | pex::Level::LEVEL_UNSPECIFIED => return None,
    };
    Some(match reduced_wiring(report) {
        Some(wiring) => {
            format!("An approximation of the layout: its {wiring}, by `pex = \"{stated}\"`")
        }
        None => {
            format!("The full extraction: `pex = \"{stated}\"` found no smaller wiring worth using")
        }
    })
}

/// The blocks below `report`'s whose extractions its simulations have, as
/// [`extractions`] says them; nothing of a target without them.
pub fn describe_extractions(report: &SpecReport) -> Option<String> {
    Some(format!("Simulated with the {}", extractions(report)?))
}

/// "extracted wiring of" the blocks below `report`'s that its
/// `pex_overrides` give an extraction, each by the fields that lead to it,
/// with how much of its wiring; None of a target without them.
pub fn extractions(report: &SpecReport) -> Option<String> {
    fn walk(forms: &[ChildForm], above: &str, found: &mut Vec<String>) {
        for form in forms.iter().filter(|form| !form.unplaced) {
            let place = format!("{above}{}", form.field);
            if form.form != child_form::Form::EXTRACTED {
                walk(&form.children, &format!("{place}/"), found);
                continue;
            }
            let wiring = form
                .pex
                .as_option()
                .and_then(|pex| Some((pex, reduction(pex.used)?)))
                .map_or_else(
                    || "in full".to_owned(),
                    |(pex, used)| {
                        format!(
                            "{used} from {} nodes to {}",
                            pex.extracted_nodes, pex.simulated_nodes
                        )
                    },
                );
            found.push(format!("{place} ({}) {wiring}", form.target));
        }
    }
    let mut found = Vec::new();
    walk(&report.child_forms, "", &mut found);
    Some(format!(
        "extracted wiring of {}, by `pex_overrides`; the rest is schematic",
        listed(&found).ok()?
    ))
}

/// Each test of `report` whose post-layout check ran a stated subset of its
/// pre-layout conditions or fewer Monte Carlo samples, a line each, with
/// the counts and the spec's stated reason (`why`); of one that a
/// `run_only` mark's conditions narrow further, what after_layout narrows
/// it to, as it ran fewer.
pub fn describe_postlayout_subsets(report: &SpecReport) -> Vec<String> {
    // The tests that a `run_only` mark's conditions narrow further, which
    // ran fewer of after_layout's subset than it holds, as the mark's line
    // says (`describe_run_only`).
    let marked: Vec<&str> = report
        .run_only
        .as_option()
        .map(|narrowed| {
            narrowed
                .conditions
                .iter()
                .filter(|test| test.ran < test.conditions)
                .map(|test| test.test.as_str())
                .collect()
        })
        .unwrap_or_default();
    report
        .postlayout_subsets
        .iter()
        .map(|subset| {
            let has_cond_subset = subset.subset_conditions < subset.full_conditions;
            let sample_parts: Vec<String> = subset
                .samples
                .iter()
                .map(|sample| {
                    format!(
                        "{} of {} Monte Carlo samples for {}",
                        sample.subset_samples, sample.full_samples, sample.measure
                    )
                })
                .collect();
            // Of a test that the mark narrows further, what after_layout
            // narrows it to, with no count of what it left unchecked, which
            // the mark's line gives.
            if marked.contains(&subset.test.as_str()) {
                let mut scope = Vec::new();
                if has_cond_subset {
                    scope.push(format!(
                        "{} of {} conditions",
                        subset.subset_conditions, subset.full_conditions
                    ));
                }
                scope.extend(sample_parts);
                let scope = scope.join(" and ");
                return if subset.why.is_empty() {
                    format!("{}'s after_layout narrows it to {scope}", subset.test)
                } else {
                    format!(
                        "{}'s after_layout narrows it to {scope}: {}",
                        subset.test, subset.why
                    )
                };
            }
            let scope = match (has_cond_subset, sample_parts.is_empty()) {
                (true, true) => {
                    let unchecked = subset
                        .full_conditions
                        .saturating_sub(subset.subset_conditions);
                    format!(
                        "{} of {} conditions, leaving {unchecked} unchecked after layout",
                        subset.subset_conditions, subset.full_conditions
                    )
                }
                (true, false) => {
                    let unchecked = subset
                        .full_conditions
                        .saturating_sub(subset.subset_conditions);
                    format!(
                        "{} of {} conditions ({unchecked} unchecked) and {}",
                        subset.subset_conditions,
                        subset.full_conditions,
                        sample_parts.join(", ")
                    )
                }
                (false, false) => sample_parts.join(", "),
                (false, true) => format!(
                    "{} of {} conditions",
                    subset.subset_conditions, subset.full_conditions
                ),
            };
            if subset.why.is_empty() {
                format!("{} ran a post-layout subset of {scope}", subset.test)
            } else {
                format!(
                    "{} ran a post-layout subset of {scope}: {}",
                    subset.test, subset.why
                )
            }
        })
        .collect()
}

/// A test with the condition of its result, where it has one.
fn place(test: &str, condition: Option<&Condition>) -> Result<String, Fault> {
    Ok(match condition {
        Some(condition) => format!("{test} [{}]", describe_condition(condition)?),
        None => test.to_owned(),
    })
}

/// A failed measurement, with its condition, value and limit: of a
/// group's, its condition as its group's record says it
/// (`describe_group_condition`).
fn failed(measurement: &Measurement) -> Result<String, Fault> {
    let place = match (
        measurement.condition.as_option(),
        measurement.group.as_option(),
    ) {
        (Some(condition), Some(group)) => format!(
            "{} [{}]",
            measurement.test,
            describe_group_condition(condition, group)?
        ),
        (condition, _) => place(&measurement.test, condition)?,
    };
    Ok(format!(
        "{} {} = {}, limit {}",
        place,
        measurement.label,
        describe_value(measurement),
        describe_limit(&measurement.limit)
    ))
}

/// An error's target: its test, with its expectation label where it names one
/// at a condition or group (condition-less refusals from `summaries` already
/// open their message with `test/label`).
pub fn error_target(error: &TestError) -> Cow<'_, str> {
    if error.label.is_empty() || error.condition.is_unset() {
        Cow::Borrowed(error.test.as_str())
    } else {
        Cow::Owned(format!("{}/{}", error.test, error.label))
    }
}

/// Each error of `report`, with its label (where it names one), condition
/// and message.
fn errors(report: &SpecReport) -> Result<Vec<String>, Fault> {
    report
        .errors
        .iter()
        .map(|error| {
            Ok(format!(
                "{}: {}",
                place(&error_target(error), error.condition.as_option())?,
                error.message
            ))
        })
        .collect()
}

/// What fails in `report`: each failed measurement, with its condition,
/// value and limit, then each error, with its message.
pub fn failures(report: &SpecReport) -> Result<Vec<String>, Fault> {
    let mut found = report
        .measurements
        .iter()
        .filter(|m| !m.passed)
        .map(failed)
        .collect::<Result<Vec<_>, _>>()?;
    found.extend(errors(report)?);
    Ok(found)
}

/// An expectation as `known_violation` lists it for `postlayout`, and the
/// qualification table names its row: its test, the spec's method without
/// `test_`, and its label, "delay: energy".
pub fn item(test: &str, label: &str) -> String {
    format!("{}: {label}", test.strip_prefix("test_").unwrap_or(test))
}

/// What `summary`'s evaluations are of, the noun that counts them: of an
/// expectation held at groups of its test's conditions, whose worst is a
/// group's, as every evaluation of its label is (the checker holds a label
/// to one kind), its groups; else its conditions.
fn evaluated(summary: &ExpectationSummary) -> &'static str {
    if summary.worst.group.is_set() {
        "group"
    } else {
        "condition"
    }
}

/// What fails `report`, a check's merged and summarized, by the
/// expectations whose shortfalls its target accepts, `listed`, only of a
/// report after layout: each failed measurement of an expectation that it
/// doesn't list, each error, each expectation after layout that falls short
/// unlisted, as an item, what fails of Ledare's estimates
/// (`estimate_problems`), and a listed expectation that meets its limit at
/// every condition, or that the spec doesn't have. With `tests`, the
/// methods that the test selects, only their entries are judged, and of a
/// check that the spec's `run_only` marks narrow, none of a test that they
/// leave out.
pub fn problems(
    report: &SpecReport,
    listed: &Listed,
    tests: &[String],
) -> Result<Vec<String>, Fault> {
    let after = report.netlist == Netlist::EXTRACTED;
    let key = |test: &str, label: &str| (test.to_owned(), label.to_owned());
    if !listed.is_empty() && !after {
        let items: Vec<String> = listed
            .keys()
            .map(|(test, label)| item(test, label))
            .collect();
        return Ok(vec![format!(
            "the spec before layout takes no entries, but the target lists {} for it",
            items.join(", ")
        )]);
    }
    let mut found = report
        .measurements
        .iter()
        .filter(|m| !m.passed && !listed.contains_key(&key(&m.test, &m.label)))
        .map(failed)
        .collect::<Result<Vec<_>, _>>()?;
    found.extend(errors(report)?);
    // After layout, each expectation that falls short unlisted, as an item.
    found.extend(
        report
            .expectations
            .iter()
            .filter(|s| after && !s.passed && !listed.contains_key(&key(&s.test, &s.label)))
            .map(|s| {
                format!(
                    "{} falls short at {} of {} {}(s), which the target's exceptions file \
                     doesn't list for {POSTLAYOUT} on {}",
                    item(&s.test, &s.label),
                    s.failures,
                    s.evaluations,
                    evaluated(s),
                    report.pdk
                )
            }),
    );
    found.extend(estimate_problems(report));
    // A dict of the summaries by test and label, the last of each.
    let mut summaries: HashMap<(&str, &str), &ExpectationSummary> = HashMap::new();
    for summary in &report.expectations {
        summaries.insert((&summary.test, &summary.label), summary);
    }
    // A test that the spec's `run_only` marks leave out has no summary of
    // the check's, so its entries are neither met nor stale.
    let left_out = report
        .run_only
        .as_option()
        .map(|narrowed| narrowed.left_out.as_slice())
        .unwrap_or_default();
    for (test, label) in listed.keys() {
        if (!tests.is_empty() && !tests.contains(test)) || left_out.contains(test) {
            continue;
        }
        let lists = format!(
            "the target's exceptions file lists {} for {POSTLAYOUT}",
            item(test, label)
        );
        match summaries.get(&(test.as_str(), label.as_str())) {
            None => {
                let mut names: Vec<String> = report
                    .expectations
                    .iter()
                    .map(|s| item(&s.test, &s.label))
                    .collect();
                names.sort();
                let names = if names.is_empty() {
                    "none".to_owned()
                } else {
                    names.join(", ")
                };
                found.push(format!(
                    "{lists}, which names no expectation of the spec's after layout: they are \
                     {names}"
                ));
            }
            Some(summary) if summary.passed => found.push(format!(
                "{lists}, which meets its limit at all its {} {}(s): remove it from the list",
                summary.evaluations,
                evaluated(summary)
            )),
            Some(_) => {}
        }
    }
    Ok(found)
}

/// The lines that the spec test prints of `report`, each as it is made,
/// to `out`, so that a line made before one that fails is printed: its
/// block, PDK and module, and whether after layout; what the spec's
/// `run_only` marks narrow it to (`describe_run_only`); what it simulates of
/// the extracted wiring, where that is reduced (`describe_pex`); the cap on its
/// supplies, the mismatches and the stress of Ledare's choosing that it
/// rests on; each expectation's worst, with its limit and margin, and why
/// the target accepts its shortfall, where `listed` says; each test that it
/// leaves to the check after layout, Unchecked here
/// (`describe_left_to_layout`); and the last line of each error's message.
pub fn print_summary(
    report: &SpecReport,
    listed: &Listed,
    reasons: &HashMap<String, String>,
    out: &mut dyn FnMut(String),
) -> Result<(), Fault> {
    let when = if report.netlist == Netlist::EXTRACTED {
        "after layout"
    } else {
        "before layout"
    };
    out(format!(
        "Spec report for {} on {} ({}), {when}:",
        report.block, report.pdk, report.module
    ));
    if let Some(narrowed) = describe_run_only(report) {
        out(format!("  {narrowed}"));
    }
    if !report.child_forms.is_empty() {
        for line in &report.resting {
            out(format!("  {line}"));
        }
    }
    if let Some(wiring) = describe_pex(report) {
        out(format!("  {wiring}"));
    }
    if let Some(capped) = describe_supply_cap(report)? {
        out(format!("  {capped}"));
    }
    let none = HashSet::new();
    for chosen in describe_chosen(report, reasons, &none) {
        out(format!("  {chosen}"));
    }
    for stressed in describe_stressed(report, reasons, &none, true) {
        out(format!("  {stressed}"));
    }
    for subset in describe_postlayout_subsets(report) {
        out(format!("  {subset}"));
    }
    // Of a test that ran some of its conditions, how many it has: of
    // after_layout's subset, before layout; else of a `run_only` mark's
    // conditions, the check's but for them.
    let mut subset_full: HashMap<&str, u32> = report
        .run_only
        .as_option()
        .map(|narrowed| {
            narrowed
                .conditions
                .iter()
                .filter(|test| test.ran < test.conditions)
                .map(|test| (test.test.as_str(), test.conditions))
                .collect()
        })
        .unwrap_or_default();
    subset_full.extend(
        report
            .postlayout_subsets
            .iter()
            .filter(|subset| subset.subset_conditions < subset.full_conditions)
            .map(|subset| (subset.test.as_str(), subset.full_conditions)),
    );
    for summary in &report.expectations {
        let worst = &*summary.worst;
        let status = if summary.passed { "PASS" } else { "FAIL" };
        let known = listed
            .get(&(summary.test.clone(), summary.label.clone()))
            .map(|why| format!("; known: {why}"))
            .unwrap_or_default();
        // Of an expectation held at groups of its test's conditions, what it
        // reduces, said back in words, which count its groups, each whole
        // after layout, as the subset's line says the conditions that it
        // ran; else its conditions, of a subset of the conditions that it
        // ran.
        let over = match (
            worst.group.as_option(),
            subset_full.get(summary.test.as_str()),
        ) {
            (Some(group), _) => {
                // Of each expectation that the label's measurements are of,
                // as their records name it (`Group.expectation`), its own
                // grouping, by its own count: a label is no expectation's
                // identity, and two that share one may group apart.
                let mut owners: Vec<(i32, &measurement_rust_proto::ledare::Group, i32)> =
                    Vec::new();
                for m in report.measurements.iter().filter(|m| {
                    m.test == summary.test && m.label == summary.label && m.group.is_set()
                }) {
                    match owners
                        .iter_mut()
                        .find(|(o, _, _)| *o == m.group.expectation)
                    {
                        Some((_, _, count)) => *count += 1,
                        None => owners.push((m.group.expectation, &m.group, 1)),
                    }
                }
                let said = |group: &measurement_rust_proto::ledare::Group, count: i32| {
                    let words = describe_group(group, count);
                    format!("{}: {}", words[0], words[1..].join("; "))
                };
                let mut each: Vec<String> = Vec::new();
                for (_, record, count) in &owners {
                    let words = said(record, *count);
                    if !each.contains(&words) {
                        each.push(words);
                    }
                }
                match each.as_slice() {
                    [_, _, ..] => format!("several groupings: {}", each.join("; ")),
                    _ => said(group, summary.evaluations),
                }
            }
            (None, Some(&full)) => format!("over {}/{full} conditions", summary.evaluations),
            (None, None) => format!("over {} conditions", summary.evaluations),
        };
        out(format!(
            "  {status} {}/{}: worst {} ({}, margin {}) {over}{known}",
            summary.test,
            summary.label,
            describe_value(worst),
            describe_limit(&worst.limit),
            describe_margin(worst)?,
        ));
    }
    for left in describe_left_to_layout(report) {
        out(format!("  UNCHECKED {left}"));
    }
    for error in &report.errors {
        let last = splitlines(&error.message).last().copied().unwrap_or("");
        out(format!("  ERROR {}: {last}", error_target(error)));
    }
    Ok(())
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
