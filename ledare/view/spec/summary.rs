// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The view's content as plain text, compact enough for an agent to read and
//! answer from: each test with its conditions, measures and expectations,
//! each expectation's limit and its value; the spec's hooks; each
//! measurement with its type, fixture, roles and parameters; and each
//! fixture with its elements' values.

use std::fmt::Write as _;

use crate::proto::{self, BenchView, Evaluated, evaluated};

/// The words of an expectation's kind.
pub fn kind_words(kind: &str) -> &'static str {
    match kind {
        "at_least" => "at least",
        "at_most" => "at most",
        "between" => "between",
        "within" => "within",
        "is_true" => "holds true",
        _ => "",
    }
}

/// What `evaluated` gives, as text: "30 dB", "0.72 V to 0.99 V over 15
/// conditions", or why it gives none.
pub fn value_text(evaluated: Option<&Evaluated>) -> String {
    let every = evaluated.is_some_and(|e| e.reads_condition && e.conditions > 1);
    match evaluated.and_then(|e| e.value.as_ref()) {
        Some(evaluated::Value::Fixed(fixed)) if every => format!(
            "{} at each of its {} conditions",
            fixed.text,
            evaluated.map_or(0, |e| e.conditions)
        ),
        Some(evaluated::Value::Fixed(fixed)) => fixed.text.clone(),
        Some(evaluated::Value::Range(range)) => format!(
            "{} to {} over {} conditions",
            range.low.as_option().map(|f| f.text.as_str()).unwrap_or(""),
            range
                .high
                .as_option()
                .map(|f| f.text.as_str())
                .unwrap_or(""),
            range.conditions
        ),
        Some(evaluated::Value::Unavailable(why)) => format!("({why})"),
        None => String::new(),
    }
}

/// `written` and what it evaluates to, where it isn't the text itself:
/// `r().load = 1 pF`.
pub fn valued_text(written: &str, evaluated: Option<&Evaluated>) -> String {
    valued_text_with(written, evaluated, &|value| value)
}

/// `valued_text`, its value as `show` writes it.
fn valued_text_with(
    written: &str,
    evaluated: Option<&Evaluated>,
    show: &dyn Fn(String) -> String,
) -> String {
    let raw = value_text(evaluated);
    if raw.is_empty() || raw == written {
        return written.to_string();
    }
    let value = show(raw);
    if value.starts_with('(') {
        format!("{written} {value}")
    } else {
        format!("{written} = {value}")
    }
}

/// An expectation's claim: its value, its kind's words and its limit's
/// bounds, each with its value.
pub fn claim(expectation: &proto::Expectation) -> String {
    claim_with(expectation, &|value| value)
}

/// An expectation's claim as the page writes it, its values for the reader
/// (`display`): "… = 30 µA".
pub fn claim_shown(expectation: &proto::Expectation) -> String {
    claim_with(expectation, &|value| crate::display::text(&value))
}

fn claim_with(expectation: &proto::Expectation, show: &dyn Fn(String) -> String) -> String {
    let bound = |role: &str| {
        expectation
            .limits
            .iter()
            .find(|l| l.role == role)
            .map(|l| valued_text_with(&l.written, l.evaluated.as_option(), show))
            .unwrap_or_default()
    };
    let value = &expectation.value;
    match expectation.kind.as_str() {
        "at_least" | "at_most" => format!(
            "{value} {} {}",
            kind_words(&expectation.kind),
            bound("limit")
        ),
        "between" => format!("{value} between {} and {}", bound("low"), bound("high")),
        // Its band by its keyword: the tolerance, a fraction or a factor.
        "within" => {
            let by = |role: &str| expectation.limits.iter().any(|l| l.role == role);
            let band = if by("relative") {
                format!("a fraction {}", bound("relative"))
            } else if by("factor") {
                format!("a factor {}", bound("factor"))
            } else {
                bound("absolute")
            };
            format!("{value} within {band} of {}", bound("target"))
        }
        "is_true" => format!("{value} holds true"),
        _ => value.clone(),
    }
}

