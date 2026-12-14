// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A spec view's results in the page: the pane that the script draws them
//! in (its header, the table of the spec's lines, each on its own scale,
//! and the chosen line's detail), and what the script reads to draw them,
//! as JSON of the page's own (each test's conditions and expectations, each
//! check's lines and their cells, each statistic's samples, the check's
//! errors and notes), which no file format of Ledare's is.
//!
//! The figures of the check after layout are written in the unit of the
//! one before it, where they convert, so that the two stand on one scale;
//! each text is the figure's in that unit, as the view writes a figure
//! (`fill::significant`), for the reader (`display`): its units' µ, powers
//! and degrees, and a true minus sign.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

use crate::display;
use crate::fill::significant;
use crate::proto::{self, BenchView};
use crate::results::difference;
use crate::summary::{claim_shown, short_condition};

/// The keys of the checks in the page's data: `s`, before layout, and `x`,
/// after it.
const CHECKS: [&str; 2] = ["s", "x"];

/// A figure's text for the reader: "−5 mV", "80.63°", "277.2 µm²".
fn figure(value: f64, unit: &str) -> String {
    display::figure(&significant(value), unit)
}

/// A margin's text: signed, in the unit of a difference.
fn signed(value: f64, unit: &str) -> String {
    let shown = significant(value);
    let shown = if value >= 0.0 && !shown.starts_with('-') {
        format!("+{shown}")
    } else {
        shown
    };
    display::figure(&shown, unit)
}

/// A limit in short, of its bounds in `unit`: "≥ 40 dB", "≤ 33 µA",
/// "24 to 36 µA", its unit once.
fn limit_words(low: Option<f64>, high: Option<f64>, unit: &str) -> String {
    let shown = |bound: f64| figure(bound, unit);
    match (low, high) {
        (Some(low), Some(high)) => {
            format!("{} to {}", display::number(&significant(low)), shown(high))
        }
        (Some(low), None) => format!("≥ {}", shown(low)),
        (None, Some(high)) => format!("≤ {}", shown(high)),
        (None, None) => String::new(),
    }
}

/// `value` of `from` in `to`, where they convert.
fn converted(value: f64, from: &str, to: &str) -> Option<f64> {
    if from == to {
        return Some(value);
    }
    quantity::convert(value, from, to).ok()
}

/// `value`, of `from`, where a figure's axis in `to` draws it
/// (`quantity::plotted`): converted, and a ratio onto a type's axis in dB at
/// its own unit's power degree, as the type's plot of it draws it.
fn plotted(value: f64, from: &str, to: &str) -> Option<f64> {
    if from == to {
        return Some(value);
    }
    quantity::plotted(value, from, to).ok()
}

/// The unit in which the page writes `line`: its own, or where it is after
/// layout that of `before`, its line before layout, where its figures
/// convert to it. A line of no measurement that states its limit
/// (results.rs, `stated_limit`) takes it only where each of its stated
/// bounds converts, finite, as `align_stated` holds it: a bound that
/// doesn't, as 0 V/V in dB, keeps the line in its own unit, with its limit.
fn shown_unit<'a>(line: &'a proto::Line, before: Option<&'a proto::Line>) -> &'a str {
    let converts = |before: &proto::Line| {
        let stated: Vec<f64> = line
            .stated_low
            .into_iter()
            .chain(line.stated_high)
            .collect();
        if stated.is_empty() {
            return converted(1.0, &line.unit, &before.unit).is_some();
        }
        stated.into_iter().all(|bound| {
            converted(bound, &line.unit, &before.unit).is_some_and(|value| value.is_finite())
        })
    };
    match before {
        Some(before) if before.unit != line.unit && converts(before) => &before.unit,
        _ => &line.unit,
    }
}

/// The spec's expectation of a report's line, as the reader found it
/// (results.rs, `owner`): its own, or of `each(...)`, the one whose member
/// it is; none of a line of none, or of several.
/// A row of a view without results: an expectation's, or of `each({...})`
/// a member's, its label, the measures that it reads, and its name, by
/// which the page and its selection name it.
pub(crate) struct BenchRow<'t> {
    pub label: &'t str,
    pub measures: &'t [String],
    pub name: String,
    /// The expectation's position among its test's, and of `each({...})`
    /// the member's key.
    pub expectation: usize,
    pub member: Option<String>,
}

/// `test`'s rows of a view without results, in the spec's order, each
/// named by its label, or of a label that several rows have by the id of
/// its expectation's position and of a member its index, begun with `#`,
/// which no label holds (decisions/specs.md, "An expectation's label is
/// ASCII letters, ..."), as the page's `benchRows` names them, as a label
/// is no row's identity.
pub(crate) fn bench_rows(test: &proto::Test) -> Vec<BenchRow<'_>> {
    let mut rows: Vec<(BenchRow<'_>, String)> = Vec::new();
    for (k, e) in test.expectations.iter().enumerate() {
        if e.members.is_empty() {
            let row = BenchRow {
                label: &e.label,
                measures: &e.measures,
                name: String::new(),
                expectation: k,
                member: None,
            };
            rows.push((row, k.to_string()));
        } else {
            for (m, member) in e.members.iter().enumerate() {
                let row = BenchRow {
                    label: &member.label,
                    measures: &member.measures,
                    name: String::new(),
                    expectation: k,
                    member: Some(member.key.clone()),
                };
                rows.push((row, format!("{k}.{m}")));
            }
        }
    }
    let shared = |label: &str| rows.iter().filter(|(r, _)| r.label == label).count() > 1;
    let names: Vec<String> = rows
        .iter()
        .map(|(row, id)| {
            if shared(row.label) {
                format!("#{id}")
            } else {
                row.label.to_owned()
            }
        })
        .collect();
    rows.into_iter()
        .zip(names)
        .map(|((row, _), name)| BenchRow { name, ..row })
        .collect()
}

/// Whether `key` is one that a script's object orders before its others,
/// as an array's index: `0`, or digits not begun with `0`, below 2^32 - 1.
fn index_like(key: &str) -> bool {
    (key == "0"
        || (!key.starts_with('0') && !key.is_empty() && key.bytes().all(|b| b.is_ascii_digit())))
        && key.parse::<u64>().is_ok_and(|n| n < u64::from(u32::MAX))
}

/// The name of `line`'s row, by which the page's lines and its selection
/// name it: its row id where a label is several rows' (`Line.row`), else
/// its label.
pub(crate) fn row_name(line: &proto::Line) -> &str {
    if line.row.is_empty() {
        &line.label
    } else {
        &line.row
    }
}

fn spec_label(line: &proto::Line) -> Option<&str> {
    (!line.expectation.is_empty()).then_some(line.expectation.as_str())
}

/// The index of the nominal condition among `conditions`: the typical
/// corners, 27 °C and the nominal supply, of no axis of the block's own, as
/// the runner's default condition; none where no condition, or more than
/// one, is.
pub(crate) fn nominal(conditions: &[proto::Condition]) -> i64 {
    let nominal = spec_fixtures::conditions::Condition::default();
    let found: Vec<usize> = conditions
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            c.corner == nominal.corner
                && (c.passive_corner.is_empty() || c.passive_corner == nominal.passive_corner)
                && c.temperature_c == nominal.temperature_c
                && c.supply_scale == nominal.supply_scale
                && c.swept.is_empty()
        })
        .map(|(i, _)| i)
        .collect();
    match found.as_slice() {
        [one] => i64::try_from(*one).unwrap_or(-1),
        _ => -1,
    }
}

/// Per-member bound and estimate converted onto the samples' axis, by key.
type MemberMarks<'a> = Vec<(&'a str, Option<[Option<f64>; 2]>)>;

/// The name of the row whose line `samples` are of, as `row_name` names the
/// line's: its row id where its label is several rows' (`Samples.row`),
/// else its label.
fn samples_row(samples: &proto::Samples) -> &str {
    if samples.row.is_empty() {
        &samples.label
    } else {
        &samples.row
    }
}

/// The cell of `line` whose figures `samples`' marks are of: its
/// condition's, or of a line of groups its group's (`Samples.group`).
fn sampled_cell<'l>(line: &'l proto::Line, samples: &proto::Samples) -> Option<&'l proto::Cell> {
    match samples.group {
        Some(group) => line
            .groups
            .get(group as usize)
            .and_then(|found| found.cell.as_option()),
        None => line.cells.get(samples.condition as usize),
    }
}

