// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Fills a block's electromigration check configuration: the PDK's own
//! limits, its package's `ledare.Electromigration` file of the tool, filled
//! from the estimates that the pool's planning reads as the block takes
//! them, and then from the tool's own estimates, each a
//! `ledare.EstimatePart` read part, writing a `ledare.ElectromigrationConfig`
//! binary proto (proposals/pdk_packages.md, "Step 2's toolbox split", 2.16).
//! A block's sign-off reports run it once a block, as the tool's
//! `block_filler`, in place of the `electromigration` answers set's action.
//!
//! Usage:
//!
//!     fill_electromigration --pdk=<name> --config=<path> --out=<path>
//!         [--planned=<path> ...] [--estimate=<path> ...]
//!         [--taken-estimates=<path>]
//!
//! It follows ledare/pdk/planned_estimates.py's `take` and
//! check_estimates.py's `filled` (`_fill_electromigration`), as answers.py
//! wrote the block's answers of the descriptor: each planned estimate that
//! the block declines left out, each that it gives its own figure for
//! derated by that figure, and the planned ones, then the tool's own,
//! filling the limits: a column above the PDK's hottest that gives every
//! wire and cut that the hottest gives, and the figures of a layer that the
//! PDK names unlimited, which it must then limit in every column. Its
//! errors are their FillError's, PlannedError's and ValueError's words.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use buffa::{EnumValue, Inline, Message, MessageField};
use descriptor_answers_rust_proto::ledare::PlannedColumn;
use electromigration_config_rust_proto::ledare::ElectromigrationConfig;
use estimate_part_rust_proto::ledare::estimate_part::Fills;
use estimate_part_rust_proto::ledare::{Basis, EstimatePart};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use exceptions_rust_proto::ledare::TakenEstimates;
use pdk_rust_proto::ledare::electromigration::Answer;
use pdk_rust_proto::ledare::{CurrentLimit, CurrentLimits, DescriptorSignoff, Electromigration};
use python_format::{format_fixed, format_g};
use quantity_rust_proto::ledare::Quantity;
use signoff_command::{Help, Option_, Stored, Style, Table, parse_table};

const PROGRAM: &str = "fill_electromigration";
const HAZARD: &str = "electromigration";

/// The figures of a limit, in the order that `derated` clears them.
const DERATED: [&str; 3] = ["unidirectional", "bidirectional", "rms"];

/// The figures of a limit that a hotter column must hold no more loosely
/// than a cooler one, in `_falling`'s order.
const FALLING: [&str; 3] = ["unidirectional", "rms", "bidirectional"];

const STYLE: Style = Style {
    help: Help::None,
    stored: Stored::Once,
};

fn options(_: &str) -> Vec<Option_> {
    vec![
        Option_::stored("--pdk", true).nonempty(),
        Option_::stored("--config", true).path(),
        Option_::appended("--planned").path(),
        Option_::appended("--estimate").path(),
        Option_::stored("--taken-estimates", false).path(),
        Option_::stored("--out", true).path(),
    ]
}

fn basis_words(basis: EnumValue<Basis>) -> Option<&'static str> {
    match basis.as_known() {
        Some(Basis::SAME_PDK_FIGURE) => Some("the same PDK's figure"),
        Some(Basis::OTHER_PDK_FIGURE) => Some("another PDK's figure"),
        Some(Basis::OTHER_PDK_RULE) => Some("another PDK's rule"),
        Some(Basis::OTHER_PDK_MODEL_RANGE) => Some("another PDK's model range"),
        Some(Basis::OTHER_PDK_FORMULA) => Some("another PDK's formula"),
        Some(Basis::MEASUREMENT) => Some("a published measurement"),
        Some(Basis::RULE_OF_THUMB) => Some("a rule of thumb"),
        _ => None,
    }
}