pub fn render(view: &BenchView) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Bench view: {} on {} ({}, {})",
        view.block, view.pdk, view.bench_file, view.spec_file
    );
    if let Some(supply) = view.nominal_supply.as_option() {
        let _ = writeln!(out, "Nominal supply: {}", supply.text);
    }
    if let Some(results) = view
        .schematic
        .as_option()
        .filter(|r| !r.child_forms.is_empty())
        .or_else(|| {
            view.extracted
                .as_option()
                .filter(|r| !r.child_forms.is_empty())
        })
    {
        write_child_forms(&mut out, view, results);
    }
    if view.schematic.as_option().is_none() && view.extracted.as_option().is_none() {
        for sentence in crate::fill::unsimulated_sentences(view) {
            let _ = writeln!(out, "  Unsimulated: {sentence}");
        }
    }
    for results in [view.schematic.as_option(), view.extracted.as_option()]
        .into_iter()
        .flatten()
    {
        out.push_str(&results_text(view, results));
    }
    let _ = writeln!(out, "\nTests");
    for test in &view.tests {
        let conditions = test.conditions.as_option();
        let summary = conditions.map(|c| c.summary.as_str()).unwrap_or("");
        let written = conditions.map(|c| c.written.as_str()).unwrap_or("");
        if written.is_empty() {
            let _ = writeln!(out, "  {} at {summary}", test.name);
        } else {
            let _ = writeln!(out, "  {} at {written}: {summary}", test.name);
        }
        if !test.doc.is_empty() {
            let _ = writeln!(out, "    {}", one_line(&test.doc));
        }
        if !test.measures.is_empty() {
            let measures: Vec<&str> = test.measures.iter().map(|m| m.written.as_str()).collect();
            let _ = writeln!(out, "    measures: {}", measures.join("; "));
        }
        if view.schematic.as_option().is_none()
            && view.extracted.as_option().is_none()
            && let Some(why) = crate::fill::test_unsimulated(view, &test.name)
        {
            let _ = writeln!(out, "    unsimulated: {why}");
        }
        for expectation in &test.expectations {
            let _ = writeln!(out, "    {}: {}", expectation.label, claim(expectation));
            if !expectation.holds.is_empty() {
                let _ = writeln!(out, "      holds the guideline {}", expectation.holds);
            }
        }
    }
    if !view.dc_states.is_empty() {
        let _ = writeln!(out, "\nDC states");
        for state in &view.dc_states {
            let mut notes = Vec::new();
            if state.typical {
                notes.push("typical".to_string());
            }
            if !state.steered.is_empty() {
                notes.push(format!("steers {}", state.steered.join(", ")));
            }
            let fixture = state
                .fixture
                .as_option()
                .map(|f| f.written.as_str())
                .unwrap_or("");
            let notes = if notes.is_empty() {
                String::new()
            } else {
                format!(" ({})", notes.join(", "))
            };
            let _ = writeln!(out, "  {}{notes}: {fixture}", state.name);
        }
    }
    if !view.activities.is_empty() {
        let _ = writeln!(out, "\nActivities");
        for activity in &view.activities {
            let fixture = activity
                .fixture
                .as_option()
                .map(|f| f.written.as_str())
                .unwrap_or("");
            let times: Vec<String> = activity
                .times
                .iter()
                .map(|t| {
                    format!(
                        "{} {}",
                        t.name,
                        valued_text(&t.written, t.evaluated.as_option())
                    )
                })
                .collect();
            let _ = writeln!(out, "  {}: {fixture}; {}", activity.name, times.join(", "));
            if !activity.steered.is_empty() {
                let _ = writeln!(out, "    steers {}", activity.steered.join(", "));
            }
        }
    }
    for reason in &view.reasons {
        let _ = writeln!(out, "\n{}: {}", reason.name, one_line(&reason.why));
    }
    let _ = writeln!(out, "\nMeasurements");
    for measurement in &view.measurements {
        let fixture = measurement
            .fixture
            .as_option()
            .map(|f| f.written.as_str())
            .unwrap_or("");
        let _ = writeln!(
            out,
            "  {}: {} on {fixture}",
            measurement.name, measurement.r#type
        );
        let roles: Vec<String> = measurement
            .roles
            .iter()
            .map(|r| {
                if let Some(pg) = r.port_group.as_option() {
                    let mut line = format!(
                        "{} -> {} {} [port group {} ({}), terminal {}]",
                        r.field,
                        r.binds,
                        r.names.join(", "),
                        pg.group,
                        pg.members.len(),
                        pg.terminal,
                    );
                    let member_errs: Vec<String> = pg
                        .members
                        .iter()
                        .filter(|m| !m.error.is_empty())
                        .map(|m| format!("{}: {}", m.port, m.error))
                        .collect();
                    if !member_errs.is_empty() {
                        line.push_str(&format!("; ERROR {}", member_errs.join(", ")));
                    }
                    line
                } else {
                    format!("{} -> {} {}", r.field, r.binds, r.names.join(", "))
                }
            })
            .collect();
        if !roles.is_empty() {
            let _ = writeln!(out, "    roles: {}", roles.join("; "));
        }
        for role in &measurement.roles {
            if let Some(pg) = role.port_group.as_option() {
                for mem in &pg.members {
                    let _ = write!(
                        out,
                        "      {} -> {} -> {}",
                        mem.port, mem.dut_port, mem.source_terminal
                    );
                    if !mem.net.is_empty() {
                        let _ = write!(out, " on {}", mem.net);
                    }
                    if !mem.error.is_empty() {
                        let _ = write!(out, " [ERROR: {}]", mem.error);
                    }
                    let _ = writeln!(out);
                }
            }
        }
        let arguments: Vec<String> = measurement
            .arguments
            .iter()
            .map(|a| {
                format!(
                    "{} = {}",
                    a.name,
                    valued_text(&a.written, a.evaluated.as_option())
                )
            })
            .collect();
        if !arguments.is_empty() {
            let _ = writeln!(out, "    parameters: {}", arguments.join("; "));
        }
        if !measurement.at.is_empty() {
            if measurement.at_cap_note.is_empty() {
                let _ = writeln!(out, "    at {}", measurement.at);
            } else {
                let _ = writeln!(
                    out,
                    "    at {} ({})",
                    measurement.at, measurement.at_cap_note
                );
            }
        }
        let readers: Vec<String> = measurement
            .readers
            .iter()
            .map(|r| {
                if r.expectations.is_empty() {
                    format!("{} ({})", r.test, r.measure)
                } else {
                    format!("{} ({})", r.test, r.expectations.join(", "))
                }
            })
            .collect();
        if readers.is_empty() {
            let _ = writeln!(out, "    read by no test of this spec");
        } else {
            let _ = writeln!(out, "    read by {}", readers.join("; "));
        }
    }
    let _ = writeln!(out, "\nFixtures");
    for fixture in &view.fixtures {
        let parameters: Vec<String> = fixture
            .parameters
            .iter()
            .map(|p| format!("{} in {}", p.name, p.dimension))
            .collect();
        let parameters = if parameters.is_empty() {
            String::new()
        } else {
            format!(", parameters {}", parameters.join(", "))
        };
        let _ = writeln!(
            out,
            "  {} (ground {}{parameters})",
            fixture.name, fixture.ground
        );
        if !fixture.doc.is_empty() {
            let _ = writeln!(out, "    {}", one_line(&fixture.doc));
        }
        for element in &fixture.elements {
            let values: Vec<String> = element
                .values
                .iter()
                .map(|v| {
                    format!(
                        "{} {}",
                        v.name,
                        valued_text(&v.written, v.evaluated.as_option())
                    )
                })
                .collect();
            let _ = writeln!(
                out,
                "    {} {}{}{}",
                element.name,
                element.kind,
                if values.is_empty() { "" } else { ": " },
                values.join("; ")
            );
        }
        if !fixture.measurements.is_empty() {
            let _ = writeln!(out, "    measured by {}", fixture.measurements.join(", "));
        }
        if !fixture.hooks.is_empty() {
            let _ = writeln!(out, "    hooks {}", fixture.hooks.join(", "));
        }
    }
    out
}