/// What the script reads of the results: per test, its conditions, its
/// nominal one and its expectations; per check, its lines, its samples,
/// errors and notes, its calls' curves and its types' figures; unless
/// `saved_curves` is set, saved curves of a call whose type gave a figure
/// are omitted and recorded in `cv.om` where the call saved any analyses.
pub fn json(view: &BenchView, out: &mut String, saved_curves: bool) {
    let _ = write!(
        out,
        ",\"block\":{},\"pdk\":{},\"tests\":{{",
        js(&view.block),
        js(&view.pdk)
    );
    for (i, test) in view.tests.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let conditions = test
            .conditions
            .as_option()
            .map(|c| c.conditions.as_slice())
            .unwrap_or_default();
        let _ = write!(out, "{}:{{\"c\":[", js(&test.name));
        for (j, c) in conditions.iter().enumerate() {
            if j > 0 {
                out.push(',');
            }
            let swept: Vec<String> = c
                .swept
                .iter()
                .map(|s| {
                    format!(
                        "{}={}",
                        s.name,
                        s.value.as_option().map(|v| v.text.as_str()).unwrap_or("")
                    )
                })
                .collect();
            // How many times the test states it (`Condition.indices`), and
            // what differs between its conditions that the report records
            // alike (`Condition.alike`).
            let _ = write!(
                out,
                "[{},{},{},{},{},{},{},{},{}]",
                js(&display::text(&short_condition(c))),
                js(&c.corner),
                js(&c.passive_corner),
                num(c.temperature_c),
                num(c.supply_scale),
                num(c.vdd),
                js(&swept.join(", ")),
                c.indices.len().max(1),
                js(&c.alike)
            );
        }
        let _ = write!(out, "],\"nom\":{}", nominal(conditions));
        if let Some(grid) = crate::curves::grid_layout(conditions) {
            let _ = write!(out, ",\"g\":[{},{}]", js(&grid.rows), js(&grid.cols));
        }
        out.push_str(",\"e\":{");
        for (k, e) in test.expectations.iter().enumerate() {
            if k > 0 {
                out.push(',');
            }
            let measures: Vec<String> = e.measures.iter().map(|m| js(m)).collect();
            // Of `each({...})`, each member's line, as a page without
            // results lists them: its label, value, measures and claim.
            let members: Vec<String> = e
                .members
                .iter()
                .map(|member| {
                    let own = proto::Expectation {
                        value: member.value.clone(),
                        measures: member.measures.clone(),
                        members: Vec::new(),
                        ..e.clone()
                    };
                    let measures: Vec<String> = member.measures.iter().map(|m| js(m)).collect();
                    format!(
                        "[{},{},[{}],{}]",
                        js(&member.label),
                        js(&member.value),
                        measures.join(","),
                        js(&claim_shown(&own))
                    )
                })
                .collect();
            // By its key, which its lines name it by (`Line.expectation`):
            // its label, or of a label that another expectation of the test
            // has too its label and its position, with its label to show.
            let key = crate::results::expectation_key(test, k);
            let shown = if key == e.label {
                String::new()
            } else {
                format!(",\"lb\":{}", js(&e.label))
            };
            let _ = write!(
                out,
                "{}:{{\"m\":[{}],\"v\":{},\"k\":{},\"claim\":{},\"h\":{},\"rl\":{},\"lim\":{},\"mb\":[{}]{shown}}}",
                js(&key),
                measures.join(","),
                js(&e.value),
                js(&e.kind),
                js(&claim_shown(e)),
                js(&e.holds),
                u8::from(e.reads_layout),
                js(&expected_limit(e)),
                members.join(",")
            );
        }
        // The rows of a view without results, in the spec's order, each its
        // name, the expectation's key and of `each({...})` the member's
        // index, the page's alone (`benchRows`), where its expectations' keys
        // in a map's order would say other names or another order: of a
        // label that several rows have, or a key that a script's object
        // orders first, as an index; none of any other, whose page keeps
        // its bytes.
        let rows = bench_rows(test);
        let keys: Vec<String> = (0..test.expectations.len())
            .map(|k| crate::results::expectation_key(test, k))
            .collect();
        let mut listed_rows = String::new();
        if rows.iter().any(|row| row.name != row.label) || keys.iter().any(|k| index_like(k)) {
            let listed: Vec<String> = rows
                .iter()
                .map(|row| {
                    let member = row.member.as_ref().and_then(|key| {
                        test.expectations[row.expectation]
                            .members
                            .iter()
                            .position(|m| m.key == *key)
                    });
                    format!(
                        "[{},{},{}]",
                        js(&row.name),
                        js(&keys[row.expectation]),
                        member.map_or("-1".to_owned(), |m| m.to_string())
                    )
                })
                .collect();
            listed_rows = format!(",\"br\":[{}]", listed.join(","));
        }
        let measures: Vec<String> = test
            .measures
            .iter()
            .map(|m| {
                format!(
                    "{}:[{},{},{}]",
                    js(&m.name),
                    js(&m.instance),
                    js(&m.population),
                    m.samples
                )
            })
            .collect();
        // The test's own facts, which its heading row shows: its doc, its
        // conditions in words, and each measure as written, with its type,
        // fixture and population.
        let facts: Vec<String> = test
            .measures
            .iter()
            .map(|m| {
                let measurement = view.measurements.iter().find(|x| x.name == m.instance);
                format!(
                    "[{},{},{},{}]",
                    js(&m.written),
                    js(measurement.map_or("", |x| x.r#type.as_str())),
                    js(measurement
                        .and_then(|x| x.fixture.as_option())
                        .map_or("", |f| f.fixture.as_str())),
                    js(&crate::html::population_words(m))
                )
            })
            .collect();
        let written = test.conditions.as_option();
        let _ = write!(
            out,
            "}}{listed_rows},\"m\":{{{}}},\"d\":{},\"cw\":{},\"cs\":{},\"ms\":[{}]}}",
            measures.join(","),
            js(&test.doc),
            js(written.map_or("", |c| c.written.as_str())),
            js(&written.map_or(String::new(), |c| display::text(&c.summary))),
            facts.join(",")
        );
    }
    out.push_str("},\"results\":{");
    let before = view.schematic.as_option();
    let collections = curve_collections(view);
    let mut first = true;
    for (key, results) in CHECKS.into_iter().zip([before, view.extracted.as_option()]) {
        let Some(results) = results else { continue };
        if !first {
            out.push(',');
        }
        first = false;
        // The line before layout of each line, where this is after it.
        let earlier = |line: &proto::Line| {
            (key == "x")
                .then_some(before)
                .flatten()
                .and_then(|b| b.lines.iter().find(|l| crate::results::same_row(l, line)))
        };
        let _ = write!(out, "{}:{{\"lines\":[", js(key));
        let mut units: HashMap<(&str, &str), (&str, &str)> = HashMap::new();
        let places = places(results);
        let ranks = crate::results::tightest_first(results);
        for (i, line) in results.lines.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let unit = shown_unit(line, earlier(line));
            // Each line by its row's name, as its samples name it, a line of
            // conditions' and a line of groups' alike, though they share a
            // label.
            units.insert((&line.test, row_name(line)), (&line.unit, unit));
            line_json(view, line, unit, &places, &collections, ranks[i], out);
        }
        out.push_str("],\"smp\":{");
        let lines_by_key: HashMap<(&str, &str), &proto::Line> = results
            .lines
            .iter()
            .map(|l| ((l.test.as_str(), row_name(l)), l))
            .collect();
        for (i, s) in results.samples.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let row = samples_row(s);
            let unit = units
                .get(&(s.test.as_str(), row))
                .filter(|(from, to)| {
                    *from == s.unit && (*from == *to || crate::results::linear_scale(from, to))
                })
                .map_or(s.unit.as_str(), |(_, to)| to);
            let to = |v: f64| converted(v, &s.unit, unit).unwrap_or(v);
            let values: Vec<String> = s.values.iter().map(|v| num(to(*v))).collect();
            let mean = to(s.mean);
            // A geometric sigma is a factor, in 1 of linear samples and in dB
            // of samples in dB or levels, which no prefix of theirs scales.
            let logarithmic = quantity::kind(unit) == Ok("level");
            let sigma = if !s.geometric && crate::results::linear_scale(&s.unit, unit) {
                to(s.sigma)
            } else {
                s.sigma
            };
            let sigma_unit = if s.geometric && !logarithmic {
                "1".to_string()
            } else {
                crate::results::difference_unit(unit)
            };
            // Where the line's figures are in another unit than the samples'
            // axis (such as dBV against V, or mK against degC), convert the
            // report's estimate, bound and limit back onto the samples' axis
            // where exact; otherwise draw no marks.
            let mut axis = s.axis.as_str();
            let mut marks: Option<[Option<f64>; 4]> = None;
            let mut member_marks: Option<MemberMarks<'_>> = None;
            let has_any_samples =
                !s.values.is_empty() || s.members.iter().any(|m| !m.values.is_empty());
            if has_any_samples
                && s.note != crate::results::MERGED_SAMPLES_NOTE
                && !axis.is_empty()
                && !unit.is_empty()
                && let Some(line) = lines_by_key.get(&(s.test.as_str(), row))
                && let Some(cell) = sampled_cell(line, s)
                && cell.measured
            {
                let shown_line_unit = units
                    .get(&(s.test.as_str(), row))
                    .map_or(line.unit.as_str(), |(_, to)| *to);
                // A geometric spread's figures are a factor's, in 1 or in
                // dB, which its line may state in another unit of it, as
                // 105 % beside samples in %: converted into the factor's
                // whatever the samples' unit.
                let factor_apart = axis == "geometric_spread" && shown_line_unit != sigma_unit;
                if !line.mixed.is_empty() || line.unit.is_empty() {
                    axis = "unmapped";
                } else if unit != shown_line_unit || factor_apart {
                    let target = if matches!(axis, "spread" | "geometric_spread") {
                        sigma_unit.as_str()
                    } else {
                        unit
                    };
                    let convert_mark = |v: f64| -> Option<f64> {
                        if !v.is_finite() {
                            return None;
                        }
                        let out = if line.unit == target {
                            v
                        } else {
                            quantity::convert(v, &line.unit, target).ok()?
                        };
                        out.is_finite().then_some(out)
                    };
                    let convert_opt = |opt: Option<f64>| -> Option<Option<f64>> {
                        match opt {
                            Some(v) => Some(Some(convert_mark(v)?)),
                            None => Some(None),
                        }
                    };
                    if !cell.every_members.is_empty() {
                        let unit_converts = line.unit == target
                            || quantity::convert(1.0, &line.unit, target).is_ok();
                        if unit_converts {
                            let bound = convert_mark(cell.value);
                            let est = cell.estimate.and_then(convert_mark);
                            let lo = cell.low.and_then(convert_mark);
                            let hi = cell.high.and_then(convert_mark);
                            marks = Some([bound, est, lo, hi]);
                            let judged = cell.every_key.as_deref();
                            let entries: MemberMarks<'_> = cell
                                .every_members
                                .iter()
                                .filter(|m| judged != Some(m.key.as_str()))
                                .map(|m| {
                                    let mb = convert_mark(m.value);
                                    let me = m.estimate.and_then(convert_mark);
                                    let pair = if mb.is_some() || me.is_some() {
                                        Some([mb, me])
                                    } else {
                                        None
                                    };
                                    (m.key.as_str(), pair)
                                })
                                .collect();
                            if !entries.is_empty() {
                                member_marks = Some(entries);
                            }
                        } else {
                            axis = "unmapped";
                        }
                    } else {
                        match (
                            convert_mark(cell.value),
                            convert_opt(cell.estimate),
                            convert_opt(cell.low),
                            convert_opt(cell.high),
                        ) {
                            (Some(bound), Some(est), Some(lo), Some(hi)) => {
                                marks = Some([Some(bound), est, lo, hi]);
                            }
                            _ => {
                                axis = "unmapped";
                            }
                        }
                    }
                }
            }
            // Its key: its line's row's, as the page names the row
            // (js/context.mjs, `rowKey`), and its condition, or of a line of
            // groups `g` and its group's position, which no condition's is.
            let place = match s.group {
                Some(group) => format!("g{group}"),
                None => s.condition.to_string(),
            };
            let _ = write!(
                out,
                "{}:{{\"s\":{},\"v\":[{}],\"m\":{},\"sd\":{},\"mt\":{},\"sdt\":{},\"u\":{},\"e\":{},\"ax\":{}",
                js(&format!(
                    "{}@{place}",
                    crate::select::line_key(&s.test, row)
                )),
                js(&s.statistic),
                values.join(","),
                num(mean),
                num(sigma),
                js(&figure(mean, unit)),
                js(&figure(sigma, &sigma_unit)),
                js(&display::unit(unit)),
                js(&s.error),
                js(axis)
            );
            if !s.note.is_empty() {
                let _ = write!(out, ",\"nt\":{}", js(&s.note));
            }
            // A geometric statistic's samples: 1 on a logarithmic axis, of
            // linear samples; 2 in equal steps of dB, of samples in dB or
            // levels.
            if s.geometric {
                let _ = write!(out, ",\"g\":{}", if logarithmic { 2 } else { 1 });
            }
            if let Some([bound, est, lo, hi]) = marks {
                let opt = |v: Option<f64>| v.map_or("null".to_string(), num);
                let _ = write!(
                    out,
                    ",\"mk\":[{},{},{},{}]",
                    opt(bound),
                    opt(est),
                    opt(lo),
                    opt(hi)
                );
            }
            let judged_key = lines_by_key
                .get(&(s.test.as_str(), row))
                .and_then(|line| sampled_cell(line, s))
                .and_then(|cell| cell.every_key.as_deref());
            let member_entries: Vec<(&str, String)> = s
                .members
                .iter()
                .filter(|m| judged_key != Some(m.key.as_str()))
                .map(|m| {
                    let encoded = if !m.error.is_empty() {
                        format!("[\"e\",{}]", js(&m.error))
                    } else if !m.note.is_empty() {
                        format!("[\"n\",{}]", js(&m.note))
                    } else {
                        let converted_vals: Vec<f64> = m.values.iter().map(|v| to(*v)).collect();
                        packed_samples(&converted_vals)
                    };
                    (m.key.as_str(), encoded)
                })
                .collect();
            if !member_entries.is_empty() {
                out.push_str(",\"ms\":{");
                for (j, (key, encoded)) in member_entries.iter().enumerate() {
                    if j > 0 {
                        out.push(',');
                    }
                    let _ = write!(out, "{}:{encoded}", js(key));
                }
                out.push('}');
                if sigma_unit != unit {
                    let _ = write!(out, ",\"su\":{}", js(&display::unit(&sigma_unit)));
                }
            }
            if let Some(entries) = member_marks {
                let opt = |v: Option<f64>| v.map_or("null".to_string(), num);
                out.push_str(",\"mm\":{");
                for (j, (key, pair)) in entries.iter().enumerate() {
                    if j > 0 {
                        out.push(',');
                    }
                    match pair {
                        Some([bound, est]) => {
                            let _ = write!(out, "{}:[{},{}]", js(key), opt(*bound), opt(*est));
                        }
                        None => {
                            let _ = write!(out, "{}:null", js(key));
                        }
                    }
                }
                out.push('}');
            }
            if s.members_budgeted {
                out.push_str(",\"mb\":1");
            }
            out.push('}');
        }
        out.push_str("},\"err\":[");
        for (i, e) in results.errors.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let _ = write!(
                out,
                "[{},{},{}",
                js(e.test.strip_prefix("test_").unwrap_or(&e.test)),
                js(&display::text(&e.condition)),
                js(&e.message)
            );
            // Of a group's error, the label of its expectation, whose line
            // alone it is of; none of any other, whose data keeps its bytes.
            if !e.label.is_empty() {
                let _ = write!(out, ",{}", js(&e.label));
            }
            out.push(']');
        }
        let notes: Vec<String> = results
            .notes
            .iter()
            .map(|n| js(&display::text(n)))
            .collect();
        let _ = write!(out, "],\"notes\":[{}]", notes.join(","));
        // The tests that a check before layout leaves to the check after
        // layout, by their names without `test_`, only where it leaves any.
        if !results.left_to_layout.is_empty() {
            let left: Vec<String> = results
                .left_to_layout
                .iter()
                .map(|test| js(test.strip_prefix("test_").unwrap_or(test)))
                .collect();
            let _ = write!(out, ",\"lt\":[{}]", left.join(","));
        }
        // Spliced child forms (`SpecReport.child_forms`), omitted when empty so
        // targets carrying no forms write identical JSON.
        if !results.child_forms.is_empty() {
            child_forms_json(view, results, out);
        }
        // Calls whose type gave a figure with at least one panel: their saved
        // curves are omitted unless `saved_curves` is requested. A panel-less
        // figure draws no plot of its own, so its saved vectors stay.
        let covered: std::collections::HashSet<String> = if saved_curves {
            std::collections::HashSet::new()
        } else {
            results
                .figures
                .iter()
                .filter(|f| {
                    f.figure
                        .as_option()
                        .is_some_and(|fig| !fig.panels.is_empty())
                })
                .map(|f| format!("{}/{}/{}", f.test, f.condition, f.measure))
                .collect()
        };
        if let Some(curves) = results.curves.as_option() {
            curves_json(curves, &covered, out);
        }
        crate::figures::json(&results.figures, &results.dropped_figure_places, out);
        if let Some(points) = results.operating_points.as_option() {
            crate::op::json(points, out);
        }
        out.push('}');
    }
    out.push('}');
}

