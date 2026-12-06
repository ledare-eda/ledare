// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a block takes of Ledare's estimates that the pools' planning reads
//! (a column of the electromigration limits above the PDK's hottest), and the
//! descriptor's answers (`DescriptorSignoff`) or electromigration limits
//! (`Electromigration`) filled from `EstimatePart` read parts as the block
//! takes them, shared by `//ledare/pdk:answers_tool` (`LedarePoolAnswers`) and
//! `//ledare/toolbox/signoff/electromigration:fill_electromigration`
//! (`LedareElectromigrationConfig`).
//!
//! It reads `EstimatePart` alone and imports nothing of `signoff.proto` or
//! `estimates.proto`, so an edit of another hazard rebuilds no pool-answers or
//! electromigration-config filler.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use buffa::{EnumValue, Inline, MessageField};
use descriptor_answers_rust_proto::ledare::{DescriptorAnswers, PlannedColumn};
use estimate_part_rust_proto::ledare::estimate_part::Fills;
use estimate_part_rust_proto::ledare::{Basis, EstimatePart, Firmness};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use exceptions_rust_proto::ledare::TakenEstimates;
use pdk_rust_proto::ledare::electromigration::Answer as EmAnswer;
use pdk_rust_proto::ledare::voltage_figure::Figure as VoltageFigureKind;
use pdk_rust_proto::ledare::voltages::Answer as VoltagesAnswer;
use pdk_rust_proto::ledare::{
    CurrentLimit, CurrentLimits, DescriptorSignoff, Electromigration, PassiveVoltages, Pdk,
    VoltageFigure, VoltageFigures, Voltages,
};
use python_format::{format_fixed, format_g};
use quantity_rust_proto::ledare::Quantity;

const ELECTROMIGRATION: &str = "electromigration";
const VOLTAGES: &str = "voltages";

/// The figures of a limit, in the order that `derated` clears them.
const DERATED: [&str; 3] = ["unidirectional", "bidirectional", "rms"];

/// The figures of a limit that a hotter column must hold no more loosely
/// than a cooler one, in `_falling`'s order.
const FALLING: [&str; 3] = ["unidirectional", "rms", "bidirectional"];

/// An estimate's basis in the words that a record keeps (`estimates.BASIS`).
pub fn basis_words(basis: EnumValue<Basis>) -> Option<&'static str> {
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

/// The metadata of an estimate (`EstimatePart` or `PdkEstimate`) that a fill's
/// record quotes, read only once every estimate's figures are held.
#[derive(Clone, Copy, Debug)]
pub struct EstimateMeta<'a> {
    pub name: &'a str,
    pub phrase: &'a str,
    pub missing: &'a str,
    pub source: &'a str,
    pub firmness: EnumValue<Firmness>,
    pub basis: EnumValue<Basis>,
}

/// Extracts `EstimateMeta` from an `EstimatePart`.
pub fn meta_of_part(estimate: &EstimatePart) -> EstimateMeta<'_> {
    EstimateMeta {
        name: &estimate.name,
        phrase: &estimate.phrase,
        missing: &estimate.missing,
        source: &estimate.source,
        firmness: estimate.firmness,
        basis: estimate.basis,
    }
}

/// A fill's record, in the words that a report keeps (`Fill.record` in
/// check_estimates.py), holding nothing yet (`held` 0).
pub fn record_of(
    hazard: &str,
    figure: &str,
    field: &str,
    meta: EstimateMeta<'_>,
) -> Result<EstimatedFigure, String> {
    let firmness = estimates::firmness_words(meta.firmness)
        .ok_or_else(|| format!("{} states no firmness, which its words name", meta.name))?;
    let estimated = estimates::estimated_words(meta.firmness)
        .ok_or_else(|| format!("{} states no firmness, which its words name", meta.name))?;
    let basis = basis_words(meta.basis)
        .ok_or_else(|| format!("{} states no basis, which its words name", meta.name))?;
    Ok(EstimatedFigure {
        hazard: hazard.to_string(),
        figure: figure.to_string(),
        field: field.to_string(),
        estimate: meta.name.to_string(),
        phrase: meta.phrase.to_string(),
        firmness: firmness.to_string(),
        estimated: estimated.to_string(),
        basis: basis.to_string(),
        source: meta.source.to_string(),
        missing: meta.missing.to_string(),
        held: 0,
        ..Default::default()
    })
}