/// A fill's record, in the words that a report keeps (`Fill.record`),
/// holding nothing yet.
fn record_of(estimate: &EstimatePart, figure: &str) -> Result<EstimatedFigure, String> {
    let firmness = estimates::firmness_words(estimate.firmness)
        .ok_or_else(|| format!("{} states no firmness, which its words name", estimate.name))?;
    let estimated = estimates::estimated_words(estimate.firmness)
        .ok_or_else(|| format!("{} states no firmness, which its words name", estimate.name))?;
    let basis = basis_words(estimate.basis)
        .ok_or_else(|| format!("{} states no basis, which its words name", estimate.name))?;
    Ok(EstimatedFigure {
        hazard: HAZARD.to_string(),
        figure: figure.to_string(),
        field: String::new(),
        estimate: estimate.name.clone(),
        phrase: estimate.phrase.clone(),
        firmness: firmness.to_string(),
        estimated: estimated.to_string(),
        basis: basis.to_string(),
        source: estimate.source.clone(),
        missing: estimate.missing.clone(),
        held: 0,
        ..Default::default()
    })
}

/// A wire or a cut of a column: its layer and the conductor below it.
type Key = (String, String);

/// `quantity`'s value in `unit`, a QuantityError's words where it doesn't
/// convert.
fn value_in(quantity: &Quantity, unit: &str) -> Result<f64, String> {
    quantity::value_in(quantity, unit).map_err(|error| error.to_string())
}

/// `quantity`'s own unit.
fn unit_of(quantity: &Quantity) -> &str {
    quantity.unit.as_deref().unwrap_or("")
}

/// A column's temperature, in °C (`_celsius`).
fn celsius(column: &CurrentLimits) -> Result<f64, String> {
    value_in(
        column
            .temperature
            .as_option()
            .unwrap_or(&Quantity::default()),
        "degC",
    )
}

/// A column as a fill names it, its temperature: "125 °C".
fn column_figure(celsius: f64) -> String {
    format!("{} °C", format_g(celsius))
}

/// A column's limits by layer and the conductor below it, each key where
/// it first stands with the last limit of it, as Python's dict of them
/// (`_layers`).
fn layers(column: &CurrentLimits) -> Vec<(Key, &CurrentLimit)> {
    let mut found: Vec<(Key, &CurrentLimit)> = Vec::new();
    for limit in &column.limits {
        let key = (limit.layer.clone(), limit.below.clone());
        match found.iter_mut().find(|(given, _)| *given == key) {
            Some(entry) => entry.1 = limit,
            None => found.push((key, limit)),
        }
    }
    found
}

fn figure_of<'a>(limit: &'a CurrentLimit, figure: &str) -> Option<&'a Quantity> {
    match figure {
        "unidirectional" => limit.unidirectional.as_option(),
        "bidirectional" => limit.bidirectional.as_option(),
        "rms" => limit.rms.as_option(),
        _ => None,
    }
}

fn figure_mut<'a>(
    limit: &'a mut CurrentLimit,
    figure: &str,
) -> &'a mut MessageField<Quantity, Inline<Quantity>> {
    match figure {
        "unidirectional" => &mut limit.unidirectional,
        "bidirectional" => &mut limit.bidirectional,
        _ => &mut limit.rms,
    }
}

/// Whether `limit` gives `figure`: a current above 0 (`_gives`).
fn gives(limit: &CurrentLimit, figure: &str) -> Result<bool, String> {
    match figure_of(limit, figure) {
        None => Ok(false),
        Some(given) => Ok(value_in(given, unit_of(given))? > 0.0),
    }
}

/// A wire or a cut for people: "licon", "contact: poly".
fn layer_words(key: &Key) -> String {
    [key.0.as_str(), key.1.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(": ")
}

fn answer_kind(answer: &Electromigration) -> Option<&'static str> {
    match &answer.answer {
        Some(Answer::Limits(_)) => Some("limits"),
        Some(Answer::Deck(_)) => Some("deck"),
        Some(Answer::Unchecked(_)) => Some("unchecked"),
        None => None,
    }
}

/// The columns of an estimate's limits, none where it gives other than
/// limits.
fn columns_of(limits: &Electromigration) -> &[CurrentLimits] {
    match &limits.answer {
        Some(Answer::Limits(rules)) => &rules.columns,
        _ => &[],
    }
}

/// A fill made: its figure, "125 °C" or "125 °C: licon", and the
/// estimate's place among those filled from.
struct Fill {
    figure: String,
    estimate: usize,
}