/// Spliced child-forms record of `results`: `"cf":{"tally":...,"unwired":...,"list":[...]}`.
fn child_forms_json(view: &BenchView, results: &proto::Results, out: &mut String) {
    let tally = crate::child_forms::tally(&results.child_forms);
    let unwired = crate::child_forms::results_unwired(results, &view.block);
    let _ = write!(
        out,
        ",\"cf\":{{\"tally\":{},\"unwired\":{},\"list\":[",
        js(&tally),
        js(&unwired)
    );
    child_form_entries_json(&results.child_forms, out);
    out.push_str("]}");
}

fn child_form_entries_json(forms: &[proto::ChildForm], out: &mut String) {
    for (i, entry) in forms.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(
            out,
            "{{\"f\":{},\"t\":{},\"fm\":{}",
            js(&entry.field),
            js(&entry.target),
            js(&entry.form)
        );
        if !entry.module.is_empty() {
            let _ = write!(out, ",\"m\":{}", js(&entry.module));
        }
        if !entry.lvs_cell.is_empty() {
            let _ = write!(out, ",\"cell\":{}", js(&entry.lvs_cell));
        }
        if !entry.lvs_gds_sha256.is_empty() {
            let _ = write!(out, ",\"gds\":{}", js(&entry.lvs_gds_sha256));
        }
        if entry.unplaced {
            out.push_str(",\"up\":1");
        }
        if !entry.children.is_empty() {
            let child_unwired =
                crate::child_forms::unwired_note(&entry.resting, &entry.module, &entry.field);
            let _ = write!(out, ",\"uw\":{},\"ch\":[", js(&child_unwired));
            child_form_entries_json(&entry.children, out);
            out.push(']');
        }
        out.push('}');
    }
}