/// The spliced variant's child-forms tree at the top of the summary: tally,
/// each child by field (form, target, LVS pass or unplaced, recursive
/// grandchildren for schematic children carrying forms), and what isn't drawn.
fn write_child_forms(out: &mut String, view: &BenchView, results: &proto::Results) {
    let tally = crate::child_forms::tally(&results.child_forms);
    if tally.is_empty() {
        let _ = writeln!(out, "\nChildren");
    } else {
        let _ = writeln!(out, "\nChildren ({tally})");
    }
    write_child_form_entries(out, &results.child_forms, &view.pdk, 2);
    let unwired = crate::child_forms::results_unwired(results, &view.block);
    let _ = writeln!(out, "  {unwired}");
}

fn write_child_form_entries(
    out: &mut String,
    forms: &[proto::ChildForm],
    pdk: &str,
    indent: usize,
) {
    let pad = " ".repeat(indent);
    for entry in forms {
        let mut details = Vec::new();
        if !entry.form.is_empty() {
            details.push(crate::child_forms::label(entry));
        }
        if !entry.target.is_empty() {
            details.push(entry.target.clone());
        }
        if entry.unplaced {
            details.push(crate::child_forms::unplaced_detail(pdk));
        } else if crate::child_forms::from_layout(entry) {
            details.push(crate::child_forms::lvs_detail(entry));
        }
        let _ = writeln!(out, "{pad}{}: {}", entry.field, details.join(", "));
        if !entry.unplaced && !entry.children.is_empty() {
            write_child_form_entries(out, &entry.children, pdk, indent + 2);
            let child_unwired =
                crate::child_forms::unwired_note(&entry.resting, &entry.module, &entry.field);
            let _ = writeln!(out, "{pad}  {child_unwired}");
        }
    }
}