/// The index of the first column at the hottest of `temperatures`, as
/// Python's `max` finds it.
fn hottest_of(temperatures: &[f64]) -> usize {
    let mut found = 0;
    for (at, &celsius) in temperatures.iter().enumerate() {
        if celsius > temperatures[found] {
            found = at;
        }
    }
    found
}

/// A value of `map`, a Python dict of float and key, as a list.
fn giver(map: &[((f64, Key), usize)], celsius: f64, key: &Key) -> Option<usize> {
    map.iter()
        .find(|((at, given), _)| *at == celsius && given == key)
        .map(|(_, estimate)| *estimate)
}

fn give(map: &mut Vec<((f64, Key), usize)>, celsius: f64, key: &Key, estimate: usize) {
    match map
        .iter_mut()
        .find(|((at, given), _)| *at == celsius && given == key)
    {
        Some(entry) => entry.1 = estimate,
        None => map.push(((celsius, key.clone()), estimate)),
    }
}

/// Fills `answer`, the PDK's electromigration limits, from `given`, each
/// estimate's place among `names` with its answer of them
/// (`_fill_electromigration`).
fn fill_limits(
    answer: &mut Electromigration,
    given: &[(usize, &Electromigration)],
    names: &[&str],
    fills: &mut Vec<Fill>,
) -> Result<(), String> {
    let which = answer_kind(answer);
    if which != Some("limits") {
        return Err(format!(
            "{} gives the electromigration limits, which the PDK answers by {}: an estimate \
             fills only what the PDK's limits leave out",
            names[given[0].0],
            which.unwrap_or("nothing"),
        ));
    }
    let Some(Answer::Limits(rules)) = &mut answer.answer else {
        unreachable!("limits");
    };
    if rules.columns.is_empty() {
        return Err("the PDK's electromigration limits have no column to fill".to_string());
    }
    let own: Vec<f64> = rules
        .columns
        .iter()
        .map(celsius)
        .collect::<Result<_, _>>()?;
    let hot = hottest_of(&own);
    let hottest = own[hot];
    let required: Vec<Key> = layers(&rules.columns[hot])
        .into_iter()
        .map(|(key, _)| key)
        .collect();
    let unlimited = rules.unlimited.clone();
    let mut reversing: Vec<Key> = Vec::new();
    for column in &rules.columns {
        for (key, limit) in layers(column) {
            if gives(limit, "bidirectional")? && !reversing.contains(&key) {
                reversing.push(key);
            }
        }
    }
    for &(at, limits) in given {
        let name = names[at];
        let mut stray: Vec<&str> = Vec::new();
        match &limits.answer {
            Some(Answer::Deck(_)) => stray.push("deck"),
            Some(Answer::Unchecked(_)) => stray.push("unchecked"),
            _ => {}
        }
        if limits.guideline {
            stray.push("guideline");
        }
        if !limits.source.is_empty() {
            stray.push("source");
        }
        if let Some(Answer::Limits(rules)) = &limits.answer {
            if !rules.unlimited.is_empty() {
                stray.push("unlimited");
            }
            if !rules.resistances.is_empty() {
                stray.push("resistances");
            }
        }
        let kind = answer_kind(limits);
        if kind != Some("limits") || !stray.is_empty() {
            let what = if stray.is_empty() {
                kind.unwrap_or("nothing").to_string()
            } else {
                stray.join(", ")
            };
            return Err(format!(
                "{name} gives the electromigration limits' {what}, which are the PDK's: an \
                 estimate gives columns of limits alone"
            ));
        }
        for column in columns_of(limits) {
            for (key, limit) in layers(column) {
                let holds = if required.contains(&key) {
                    reversing.contains(&key)
                } else {
                    !reversing.is_empty()
                };
                if gives(limit, "bidirectional")? && !holds {
                    return Err(format!(
                        "{name} gives {} a bidirectional figure at {} °C, where the PDK gives \
                         none, so that the check holds each direction to the steady limit: an \
                         estimate loosens no figure that Ledare holds",
                        key.0,
                        format_g(celsius(column)?),
                    ));
                }
            }
        }
    }
    // Each column above the PDK's hottest that gives every wire and cut of
    // it, whole, with its estimate's place.
    let mut added: Vec<(f64, usize)> = Vec::new();
    // Each figure that an estimate gives, by its column's temperature and
    // its layer, with the estimate's place.
    let mut givers: Vec<((f64, Key), usize)> = Vec::new();
    for &(at, limits) in given {
        let name = names[at];
        for column in columns_of(limits) {
            let temperature = celsius(column)?;
            if own.contains(&temperature) {
                continue;
            }
            if temperature <= hottest {
                return Err(format!(
                    "{name} gives a column at {} °C, at or below the PDK's hottest, {} °C: an \
                     estimate adds a column above it alone, where it would otherwise stand in \
                     for the PDK's coolest column above a use's temperature, which holds that \
                     use more strictly",
                    format_g(temperature),
                    format_g(hottest),
                ));
            }
            let found = layers(column);
            if !required
                .iter()
                .all(|key| found.iter().any(|(given, _)| given == key))
            {
                continue;
            }
            if let Some(&(_, earlier)) = added.iter().find(|(c, _)| *c == temperature) {
                return Err(format!(
                    "{name} gives a column at {} °C, which {} gives already: two estimates \
                     fill one figure",
                    format_g(temperature),
                    names[earlier],
                ));
            }
            let new = CurrentLimits {
                temperature: column.temperature.clone(),
                limits: found
                    .iter()
                    .filter(|(key, _)| required.contains(key))
                    .map(|(_, limit)| (*limit).clone())
                    .collect(),
                ..Default::default()
            };
            rules.columns.push(new);
            added.push((temperature, at));
            fills.push(Fill {
                figure: column_figure(temperature),
                estimate: at,
            });
            for key in &required {
                give(&mut givers, temperature, key, at);
            }
        }
    }
    // The merged columns by temperature, each where it first stands with
    // the last of it, as a dict of them.
    let mut merged: Vec<(f64, usize)> = Vec::new();
    for (index, column) in rules.columns.iter().enumerate() {
        let temperature = celsius(column)?;
        match merged.iter_mut().find(|(c, _)| *c == temperature) {
            Some(entry) => entry.1 = index,
            None => merged.push((temperature, index)),
        }
    }
    let mut limited: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for &(at, limits) in given {
        let name = names[at];
        for column in columns_of(limits) {
            let temperature = celsius(column)?;
            let Some(&(_, into)) = merged.iter().find(|(c, _)| *c == temperature) else {
                // Figures of unlimited layers at a temperature that no
                // column has: they hold nothing.
                let found = layers(column);
                if found.iter().any(|(key, _)| required.contains(key)) {
                    return Err(format!(
                        "{name} gives a column at {} °C without every wire and cut of the PDK's \
                         hottest",
                        format_g(temperature),
                    ));
                }
                let mut strays: Vec<&str> = found
                    .iter()
                    .filter(|(key, _)| !unlimited.contains(&key.0))
                    .map(|(key, _)| key.0.as_str())
                    .collect();
                strays.sort_unstable();
                if !strays.is_empty() {
                    return Err(format!(
                        "{name} gives {} at {} °C, which the PDK neither limits nor names \
                         unlimited",
                        strays.join(", "),
                        format_g(temperature),
                    ));
                }
                continue;
            };
            let whole = added
                .iter()
                .find(|(c, _)| *c == temperature)
                .map(|(_, estimate)| *estimate);
            let mine: Vec<Key> = layers(&rules.columns[into])
                .into_iter()
                .map(|(key, _)| key)
                .collect();
            let mut taken: Vec<CurrentLimit> = Vec::new();
            for (key, limit) in layers(column) {
                if whole == Some(at) && required.contains(&key) {
                    continue;
                }
                let place = format!("{}: {}", column_figure(temperature), layer_words(&key));
                if !unlimited.contains(&key.0) && required.contains(&key) {
                    return Err(format!(
                        "{name} gives {HAZARD}: {place}, a layer that the PDK limits: an \
                         estimate fills only figures that it leaves out, and the PDK's own \
                         figure always wins"
                    ));
                }
                if !unlimited.contains(&key.0) {
                    return Err(format!(
                        "{name} gives {HAZARD}: {place}, which the PDK neither limits nor names \
                         unlimited"
                    ));
                }
                if mine.contains(&key) {
                    let earlier = fills
                        .iter()
                        .find(|fill| fill.figure == place)
                        .map(|fill| names[fill.estimate])
                        .unwrap_or("another estimate");
                    return Err(format!(
                        "{name} gives {HAZARD}: {place}, which {earlier} fills already: two \
                         estimates fill one figure"
                    ));
                }
                taken.push(limit.clone());
                let temperatures = limited.entry(key.0.clone()).or_default();
                if !temperatures.contains(&temperature) {
                    temperatures.push(temperature);
                }
                give(&mut givers, temperature, &key, at);
                fills.push(Fill {
                    figure: place,
                    estimate: at,
                });
            }
            rules.columns[into].limits.extend(taken);
        }
    }
    let by_temperature = |a: &f64, b: &f64| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal);
    for (layer, temperatures) in &limited {
        let mut have = temperatures.clone();
        have.sort_by(by_temperature);
        let mut missing: Vec<f64> = merged
            .iter()
            .map(|(c, _)| *c)
            .filter(|c| !temperatures.contains(c))
            .collect();
        missing.sort_by(by_temperature);
        if !missing.is_empty() {
            let words = |all: &[f64]| {
                all.iter()
                    .map(|c| column_figure(*c))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            return Err(format!(
                "{HAZARD}: {layer}, which the PDK names unlimited, has Ledare's figures at {} but \
                 not at {}: the check reads a layer as limited at every temperature or at none",
                words(&have),
                words(&missing),
            ));
        }
    }
    falling(&rules.columns, &merged, &givers, names)?;
    rules.unlimited.retain(|layer| !limited.contains_key(layer));
    let mut ordered: Vec<(f64, CurrentLimits)> = Vec::with_capacity(rules.columns.len());
    for column in rules.columns.drain(..) {
        ordered.push((celsius(&column)?, column));
    }
    ordered.sort_by(|a, b| by_temperature(&a.0, &b.0));
    rules.columns = ordered.into_iter().map(|(_, column)| column).collect();
    Ok(())
}