/// A filled figure, for people: `"voltages: core: pmos: gate_body"`.
pub fn where_text(hazard: &str, figure: &str, field: &str) -> String {
    let mut parts = vec![hazard];
    if !figure.is_empty() {
        parts.push(figure);
    }
    if !field.is_empty() {
        parts.push(field);
    }
    parts.join(": ")
}

/// A figure's place within its hazard's answer (`Fill.place` in
/// check_estimates.py), outermost first.
pub fn place_of(figure: &str, field: &str) -> Vec<String> {
    let mut place: Vec<String> = if figure.is_empty() {
        Vec::new()
    } else {
        figure.split(": ").map(str::to_string).collect()
    };
    if !field.is_empty() {
        place.push(field.to_string());
    }
    place
}

/// A fill made before its words are rendered into an `EstimatedFigure`.
#[derive(Clone, Debug)]
pub struct PendingFill<'a> {
    pub hazard: &'static str,
    pub figure: String,
    pub field: String,
    pub meta: EstimateMeta<'a>,
}

/// The earlier fill of `hazard` within which `place` lies, the innermost where
/// several do, unless not `covering`, or, where `place` is filled `whole`, one
/// that lies within it (`_earlier` in check_estimates.py).
pub fn earlier_fill<'a>(
    fills: &'a [PendingFill<'a>],
    hazard: &str,
    place: &[String],
    whole: bool,
    covering: bool,
) -> Option<&'a PendingFill<'a>> {
    fills
        .iter()
        .filter(|fill| {
            if fill.hazard != hazard {
                return false;
            }
            let fill_place = place_of(&fill.figure, &fill.field);
            (covering
                && place.len() >= fill_place.len()
                && place[..fill_place.len()] == fill_place[..])
                || (whole
                    && fill_place.len() >= place.len()
                    && fill_place[..place.len()] == place[..])
        })
        .max_by_key(|fill| place_of(&fill.figure, &fill.field).len())
}