/// A check's curves (`curves`): `"cv":{"axes":[...],"calls":{...},"om":{...},"note":...}`,
/// each axis and each series's numbers base64 of their bytes, a series
/// `["f",<float32>]`, `["q",<low>,<high>,<uint16>]` or `["c",<value>]`,
/// each call's analyses by `<test>/<index>/<measure>`. Calls in `left_out`
/// drop their `calls` entry; those that saved analyses are recorded under
/// `"om":{"<test>/<measure>":[<condition>, ...]}` (omitted when empty) so the
/// page distinguishes omitted vectors from calls that saved none. Calls whose
/// curves or figures were trimmed because the check passed `curves::BUDGET`
/// are recorded under `"dr":{"<test>/<measure>":[<condition>, ...]}` (omitted
/// when empty) so failed simulations are never blamed on the size threshold.
fn curves_json(
    curves: &proto::Curves,
    left_out: &std::collections::HashSet<String>,
    out: &mut String,
) {
    let mut calls: Vec<&proto::CallCurves> = Vec::new();
    let mut omitted: std::collections::BTreeMap<String, Vec<u32>> = Default::default();
    for call in &curves.calls {
        let key = format!("{}/{}/{}", call.test, call.condition, call.measure);
        if left_out.contains(&key) {
            if !call.analyses.is_empty() || call.omitted_analyses {
                omitted
                    .entry(format!("{}/{}", call.test, call.measure))
                    .or_default()
                    .push(call.condition);
            }
        } else {
            calls.push(call);
        }
    }
    // The axes that the calls kept read, renumbered.
    let mut axis_of: std::collections::BTreeMap<u32, usize> = Default::default();
    for call in &calls {
        for analysis in &call.analyses {
            let next = axis_of.len();
            axis_of.entry(analysis.axis).or_insert(next);
        }
    }
    let mut kept: Vec<(usize, u32)> = axis_of.iter().map(|(old, new)| (*new, *old)).collect();
    kept.sort();
    let axes: Vec<String> = kept
        .iter()
        .map(|(_, old)| js(&base64(&curves.axes[*old as usize])))
        .collect();
    let _ = write!(out, ",\"cv\":{{\"axes\":[{}],\"calls\":{{", axes.join(","));
    for (i, call) in calls.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(
            out,
            "{}:{{\"e\":{},\"a\":[",
            js(&format!(
                "{}/{}/{}",
                call.test, call.condition, call.measure
            )),
            js(&call.error)
        );
        for (j, analysis) in call.analyses.iter().enumerate() {
            if j > 0 {
                out.push(',');
            }
            let _ = write!(
                out,
                "{{\"k\":{},\"t\":{},\"xn\":{},\"xu\":{},\"x\":{},\"s\":[",
                js(&analysis.kind),
                js(&analysis.title),
                js(&analysis.x_name),
                js(&display::unit(&analysis.x_unit)),
                axis_of[&analysis.axis]
            );
            for (k, series) in analysis.series.iter().enumerate() {
                if k > 0 {
                    out.push(',');
                }
                let values = match &series.values {
                    Some(proto::series::Values::F32(bytes)) => {
                        format!("\"f\",{}", js(&base64(bytes)))
                    }
                    Some(proto::series::Values::Q16(q)) => format!(
                        "\"q\",{},{},{}",
                        num(q.low),
                        num(q.high),
                        js(&base64(&q.values))
                    ),
                    Some(proto::series::Values::Constant(c)) => format!("\"c\",{}", num(*c)),
                    None => "\"c\",null".to_string(),
                };
                let _ = write!(
                    out,
                    "[{},{},{},{}]",
                    js(&series.vector),
                    js(&display::unit(&series.unit)),
                    js(&series.part),
                    values
                );
            }
            out.push(']');
            // Its readings' bindings, by which the roles name what each
            // reads (`ReadingCurve`).
            if !analysis.readings.is_empty() {
                out.push_str(",\"r\":[");
                for (k, reading) in analysis.readings.iter().enumerate() {
                    if k > 0 {
                        out.push(',');
                    }
                    let nodes: Vec<String> = reading.nodes.iter().map(|node| js(node)).collect();
                    let weights: Vec<String> =
                        reading.weights.iter().map(|weight| num(*weight)).collect();
                    // Its series' key first, by which the tab chooses its
                    // series, and its label last, by which it names it.
                    let _ = write!(
                        out,
                        "[{},{},[{}],[{}],{}]",
                        js(&reading.series),
                        js(&reading.mean),
                        nodes.join(","),
                        weights.join(","),
                        js(&reading.vector)
                    );
                }
                out.push(']');
            }
            out.push('}');
        }
        out.push_str("]}");
    }
    out.push('}');
    if !omitted.is_empty() {
        out.push_str(",\"om\":{");
        for (i, (tm, conds)) in omitted.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let mut sorted = conds.clone();
            sorted.sort_unstable();
            sorted.dedup();
            let list: Vec<String> = sorted.iter().map(u32::to_string).collect();
            let _ = write!(out, "{}:[{}]", js(tm), list.join(","));
        }
        out.push('}');
    }
    if !curves.dropped.is_empty() {
        let mut dropped: std::collections::BTreeMap<String, Vec<u32>> = Default::default();
        for call in &curves.dropped {
            dropped
                .entry(format!("{}/{}", call.test, call.measure))
                .or_default()
                .push(call.condition);
        }
        out.push_str(",\"dr\":{");
        for (i, (tm, conds)) in dropped.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let mut sorted = conds.clone();
            sorted.sort_unstable();
            sorted.dedup();
            let list: Vec<String> = sorted.iter().map(u32::to_string).collect();
            let _ = write!(out, "{}:[{}]", js(tm), list.join(","));
        }
        out.push('}');
    }
    if curves.budgeted {
        let _ = write!(out, ",\"bg\":{}", js(&crate::curves::budget_text()));
    }
    let _ = write!(out, ",\"note\":{}}}", js(&curves.note));
}