/// Refuses a figure that an estimate gives (`givers`) that holds its wire
/// or cut more loosely than the next cooler column of `merged` holds it
/// (`_falling`).
fn falling(
    columns: &[CurrentLimits],
    merged: &[(f64, usize)],
    givers: &[((f64, Key), usize)],
    names: &[&str],
) -> Result<(), String> {
    let mut ordered = merged.to_vec();
    ordered.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    for pair in ordered.windows(2) {
        let (cool, cooler) = pair[0];
        let (hot, hotter) = pair[1];
        let before = layers(&columns[cooler]);
        for (key, limit) in layers(&columns[hotter]) {
            let Some(estimate) = giver(givers, hot, &key) else {
                continue;
            };
            let Some((_, earlier)) = before.iter().find(|(given, _)| *given == key) else {
                continue;
            };
            for figure in FALLING {
                if !gives(earlier, figure)? {
                    continue;
                }
                let held = figure_of(earlier, figure).expect("given");
                let unit = unit_of(held);
                let was = value_in(held, unit)?;
                let now = match figure_of(limit, figure) {
                    Some(given) => value_in(given, unit)?,
                    None => 0.0,
                };
                if !(0.0 < now && now <= was) {
                    return Err(format!(
                        "{} gives {HAZARD}: {}: {} a {figure} of {}, looser than its {} at {} \
                         °C: a limit falls with temperature, so a hotter column holds no wire or \
                         cut more loosely than a cooler one",
                        names[estimate],
                        column_figure(hot),
                        layer_words(&key),
                        format_g(now),
                        format_g(was),
                        format_g(cool),
                    ));
                }
            }
        }
    }
    Ok(())
}