/// Refuses a figure that an earlier estimate filled (`_refuse_earlier` in
/// check_estimates.py).
pub fn refuse_earlier(
    fills: &[PendingFill<'_>],
    hazard: &str,
    figure: &str,
    field: &str,
    estimate_name: &str,
    whole: bool,
    covering: bool,
) -> Result<(), String> {
    if let Some(earlier) = earlier_fill(fills, hazard, &place_of(figure, field), whole, covering) {
        return Err(format!(
            "{estimate_name} gives {}, which {} fills already: two estimates fill one figure",
            where_text(hazard, figure, field),
            earlier.meta.name,
        ));
    }
    Ok(())
}

/// Decodes a protobuf message strictly, refusing any unknown fields
/// (`with_unknown_field_limit(0)`), while keeping `build_decode`'s uncapped
/// element-memory budget (`decisions/pdks_and_tools.md`).
pub fn decode_strict<M: buffa::Message + Default>(
    path: &Path,
    bytes: &[u8],
    type_name: &str,
) -> Result<M, String> {
    build_decode::options()
        .with_unknown_field_limit(0)
        .decode_from_slice::<M>(bytes)
        .map_err(|e| {
            format!(
                "{}: failed to decode ledare.{type_name}: {e}",
                path.display()
            )
        })
}

/// The estimate's name derived from its read-part path,
/// `<pdk>_<name>_read.binpb`, matching `answers.py`'s `parts`.
pub fn estimate_name_from_path(pdk: &str, path: &Path) -> String {
    let file = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
    let prefix = format!("{pdk}_");
    let stripped = file.strip_prefix(&prefix).unwrap_or(file);
    stripped
        .strip_suffix("_read.binpb")
        .unwrap_or(stripped)
        .to_string()
}

/// Reads raw bytes from `path`, prefixing errors with `path`.
pub fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Reads each `EstimatePart` at `paths`, refusing unknown fields and naming
/// the estimate from its path (`<pdk>_<name>_read.binpb`), matching
/// `answers.py`'s `parts` and `estimates.parsed`.
pub fn parts(pdk: &str, paths: &[PathBuf]) -> Result<Vec<EstimatePart>, String> {
    paths
        .iter()
        .map(|path| {
            let bytes = read_bytes(path)?;
            let _ = build_decode::decode::<EstimatePart>(&bytes).map_err(|_| {
                format!(
                    "{}: Error parsing message with type 'ledare.EstimatePart'",
                    path.display()
                )
            })?;
            build_decode::options()
                .with_unknown_field_limit(0)
                .decode_from_slice::<EstimatePart>(&bytes)
                .map_err(|_| {
                    format!(
                        "{pdk}'s estimate {} has fields that a EstimatePart doesn't carry: read \
                         it as a PdkEstimate, in a program that loads the sign-off file",
                        estimate_name_from_path(pdk, path)
                    )
                })
        })
        .collect()
}

/// What a block takes of the planned estimates: the names that it declines
/// and its own figures (`taken_estimates.py`'s `read`, of one file or none).
/// Refuses unknown fields as a schema mismatch.
pub fn taken_of(
    path: Option<&Path>,
    bytes: Option<&[u8]>,
) -> Result<(BTreeSet<String>, BTreeMap<String, f64>), String> {
    let mut declined = BTreeSet::new();
    let mut overrides = BTreeMap::new();
    let (Some(path), Some(bytes)) = (path, bytes) else {
        return Ok((declined, overrides));
    };
    let found: TakenEstimates = decode_strict(path, bytes, "TakenEstimates")?;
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
pub fn celsius(column: &CurrentLimits) -> Result<f64, String> {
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

fn em_answer_kind(answer: &Electromigration) -> Option<&'static str> {
    match &answer.answer {
        Some(EmAnswer::Limits(_)) => Some("limits"),
        Some(EmAnswer::Deck(_)) => Some("deck"),
        Some(EmAnswer::Unchecked(_)) => Some("unchecked"),
        None => None,
    }
}

/// The columns of an estimate's limits, none where it gives other than
/// limits.
pub fn columns_of(limits: &Electromigration) -> &[CurrentLimits] {
    match &limits.answer {
        Some(EmAnswer::Limits(rules)) => &rules.columns,
        _ => &[],
    }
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
/// estimate's place among `estimated` with its answer of them
/// (`_fill_electromigration`).
fn fill_em_limits<'a>(
    answer: &mut Electromigration,
    given: &[(usize, &Electromigration)],
    estimated: &'a [EstimatePart],
    fills: &mut Vec<PendingFill<'a>>,
) -> Result<(), String> {
    let names: Vec<&str> = estimated.iter().map(|e| e.name.as_str()).collect();
    let which = em_answer_kind(answer);
    if which != Some("limits") {
        return Err(format!(
            "{} gives the electromigration limits, which the PDK answers by {}: an estimate \
             fills only what the PDK's limits leave out",
            names[given[0].0],
            which.unwrap_or("nothing"),
        ));
    }
    let Some(EmAnswer::Limits(rules)) = &mut answer.answer else {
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
            Some(EmAnswer::Deck(_)) => stray.push("deck"),
            Some(EmAnswer::Unchecked(_)) => stray.push("unchecked"),
            _ => {}
        }
        if limits.guideline {
            stray.push("guideline");
        }
        if !limits.source.is_empty() {
            stray.push("source");
        }
        if let Some(EmAnswer::Limits(rules)) = &limits.answer {
            if !rules.unlimited.is_empty() {
                stray.push("unlimited");
            }
            if !rules.resistances.is_empty() {
                stray.push("resistances");
            }
        }
        let kind = em_answer_kind(limits);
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
            fills.push(PendingFill {
                hazard: ELECTROMIGRATION,
                figure: column_figure(temperature),
                field: String::new(),
                meta: meta_of_part(&estimated[at]),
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
                        "{name} gives {ELECTROMIGRATION}: {place}, a layer that the PDK limits: \
                         an estimate fills only figures that it leaves out, and the PDK's own \
                         figure always wins"
                    ));
                }
                if !unlimited.contains(&key.0) {
                    return Err(format!(
                        "{name} gives {ELECTROMIGRATION}: {place}, which the PDK neither limits \
                         nor names unlimited"
                    ));
                }
                if mine.contains(&key) {
                    let earlier = fills
                        .iter()
                        .find(|fill| fill.hazard == ELECTROMIGRATION && fill.figure == place)
                        .map(|fill| fill.meta.name)
                        .unwrap_or("another estimate");
                    return Err(format!(
                        "{name} gives {ELECTROMIGRATION}: {place}, which {earlier} fills already: \
                         two estimates fill one figure"
                    ));
                }
                taken.push(limit.clone());
                let temperatures = limited.entry(key.0.clone()).or_default();
                if !temperatures.contains(&temperature) {
                    temperatures.push(temperature);
                }
                give(&mut givers, temperature, &key, at);
                fills.push(PendingFill {
                    hazard: ELECTROMIGRATION,
                    figure: place,
                    field: String::new(),
                    meta: meta_of_part(&estimated[at]),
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
                "{ELECTROMIGRATION}: {layer}, which the PDK names unlimited, has Ledare's \
                 figures at {} but not at {}: the check reads a layer as limited at every \
                 temperature or at none",
                words(&have),
                words(&missing),
            ));
        }
    }
    falling(&rules.columns, &merged, &givers, &names)?;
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
                        "{} gives {ELECTROMIGRATION}: {}: {} a {figure} of {}, looser than its {} \
                         at {} °C: a limit falls with temperature, so a hotter column holds no \
                         wire or cut more loosely than a cooler one",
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

