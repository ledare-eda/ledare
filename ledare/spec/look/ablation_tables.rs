// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a look's `wiring_ablation(...)` writes for a reader beside the Arrow
//! tables (decisions/specs.md, "A look's wiring ablation writes each figure's
//! table as text, ..."): of each figure of the measure,
//! `wiring_ablation/<query>/<measure>/<figure>.txt`, with a table for each
//! condition of what the figure is without each part of the wiring.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use python_format::{format_fixed, signed};
use spec_fixtures::conditions::{Condition, NO_WIRING};

use super::{CallRow, FigureRow};
use crate::calls::{Chosen, shown};
use crate::round::{capacitance, notes};

/// The significant digits that the figure of all of the wiring and the largest
/// difference from it have at least, so that a difference of a thousandth of
/// the largest shows.
const DIGITS: i32 = 4;

/// The most significant digits of a table's largest figure, past which a
/// difference is the solver's noise.
const MOST_DIGITS: i32 = 9;

/// Writes into `out`, the look's tables' directory, the texts of the wiring
/// ablations of `asked`, whose rows are `calls` and `figures`, on the extracted
/// wiring that `wiring` says, where a `pex` reduced it.
pub(super) fn write(
    out: &Path,
    wiring: Option<&str>,
    asked: &Chosen,
    calls: &[CallRow],
    figures: &[FigureRow],
) -> Result<(), String> {
    for (measure, found) in &asked.ablated {
        let directory = (out.join("wiring_ablation"))
            .join(&asked.query.name)
            .join(measure);
        std::fs::create_dir_all(&directory)
            .map_err(|error| format!("{}: {error}", directory.display()))?;
        let calls: Vec<&CallRow> = (calls.iter())
            .filter(|call| call.measure == Some(*measure))
            .collect();
        let mut head: Vec<String> = wiring.iter().map(|words| words.to_string()).collect();
        head.extend(notes(found));
        for (name, text) in texts(&head, &calls, figures)? {
            let path = directory.join(name);
            std::fs::write(&path, text).map_err(|error| format!("{}: {error}", path.display()))?;
        }
    }
    Ok(())
}

/// The files of one measure's `calls`, by their names: of each field that
/// `figures` has of them, the field, the lines of `head`, and a table for each
/// condition.
fn texts(
    head: &[String],
    calls: &[&CallRow],
    figures: &[FigureRow],
) -> Result<BTreeMap<String, String>, String> {
    let ids: HashSet<&str> = calls.iter().map(|call| call.id).collect();
    let mut fields: BTreeMap<&str, HashMap<&str, &FigureRow>> = BTreeMap::new();
    for row in figures.iter().filter(|row| ids.contains(&*row.call)) {
        fields.entry(&row.field).or_default().insert(&row.call, row);
    }
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    for (field, found) in fields {
        let file = files.entry(file_name(field)).or_default();
        if !file.is_empty() {
            file.push('\n');
        }
        file.push_str(&format!("{field}\n"));
        for line in head {
            file.push_str(&format!("{line}\n"));
        }
        for condition in calls.chunk_by(|a, b| a.index == b.index) {
            let table = table(condition, &found).map_err(|why| format!("{field}: {why}"))?;
            file.push_str(&format!("\n{table}"));
        }
    }
    Ok(files)
}

/// The name of the file of `field`, which a shell needs no quotes for.
fn file_name(field: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_+-".contains(c);
    let runs: Vec<&str> = (field.split(|c| !plain(c)))
        .filter(|run| !run.is_empty())
        .collect();
    format!("{}.txt", runs.join("."))
}