/// `own` filled from `estimated`, in their order, and the fills
/// (check_estimates.py's `filled` of the descriptor's answers, of the
/// electromigration limits alone).
fn filled(
    own: &Electromigration,
    estimated: &[EstimatePart],
) -> Result<(Electromigration, Vec<Fill>), String> {
    let names: Vec<&str> = estimated.iter().map(|e| e.name.as_str()).collect();
    let mut found = own.clone();
    let mut fills = Vec::new();
    let mut limits: Vec<(usize, &Electromigration)> = Vec::new();
    for (at, estimate) in estimated.iter().enumerate() {
        let Some(Fills::Signoff(signoff)) = &estimate.fills else {
            return Err(format!(
                "{} is no estimate of a check's figures",
                estimate.name
            ));
        };
        let DescriptorSignoff {
            tap_distance,
            voltages,
            electromigration,
            matched_cuts,
            ..
        } = &**signoff;
        // In ascending field-number order, as Python's `ListFields()`.
        let fields = [
            ("tap_distance", tap_distance.is_set()),
            ("voltages", voltages.is_set()),
            ("electromigration", electromigration.is_set()),
            ("matched_cuts", matched_cuts.is_set()),
        ];
        if !fields.iter().any(|(_, set)| *set) {
            return Err(format!(
                "{} fills nothing: it gives no hazard's answer",
                estimate.name
            ));
        }
        for (field, set) in fields {
            if !set {
                continue;
            }
            if field == "tap_distance" || field == "matched_cuts" {
                return Err(format!(
                    "{} gives {field}, by whose figures the rows draw: no estimate fills a \
                     figure that drawing reads, so that no layout depends on one",
                    estimate.name
                ));
            }
            if field != HAZARD {
                return Err(format!(
                    "{} gives {field}, which the electromigration check's configuration doesn't \
                     hold: its filler fills {HAZARD} alone",
                    estimate.name
                ));
            }
            limits.push((at, electromigration.as_option().expect("set")));
        }
    }
    if !limits.is_empty() {
        fill_limits(&mut found, &limits, &names, &mut fills)?;
    }
    Ok((found, fills))
}