fn fill_voltage_figure<'a>(
    mine_slot: Option<&mut MessageField<VoltageFigure, Inline<VoltageFigure>>>,
    given_slot: &MessageField<VoltageFigure, Inline<VoltageFigure>>,
    figure: &str,
    field: &str,
    meta: EstimateMeta<'a>,
    fills: &mut Vec<PendingFill<'a>>,
) -> Result<(), String> {
    let Some(given) = given_slot.as_option() else {
        return Ok(());
    };
    let mine_which = mine_slot
        .as_deref()
        .and_then(|slot| slot.as_option())
        .and_then(|mine| match &mine.figure {
            Some(VoltageFigureKind::AtMost(_)) => Some("at_most"),
            Some(VoltageFigureKind::Unchecked(_)) => Some("unchecked"),
            None => None,
        });
    if mine_which != Some("unchecked") {
        refuse_earlier(fills, VOLTAGES, figure, field, meta.name, false, true)?;
    }
    let Some(which) = mine_which else {
        return Err(format!(
            "{} gives {}, which the PDK doesn't answer: an estimate fills an answer that the PDK \
             leaves unchecked, with why",
            meta.name,
            where_text(VOLTAGES, figure, field),
        ));
    };
    let given_which = match &given.figure {
        Some(VoltageFigureKind::AtMost(_)) => Some("at_most"),
        Some(VoltageFigureKind::Unchecked(_)) => Some("unchecked"),
        None => None,
    };
    if matches!(given_which, None | Some("unchecked")) {
        return Err(format!(
            "{} gives {} as {}: an estimate gives a figure or a rule",
            meta.name,
            where_text(VOLTAGES, figure, field),
            given_which.unwrap_or("nothing"),
        ));
    }
    if which == "unchecked" {
        refuse_earlier(fills, VOLTAGES, figure, field, meta.name, true, false)?;
        let slot = mine_slot.expect("unchecked mine_which implies mine_slot is Some");
        *slot = MessageField::some(given.clone());
        fills.push(PendingFill {
            hazard: VOLTAGES,
            figure: figure.to_string(),
            field: field.to_string(),
            meta,
        });
        return Ok(());
    }
    Err(format!(
        "{} gives {}, which the PDK answers by {which}: an estimate fills only what it leaves \
         out, and the PDK's own figure always wins",
        meta.name,
        where_text(VOLTAGES, figure, field),
    ))
}

fn fill_passive_voltages<'a>(
    kind: &str,
    mine_list: &mut [PassiveVoltages],
    given_list: &[PassiveVoltages],
    meta: EstimateMeta<'a>,
    fills: &mut Vec<PendingFill<'a>>,
) -> Result<(), String> {
    if given_list.is_empty() {
        return Ok(());
    }
    refuse_earlier(fills, VOLTAGES, "", kind, meta.name, false, true)?;
    for given in given_list {
        let Some(mine) = mine_list
            .iter_mut()
            .find(|entry| entry.device_class == given.device_class)
        else {
            return Err(format!(
                "{} gives {VOLTAGES}: {kind} {}, which the PDK doesn't",
                meta.name, given.device_class
            ));
        };
        fill_voltage_figure(
            Some(&mut mine.across),
            &given.across,
            &given.device_class,
            "across",
            meta,
            fills,
        )?;
    }
    Ok(())
}