/// The table of one condition's `calls`, a call for each case, of the field
/// whose rows are `found`, by their calls.
fn table(calls: &[&CallRow], found: &HashMap<&str, &FigureRow>) -> Result<String, String> {
    let cases: Vec<_> = calls.iter().filter_map(|call| call.case).collect();
    let rows: Vec<Option<&FigureRow>> = (calls.iter())
        .map(|call| found.get(call.id).copied())
        .collect();
    let measured: Vec<bool> = calls.iter().map(|call| call.error().is_none()).collect();
    let numbered = (rows.iter().flatten()).any(|row| matches!(row.kind, "quantity" | "number"));

    let (unit, values) = if numbered {
        in_one_unit(&rows)?
    } else {
        (String::new(), vec![None; rows.len()])
    };
    let all_wiring = (cases.iter())
        .position(|case| case.ablation.is_none())
        .and_then(|place| values[place]);
    let effects: Vec<Option<f64>> = (cases.iter().zip(&values))
        .map(|(case, value)| {
            case.ablation.as_ref()?;
            Some((*value)? - all_wiring?).filter(|effect| effect.is_finite())
        })
        .collect();
    let decimals = decimals(&values, all_wiring, &effects);
    let difference = |effect: f64| {
        let written = format_fixed(effect, decimals);
        // One too small to show has no sign, so that "-0.0" catches no eye.
        if written.contains(|c| matches!(c, '1'..='9')) {
            signed(&written)
        } else {
            format_fixed(0.0, decimals)
        }
    };

    // Each case's name, the capacitance that it takes out, its figure and the
    // figure's difference, each column as wide as its widest.
    let cells: Vec<[String; 4]> = (0..calls.len())
        .map(|k| {
            let figure = match values[k] {
                _ if !measured[k] => String::new(),
                Some(value) => format!("{}{unit}", format_fixed(value, decimals)),
                None => unnumbered(rows[k]),
            };
            [
                cases[k].name().to_string(),
                capacitance(cases[k]).unwrap_or_default(),
                figure,
                effects[k].map(difference).unwrap_or_default(),
            ]
        })
        .collect();
    let width = |column: usize| {
        let widths = cells.iter().map(|row| row[column].chars().count());
        widths.max().unwrap_or(0)
    };
    let widths = [0, 1, 2, 3].map(width);
    let line = |k: usize| {
        let [name, size, figure, difference] = &cells[k];
        let [w0, w1, w2, w3] = widths;
        let line = format!("  {name:<w0$}   {size:>w1$}   {figure:>w2$}   {difference:>w3$}");
        format!("{}\n", line.trim_end())
    };
    let named = |name: &str| (0..cells.len()).find(|k| measured[*k] && cells[*k][0] == name);

    let mut out = shown(&Condition {
        ablation: None,
        ..calls[0].simulated.clone()
    });
    out.push('\n');
    for name in [NO_WIRING, "all wiring"] {
        out.extend(named(name).map(line));
    }
    let mut parts = String::new();
    let mut sums: Vec<String> = Vec::new();
    for kind in ["C", "R"] {
        let mut classes: Vec<usize> = (0..cells.len())
            .filter(|k| {
                cells[*k][0]
                    .split_once(' ')
                    .is_some_and(|(of, _)| of == kind)
            })
            .collect();
        let size = |k: usize| effects[k].map_or(-1.0, f64::abs);
        classes.sort_by(|a, b| size(*b).total_cmp(&size(*a)));
        let whole = named(kind);
        let classed = classes.iter().copied().filter(|k| measured[*k]);
        parts.extend(whole.into_iter().chain(classed).map(line));
        let each: Option<Vec<f64>> = classes.iter().map(|k| effects[*k]).collect();
        if let Some(whole) = whole.and_then(|k| effects[k])
            && let Some(each) = each.filter(|each| !each.is_empty())
        {
            let sum = each.iter().sum();
            sums.push(format!(
                "{kind} {} of {}",
                difference(sum),
                difference(whole)
            ));
        }
    }
    if !parts.is_empty() {
        out.push_str(if numbered && all_wiring.is_none() {
            "taken out of all wiring, which has no figure, so that there are no differences:\n"
        } else {
            "taken out of all wiring:\n"
        });
        out.push_str(&parts);
    }
    if measured.contains(&false) {
        out.push_str("couldn't be measured:\n");
    }
    for (k, call) in calls.iter().enumerate() {
        if let Some(why) = call.error() {
            let why = one_line(&why);
            let [name, size, ..] = &cells[k];
            let [w0, w1, ..] = widths;
            let status = call.status();
            out.push_str(&format!("  {name:<w0$}   {size:>w1$}   {status}: {why}\n"));
        }
    }
    if !sums.is_empty() {
        out.push_str(&format!("the classes add up to: {}\n", sums.join(", ")));
    }
    Ok(out)
}

/// The figure of a measured case that has no number: of `row`, a string or a
/// boolean, or that its type left it unset, or has no such field, as a list may
/// be shorter.
fn unnumbered(row: Option<&FigureRow>) -> String {
    match row.map(|row| (&row.text, row.value)) {
        Some((Some(text), _)) => one_line(text),
        Some((None, Some(value))) => (value != 0.0).to_string(),
        Some((None, None)) | None => "unset".to_string(),
    }
}

/// The numbers of `rows`, none of one without, in the unit whose prefix suits
/// the largest; and the unit as it follows a number.
fn in_one_unit(rows: &[Option<&FigureRow>]) -> Result<(String, Vec<Option<f64>>), String> {
    let given: Vec<Option<(f64, &str)>> = (rows.iter())
        .map(|row| {
            let row = (*row)?;
            Some((row.value?, row.unit.as_deref().unwrap_or("1")))
        })
        .collect();
    let within = |unit: &str| -> Result<Vec<Option<f64>>, String> {
        (given.iter())
            .map(|given| given.map(|(value, from)| quantity::convert(value, from, unit)))
            .map(|value| value.transpose().map_err(|error| error.to_string()))
            .collect()
    };
    let first = given.iter().flatten().next().map_or("1", |(_, unit)| unit);
    let largest = (within(first)?.iter().flatten())
        .map(|value| value.abs())
        .filter(|value| value.is_finite())
        .fold(0.0, f64::max);
    let (_, unit) = quantity::with_prefix(largest, first);
    let values = within(&unit)?;
    let after = if unit == "1" {
        String::new()
    } else {
        format!(" {unit}")
    };
    Ok((after, values))
}

/// The decimals of a table's `values` and `effects`, one number for all, so that
/// their points line up: the fewest that give `all_wiring` and the largest
/// effect [`DIGITS`] significant digits, or each value where there are no
/// effects; but no more than give the largest value [`MOST_DIGITS`], and an
/// effect that would still not show counts for none. None where every value is
/// whole, as a count.
fn decimals(values: &[Option<f64>], all_wiring: Option<f64>, effects: &[Option<f64>]) -> usize {
    let decades = |of: &[Option<f64>]| -> Vec<i32> {
        (of.iter().flatten())
            .map(|value| value.abs())
            .filter(|size| size.is_finite() && *size > 0.0)
            .map(|size| size.log10().floor() as i32)
            .collect()
    };
    if values.iter().flatten().all(|value| value.fract() == 0.0) {
        return 0;
    }
    let Some(most) = decades(values).into_iter().max() else {
        return 0;
    };
    let effect = (decades(effects).into_iter().max()).filter(|effect| *effect > most - MOST_DIGITS);
    let shown = if all_wiring.is_some() {
        decades(&[all_wiring])
    } else {
        decades(values)
    };
    let least = shown.into_iter().chain(effect).min().unwrap_or(most);
    (DIGITS - 1 - least).min(MOST_DIGITS - 1 - most).max(0) as usize
}

/// `text` with each run of white space one space.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
#[path = "ablation_tables_tests.rs"]
mod tests;