/// `text`'s paragraphs on one line.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A condition in short: its corner, its passive corner where it isn't the
/// typical one, its temperature, its supply where it isn't the nominal one,
/// and its own axes: "ss, 125 °C", "tt, 27 °C, 1.1x supply, iin 5 uA".
pub fn short_condition(condition: &proto::Condition) -> String {
    let mut parts = vec![condition.corner.clone()];
    if !condition.passive_corner.is_empty() {
        parts.push(format!("passives {}", condition.passive_corner));
    }
    parts.push(format!(
        "{} °C",
        crate::fill::significant(condition.temperature_c)
    ));
    if condition.supply_scale != 1.0 {
        parts.push(format!(
            "{}x supply",
            crate::fill::significant(condition.supply_scale)
        ));
    }
    for swept in &condition.swept {
        parts.push(format!(
            "{} {}",
            swept.name,
            swept
                .value
                .as_option()
                .map(|v| v.text.as_str())
                .unwrap_or("")
        ));
    }
    parts.join(", ")
}

/// The conditions of `test`, by their index.
pub fn conditions_of<'a>(view: &'a BenchView, test: &str) -> &'a [proto::Condition] {
    view.tests
        .iter()
        .find(|t| t.name == test)
        .and_then(|t| t.conditions.as_option())
        .map(|c| c.conditions.as_slice())
        .unwrap_or_default()
}

/// The short name of condition `at` in `conditions`, if present.
pub(crate) fn condition_label(conditions: &[proto::Condition], at: u32) -> String {
    conditions
        .get(at as usize)
        .map(short_condition)
        .unwrap_or_default()
}

pub use crate::results::tightest;