fn fill_voltage_limits<'a>(
    mine: &mut VoltageFigures,
    given: &VoltageFigures,
    meta: EstimateMeta<'a>,
    fills: &mut Vec<PendingFill<'a>>,
) -> Result<(), String> {
    if given.kind != VoltageFigures::default().kind {
        refuse_earlier(fills, VOLTAGES, "", "kind", meta.name, false, true)?;
        return Err(format!(
            "{} gives {VOLTAGES}: kind {}, which the PDK answers: its own figure always wins",
            meta.name,
            given.kind.to_i32(),
        ));
    }
    if !given.mosfets.is_empty() {
        refuse_earlier(fills, VOLTAGES, "", "mosfets", meta.name, false, true)?;
    }
    for given_mos in &given.mosfets {
        let Some(mine_mos) = mine
            .mosfets
            .iter_mut()
            .find(|entry| entry.device_class == given_mos.device_class)
        else {
            return Err(format!(
                "{} gives {VOLTAGES}: mosfets {}, which the PDK doesn't",
                meta.name, given_mos.device_class
            ));
        };
        for (polarity, mine_term_slot, given_term_slot) in [
            ("nmos", &mut mine_mos.nmos, &given_mos.nmos),
            ("pmos", &mut mine_mos.pmos, &given_mos.pmos),
        ] {
            let Some(given_term) = given_term_slot.as_option() else {
                continue;
            };
            refuse_earlier(
                fills,
                VOLTAGES,
                &given_mos.device_class,
                polarity,
                meta.name,
                false,
                true,
            )?;
            let figure = format!("{}: {polarity}", given_mos.device_class);
            fill_voltage_figure(
                mine_term_slot.as_option_mut().map(|m| &mut m.gate_source),
                &given_term.gate_source,
                &figure,
                "gate_source",
                meta,
                fills,
            )?;
            fill_voltage_figure(
                mine_term_slot.as_option_mut().map(|m| &mut m.gate_drain),
                &given_term.gate_drain,
                &figure,
                "gate_drain",
                meta,
                fills,
            )?;
            fill_voltage_figure(
                mine_term_slot.as_option_mut().map(|m| &mut m.gate_body),
                &given_term.gate_body,
                &figure,
                "gate_body",
                meta,
                fills,
            )?;
            fill_voltage_figure(
                mine_term_slot.as_option_mut().map(|m| &mut m.drain_source),
                &given_term.drain_source,
                &figure,
                "drain_source",
                meta,
                fills,
            )?;
            fill_voltage_figure(
                mine_term_slot.as_option_mut().map(|m| &mut m.forward_bias),
                &given_term.forward_bias,
                &figure,
                "forward_bias",
                meta,
                fills,
            )?;
            fill_voltage_figure(
                mine_term_slot.as_option_mut().map(|m| &mut m.reverse_bias),
                &given_term.reverse_bias,
                &figure,
                "reverse_bias",
                meta,
                fills,
            )?;
        }
    }
    fill_passive_voltages(
        "resistors",
        &mut mine.resistors,
        &given.resistors,
        meta,
        fills,
    )?;
    fill_passive_voltages(
        "capacitors",
        &mut mine.capacitors,
        &given.capacitors,
        meta,
        fills,
    )?;
    fill_passive_voltages("diodes", &mut mine.diodes, &given.diodes, meta, fills)?;
    Ok(())
}