/// `values` as little-endian IEEE-754 float64 bytes, base64-encoded.
pub(crate) fn f64_base64(values: &[f64]) -> String {
    let mut bytes = Vec::with_capacity(values.len() * 8);
    for &value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    base64(&bytes)
}

/// `values` packed for the page's JSON: `["c", <value>, <count>]` where every
/// sample shares one finite bit pattern, else `["d", <base64 float64>]`.
fn packed_samples(values: &[f64]) -> String {
    if let Some(&first) = values.first()
        && first.is_finite()
        && values.iter().all(|v| v.to_bits() == first.to_bits())
    {
        format!("[\"c\",{},{}]", num(first), values.len())
    } else {
        format!("[\"d\",{}]", js(&f64_base64(values)))
    }
}

/// `bytes` in base64, its standard alphabet and padding.
pub(crate) fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET[((n >> shift) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The places of the figures' fields (`places`): by test, condition,
/// measure and field, the unit of the axis that the field lies on.
pub(crate) type Places = HashMap<(String, u32, String, String), Vec<Placed>>;

/// A field's place on a call's figure: its panel, its axis, "x" or "y",
/// and the unit of that axis.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Placed {
    pub(crate) panel: u32,
    pub(crate) side: &'static str,
    pub(crate) unit: String,
}

/// Where each field of each call's figure of `results` lies (including figures
/// dropped by the budget, whose places and axes `dropped_figure_places` keeps),
/// by its test, its condition, its measure and its name: each panel and axis
/// that it is placed on and that axis's unit, which one call's figure may write
/// in s and another's in ns, and one panel in V and another in mV.
pub(crate) fn places(results: &proto::Results) -> Places {
    let mut found = HashMap::new();
    for call in &results.figures {
        let Some(figure) = call.figure.as_option() else {
            continue;
        };
        for place in &figure.fields {
            let Some(panel) = figure.panels.get(place.panel as usize) else {
                continue;
            };
            let axis = match place.axis.as_known() {
                Some(crate::figures::Side::X) => panel.x.as_option().map(|a| ("x", a)),
                Some(crate::figures::Side::Y) => panel.y.as_option().map(|a| ("y", a)),
                _ => None,
            };
            if let Some((side, axis)) = axis {
                found
                    .entry((
                        call.test.clone(),
                        call.condition,
                        call.measure.clone(),
                        place.field.clone(),
                    ))
                    .or_insert_with(Vec::new)
                    .push(Placed {
                        panel: place.panel,
                        side,
                        unit: axis.unit.clone(),
                    });
            }
        }
    }
    for call in &results.dropped_figure_places {
        for place in &call.fields {
            let side = match place.axis.as_known() {
                Some(crate::figures::Side::X) => "x",
                Some(crate::figures::Side::Y) => "y",
                _ => continue,
            };
            let Some(axis) = place.on.as_option() else {
                continue;
            };
            found
                .entry((
                    call.test.clone(),
                    call.condition,
                    call.measure.clone(),
                    place.field.clone(),
                ))
                .or_insert_with(Vec::new)
                .push(Placed {
                    panel: place.panel,
                    side,
                    unit: axis.unit.clone(),
                });
        }
    }
    found
}

/// A cell's bounds on one place of its call's figure: the panel, the axis,
/// and the low and high bounds in that axis's unit.
pub(crate) type Bounds = (u32, &'static str, Option<f64>, Option<f64>);

/// The bounds of each of `line`'s cells on each place of `measure.field`
/// on its own call's figure (`places`), each in that place's axis's unit,
/// from the line's unit by way of `unit`, the page's: none of a cell whose
/// call placed no field; a place whose axis isn't of the limit's dimension
/// none; none at all where no call placed it. Each bound stands where the
/// field's own figure would, the field's unit `line.field_unit`: of a line
/// that judges the field as it is, on an axis in a level of a ratio, `dB`
/// or a density of one, as `dB/Hz` (`ratio_level_axis`), the bound in the
/// field's unit, whose spelling says what the type's plot draws it at
/// (`quantity::plotted`), so that a limit of `100 W/W` or `10000 %` on a
/// gain in `V/V` stands at 40 dB, as one of `100 V/V` does, and one of
/// `100 (V/V)/Hz` or `100 1/Hz` on a gain density in `(W/W)/Hz` at 20
/// dB/Hz, as one of `100 (W/W)/Hz` does; of a line that converts the field
/// to dB (`judged_decibels`), as `field_figure` places it.
pub(crate) fn field_limits(
    line: &proto::Line,
    unit: &str,
    places: &Places,
    measure: &str,
    field: &str,
    decibels: Option<Decibels>,
) -> Option<Vec<Vec<Bounds>>> {
    let placed = |c: &proto::Cell| {
        places.get(&(
            line.test.clone(),
            c.condition,
            measure.to_string(),
            field.to_string(),
        ))
    };
    if !line.cells.iter().any(|c| placed(c).is_some()) {
        return None;
    }
    let bound = |b: Option<f64>, axis: &str| match decibels {
        Some(decibels) => field_figure(
            converted(b?, &line.unit, "dB")?,
            decibels,
            &line.field_unit,
            axis,
        ),
        None => {
            let shown = converted(b?, &line.unit, unit).unwrap_or(b?);
            match converted(shown, unit, &line.field_unit) {
                Some(in_field) if ratio_level_axis(axis) => {
                    plotted(in_field, &line.field_unit, axis)
                }
                _ => plotted(shown, unit, axis),
            }
        }
    };
    Some(
        line.cells
            .iter()
            .map(|c| {
                placed(c)
                    .into_iter()
                    .flatten()
                    .map(|p| {
                        (
                            p.panel,
                            p.side,
                            bound(c.low, &p.unit),
                            bound(c.high, &p.unit),
                        )
                    })
                    .collect()
            })
            .collect(),
    )
}

/// Whether `axis` is in dB, the level of a ratio, on which a figure draws a
/// ratio at the power degree that its unit's spelling says
/// (`quantity::plotted`).
fn decibel_axis(axis: &str) -> bool {
    converted(0.0, "dB", axis).is_some()
}

/// Whether `axis` is in a level of a ratio, `dB` or a density of one, as
/// `dB/Hz`, which says neither a power nor an amplitude, so that a figure
/// draws a ratio, or a ratio's density, on it at the power degree that its
/// unit's spelling says (`quantity::plotted`).
fn ratio_level_axis(axis: &str) -> bool {
    quantity::unspecified_ratio_level(axis) == Ok(true)
}

/// Where a figure in dB, `decibels`, of a field in `from` that a spec
/// converts to dB by `conversion` stands on an axis in `axis`, as the field's
/// own figure would: on an axis in dB, of a field written as a ratio of like
/// units, which a type's plot in dB draws at the power degree of what it is
/// a ratio of (`quantity::plotted`), the field's figure in dB, which is the
/// same figure where the conversion's decibels a decade are the unit's
/// (`amplitude_db` of a gain in `V/V`) and twice it of `power_db` of one; on
/// any other axis, and of any other field, the ratio that the conversion
/// gives the figure of, the conversion inverted, in the axis's unit, so that
/// 40 dB of `amplitude_db` stands at 100 on an axis in `W/W` as on one in
/// `V/V`; none where `from` is no unit.
pub(crate) fn field_figure(
    decibels: f64,
    conversion: Decibels,
    from: &str,
    axis: &str,
) -> Option<f64> {
    let normative = quantity::normative(from).ok()?;
    // The field's own decibels a decade, of its unit as written, whatever
    // its scale: of mV/V as of V/V.
    let own = quantity::plotted(10.0, from, "dB")
        .and_then(|ten| Ok(ten - quantity::plotted(1.0, from, "dB")?));
    match own {
        Ok(own) if decibel_axis(axis) => {
            plotted(decibels * (own / conversion.multiplier()), "dB", axis)
        }
        _ => plotted(
            10f64.powf(decibels / conversion.multiplier()),
            &normative,
            axis,
        ),
    }
}

/// How an expectation judges a single field path of one measure: bare
/// (`measure.path`), one constant member of a collection (`measure.f[0]`,
/// `measure.outputs["outa"].low`, `measure.outputs["outa"].settling[1]`), per
/// member (`each(measure.path)`), or across every member
/// (`worst(measure.path)`), with any single list slice (`[start:stop]`) inside
/// `each(...)` or `worst(...)` stripped so the path matches the collection's
/// `FieldPlace`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum JudgedField<'a> {
    Bare(&'a str, String),
    Member(&'a str, String, String),
    Each(&'a str, String),
    Every(&'a str, String),
}

impl<'a> JudgedField<'a> {
    pub(crate) fn pair(&self) -> (&'a str, &str) {
        match self {
            Self::Bare(m, f) | Self::Member(m, f, _) | Self::Each(m, f) | Self::Every(m, f) => {
                (m, f.as_str())
            }
        }
    }
}

fn is_word(w: &str) -> bool {
    !w.is_empty() && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn parse_path_parts(text: &str) -> Option<Vec<String>> {
    let converted = spec_format::tree(
        &spec_format::model::Expression {
            text: text.to_string(),
            ..Default::default()
        },
        true,
    )
    .ok()?;
    if !converted.statistics.is_empty() {
        return None;
    }
    match &converted.tree.node {
        quantity::evaluator::Node::Name(parts) => Some(parts.clone()),
        _ => None,
    }
}

fn measure_of<'a>(expectation: &'a proto::Expectation, root: &str) -> Option<&'a str> {
    expectation
        .measures
        .iter()
        .find(|m| m.as_str() == root)
        .map(String::as_str)
}

/// A bare field path or a single constant member of one collection: the first
/// constant map key or non-negative integer index selects the free
/// collection's member (`JudgedField::Member`); any later non-negative integer
/// index stays on its repeated field segment (`outputs.settling[1]`).
fn bare_or_member_field<'a>(
    expectation: &'a proto::Expectation,
    text: &str,
) -> Option<JudgedField<'a>> {
    let parts = parse_path_parts(text)?;
    let measure = measure_of(expectation, parts.first()?.as_str())?;
    if parts.len() < 2 {
        return None;
    }
    let mut segments: Vec<String> = Vec::new();
    let mut member_key: Option<String> = None;
    let mut just_named = false;
    for part in &parts[1..] {
        if spec_format::slice_of(part).is_some() {
            return None;
        }
        if let Some(key) = spec_format::key_of(part) {
            if !just_named || member_key.is_some() {
                return None;
            }
            member_key = Some(key.to_string());
            just_named = false;
        } else if let Some(index) = spec_format::index_of(part) {
            if !just_named || index < 0 {
                return None;
            }
            if member_key.is_none() {
                member_key = Some(index.to_string());
            } else {
                let last = segments.last_mut()?;
                let _ = write!(last, "[{index}]");
            }
            just_named = false;
        } else {
            if !is_word(part) {
                return None;
            }
            segments.push(part.clone());
            just_named = true;
        }
    }
    if segments.is_empty() {
        return None;
    }
    let field = segments.join(".");
    match member_key {
        Some(key) => Some(JudgedField::Member(measure, field, key)),
        None => Some(JudgedField::Bare(measure, field)),
    }
}

/// The measure and field path inside `each(...)` or `worst(...)`, stripping at
/// most one slice `[start:stop]` and keeping constant non-negative indices
/// `[n]` on repeated fields after an earlier collection segment.
fn collection_field<'a>(
    expectation: &'a proto::Expectation,
    text: &str,
) -> Option<(&'a str, String)> {
    let parts = parse_path_parts(text)?;
    let measure = measure_of(expectation, parts.first()?.as_str())?;
    if parts.len() < 2 {
        return None;
    }
    let mut segments: Vec<String> = Vec::new();
    let mut sliced = false;
    let mut indexed = false;
    let mut just_named = false;
    for part in &parts[1..] {
        if spec_format::slice_of(part).is_some() {
            if !just_named || sliced || indexed {
                return None;
            }
            sliced = true;
            just_named = false;
        } else if let Some(index) = spec_format::index_of(part) {
            if !just_named || index < 0 || segments.len() < 2 {
                return None;
            }
            let last = segments.last_mut()?;
            let _ = write!(last, "[{index}]");
            indexed = true;
            just_named = false;
        } else if spec_format::key_of(part).is_some() {
            return None;
        } else {
            if !is_word(part) {
                return None;
            }
            segments.push(part.clone());
            just_named = true;
        }
    }
    (!segments.is_empty()).then(|| (measure, segments.join(".")))
}

/// A ratio's conversion to dB that a spec names around a field that it
/// judges, `amplitude_db(m.f)` or `power_db(m.f)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decibels {
    Amplitude,
    Power,
}