/// The results in text: a line a expectation, its limit, its worst value and
/// where, its margin and whether it passes; then each test's table, its
/// conditions by index and each line's values, a failed one marked `!`.
fn results_text(view: &BenchView, results: &proto::Results) -> String {
    let mut out = String::new();
    let netlist = if results.netlist == "extracted" {
        "after layout, extracted"
    } else {
        "before layout, schematic"
    };
    // A line passes as its own verdict says (`line_words`): of one that its
    // test's, condition's, or group's error errs, no pass, though its summary
    // passed.
    let passing = results
        .lines
        .iter()
        .filter(|l| {
            l.passed
                && !line_words(
                    l,
                    &crate::results::line_errors(results, l),
                    conditions_of(view, &l.test),
                )
                .1
                .starts_with("ERROR")
        })
        .count();
    let checked = results.lines.iter().filter(|l| l.checked).count();
    let unchecked = results.lines.len() - checked;
    let _ = writeln!(
        out,
        "\nResults {netlist} ({}): {passing} of {checked} expectations pass{}",
        results.module,
        if unchecked > 0 {
            format!("; {unchecked} not checked")
        } else {
            String::new()
        }
    );
    if let Some((line, (cell, group))) =
        tightest(results).and_then(|line| Some((line, crate::results::worst_of(line)?)))
    {
        let at = match group {
            Some(name) => name.to_string(),
            None => conditions_of(view, &line.test)
                .get(cell.condition as usize)
                .map(short_condition)
                .unwrap_or_default(),
        };
        let equivalent = if cell.from_decibels {
            format!(" ({})", crate::results::decibel_percent(cell.tightness))
        } else {
            String::new()
        };
        let _ = writeln!(
            out,
            "  Tightest: {}/{} at {at}, margin {}{equivalent}",
            line.test, line.label, cell.margin_text
        );
    }
    for error in &results.errors {
        if error.label.is_empty() || error.condition.is_empty() {
            let _ = writeln!(
                out,
                "  Error in {} at {}: {}",
                error.test, error.condition, error.message
            );
        } else {
            let _ = writeln!(
                out,
                "  Error in {}/{} at {}: {}",
                error.test, error.label, error.condition, error.message
            );
        }
    }
    for note in &results.notes {
        let _ = writeln!(out, "  Note: {}", one_line(note));
    }
    for sentence in crate::fill::unsimulated_sentences(view) {
        let _ = writeln!(out, "  Unsimulated: {sentence}");
    }
    for line in &results.lines {
        // Its worst cell, a condition's or of a line of groups its worst
        // group's, by the group's name.
        let found = crate::results::worst_of(line);
        let worst = found.map(|(cell, _)| cell);
        let at = match found {
            Some((_, Some(name))) => name.to_string(),
            _ => worst
                .and_then(|cell| conditions_of(view, &line.test).get(cell.condition as usize))
                .map(short_condition)
                .unwrap_or_default(),
        };
        let value = worst
            .map(|cell| unit_text(&cell.text, &line.unit))
            .unwrap_or_else(|| "no value".to_string());
        // Its test's unlabelled errors in the report, which no line of it
        // passes; an expectation's own error at a condition or group stands on
        // its own cell alone.
        let erred = crate::results::line_errors(results, line);
        let (limit, mut verdict) = line_words(line, &erred, conditions_of(view, &line.test));
        if !line.checked
            && !crate::fill::line_has_error(line, &erred)
            && let Some(why) = crate::fill::test_unsimulated(view, &line.test)
        {
            verdict = format!("unsimulated: {why}");
        } else if !line.checked
            && !crate::fill::line_has_error(line, &erred)
            && let Some((_, why)) = crate::fill::left_to_layout(view, results, &line.test)
        {
            verdict = why.to_lowercase();
        }
        let _ = writeln!(
            out,
            "  {}/{}: {limit}; worst {value} at {at}; margin {}; {verdict}",
            line.test,
            line.label,
            worst.map(|c| c.margin_text.as_str()).unwrap_or(""),
        );
        // Its operating point at its worst condition, where its call kept
        // one, at the condition that the call ran at (op.rs).
        if let Some(said) = crate::op::summary_line(view, results, line) {
            let _ = writeln!(out, "    operating point {said}");
        }
    }
    let _ = writeln!(out, "  Table:");
    let mut test = "";
    for line in &results.lines {
        if line.test != test {
            test = &line.test;
            let conditions: Vec<String> = conditions_of(view, test)
                .iter()
                .enumerate()
                .map(|(i, c)| format!("@{i} {}", short_condition(c)))
                .collect();
            let _ = writeln!(out, "    {test}: {}", conditions.join("; "));
        }
        let cells: Vec<String> = line
            .cells
            .iter()
            .map(|cell| {
                if !cell.measured {
                    "-".to_string()
                } else if cell.passed {
                    cell.text.clone()
                } else {
                    format!("!{}", cell.text)
                }
            })
            .collect();
        let _ = writeln!(
            out,
            "      {} [{}]: {}",
            line.label,
            line.unit,
            cells.join(" ")
        );
    }
    out
}