fn fill_voltages_answer<'a>(
    mine_slot: &mut MessageField<Voltages, Inline<Voltages>>,
    given: &Voltages,
    meta: EstimateMeta<'a>,
    fills: &mut Vec<PendingFill<'a>>,
) -> Result<(), String> {
    let mine_which = mine_slot.as_option().and_then(|v| match &v.answer {
        Some(VoltagesAnswer::Limits(_)) => Some("limits"),
        Some(VoltagesAnswer::Deck(_)) => Some("deck"),
        Some(VoltagesAnswer::Unchecked(_)) => Some("unchecked"),
        None => None,
    });
    if !matches!(mine_which, Some("unchecked" | "limits")) {
        refuse_earlier(fills, VOLTAGES, "", "", meta.name, false, true)?;
    }
    let Some(which) = mine_which else {
        return Err(format!(
            "{} gives {VOLTAGES}, which the PDK doesn't answer: an estimate fills an answer that \
             the PDK leaves unchecked, with why",
            meta.name
        ));
    };
    let given_which = match &given.answer {
        Some(VoltagesAnswer::Limits(_)) => Some("limits"),
        Some(VoltagesAnswer::Deck(_)) => Some("deck"),
        Some(VoltagesAnswer::Unchecked(_)) => Some("unchecked"),
        None => None,
    };
    if matches!(given_which, None | Some("unchecked")) {
        return Err(format!(
            "{} gives {VOLTAGES} as {}: an estimate gives a figure or a rule",
            meta.name,
            given_which.unwrap_or("nothing"),
        ));
    }
    match which {
        "unchecked" => {
            refuse_earlier(fills, VOLTAGES, "", "", meta.name, true, false)?;
            *mine_slot = MessageField::some(given.clone());
            fills.push(PendingFill {
                hazard: VOLTAGES,
                figure: String::new(),
                field: String::new(),
                meta,
            });
            Ok(())
        }
        "limits" => {
            let mut stray: Vec<&str> = Vec::new();
            if let Some(other) = given_which
                && other != "limits"
            {
                stray.push(other);
            }
            if given.guideline {
                stray.push("guideline");
            }
            if !given.source.is_empty() {
                stray.push("source");
            }
            if !stray.is_empty() {
                refuse_earlier(fills, VOLTAGES, "", "", meta.name, false, true)?;
                return Err(format!(
                    "{} gives {VOLTAGES}'s {}, which the PDK answers by its figures: an estimate \
                     fills only figures that it leaves out",
                    meta.name,
                    stray.join(", "),
                ));
            }
            let Some(mine) = mine_slot.as_option_mut() else {
                unreachable!("matched limits")
            };
            let Some(VoltagesAnswer::Limits(mine_limits)) = &mut mine.answer else {
                unreachable!("matched limits")
            };
            let Some(VoltagesAnswer::Limits(given_limits)) = &given.answer else {
                unreachable!("checked non-limits above")
            };
            fill_voltage_limits(mine_limits, given_limits, meta, fills)
        }
        other => Err(format!(
            "{} gives {VOLTAGES}, which the PDK answers by {other}: an estimate fills only what \
             it leaves out, and the PDK's own figure always wins",
            meta.name
        )),
    }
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
    let Some(EmAnswer::Limits(rules)) = &mut limits.answer else {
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

/// Validates `declined` and `overrides` against `planned`, then builds the
/// combined estimate list (`planned` with declines dropped and overrides
/// derated, followed by `checked`), before filling (`planned_estimates.take`).
fn kept_estimates(
    pdk: &str,
    own_em: &Electromigration,
    planned: &[EstimatePart],
    checked: &[EstimatePart],
    declined: &BTreeSet<String>,
    overrides: &BTreeMap<String, f64>,
) -> Result<Vec<EstimatePart>, String> {
    estimates::taken(planned, declined, overrides).map_err(|e| e.to_string())?;
    let mut all: Vec<EstimatePart> = Vec::with_capacity(planned.len() + checked.len());
    for estimate in planned {
        if declined.contains(&estimate.name) {
            continue;
        }
        all.push(match overrides.get(&estimate.name) {
            Some(&factor) => derated(pdk, own_em, estimate, factor)?,
            None => estimate.clone(),
        });
    }
    all.extend(checked.iter().cloned());
    Ok(all)
}

/// Computes the `PlannedColumn` records sorted by estimate name, after filling
/// succeeds (`planned_estimates.take` + `descriptor_answers.record`).
fn planned_columns(
    pdk: &str,
    own_em: &Electromigration,
    planned: &[EstimatePart],
    declined: &BTreeSet<String>,
) -> Result<Vec<PlannedColumn>, String> {
    let mut deratings: BTreeMap<String, f64> = BTreeMap::new();
    for estimate in planned {
        if !declined.contains(&estimate.name) {
            deratings.insert(estimate.name.clone(), derating(pdk, own_em, estimate)?);
        }
    }
    let mut uncovered: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for estimate in planned {
        if declined.contains(&estimate.name) {
            let mut temperatures = Vec::new();
            for column in derated_columns(pdk, own_em, estimate)? {
                temperatures.push(celsius(column)?);
            }
            uncovered.insert(estimate.name.clone(), temperatures);
        }
    }
    let names: BTreeSet<&String> = deratings.keys().chain(uncovered.keys()).collect();
    Ok(names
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
        .collect())
}

fn render_records(pending: &[PendingFill<'_>]) -> Result<Vec<EstimatedFigure>, String> {
    pending
        .iter()
        .map(|fill| record_of(fill.hazard, &fill.figure, &fill.field, fill.meta))
        .collect()
}

/// The result of filling a PDK's electromigration limits from planned and
/// tool-specific estimates, before wrapping into `ElectromigrationConfig`.
#[derive(Clone, Debug, PartialEq)]
pub struct TakenElectromigration {
    pub answers: Electromigration,
    pub fills: Vec<EstimatedFigure>,
    pub planned: Vec<PlannedColumn>,
}

/// `own`, the PDK's electromigration limits, filled from `planned` as the
/// block takes them (`declined`, `overrides`), then from `checked`, refusing
/// any hazard outside `electromigration` (`fill_electromigration`).
pub fn take_electromigration(
    pdk: &str,
    own: &Electromigration,
    planned: &[EstimatePart],
    checked: &[EstimatePart],
    declined: &BTreeSet<String>,
    overrides: &BTreeMap<String, f64>,
) -> Result<TakenElectromigration, String> {
    let all = kept_estimates(pdk, own, planned, checked, declined, overrides)?;
    let mut found = own.clone();
    let mut pending = Vec::new();
    let mut limits: Vec<(usize, &Electromigration)> = Vec::new();
    for (at, estimate) in all.iter().enumerate() {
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
            if field != ELECTROMIGRATION {
                return Err(format!(
                    "{} gives {field}, which the electromigration check's configuration doesn't \
                     hold: its filler fills {ELECTROMIGRATION} alone",
                    estimate.name
                ));
            }
            limits.push((at, electromigration.as_option().expect("set")));
        }
    }
    if !limits.is_empty() {
        fill_em_limits(&mut found, &limits, &all, &mut pending)?;
    }
    let planned = planned_columns(pdk, own, planned, declined)?;
    let fills = render_records(&pending)?;
    Ok(TakenElectromigration {
        answers: found,
        fills,
        planned,
    })
}

/// `descriptor`'s answers (`DescriptorSignoff`) filled from `planned`, as the
/// block takes them (`declined`, `overrides`), then from `checked`, recorded
/// as a `DescriptorAnswers` (`planned_estimates.py`'s `take` and
/// `descriptor_answers.py`'s `record`, for `LedarePoolAnswers`).
pub fn take_descriptor(
    descriptor: &Pdk,
    planned: &[EstimatePart],
    checked: &[EstimatePart],
    declined: &BTreeSet<String>,
    overrides: &BTreeMap<String, f64>,
) -> Result<DescriptorAnswers, String> {
    let default_em = Electromigration::default();
    let own_em = descriptor
        .signoff
        .as_option()
        .and_then(|s| s.electromigration.as_option())
        .unwrap_or(&default_em);
    let all = kept_estimates(
        &descriptor.name,
        own_em,
        planned,
        checked,
        declined,
        overrides,
    )?;
    let mut found = descriptor.signoff.as_option().cloned().unwrap_or_default();
    let mut pending = Vec::new();
    let mut limits: Vec<(usize, &Electromigration)> = Vec::new();
    for (at, estimate) in all.iter().enumerate() {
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
            if field == VOLTAGES {
                let given = voltages.as_option().expect("voltages is set");
                fill_voltages_answer(
                    &mut found.voltages,
                    given,
                    meta_of_part(estimate),
                    &mut pending,
                )?;
                continue;
            }
            if field == ELECTROMIGRATION {
                limits.push((at, electromigration.as_option().expect("set")));
            }
        }
    }
    if !limits.is_empty() {
        match found.electromigration.as_option_mut() {
            Some(em) => fill_em_limits(em, &limits, &all, &mut pending)?,
            None => {
                let mut empty = Electromigration::default();
                fill_em_limits(&mut empty, &limits, &all, &mut pending)?;
            }
        }
    }
    let planned = planned_columns(&descriptor.name, own_em, planned, declined)?;
    let fills = render_records(&pending)?;
    Ok(DescriptorAnswers {
        answers: MessageField::some(found),
        fills,
        planned,
        ..Default::default()
    })
}

#[cfg(test)]
#[path = "planned_estimates_tests.rs"]
mod tests;