impl Decibels {
    /// Its decibels a decade.
    pub(crate) fn multiplier(self) -> f64 {
        match self {
            Decibels::Amplitude => 20.0,
            Decibels::Power => 10.0,
        }
    }
}

/// `text` without a conversion of a ratio to dB around it, and that
/// conversion, where it has one.
fn unconverted(text: &str) -> (Option<Decibels>, &str) {
    for (name, decibels) in [
        ("amplitude_db(", Decibels::Amplitude),
        ("power_db(", Decibels::Power),
    ] {
        if let Some(inner) = text
            .strip_prefix(name)
            .and_then(|rest| rest.strip_suffix(')'))
        {
            return (Some(decibels), inner.trim());
        }
    }
    (None, text)
}

/// The value of `expectation` inside `each(...)` or `worst(...)`, which
/// word, and of neither the value itself.
fn crossing(expectation: &proto::Expectation) -> (Option<&'static str>, &str) {
    let text = expectation.value.trim();
    for word in ["each", "worst"] {
        if let Some(inner) = text
            .strip_prefix(word)
            .and_then(|rest| rest.strip_prefix('('))
            .and_then(|rest| rest.strip_suffix(')'))
        {
            return (Some(word), inner.trim());
        }
    }
    (None, text)
}

/// The measure and field path that an expectation judges directly: bare
/// `measure.path`, one constant member of a collection (`measure.f[0]`,
/// `measure.outputs["outa"].settling[1]`), `each(measure.path)` or
/// `worst(measure.path)` (with an optional single slice `[start:stop]`
/// stripped from `each`/`worst` and optional constant non-negative indices
/// after the collection), each also converted to dB, as
/// `amplitude_db(measure.path)` or `each(power_db(measure.path))`, which
/// judges the field that it converts (`judged_decibels`); none of any other
/// expression of fields, such as `each(3 * sigma(curves.linearity))` or
/// `abs(measure.f[0])`, or of negative indices.
pub(crate) fn judged_field(expectation: &proto::Expectation) -> Option<JudgedField<'_>> {
    let (word, text) = crossing(expectation);
    let (_, text) = unconverted(text);
    match word {
        Some("each") => {
            let (measure, field) = collection_field(expectation, text)?;
            Some(JudgedField::Each(measure, field))
        }
        Some(_) => {
            let (measure, field) = collection_field(expectation, text)?;
            Some(JudgedField::Every(measure, field))
        }
        None => bare_or_member_field(expectation, text),
    }
}

/// The conversion to dB through which `expectation` judges its field,
/// `amplitude_db(m.f)` or `power_db(m.f)` (`judged_field`); none of one that
/// judges a field as it is, or none.
pub(crate) fn judged_decibels(expectation: &proto::Expectation) -> Option<Decibels> {
    judged_field(expectation)?;
    unconverted(crossing(expectation).1).0
}

/// The keyed-curve collections carried by each `(test, measure)`'s figures
/// across the view's checks (`curve_collections`).
pub(crate) type CurveCollections = HashMap<(String, String), BTreeSet<String>>;

/// Every non-empty collection (`Curve.collection` and `Curve.more_collections`)
/// paired with a `Curve.key` across the figures of `view`'s schematic and
/// extracted checks, grouped by `(test, measure)`.
pub(crate) fn curve_collections(view: &BenchView) -> CurveCollections {
    let mut found: CurveCollections = HashMap::new();
    for results in [view.schematic.as_option(), view.extracted.as_option()]
        .into_iter()
        .flatten()
    {
        for call in &results.figures {
            let Some(figure) = call.figure.as_option() else {
                continue;
            };
            for panel in &figure.panels {
                for curve in &panel.curves {
                    if curve.key.is_some() && !curve.collection.is_empty() {
                        let entry = found
                            .entry((call.test.clone(), call.measure.clone()))
                            .or_default();
                        entry.insert(curve.collection.clone());
                        for extra in &curve.more_collections {
                            if !extra.is_empty() {
                                entry.insert(extra.clone());
                            }
                        }
                    }
                }
            }
        }
    }
    found
}