/// The PDK's own column at its hottest temperature (`hottest`).
fn hottest<'a>(pdk: &str, own: &'a Electromigration) -> Result<&'a CurrentLimits, String> {
    let columns = columns_of(own);
    if columns.is_empty() {
        return Err(format!(
            "{pdk}'s descriptor gives no electromigration limits"
        ));
    }
    let temperatures: Vec<f64> = columns.iter().map(celsius).collect::<Result<_, _>>()?;
    Ok(&columns[hottest_of(&temperatures)])
}

/// The PDK's hottest column's limits by layer, the last of each.
fn own_limits(column: &CurrentLimits) -> BTreeMap<Key, &CurrentLimit> {
    column
        .limits
        .iter()
        .map(|limit| ((limit.layer.clone(), limit.below.clone()), limit))
        .collect()
}

fn electromigration_of(estimate: &EstimatePart) -> Option<&Electromigration> {
    match &estimate.fills {
        Some(Fills::Signoff(signoff)) => signoff.electromigration.as_option(),
        _ => None,
    }
}

/// The columns of `estimate` above the PDK's hottest (`derated_columns`).
fn derated_columns<'a>(
    pdk: &str,
    own: &Electromigration,
    estimate: &'a EstimatePart,
) -> Result<Vec<&'a CurrentLimits>, String> {
    let top = celsius(hottest(pdk, own)?)?;
    let mut found = Vec::new();
    for column in electromigration_of(estimate).map(columns_of).unwrap_or(&[]) {
        if celsius(column)? > top {
            found.push(column);
        }
    }
    Ok(found)
}

/// Python's `round(value, 9)`: the float nearest the value correctly
/// rounded to nine places.
fn round9(value: f64) -> f64 {
    format_fixed(value, 9).parse().unwrap_or(value)
}

