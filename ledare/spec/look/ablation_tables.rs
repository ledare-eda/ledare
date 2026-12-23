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
use spec_runner::rounds::headline_and_detail;
use spec_wiring_cases::Case;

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

/// The most elements of a list that have a file each. A longer one is samples,
/// as a waveform's, of which nobody reads a table each.
const MOST_ELEMENTS: usize = 100;

/// Writes into `out`, the look's tables' directory, the texts of the wiring
/// ablations of `asked`, whose rows are `calls` and `figures`, on the extracted
/// wiring of the look's own pool that `wiring` says, where a `pex` reduced it.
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
/// condition; and of a list of more than [`MOST_ELEMENTS`], one that says so.
fn texts(
    head: &[String],
    calls: &[&CallRow],
    figures: &[FigureRow],
) -> Result<BTreeMap<String, String>, String> {
    let ids: HashSet<&str> = calls.iter().map(|call| call.id).collect();
    let figures = || figures.iter().filter(|row| ids.contains(&*row.call));
    // Each list's elements, of each call that has any.
    let mut lists: HashMap<&str, HashMap<&str, HashSet<&str>>> = HashMap::new();
    for row in figures() {
        for (list, element) in elements(&row.field) {
            let of_call = lists.entry(list).or_default().entry(&row.call);
            of_call.or_default().insert(element);
        }
    }
    let measured = calls.iter().filter(|call| call.error().is_none()).count();
    let long: HashMap<&str, (usize, usize)> = (lists.into_iter())
        .filter_map(|(list, calls)| {
            // A call that was measured and isn't among them has an empty one.
            let empty = (calls.len() < measured).then_some(0);
            let counts = || calls.values().map(HashSet::len).chain(empty);
            let (least, most) = (counts().min()?, counts().max()?);
            (most > MOST_ELEMENTS).then_some((list, (least, most)))
        })
        .collect();
    // Each field's rows, those of a long list's elements under the list.
    let mut fields: BTreeMap<&str, HashMap<&str, &FigureRow>> = BTreeMap::new();
    for row in figures() {
        let list = (elements(&row.field).into_iter())
            .map(|(list, _)| list)
            .find(|list| long.contains_key(list));
        let field = fields.entry(list.unwrap_or(&row.field));
        field.or_default().insert(&row.call, row);
    }
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    for (field, found) in fields {
        let file = files.entry(file_name(field)).or_default();
        if !file.is_empty() {
            file.push('\n');
        }
        file.push_str(&format!("{field}\n"));
        if let Some((least, most)) = long.get(field) {
            let count = if least == most {
                most.to_string()
            } else {
                format!("{least} to {most}")
            };
            file.push_str(&format!(
                "{count} elements, too many for a table each: they are in figures.arrow, as the fields that start with {field}[\n"
            ));
            continue;
        }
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

/// Each list that `field` is an element of or inside one, by its path, with the
/// element's place, the outermost first: `traces[0].points` and `7` of
/// `traces[0].points[7]`. A map's key is quoted, and may hold a bracket, unless
/// it is a number, whose map counts as a list.
fn elements(field: &str) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    let (mut quoted, mut escaped, mut open) = (false, false, None);
    for (at, c) in field.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => {
                quoted = !quoted;
                open = None;
            }
            '[' if !quoted => open = Some(at),
            ']' if !quoted => {
                let list = open.take();
                found.extend(list.map(|open| (&field[..open], &field[open + 1..at])));
            }
            _ => {}
        }
    }
    found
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
    let cases: Vec<&Case> = calls.iter().filter_map(|call| call.case).collect();
    let rows: Vec<Option<&FigureRow>> = (calls.iter())
        .map(|call| found.get(call.id).copied())
        .collect();
    let measured: Vec<bool> = calls.iter().map(|call| call.error().is_none()).collect();
    let numbered = (rows.iter().flatten()).any(|row| matches!(row.kind, "quantity" | "number"));
    let Numbers {
        values,
        exponent,
        unit,
    } = if numbered {
        Numbers::of(&rows)?
    } else {
        Numbers::none(rows.len())
    };
    let all_wiring = (cases.iter())
        .position(|case| case.ablation.is_none())
        .and_then(|place| values[place]);
    // None between two that are infinite alike.
    let effects: Vec<Option<f64>> = (cases.iter().zip(&values))
        .map(|(case, value)| {
            case.ablation.as_ref()?;
            Some((*value)? - all_wiring?).filter(|effect| !effect.is_nan())
        })
        .collect();
    let decimals = decimals(&values, all_wiring, &effects);
    let number = |value: f64| {
        let exponent = if value.is_finite() { &*exponent } else { "" };
        format!("{}{exponent}", format_fixed(value, decimals))
    };
    let difference = |effect: f64| {
        // One too small to show has no sign, so that "-0.0" catches no eye.
        let shows = format_fixed(effect, decimals).contains(|c| matches!(c, '1'..='9'));
        if shows || effect.is_infinite() {
            signed(&number(effect))
        } else {
            number(0.0)
        }
    };

    let cells: Vec<[String; 4]> = (0..calls.len())
        .map(|k| {
            let figure = match values[k] {
                _ if !measured[k] => String::new(),
                Some(value) => format!("{}{unit}", number(value)),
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
    let headings = [(0, "case"), (1, "takes out"), (2, "figure"), (3, "change")];
    let headings = headings.map(|(column, heading)| {
        let some = cells.iter().any(|row| !row[column].is_empty());
        if some {
            heading.to_string()
        } else {
            String::new()
        }
    });
    let widths = [0, 1, 2, 3].map(|column| {
        let cells = cells.iter().chain([&headings]);
        let widths = cells.map(|row| row[column].chars().count());
        widths.max().unwrap_or(0)
    });
    let line = |[name, size, figure, difference]: &[String; 4]| {
        let [w0, w1, w2, w3] = widths;
        let line = format!("  {name:<w0$}   {size:>w1$}   {figure:>w2$}   {difference:>w3$}");
        format!("{}\n", line.trim_end())
    };
    let shown_case = |name: &str| {
        let place = cases.iter().position(|case| case.name() == name);
        place.filter(|k| measured[*k])
    };

    let mut out = shown(&Condition {
        ablation: None,
        ..calls[0].simulated.clone()
    });
    out.push_str(&format!("\n{}", line(&headings)));
    for name in [NO_WIRING, "all wiring"] {
        out.extend(shown_case(name).map(|k| line(&cells[k])));
    }
    let mut parts = String::new();
    for kind in KINDS {
        let mut classes = classes(&cases, kind);
        let size = |k: usize| effects[k].map_or(-1.0, f64::abs);
        // From an infinite figure every change is infinite, and the strongest is
        // to the figure farthest from it.
        let far = |k: usize| match (all_wiring, values[k]) {
            (Some(whole), Some(value)) if whole.is_infinite() => -value * whole.signum(),
            _ => 0.0,
        };
        classes.sort_by(|a, b| (size(*b).total_cmp(&size(*a))).then(far(*b).total_cmp(&far(*a))));
        let classes = classes.into_iter().filter(|k| measured[*k]);
        let of_kind = shown_case(kind).into_iter().chain(classes);
        parts.extend(of_kind.map(|k| line(&cells[k])));
    }
    if !parts.is_empty() {
        let differences = match all_wiring {
            _ if !numbered => String::new(),
            None => ", which has no figure, so that there are no changes".to_string(),
            Some(whole) if whole.is_infinite() => {
                let (side, first) = if whole > 0.0 {
                    ("below", "lowest")
                } else {
                    ("above", "highest")
                };
                format!(
                    ", whose figure is {0}: a change of {1} takes it {side} {0}, the {first} first, and no change leaves it {0}",
                    number(whole),
                    difference(-whole)
                )
            }
            Some(_) => String::new(),
        };
        out.push_str(&format!("taken out of all wiring{differences}:\n{parts}"));
    }
    if measured.contains(&false) {
        out.push_str("couldn't be measured:\n");
    }
    for (k, call) in calls.iter().enumerate() {
        if let Some(why) = call.error() {
            // Of a type's exception, not its traceback, which calls.arrow has.
            let why = one_line(&headline_and_detail(&why).0);
            let [name, size, ..] = &cells[k];
            let [w0, w1, ..] = widths;
            let status = call.status();
            out.push_str(&format!("  {name:<w0$}   {size:>w1$}   {status}: {why}\n"));
        }
    }
    if let Some(whole) = all_wiring {
        out.push_str(&sums(&cases, &values, &effects, whole, &difference));
    }
    Ok(out)
}

/// The kinds of wiring that a case takes out, each the name of the case that
/// takes out all of it.
const KINDS: [&str; 2] = ["C", "R"];

/// The places in `cases` of the classes of `kind`, `C a|b` of `C`.
fn classes(cases: &[&Case], kind: &str) -> Vec<usize> {
    let of_kind = |case: &Case| (case.name().split_once(' ')).is_some_and(|(of, _)| of == kind);
    (0..cases.len()).filter(|k| of_kind(cases[*k])).collect()
}

/// What the classes of each kind add up to beside the whole, and of a kind that
/// has no sum, why: a line each. `all_wiring` is the figure of all of the wiring,
/// and `difference` writes an effect.
fn sums(
    cases: &[&Case],
    values: &[Option<f64>],
    effects: &[Option<f64>],
    all_wiring: f64,
    difference: &dyn Fn(f64) -> String,
) -> String {
    if all_wiring.is_infinite() {
        return "the classes have no sum, as all wiring is infinite\n".to_string();
    }
    let mut sums: Vec<String> = Vec::new();
    let mut without = String::new();
    for kind in KINDS {
        let classes = classes(cases, kind);
        let Some(whole) = cases.iter().position(|case| case.name() == kind) else {
            continue;
        };
        if classes.is_empty() {
            continue;
        }
        let finite = |k: &usize| effects[*k].filter(|effect| effect.is_finite());
        let every = || classes.iter().chain([&whole]);
        if let Some(k) = every().find(|k| finite(k).is_none()) {
            let why = match values[*k] {
                Some(_) => "is infinite",
                None => "has no figure",
            };
            without.push_str(&format!(
                "the classes of {kind} have no sum, as {} {why}\n",
                cases[*k].name()
            ));
            continue;
        }
        let sum = classes.iter().filter_map(finite).sum();
        let whole = finite(&whole).map(difference).unwrap_or_default();
        sums.push(format!("{kind} {} of {whole}", difference(sum)));
    }
    if sums.is_empty() {
        return without;
    }
    format!("the classes add up to: {}\n{without}", sums.join(", "))
}

/// The figure of a measured case that has no number: of `row`, a string, a
/// boolean or a NaN, or that its type left it unset, or has no such field, as a
/// list may be shorter.
fn unnumbered(row: Option<&FigureRow>) -> String {
    match row.map(|row| (&row.text, row.value)) {
        Some((Some(text), _)) => one_line(text),
        Some((None, Some(value))) if value.is_nan() => "nan".to_string(),
        Some((None, Some(value))) => (value != 0.0).to_string(),
        Some((None, None)) | None => "unset".to_string(),
    }
}

/// A table's numbers in one unit and of one exponent.
struct Numbers {
    /// None of a case without a number, as a NaN is.
    values: Vec<Option<f64>>,
    /// What follows a finite value's digits, `e-11`; empty where a prefix or none
    /// gives digits that can be read.
    exponent: String,
    /// What follows a figure, ` ps`; empty of a plain number.
    unit: String,
}

impl Numbers {
    /// Those of `count` cases without any.
    fn none(count: usize) -> Numbers {
        Numbers {
            values: vec![None; count],
            exponent: String::new(),
            unit: String::new(),
        }
    }

    /// Those of `rows`, in the unit whose prefix suits the largest.
    fn of(rows: &[Option<&FigureRow>]) -> Result<Numbers, String> {
        let given: Vec<Option<(f64, &str)>> = (rows.iter())
            .map(|row| {
                let row = (*row)?;
                let value = row.value.filter(|value| !value.is_nan())?;
                Some((value, row.unit.as_deref().unwrap_or("1")))
            })
            .collect();
        let within = |unit: &str| -> Result<Vec<Option<f64>>, String> {
            (given.iter())
                .map(|given| given.map(|(value, from)| quantity::convert(value, from, unit)))
                .map(|value| value.transpose().map_err(|error| error.to_string()))
                .collect()
        };
        let largest = |values: &[Option<f64>]| {
            let sizes = values.iter().flatten().map(|value| value.abs());
            sizes.filter(|size| size.is_finite()).fold(0.0, f64::max)
        };
        let first = given.iter().flatten().next().map_or("1", |(_, unit)| unit);
        let (_, unit) = quantity::with_prefix(largest(&within(first)?), first);
        let mut values = within(&unit)?;
        // Where no prefix brings the largest to digits that can be read, an
        // exponent, from where Ledare writes a small number with one
        // (`format_general`), and past the digits that a figure has here.
        let mut exponent = String::new();
        if let Some(decade) = decade(largest(&values))
            && !(-4..MOST_DIGITS).contains(&decade)
        {
            // Within what a double's power of ten holds.
            let decade = decade.clamp(-300, 300);
            for value in values.iter_mut().flatten() {
                *value *= 10f64.powi(-decade);
            }
            let sign = if decade < 0 { '-' } else { '+' };
            exponent = format!("e{sign}{:02}", decade.abs());
        }
        let unit = if unit == "1" {
            String::new()
        } else {
            format!(" {unit}")
        };
        Ok(Numbers {
            values,
            exponent,
            unit,
        })
    }
}

/// The power of ten of `value`'s first digit; none of 0 and of what isn't
/// finite.
fn decade(value: f64) -> Option<i32> {
    let size = value.abs();
    (size.is_finite() && size > 0.0).then(|| size.log10().floor() as i32)
}

/// The decimals of a table's `values` and `effects`, one number for all, so that
/// their points line up: the fewest that give `all_wiring` and the largest
/// finite effect [`DIGITS`] significant digits, or each value where `all_wiring`
/// isn't finite; but no more than give the largest value [`MOST_DIGITS`], and an
/// effect that would still not show counts for none. None where every value is
/// whole, as a count.
fn decimals(values: &[Option<f64>], all_wiring: Option<f64>, effects: &[Option<f64>]) -> usize {
    let decades = |of: &[Option<f64>]| -> Vec<i32> {
        of.iter()
            .flatten()
            .filter_map(|value| decade(*value))
            .collect()
    };
    let mut finite = (values.iter().flatten()).filter(|value| value.is_finite());
    if finite.all(|value| value.fract() == 0.0) {
        return 0;
    }
    let Some(most) = decades(values).into_iter().max() else {
        return 0;
    };
    let effect = (decades(effects).into_iter().max()).filter(|effect| *effect > most - MOST_DIGITS);
    let shown = if all_wiring.is_some_and(f64::is_finite) {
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