/// Whether a judged field path `field` crosses the collection `collection`:
/// either `field == collection` (a collection of quantities, such as
/// `dnl_magnitude`) or `collection` is a dot-delimited prefix of `field`
/// (a collection of messages, such as `outputs` in `outputs.low` or
/// `nested.outputs` in `nested.outputs.low`). Because proto field names are
/// unique within each message and `figure.check` verifies `collection` is a
/// collection field while a judged path crosses at most one collection, this
/// matches if and only if `field` crosses `collection`.
pub(crate) fn path_crosses_collection(field: &str, collection: &str) -> bool {
    !collection.is_empty()
        && (field == collection
            || field
                .strip_prefix(collection)
                .is_some_and(|rest| rest.starts_with('.')))
}

/// The keyed-curve collection of `(test, measure)` that `field` crosses, if
/// any (`path_crosses_collection`), written on the line's JSON as `mc` so the
/// script matches curves by equality without path parsing.
pub(crate) fn matched_collection<'a>(
    collections: &'a CurveCollections,
    test: &str,
    measure: &str,
    field: &str,
) -> Option<&'a str> {
    collections
        .get(&(test.to_string(), measure.to_string()))?
        .iter()
        .find(|col| path_crosses_collection(field, col))
        .map(String::as_str)
}

/// A line of a check, its figures in `unit`, its rank tightest first and
/// its group (`results::tightest_first`), each cell's tightness where it
/// has one and whether it is of a margin in dB; the field that its
/// expectation judges bare, where it does, `bf`; where it crosses a
/// keyed-curve collection, `mc`; and where a figure places
/// that field on an axis, its limit at each condition in that axis's unit.
fn line_json(
    view: &BenchView,
    line: &proto::Line,
    unit: &str,
    places: &Places,
    collections: &CurveCollections,
    (rank, group): (usize, u8),
    out: &mut String,
) {
    let value = |v: f64| converted(v, &line.unit, unit).unwrap_or(v);
    let margin = |m: f64| difference(m, &line.unit, unit);
    let differences = if unit == line.unit {
        line.difference_unit.clone()
    } else {
        crate::results::difference_unit(unit)
    };
    // The limit in short where every measured cell has the same, else none.
    let measured: Vec<&proto::Cell> = line.cells.iter().filter(|c| c.measured).collect();
    let same = measured.windows(2).all(|pair| {
        let equal = |a: Option<f64>, b: Option<f64>| match (a, b) {
            (Some(a), Some(b)) => (a - b).abs() <= 1e-9 * a.abs().max(b.abs()),
            (None, None) => true,
            _ => false,
        };
        equal(pair[0].low, pair[1].low) && equal(pair[0].high, pair[1].high)
    });
    // A line of no measurement, its stated limit's bounds (results.rs,
    // `stated_limit`), written as a measured line's are, where each
    // converts to `unit`, finite; else none.
    let stated = |bound: Option<f64>| -> Option<Option<f64>> {
        match bound {
            None => Some(None),
            Some(b) => converted(b, &line.unit, unit)
                .filter(|v| v.is_finite())
                .map(Some),
        }
    };
    let limit = match measured.first() {
        Some(cell) if same => limit_words(cell.low.map(value), cell.high.map(value), unit),
        Some(_) => String::new(),
        None if line.stated_low.is_some() || line.stated_high.is_some() => {
            match (stated(line.stated_low), stated(line.stated_high)) {
                (Some(low), Some(high)) => limit_words(low, high, unit),
                _ => String::new(),
            }
        }
        None => display::text(&line.limit),
    };
    let _ = write!(
        out,
        "{{\"t\":{},\"l\":{},\"e\":{},\"u\":{},\"du\":{},\"lim\":{},\"w\":{},\"p\":{},\"k\":{},\"bm\":{},\"f\":{},\"n\":{},\"rk\":{rank},\"rg\":{group},{}\"c\":[",
        js(&line.test),
        js(&line.label),
        spec_label(line).map_or("null".to_string(), js),
        js(&display::unit(unit)),
        js(&display::unit(&differences)),
        js(&limit),
        line.worst,
        u8::from(line.passed),
        u8::from(line.checked),
        u8::from(line.by_margin),
        line.failures,
        line.evaluations,
        // Why it is of no expectation of the spec, or of several; why it
        // has no worst, of different quantities; and why the run refused
        // its label, of a line of two kinds alone.
        if line.unowned.is_empty() {
            String::new()
        } else {
            format!("\"uo\":{},", js(&line.unowned))
        } + &if line.mixed.is_empty() {
            String::new()
        } else {
            format!("\"mx\":{},", js(&line.mixed))
        } + &if line.refused.is_empty() {
            String::new()
        } else {
            format!("\"rf\":{},", js(&line.refused))
        } + &if line.row.is_empty() {
            String::new()
        } else {
            format!("\"r\":{},", js(&line.row))
        }
    );
    // A cell's data, a condition's or a group's.
    let cell_json = |c: &proto::Cell, out: &mut String| {
        if !c.measured {
            let _ = write!(out, "{{\"e\":{}}}", js(&c.error));
            return;
        }
        let shown = value(c.value);
        let unit_margin = margin(c.unit_margin);
        // Of a line of different quantities, each cell's figure in its own
        // unit, as written (results.rs, `own_cell`).
        let text = if line.mixed.is_empty() {
            display::number(&significant(shown))
        } else {
            display::text(&c.text)
        };
        let _ = write!(
            out,
            "{{\"v\":{},\"t\":{},\"lo\":{},\"hi\":{},\"mg\":{},\"mt\":{},\"rm\":{}{},\"ok\":{},\"or\":{}",
            close(shown),
            js(&text),
            c.low.map(value).map_or("null".to_string(), close),
            c.high.map(value).map_or("null".to_string(), close),
            close(unit_margin),
            js(&signed(unit_margin, &differences)),
            if line.by_margin {
                "null".to_string()
            } else {
                close(c.relative_margin)
            },
            // Its relative margin's text; none where it has none, its margin
            // in its unit, `mt`, saying it.
            if line.by_margin {
                String::new()
            } else {
                format!(",\"rt\":{}", js(&display::text(&c.margin_text)))
            },
            u8::from(c.passed),
            c.rank
        );
        // The several evaluations under its label at its condition, where
        // the report holds several that differ (results.rs).
        if !c.evaluations.is_empty() {
            let each: Vec<String> = c.evaluations.iter().map(|e| js(e)).collect();
            // `es`, as `ev` is the sentence of `worst(...)`'s cell.
            let _ = write!(out, ",\"es\":[{}]", each.join(","));
        }
        if let Some(estimate) = c.estimate {
            let estimate = value(estimate);
            let _ = write!(
                out,
                ",\"est\":{},\"estt\":{},\"ns\":{},\"conf\":{},\"sa\":{}",
                num(estimate),
                js(&figure(estimate, unit)),
                c.samples,
                num(c.confidence),
                js(&display::text(&c.sampled))
            );
        }
        if !c.every.is_empty() {
            let _ = write!(out, ",\"ev\":{}", js(&c.every));
        }
        if let Some(key) = &c.every_key {
            let _ = write!(out, ",\"ek\":{}", js(key));
        }
        // Of a reduction across a collection, the member or members that
        // set its value, in the report's words.
        if !c.reduced.is_empty() {
            let _ = write!(out, ",\"cr\":{}", js(&c.reduced));
        }
        // Per-member bounds and estimates of `worst(...)` over a statistic,
        // packed as little-endian float64 base64 so every figure on the spread
        // and histogram marks matches the report exactly; plain `worst(...)`
        // lines already show their spread on the Curve tab.
        if c.estimate.is_some() && !c.every_members.is_empty() {
            let keys: Vec<String> = c.every_members.iter().map(|m| js(&m.key)).collect();
            let values: Vec<f64> = c.every_members.iter().map(|m| value(m.value)).collect();
            let estimates_b64 = if c.every_members.iter().any(|m| m.estimate.is_some()) {
                let estimates: Vec<f64> = c
                    .every_members
                    .iter()
                    .map(|m| m.estimate.map(value).unwrap_or(f64::NAN))
                    .collect();
                f64_base64(&estimates)
            } else {
                String::new()
            };
            let _ = write!(
                out,
                ",\"em\":[[{}],{},{}]",
                keys.join(","),
                js(&f64_base64(&values)),
                js(&estimates_b64)
            );
        }
        if c.ranked {
            let _ = write!(out, ",\"tg\":{}", close(c.tightness));
            if c.from_decibels {
                out.push_str(",\"td\":1");
            }
        }
        out.push('}');
    };
    for (j, c) in line.cells.iter().enumerate() {
        if j > 0 {
            out.push(',');
        }
        cell_json(c, out);
    }
    out.push(']');
    // Of a line of groups: each group's place, its name, the conditions
    // whose calls it reads and its cell; its worst; and what it reduces,
    // in words. None of any other line, whose data keeps its bytes.
    if !line.groups.is_empty() {
        out.push_str(",\"gr\":[");
        for (j, group) in line.groups.iter().enumerate() {
            if j > 0 {
                out.push(',');
            }
            let conditions: Vec<String> = group.conditions.iter().map(u32::to_string).collect();
            let _ = write!(
                out,
                "{{\"n\":{},\"cs\":[{}],\"c\":",
                js(&group.name),
                conditions.join(",")
            );
            cell_json(&group.cell, out);
            out.push('}');
        }
        let reduced: Vec<String> = line.reduced.iter().map(|r| js(r)).collect();
        let _ = write!(
            out,
            "],\"wg\":{},\"rd\":[{}]",
            line.worst_group.unwrap_or(-1),
            reduced.join(",")
        );
    }
    let line_expectation = view
        .tests
        .iter()
        .find(|t| t.name == line.test)
        .and_then(|t| crate::results::line_expectation(t, line));
    let expectation = line_expectation.as_deref();
    // Of a member of `each({...})`, what it judges of its own: its value,
    // its measures and its claim, in place of its expectation's.
    if let Some(std::borrow::Cow::Owned(member)) = &line_expectation {
        let measures: Vec<String> = member.measures.iter().map(|m| js(m)).collect();
        let _ = write!(
            out,
            ",\"sp\":{{\"m\":[{}],\"v\":{},\"claim\":{}}}",
            measures.join(","),
            js(&member.value),
            js(&claim_shown(member))
        );
    }
    let judged = expectation.and_then(judged_field);
    if let Some(found) = judged.as_ref() {
        let (measure, field) = found.pair();
        let _ = write!(out, ",\"bf\":[{},{}]", js(measure), js(field));
        let member_key = match found {
            JudgedField::Member(_, _, key) => Some(key.as_str()),
            JudgedField::Each(..) => line.key.as_deref(),
            JudgedField::Bare(..) | JudgedField::Every(..) => None,
        };
        if let Some(key) = member_key {
            let _ = write!(out, ",\"mk\":{}", js(key));
        }
        if !matches!(found, JudgedField::Bare(..))
            && let Some(collection) = matched_collection(collections, &line.test, measure, field)
        {
            let _ = write!(out, ",\"mc\":{}", js(collection));
        }
    }
    let decibels = expectation.and_then(judged_decibels);
    if let Some((measure, field)) = judged.as_ref().map(JudgedField::pair)
        && let Some(cells) = field_limits(line, unit, places, measure, field, decibels)
    {
        // Each cell's places, `[panel, "x" or "y", low, high]`.
        let bound = |b: Option<f64>| b.map_or("null".to_string(), num);
        let written: Vec<String> = cells
            .iter()
            .map(|placed| {
                let each: Vec<String> = placed
                    .iter()
                    .map(|(panel, side, low, high)| {
                        format!("[{panel},{},{},{}]", js(side), bound(*low), bound(*high))
                    })
                    .collect();
                format!("[{}]", each.join(","))
            })
            .collect();
        let _ = write!(
            out,
            ",\"fl\":{{\"m\":{},\"f\":{},\"at\":[{}]}}",
            js(measure),
            js(field),
            written.join(",")
        );
    }
    out.push('}');
}