/// The share of the PDK's hottest column that `estimate`'s column above it
/// takes, to nine places (`derating`).
fn derating(pdk: &str, own: &Electromigration, estimate: &EstimatePart) -> Result<f64, String> {
    let held = own_limits(hottest(pdk, own)?);
    for column in derated_columns(pdk, own, estimate)? {
        for limit in &column.limits {
            let Some(mine) = held.get(&(limit.layer.clone(), limit.below.clone())) else {
                continue;
            };
            let Some(steady) = mine.unidirectional.as_option() else {
                continue;
            };
            let unit = unit_of(steady);
            let steady = value_in(steady, unit)?;
            if steady > 0.0 {
                let given = limit
                    .unidirectional
                    .as_option()
                    .cloned()
                    .unwrap_or_default();
                return Ok(round9(value_in(&given, unit)? / steady));
            }
        }
    }
    Err(format!(
        "{} gives no column of {pdk}'s limits above its hottest to derate",
        estimate.name
    ))
}

/// `estimate` with each figure of its column above the PDK's hottest
/// `factor` times the hottest's (`derated`).
fn derated(
    pdk: &str,
    own: &Electromigration,
    estimate: &EstimatePart,
    factor: f64,
) -> Result<EstimatePart, String> {
    let column = hottest(pdk, own)?;
    let top = celsius(column)?;
    let held = own_limits(column);
    let mut found = estimate.clone();
    let Some(Fills::Signoff(signoff)) = &mut found.fills else {
        return Ok(found);
    };
    let Some(limits) = signoff.electromigration.as_option_mut() else {
        return Ok(found);
    };
    let Some(Answer::Limits(rules)) = &mut limits.answer else {
        return Ok(found);
    };
    for column in rules.columns.iter_mut() {
        let temperature = celsius(column)?;
        if temperature <= top {
            continue;
        }
        for limit in column.limits.iter_mut() {
            let Some(mine) = held.get(&(limit.layer.clone(), limit.below.clone())) else {
                return Err(format!(
                    "{} gives {} at {} °C, which {pdk}'s hottest column doesn't limit, so that \
                     no derating of it gives the block's own figure",
                    estimate.name,
                    limit.layer,
                    format_g(temperature),
                ));
            };
            for figure in DERATED {
                let given = figure_of(mine, figure).cloned();
                let into = figure_mut(limit, figure);
                *into = MessageField::none();
                if let Some(given) = given {
                    *into = MessageField::some(Quantity {
                        value: Some(factor * value_in(&given, unit_of(&given))?),
                        unit: given.unit.clone(),
                        ..Default::default()
                    });
                }
            }
        }
    }
    Ok(found)
}

/// What a block takes of the planned estimates: the names that it declines
/// and its own figures (taken_estimates.py's `read`, of one file or none).
pub fn taken_of(
    path: Option<&Path>,
    bytes: Option<&[u8]>,
) -> Result<(BTreeSet<String>, BTreeMap<String, f64>), String> {
    let mut declined = BTreeSet::new();
    let mut overrides = BTreeMap::new();
    let (Some(path), Some(bytes)) = (path, bytes) else {
        return Ok((declined, overrides));
    };
    let found = build_decode::decode::<TakenEstimates>(bytes)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    for name in &found.declined {
        if declined.contains(name) || overrides.contains_key(name) {
            return Err(format!("{} takes {name} more than once", path.display()));
        }
        declined.insert(name.clone());
    }
    for taken in &found.overridden {
        if declined.contains(&taken.estimate) || overrides.contains_key(&taken.estimate) {
            return Err(format!(
                "{} takes {} more than once",
                path.display(),
                taken.estimate
            ));
        }
        overrides.insert(taken.estimate.clone(), taken.value);
    }
    Ok((declined, overrides))
}