/// A line's limit and its verdict in the summary's words: its one limit,
/// or of a limit by condition, or of a line of groups by group, its worst
/// cell's, said to be that; a limit that the report recorded none of,
/// unavailable; of a line of groups that a group erred at, that group's
/// name and why, though no group measured (`results::erred_groups`); of a
/// line whose test the report records an error of, `erred`, that error and
/// where, as such a test is no pass; of a line held at conditions whose own
/// expectation erred at a condition (`results::erred_conditions`), that
/// condition and why; and of a line that some of its conditions, or groups,
/// measured nothing of, that it is partly measured, never a pass of it all.
pub(crate) fn line_words(
    line: &proto::Line,
    erred: &[&proto::Problem],
    conditions: &[proto::Condition],
) -> (String, String) {
    let cells = crate::results::line_cells(line);
    let (by, places) = if line.groups.is_empty() {
        ("condition", "conditions")
    } else {
        ("group", "groups")
    };
    let measured: Vec<&proto::Cell> = cells.iter().copied().filter(|c| c.measured).collect();
    let limit = if line.limit.is_empty() {
        "limit unavailable".to_string()
    } else if crate::results::limits_differ(line) {
        format!("limit by {by}, {} at the worst", line.limit)
    } else {
        format!("limit {}", line.limit)
    };
    let judged = if line.passed {
        "pass".to_string()
    } else {
        format!("FAIL at {} of {}", line.failures, line.evaluations)
    };
    let more = |n: usize| match n {
        0 => String::new(),
        1 => "; and 1 more error".to_string(),
        n => format!("; and {n} more errors"),
    };
    let groups_erred = crate::results::erred_groups(line);
    let cells_erred = crate::results::erred_conditions(line);
    let verdict = if !line.refused.is_empty() {
        format!("ERROR: {}", line.refused)
    } else if let Some((name, why)) = groups_erred.first() {
        format!("ERROR at {name}: {why}{}", more(groups_erred.len() - 1))
    } else if !line.checked {
        "not checked".to_string()
    } else if let Some(first) = erred.first() {
        format!(
            "ERROR at {}: {}{}",
            first.condition,
            first.message,
            more(erred.len() - 1)
        )
    } else if let Some(&(at, why)) = cells_erred.first() {
        let where_ = condition_label(conditions, at);
        if where_.is_empty() {
            format!("ERROR: {why}{}", more(cells_erred.len() - 1))
        } else {
            format!("ERROR at {where_}: {why}{}", more(cells_erred.len() - 1))
        }
    } else if measured.len() < cells.len() {
        format!(
            "partly measured, {} of {} {places}; {}",
            measured.len(),
            cells.len(),
            if line.passed {
                "those pass".to_string()
            } else {
                judged
            }
        )
    } else {
        judged
    };
    (limit, verdict)
}

fn unit_text(text: &str, unit: &str) -> String {
    match unit {
        "" | "1" => text.to_string(),
        "degC" => format!("{text} °C"),
        unit => format!("{text} {unit}"),
    }
}

#[cfg(test)]
#[path = "summary_tests.rs"]
mod tests;