/// A cell's number as the page keeps it: six significant digits, which
/// its strips, grids and plots draw finer than a pixel and the page writes
/// as four, and a page of many conditions holds tens of thousands of; null
/// of what isn't finite.
fn close(value: f64) -> String {
    if !value.is_finite() {
        return "null".to_string();
    }
    let rounded: f64 = format!("{value:.5e}").parse().unwrap_or(value);
    format!("{rounded}")
}

/// A number as JSON writes it: the shortest text that reads back as it,
/// null of what isn't finite.
fn num(value: f64) -> String {
    if value.is_finite() {
        format!("{value}")
    } else {
        "null".to_string()
    }
}

fn js(text: &str) -> String {
    crate::html::json_string(text)
}

/// An expectation's limit in short, as a page without results lists it
/// beside its line: "≥ 40 dB", "24 µA to 36 µA", "30 µA ± 20%", "holds
/// true"; each bound the value that it evaluates to, of one that varies
/// with the condition its range, else as written.
pub(crate) fn expected_limit(e: &proto::Expectation) -> String {
    let bound = |role: &str| -> Option<(String, Option<f64>)> {
        let limit = e.limits.iter().find(|l| l.role == role)?;
        Some(
            match limit.evaluated.as_option().and_then(|v| v.value.as_ref()) {
                Some(proto::evaluated::Value::Fixed(fixed)) => (
                    display::text(&fixed.text),
                    fixed.text.trim().parse::<f64>().ok(),
                ),
                Some(proto::evaluated::Value::Range(range)) => (
                    format!(
                        "{} to {}",
                        range
                            .low
                            .as_option()
                            .map(|f| display::text(&f.text))
                            .unwrap_or_default(),
                        range
                            .high
                            .as_option()
                            .map(|f| display::text(&f.text))
                            .unwrap_or_default()
                    ),
                    None,
                ),
                _ => (limit.written.clone(), None),
            },
        )
    };
    let text = |role: &str| bound(role).map(|b| b.0).unwrap_or_default();
    match e.kind.as_str() {
        "at_least" => format!("≥ {}", text("limit")),
        "at_most" => format!("≤ {}", text("limit")),
        "between" => format!("{} to {}", text("low"), text("high")),
        // A band by its keyword: a tolerance, a fraction of the target, or a
        // factor, which in dB is the target's ± in dB, and else ×/÷.
        "within" if bound("relative").is_some() => match bound("relative") {
            Some((_, Some(fraction))) => format!(
                "{} ± {}%",
                text("target"),
                crate::fill::significant(fraction * 100.0)
            ),
            Some((written, None)) => format!("{} ± {written}×", text("target")),
            None => text("target"),
        },
        "within" if bound("factor").is_some() => {
            let in_db = e.limits.iter().any(|l| {
                l.role == "factor"
                    && matches!(
                        l.evaluated.as_option().and_then(|v| v.value.as_ref()),
                        Some(proto::evaluated::Value::Fixed(fixed)) if fixed.unit == "dB"
                    )
            });
            let sign = if in_db { "±" } else { "×/÷" };
            format!("{} {sign} {}", text("target"), text("factor"))
        }
        "within" => format!("{} ± {}", text("target"), text("absolute")),
        "is_true" => "holds true".to_string(),
        _ => String::new(),
    }
}

/// The keys of the results, which a selector may name: `results`, each line,
/// `result:<test>/<label>`, and each of its cells,
/// `result:<test>/<label>@<index>`, its row's name escaped
/// (`select::line_key`).
pub fn keys(view: &BenchView) -> Vec<String> {
    let mut keys = Vec::new();
    let checks: Vec<&proto::Results> = [view.extracted.as_option(), view.schematic.as_option()]
        .into_iter()
        .flatten()
        .collect();
    keys.push("results".to_string());
    if checks.is_empty() {
        // Without results, each expectation's line, a member of each({...})
        // its own, at each of its test's conditions, by its row's name
        // (`bench_rows`).
        for test in &view.tests {
            let conditions = test
                .conditions
                .as_option()
                .map_or(0, |c| c.conditions.len());
            for row in bench_rows(test) {
                let key = format!("result:{}", crate::select::line_key(&test.name, &row.name));
                keys.push(key.clone());
                for i in 0..conditions {
                    keys.push(format!("{key}@{i}"));
                }
            }
        }
        return keys;
    }
    for results in checks {
        for line in &results.lines {
            let key = format!(
                "result:{}",
                crate::select::line_key(&line.test, row_name(line))
            );
            if keys.contains(&key) {
                continue;
            }
            keys.push(key.clone());
            for i in 0..line.cells.len() {
                keys.push(format!("{key}@{i}"));
            }
        }
    }
    keys
}

#[cfg(test)]
#[path = "results_html_tests.rs"]
mod tests;