/// The block's configuration: `own`, the PDK's limits, filled from
/// `planned`, the estimates that the pool's planning reads, as the block
/// takes them (`declined`, `overrides`), then from `checked`, the tool's own
/// (planned_estimates.py's `take`), with the fills' records and what the
/// block takes of each planned estimate (descriptor_answers.py's `record`).
pub fn take(
    pdk: &str,
    own: &Electromigration,
    planned: &[EstimatePart],
    checked: &[EstimatePart],
    declined: &BTreeSet<String>,
    overrides: &BTreeMap<String, f64>,
) -> Result<ElectromigrationConfig, String> {
    estimates::taken(planned, declined, overrides).map_err(|e| e.to_string())?;
    let mut all: Vec<EstimatePart> = Vec::with_capacity(planned.len() + checked.len());
    for estimate in planned {
        if declined.contains(&estimate.name) {
            continue;
        }
        all.push(match overrides.get(&estimate.name) {
            Some(&factor) => derated(pdk, own, estimate, factor)?,
            None => estimate.clone(),
        });
    }
    all.extend(checked.iter().cloned());
    let (answers, fills) = filled(own, &all)?;
    let mut deratings: BTreeMap<String, f64> = BTreeMap::new();
    for estimate in planned {
        if !declined.contains(&estimate.name) {
            deratings.insert(estimate.name.clone(), derating(pdk, own, estimate)?);
        }
    }
    let mut uncovered: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for estimate in planned {
        if declined.contains(&estimate.name) {
            let mut temperatures = Vec::new();
            for column in derated_columns(pdk, own, estimate)? {
                temperatures.push(celsius(column)?);
            }
            uncovered.insert(estimate.name.clone(), temperatures);
        }
    }
    let mut records = Vec::with_capacity(fills.len());
    for fill in &fills {
        records.push(record_of(&all[fill.estimate], &fill.figure)?);
    }
    let names: BTreeSet<&String> = deratings.keys().chain(uncovered.keys()).collect();
    let planned = names
        .into_iter()
        .map(|name| PlannedColumn {
            estimate: name.clone(),
            declined: uncovered.contains_key(name),
            derating: match deratings.get(name) {
                Some(&derating) => MessageField::some(Quantity {
                    value: Some(derating),
                    unit: Some("1".to_string()),
                    ..Default::default()
                }),
                None => MessageField::none(),
            },
            uncovered: uncovered
                .get(name)
                .map(|all| {
                    all.iter()
                        .map(|&celsius| Quantity {
                            value: Some(celsius),
                            unit: Some("degC".to_string()),
                            ..Default::default()
                        })
                        .collect()
                })
                .unwrap_or_default(),
            ..Default::default()
        })
        .collect();
    Ok(ElectromigrationConfig {
        own: MessageField::some(own.clone()),
        answers: MessageField::some(answers),
        fills: records,
        planned,
        ..Default::default()
    })
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn parts(pdk: &str, paths: &[PathBuf]) -> Result<Vec<EstimatePart>, String> {
    paths
        .iter()
        .map(|path| {
            estimates::parsed(pdk, &read_bytes(path)?)
                .map_err(|e| format!("{}: {e}", path.display()))
        })
        .collect()
}

fn run(argv: &[OsString]) -> Result<(), String> {
    let table = Table {
        commands: &[],
        options: &options,
    };
    let parsed = match parse_table(PROGRAM, table, STYLE, argv) {
        Ok(parsed) => parsed,
        Err(refused) => {
            eprint!("{}", refused.printed());
            std::process::exit(2);
        }
    };
    let pdk = parsed.one("--pdk");
    let own_path = PathBuf::from(parsed.path("--config").expect("required --config"));
    let out_path = PathBuf::from(parsed.path("--out").expect("required --out"));
    let paths = |name: &str| -> Vec<PathBuf> {
        parsed.paths(name).into_iter().map(PathBuf::from).collect()
    };
    let own = build_decode::decode::<Electromigration>(&read_bytes(&own_path)?).map_err(|e| {
        format!(
            "{}: failed to decode ledare.Electromigration: {e}",
            own_path.display()
        )
    })?;
    let planned = parts(pdk, &paths("--planned"))?;
    let checked = parts(pdk, &paths("--estimate"))?;
    let taken_path = parsed.path("--taken-estimates").map(PathBuf::from);
    let taken_bytes = match &taken_path {
        Some(path) => Some(read_bytes(path)?),
        None => None,
    };
    let (declined, overrides) = taken_of(taken_path.as_deref(), taken_bytes.as_deref())?;
    let found = take(pdk, &own, &planned, &checked, &declined, &overrides)?;
    std::fs::write(&out_path, found.encode_to_vec())
        .map_err(|e| format!("{}: {e}", out_path.display()))
}

fn main() {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    if let Err(err) = run(&argv) {
        eprintln!("{PROGRAM}: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
#[path = "fill_electromigration_tests.rs"]
mod tests;
