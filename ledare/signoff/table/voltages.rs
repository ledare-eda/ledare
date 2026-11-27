//! A row of the voltage check's lines, as table.py writes it
//! (`_voltages_line`, `_own_transients`; decisions/verification.md, "The
//! voltage check has independent supply, gate and channel, junction,
//! passive and block-owned transient rows, ..."): of a report that holds
//! the row's findings alone, as the split of the report into rows gives it
//! (`voltages_lines`, the port's MR 11), its rating, what follows it, what
//! checked it and what came of it: the figures' sources and kind, the use's
//! supply or the quantities, the hooks and the conditions read, each
//! estimate that held its items with what the block takes of it, a
//! failure's problems, the worst ratio and the items at it, the items that
//! the block's own figure for their class's transients holds, the stated
//! junctions, what the block lists, the figures that it gives in place of
//! Ledare's estimates, the quantities left unchecked and why, and what the
//! spec refuses; and every finding of it, an item each.
//!
//! The row is composed of the report as its test holds and judges it: held
//! by what the block takes of Ledare's estimates and its own figures for
//! its classes' transients (the crate `voltages_reading`'s `hold`, whose
//! marks `apply_held` makes on a copy), its findings marked with what the
//! block lists (`known_issues`), and split into the row's.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use estimated_figure_rust_proto::ledare::EstimatedFigure;
use listing::{Dict, Taken};
use python_format::{format_g, format_general};
use signoff_table_rust_proto::ledare::signoff::table::{
    Acceptance, AcceptedItem, CheckedBy, Family, Figure, HeldEstimate, Item, LeftOut, Line, Place,
    Rating, Resting, Sentence, Source, Worst as WorstData, held_estimate, left_out::Whose, resting,
    sentence::Of as Says,
};
use voltages_reading::{CHECK, at, figure_of, given_figure, judged, kind, percent};
use voltages_report_rust_proto::ledare::{VoltageFinding as Finding, VoltagesReport as Report};

use crate::accepts::{absent, listing, opted_out};
use crate::arguments::Block;
use crate::estimates::{estimate, held, meeting, rests_on, taken as taken_of};
use crate::heading::OWN_TRANSIENTS;
use crate::inputs::Listed;
use crate::words::{
    UNLISTED, and, code, fails, hooks, line, named, natural_set, natural_sorted, note, python_max,
    refusals, sentence, single, strip,
};
use crate::worst::{Of, Worst, at_worst, worst};

#[cfg(test)]
#[path = "voltages_tests.rs"]
mod tests;

/// The unit of the voltage check's figures, as its report states them.
const VOLTS: &str = "V";

/// The reader of Ledare's estimates whose listing the row takes them by,
/// as its `--estimate-reader` names it (`voltages_estimates_listing`).
const READER: &str = "voltages";

/// What the block states its forward-biased junctions with, as the
/// acceptance of those that a finding bears out names it, and as what
/// accepts such an item (`Item.accepted_by`): the schematic's
/// `ForwardBiased` statements.
pub const FORWARD_BIAS: &str = "forward_bias";

/// What accepts an item that the block's own figure for its class's
/// transients holds and that meets it, in place of the figure that holds it
/// at DC (`Item.accepted_by`): its BUILD.bazel's `transient_figures`.
pub const OWN_FIGURE: &str = "transient_figure";

/// The distinct `values`, in the order first found, as a Python set of
/// floats keeps them: two alike where they are equal, as a 0 and a -0 are,
/// the first kept, and a NaN apart from every other, as a report's floats,
/// each a float of its own, are in Python.
fn distinct(values: impl IntoIterator<Item = f64>) -> Vec<f64> {
    let mut found: Vec<f64> = Vec::new();
    for value in values {
        if !found.contains(&value) {
            found.push(value);
        }
    }
    found
}

/// The distinct `words`, in the order first found (`dict.fromkeys`).
fn ordered<'a>(words: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let mut found: Vec<&str> = Vec::new();
    for word in words {
        if !found.contains(&word) {
            found.push(word);
        }
    }
    found
}

/// A finding's fraction of a period past its figure, 0 where the report
/// gives none, as Python reads an unset `past`.
fn fraction(finding: &Finding) -> f64 {
    finding.past.as_option().map_or(0.0, |past| past.fraction)
}

/// What the block's own figures for its classes' transients hold of `met`,
/// the items over their DC figures over the activities' periods that meet
/// them, a sentence a class, in the classes' order: how many, the figure,
/// the worst ratio to the DC figure, to three significant figures, and the
/// longest time past it, each naming its items, and why the block gives it
/// (`_own_transients`). Refused where an item's place in the natural order
/// is (`natural_set`).
pub fn own_transients(met: &[&Finding]) -> Result<Vec<Sentence>, String> {
    let mut by_class: Vec<(&str, Vec<&Finding>)> = Vec::new();
    for &finding in met {
        let class = finding.device_class.as_str();
        match by_class.iter_mut().find(|(found, _)| *found == class) {
            Some((_, found)) => found.push(finding),
            None => by_class.push((class, vec![finding])),
        }
    }
    by_class.sort_by(|a, b| a.0.cmp(b.0));
    let mut sentences = Vec::new();
    for (class, found) in by_class {
        let figure = found[0]
            .transient_figure
            .as_option()
            .cloned()
            .unwrap_or_default();
        let limits = distinct(found.iter().map(|f| f.limit_v));
        let of = match limits.as_slice() {
            [limit] => format!("{} V", format_g(*limit)),
            _ => "their DC figures".to_string(),
        };
        // To three significant figures, as two read "1.0" of an item past
        // 3.63 V by up to 4 % of it.
        let top = format_general(python_max(found.iter().map(|f| f.ratio))?, 3);
        let worst = natural_set(
            found
                .iter()
                .filter(|f| format_general(f.ratio, 3) == top)
                .map(|f| f.item.clone()),
        )?;
        let longest = python_max(found.iter().map(|f| fraction(f)))?;
        let at = natural_set(
            found
                .iter()
                .filter(|f| percent(fraction(f)) == percent(longest))
                .map(|f| f.item.clone()),
        )?;
        let s = if found.len() > 1 { "s" } else { "" };
        sentences.push(note(format!(
            "Its activities put {} item{s} past {of}, within the block's own figure for \
             `{class}`'s transients, at most {} of the figure that holds each at DC for at most \
             {} of a period: worst {top} of {of}, {}, and past it for at most {} of a period, {}. \
             Its BUILD.bazel gives it in place of the DC figure: {}",
            found.len(),
            format_g(figure.peak),
            percent(figure.duty),
            named(&worst, 3),
            percent(longest),
            named(&at, 3),
            figure.why
        )));
    }
    Ok(sentences)
}

/// The quantities of `findings` in words, in the order first found, plain
/// and as code, each of their figures' keys, as code, in their order, where
/// `classes` (`quantities_of`): "V_GB" and "`V_GB`", "V_GB of `core:
/// nmos`" and "`V_GB` of `core: nmos`".
fn quantities_of(findings: &[&Finding], classes: bool) -> (String, String) {
    let quantities = ordered(findings.iter().map(|f| f.quantity.as_str()));
    let mut label = and(&quantities);
    let coded: Vec<String> = quantities.iter().map(|q| code(q)).collect();
    let mut coded_label = and(&coded);
    if classes {
        let figures: BTreeSet<String> = findings.iter().map(|f| figure_of(f)).collect();
        let figures: Vec<String> = figures.iter().map(|figure| code(figure)).collect();
        let names = and(&figures);
        label = format!("{label} of {names}");
        coded_label = format!("{coded_label} of {names}");
    }
    (label, coded_label)
}

/// Every finding of the row's report, an item each, in the report's order:
/// the use's supply against each class, then the DC states', then the
/// activities', each with its value, figure and ratio in volts, where it
/// was worst, why the block accepts it (`accepted`) and what does where
/// that isn't the entry of its own name (`accepted_by`): the block's
/// statement of a forward-biased junction, `FORWARD_BIAS`, its own figure
/// for the class's transients that it meets, `OWN_FIGURE`, or the entry of
/// its exceptions file that the test marks it with, with its bound, where
/// the row lists that entry (`listed`): the test marks every finding of an
/// item that an entry accepts, as the split lists the entry on the rows of
/// those that it covers over their figures alone, so that what accepts an
/// item on a row is what the row lists; the estimate that holds it and why
/// no figure does, and the device and the nodes that a view shows it by.
fn items(report: &Report, listed: &Listed) -> Vec<Item> {
    let entries = listed.entries(CHECK);
    report
        .supplies
        .iter()
        .chain(&report.terminals)
        .chain(&report.transients)
        .map(|f| {
            let devices = if f.kind.is_empty() || f.device.is_empty() {
                Vec::new()
            } else {
                vec![f.device.clone()]
            };
            let nets: Vec<String> = ordered(f.causes.iter().map(|c| c.node.as_str()))
                .into_iter()
                .map(str::to_string)
                .collect();
            let places = if devices.is_empty() && nets.is_empty() {
                Vec::new()
            } else {
                vec![Place {
                    devices,
                    nets,
                    ..Place::default()
                }]
            };
            let met = f.transient_figure.as_option().filter(|t| t.met);
            // Why the block accepts it, what accepts it where that isn't
            // the entry of its own name, and the entry's bound.
            let (accepted, accepted_by, at_most) = if !f.stated.is_empty() {
                (f.stated.clone(), FORWARD_BIAS.to_string(), None)
            } else if let Some(figure) = met {
                (figure.why.clone(), OWN_FIGURE.to_string(), None)
            } else if !f.known_by.is_empty() && entries.contains(f.known_by.as_bytes()) {
                let by = if f.known_by == f.item {
                    String::new()
                } else {
                    f.known_by.clone()
                };
                (f.known.clone(), by, Some(f.at_most))
            } else {
                (String::new(), String::new(), None)
            };
            Item {
                item: f.item.clone(),
                quantity: f.quantity.clone(),
                held: f.unchecked.is_empty() && f.limit_v != 0.0,
                value: f.volts,
                limit: f.limit_v,
                ratio: f.ratio,
                unit: VOLTS.to_string(),
                over: f.over,
                state: f.state.clone(),
                condition: f.condition.clone(),
                time_s: f.time_s,
                accepted,
                accepted_by,
                at_most,
                estimate: f.estimate.clone(),
                unchecked: f.unchecked.clone(),
                places,
                ..Item::default()
            }
        })
        .collect()
}

/// Ledare's figures of `estimate` that `estimated` gives, by the figure's
/// key, of those that `figures` names, in the keys' order.
fn ledares(
    estimated: &BTreeMap<(String, String), f64>,
    estimate: &str,
    figures: impl Fn(&str) -> bool,
) -> Vec<(String, f64)> {
    estimated
        .iter()
        .filter(|((name, figure), _)| name == estimate && figures(figure))
        .map(|((_, figure), limit)| (figure.clone(), *limit))
        .collect()
}

/// A row's line, `Voltages: <part>`, of `report`, the row's findings as the
/// split of the voltage check's report gives them, judged already; what the
/// block lists of the check on the row, `listed`; what fails the row,
/// `problems`; and Ledare's estimated figure of each finding that an
/// estimate held, by its estimate and its figure's key, as the action held
/// it, `estimated` (`_voltages_line`). Refused, in Python's words, where
/// table.py raises: a figure of the block's own that it gives no reason
/// for (`given`), an item's place in the natural order, a ratio that
/// doesn't round, and a bound of what the block lists (`listing`).
pub fn voltages_line(
    report: &Report,
    block: &Block,
    listed: &Listed,
    part: &str,
    problems: &[String],
    estimated: &BTreeMap<(String, String), f64>,
) -> Result<Line, String> {
    let name = format!("Voltages: {part}");
    let taken = taken_of(listed, block, READER, &report.pdk, "");
    let mut by = String::new();
    let mut checked = CheckedBy::default();
    let findings: Vec<&Finding> = report
        .supplies
        .iter()
        .chain(&report.terminals)
        .chain(&report.transients)
        .collect();
    if report.unchecked.is_empty() && report.error.is_empty() {
        let sources = ordered(
            findings
                .iter()
                .filter(|f| f.estimate.is_empty() && f.unchecked.is_empty())
                .flat_map(|f| f.sources.iter().map(String::as_str)),
        );
        if !sources.is_empty() {
            let kind = kind(report.kind.to_i32());
            by = format!("{} ({kind})", sources.join("; "));
            checked.sources = sources
                .iter()
                .map(|source| Source {
                    words: source.to_string(),
                    ..Source::default()
                })
                .collect();
            checked.kind = kind.to_string();
        }
        let evidence = if part == "supply" {
            let evidence = format!(
                "the use's highest supply, {} V, against each class",
                format_general(report.supply_v, 4)
            );
            checked.measured = evidence.clone();
            evidence
        } else {
            let quantities: Vec<String> = ordered(findings.iter().map(|f| f.quantity.as_str()))
                .into_iter()
                .map(code)
                .collect();
            let mut evidence = and(&quantities);
            checked.measured = evidence.clone();
            let hooks = hooks(&report.states, &report.activities, &mut checked);
            if !hooks.is_empty() {
                evidence = format!("{evidence} at {hooks}, at {}", report.conditions);
                checked.conditions = report.conditions.clone();
            }
            evidence
        };
        if !evidence.is_empty() {
            by = if by.is_empty() {
                evidence
            } else {
                format!("{by}: {evidence}")
            };
        }
    }
    let found: Vec<&Finding> = report.terminals.iter().chain(&report.transients).collect();
    let mut held_by: Vec<(&str, &EstimatedFigure)> = Vec::new();
    for e in &report.estimated {
        if e.held != 0 && !held_by.iter().any(|(name, _)| *name == e.estimate) {
            held_by.push((&e.estimate, e));
        }
    }
    // An override is per class/polarity figure. An estimate can still hold
    // another class on this row, or on another row, at its original figure.
    let mut row_figures: Dict<Dict<f64>> = Dict::new();
    for (estimate, figures) in &taken.figures.items {
        let mut held_here = Dict::new();
        for (figure, value) in &figures.items {
            if found.iter().any(|f| {
                f.estimate.as_bytes() == estimate.as_slice()
                    && figure_of(f).as_bytes() == figure.as_slice()
            }) {
                held_here.set(figure, *value);
            }
        }
        row_figures.set(estimate, held_here);
    }
    let mut row = Taken {
        declined: taken.declined.clone(),
        ..Taken::default()
    };
    for (name, why) in &taken.overridden.items {
        if row_figures
            .get(name)
            .is_some_and(|figures| !figures.is_empty())
        {
            row.overridden.set(name, why.clone());
        }
    }
    for (name, figures) in &row_figures.items {
        if !figures.is_empty() {
            row.figures.set(name, figures.clone());
        }
    }
    let original = Taken {
        declined: taken.declined.clone(),
        ..Taken::default()
    };
    let short_of = |given: bool| -> HashSet<&str> {
        found
            .iter()
            .filter(|f| {
                !f.estimate.is_empty() && f.over && given_figure(f, &row).is_some() == given
            })
            .map(|f| f.estimate.as_str())
            .collect()
    };
    let short = short_of(false);
    let overridden_short = short_of(true);

    // Each estimate that held an item of the row: at its own figures, where
    // the block takes it, and at the block's own figures in their place.
    let mut held_estimates: Vec<(String, String, &EstimatedFigure)> = Vec::new();
    let mut overridden_estimates: Vec<(String, &EstimatedFigure)> = Vec::new();
    let mut given_sentences: Vec<Sentence> = Vec::new();
    let joined = |by: &mut String, what: String| {
        *by = if by.is_empty() {
            what
        } else {
            format!("{by}; {what}")
        };
    };
    for &(name, e) in &held_by {
        let (ours, theirs): (Vec<&Finding>, Vec<&Finding>) = found
            .iter()
            .copied()
            .filter(|f| f.estimate == name)
            .partition(|f| given_figure(f, &row).is_some());
        let declined = row.declined.contains(name.as_bytes());
        if !theirs.is_empty() && !declined {
            let (label, coded) = quantities_of(&theirs, !ours.is_empty());
            joined(&mut by, format!("{coded} by {}", estimate(e)));
            let keys: BTreeSet<String> = theirs.iter().map(|f| figure_of(f)).collect();
            checked.estimates.push(HeldEstimate {
                ledares: figures(&ledares(estimated, name, |figure| keys.contains(figure))),
                unit: VOLTS.to_string(),
                short: short.contains(name),
                ..held(e, &label, &original)
            });
            held_estimates.push((label, coded, e));
        } else if declined {
            let of: Vec<&Finding> = found
                .iter()
                .copied()
                .filter(|f| f.estimate == name)
                .collect();
            let (label, _) = quantities_of(&of, false);
            checked.estimates.push(HeldEstimate {
                unit: VOLTS.to_string(),
                ..held(e, &label, &original)
            });
        }
        if !ours.is_empty() {
            let (label, coded) = quantities_of(&ours, !theirs.is_empty());
            joined(
                &mut by,
                format!(
                    "{coded} by the block's own figure, in place of {}",
                    estimate(e)
                ),
            );
            let own = row.figures.get(name.as_bytes());
            let given_here = ledares(estimated, name, |figure| {
                own.is_some_and(|own| own.contains(figure.as_bytes()))
            });
            let pairs: Vec<(&str, f64)> = given_here
                .iter()
                .map(|(figure, limit)| (figure.as_str(), *limit))
                .collect();
            given_sentences.push(crate::estimates::given(e, &row, &pairs, VOLTS)?);
            checked.estimates.push(HeldEstimate {
                ledares: figures(&given_here),
                unit: VOLTS.to_string(),
                short: overridden_short.contains(name),
                ..held(e, &label, &row)
            });
            overridden_estimates.push((label, e));
        }
    }
    // Each estimate that the block declines of a finding of the row's, as
    // declined, where the report counts none that it held, so that what the
    // row leaves unchecked says whose reason it is of its structure.
    for f in &found {
        if f.estimate.is_empty()
            || !row.declined.contains(f.estimate.as_bytes())
            || checked.estimates.iter().any(|e| e.estimate == f.estimate)
        {
            continue;
        }
        let of: Vec<&Finding> = found
            .iter()
            .copied()
            .filter(|g| g.estimate == f.estimate)
            .collect();
        let (label, _) = quantities_of(&of, false);
        let why = row
            .declined
            .get(f.estimate.as_bytes())
            .map_or_else(String::new, |w| text(w));
        checked.estimates.push(HeldEstimate {
            estimate: f.estimate.clone(),
            holds: label,
            taken: held_estimate::Taken::DECLINED.into(),
            why,
            unit: VOLTS.to_string(),
            ..HeldEstimate::default()
        });
    }
    // The block's own figures for its classes' transients that hold an
    // item, and whether one that they hold falls short of them.
    let owned: Vec<&Finding> = report
        .transients
        .iter()
        .filter(|f| f.transient_figure.is_set())
        .collect();
    let classes: BTreeSet<&str> = owned.iter().map(|f| f.device_class.as_str()).collect();
    for class in classes {
        by = format!(
            "{by}; the transients of `{class}` by the block's own figure, in place of the \
             figures that hold them at DC"
        );
    }
    let own_short = owned.iter().any(|f| {
        f.transient_figure
            .as_option()
            .is_some_and(|figure| !figure.met)
    });

    // What a line rated `rating` rests on: the estimates that it holds
    // (`rests_on`), and the block's own figures for its classes'
    // transients, of an OK line where they hold an item, of a Not OK one
    // where one that they hold falls short.
    let resting = |rating: Rating| -> (String, Vec<Resting>) {
        let theirs: Vec<(&str, &EstimatedFigure)> = held_estimates
            .iter()
            .map(|(label, _, e)| (label.as_str(), *e))
            .collect();
        let ours: Vec<(&str, &EstimatedFigure)> = overridden_estimates
            .iter()
            .map(|(label, e)| (label.as_str(), *e))
            .collect();
        let short: Vec<&str> = short.iter().copied().collect();
        let overridden_short: Vec<&str> = overridden_short.iter().copied().collect();
        let (_, mut clauses) = rests_on(&theirs, &original, rating, &short);
        clauses.extend(rests_on(&ours, &row, rating, &overridden_short).1);
        if !owned.is_empty() && (rating != Rating::NOT_OK || own_short) {
            clauses.push(Resting {
                words: OWN_TRANSIENTS.to_string(),
                kind: resting::Kind::OWN_TRANSIENTS.into(),
                ..Resting::default()
            });
        }
        let words: Vec<&str> = clauses.iter().map(|c| c.words.as_str()).collect();
        (words.join("; "), clauses)
    };
    let made = |line: Line, rating: Rating| -> Line {
        let (resting, rests_on) = resting(rating);
        Line {
            family: Family::VOLTAGES.into(),
            key: CHECK.to_string(),
            part: part.to_string(),
            resting,
            rests_on,
            items: items(report, listed),
            ..line
        }
    };

    if !problems.is_empty() {
        let failed = single(&name, &by, fails(problems), Rating::NOT_OK);
        return Ok(made(
            Line {
                checked_by: checked.into(),
                ..failed
            },
            Rating::NOT_OK,
        ));
    }
    if !report.unchecked.is_empty() {
        let line = opted_out(&name, CHECK, listed, &report.unchecked);
        return Ok(Line {
            family: Family::VOLTAGES.into(),
            part: part.to_string(),
            items: items(report, listed),
            ..line
        });
    }
    if report.device_count == 0 {
        let line = absent(&name, "Circuit inventory: no device", "No device");
        return Ok(Line {
            family: Family::VOLTAGES.into(),
            key: CHECK.to_string(),
            part: part.to_string(),
            items: items(report, listed),
            ..line
        });
    }
    let judged: Vec<&Finding> = judged(report).into_iter().map(|k| at(report, k)).collect();
    let met: Vec<&Finding> = judged
        .iter()
        .copied()
        .filter(|f| f.transient_figure.as_option().is_some_and(|t| t.met))
        .collect();
    let held_findings: Vec<&Finding> = judged
        .iter()
        .copied()
        .filter(|f| {
            f.unchecked.is_empty()
                && f.stated.is_empty()
                && f.limit_v != 0.0
                && !met.iter().any(|m| std::ptr::eq(*m, *f))
        })
        .collect();
    let mut sentences: Vec<Sentence> = Vec::new();
    if let Some((worst, of)) = worst_of_items(&items(report, listed))? {
        sentences.push(at_worst(&worst, &of));
    }
    sentences.extend(own_transients(&met)?);
    // The block's statements of its forward-biased junctions: those that a
    // finding bears out, which the layout marks and rings, and those for
    // which the bench gives no evidence, a shortfall, accepted with its
    // reason where listed.
    let stated = natural_set(
        judged
            .iter()
            .filter(|f| !f.stated.is_empty())
            .map(|f| f.item.clone()),
    )?;
    if !stated.is_empty() {
        sentences.push(sentence(
            format!(
                "{} stated forward-biased, marked and ringed",
                named(&stated, 3)
            ),
            Acceptance {
                statement: FORWARD_BIAS.to_string(),
                items: stated
                    .iter()
                    .map(|item| AcceptedItem {
                        item: item.clone(),
                        why: judged
                            .iter()
                            .find(|f| f.item == *item)
                            .map_or_else(String::new, |f| f.stated.clone()),
                        ..AcceptedItem::default()
                    })
                    .collect(),
                ..Acceptance::default()
            },
        ));
    }
    for statement in &report.stale_forward_bias {
        let accepted = if statement.known.is_empty() {
            String::new()
        } else {
            format!(", accepted: {}", statement.known)
        };
        sentences.push(note(format!(
            "{} stated forward-biased, for which the bench gives no evidence{accepted}",
            code(&statement.item)
        )));
    }
    let beyond: Vec<&Finding> = judged
        .iter()
        .copied()
        .filter(|f| f.transient_figure.as_option().is_some_and(|t| !t.met))
        .collect();
    if !beyond.is_empty() {
        let items = natural_sorted(beyond.iter().map(|f| f.item.clone()).collect())?;
        let classes: BTreeSet<String> = beyond.iter().map(|f| code(&f.device_class)).collect();
        let classes: Vec<String> = classes.into_iter().collect();
        sentences.push(note(format!(
            "{} beyond the block's own figure for {}'s transients",
            named(&items, 3),
            and(&classes)
        )));
    }
    sentences.extend(listing(CHECK, listed, &HashMap::new(), false)?);
    sentences.extend(given_sentences);
    // The quantities that no figure holds, by why, each once, in the order
    // first found: the PDK's, or the block's where it declines the estimate
    // that would.
    let mut unchecked: Vec<(&str, Vec<String>, LeftOut)> = Vec::new();
    for finding in &judged {
        if finding.unchecked.is_empty() {
            continue;
        }
        let at = match unchecked
            .iter()
            .position(|(why, _, _)| *why == finding.unchecked)
        {
            Some(at) => at,
            None => {
                unchecked.push((
                    &finding.unchecked,
                    Vec::new(),
                    LeftOut {
                        why: finding.unchecked.clone(),
                        whose: Whose::REPORT.into(),
                        ..LeftOut::default()
                    },
                ));
                unchecked.len() - 1
            }
        };
        let (_, coded, left_out) = &mut unchecked[at];
        // The block's where a finding of the reason's carries an estimate
        // that it declines, as `left_out_problems` derives it.
        if findings.iter().any(|f| {
            f.unchecked == finding.unchecked
                && !f.estimate.is_empty()
                && row.declined.contains(f.estimate.as_bytes())
        }) {
            left_out.whose = Whose::BLOCK.into();
        }
        let quantity = code(&finding.quantity);
        if !coded.contains(&quantity) {
            coded.push(quantity);
            left_out.what.push(finding.quantity.clone());
        }
    }
    for (why, coded, left_out) in unchecked {
        sentences.push(sentence(
            format!("{} unchecked: {why}", and(&coded)),
            left_out,
        ));
    }
    if part != "supply" {
        let no_operating_point = if part == "transients" {
            ""
        } else {
            report.no_operating_point.as_str()
        };
        sentences.extend(refusals(no_operating_point, &report.no_activity));
    }
    // Rated on what a figure holds: unlisted where none does, as the PDK
    // gives none; Unchecked where the block declines an estimate that held
    // some of it, as it leaves that part out.
    let declined = held_by
        .iter()
        .any(|(name, _)| row.declined.contains(name.as_bytes()));
    let rating = if held_findings.iter().any(|f| f.over) || !report.stale_forward_bias.is_empty() {
        Rating::NOT_OK
    } else if declined {
        Rating::UNCHECKED
    } else if !held_findings.is_empty() || !met.is_empty() || !stated.is_empty() {
        Rating::OK
    } else {
        UNLISTED
    };
    // An estimate's items that the block's own figure for their class's
    // transients holds meet that figure, not the estimate's.
    let own_held: HashSet<&str> = met
        .iter()
        .filter(|f| !f.estimate.is_empty())
        .map(|f| f.estimate.as_str())
        .collect();
    if rating == Rating::NOT_OK {
        for (_, coded, e) in &held_estimates {
            if short.contains(e.estimate.as_str()) {
                continue;
            }
            let mut met = meeting(e, coded, "item");
            if own_held.contains(e.estimate.as_str()) {
                met.words += ", or, in transients, the block's own figure";
            }
            sentences.push(met);
        }
    }
    Ok(made(
        Line {
            checked_by: checked.into(),
            ..line(&name, &by, sentences, rating)
        },
        rating,
    ))
}

/// Each item's worst finding, as the test holds the item by it
/// (`voltages_reading::judged`), of the row's items, which are the report's
/// findings in its order: the first of a name, or one over its figure where
/// the first isn't, or of a greater ratio, in the order of the names' first.
fn judged_items(items: &[Item]) -> Vec<&Item> {
    let mut judged: Vec<&Item> = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    for item in items {
        match index.get(item.item.as_str()) {
            None => {
                index.insert(&item.item, judged.len());
                judged.push(item);
            }
            Some(&at) => {
                let first = judged[at];
                let worse = if item.over != first.over {
                    item.over && !first.over
                } else {
                    item.ratio != first.ratio && item.ratio > first.ratio
                };
                if worse {
                    judged[at] = item;
                }
            }
        }
    }
    judged
}

/// The worst of a row's items, as its line names it, and the figure that
/// it is of (`_voltages_line`'s `held` and `_worst`): of each item its
/// worst finding, the first, or one over its figure where the first isn't,
/// or of a greater ratio (`voltages_reading::judged`, in the items' order,
/// which is the report's); of those that a figure holds, that neither the
/// block's statement nor its own figure for the class's transients
/// accepts, the worst ratio and the items at it (`worst`); and of them, one
/// figure in volts, or "their figures". The row's composer writes its worst
/// of it, and `inconsistent` derives it again of the items alone. Refused
/// where `worst` is.
pub fn worst_of_items(items: &[Item]) -> Result<Option<(Worst, Of)>, String> {
    let held: Vec<&Item> = judged_items(items)
        .into_iter()
        .filter(|i| {
            i.unchecked.is_empty()
                && i.limit != 0.0
                && i.accepted_by != FORWARD_BIAS
                && i.accepted_by != OWN_FIGURE
        })
        .collect();
    let found = worst(
        &held
            .iter()
            .map(|i| (i.item.as_str(), i.ratio, i.over))
            .collect::<Vec<_>>(),
    )?;
    Ok(found.map(|worst| {
        let limits = distinct(
            held.iter()
                .filter(|i| worst.items.contains(&i.item))
                .map(|i| i.limit),
        );
        let of = match limits.as_slice() {
            [limit] => Of::figure(format!("{} V", format_g(*limit)), *limit, VOLTS),
            _ => Of::words("their figures"),
        };
        (worst, of)
    }))
}

/// What checked a row, in words, of its structure, as `voltages_line`
/// begins its "What checked it": the figures' sources and their kind, what
/// it measured, and the hooks and the conditions that it read.
fn evidence_of(by: &CheckedBy) -> String {
    let sources: Vec<&str> = by.sources.iter().map(|s| s.words.as_str()).collect();
    let mut words = if sources.is_empty() {
        String::new()
    } else {
        format!("{} ({})", sources.join("; "), by.kind)
    };
    let mut evidence = by.measured.clone();
    let hooks = hooks(&by.states, &by.activities, &mut CheckedBy::default());
    if !hooks.is_empty() {
        evidence = format!("{evidence} at {hooks}, at {}", by.conditions);
    }
    if !evidence.is_empty() {
        words = if words.is_empty() {
            evidence
        } else {
            format!("{words}: {evidence}")
        };
    }
    words
}

/// What is inconsistent in a voltage row's structure, beside what
/// `gate::consistent` holds of every line: its check its part's; what
/// checked it beginning with its sources, their kind, what it measured, and
/// the hooks and the conditions that it read, as its structure says them
/// (`evidence_of`); the junctions that the block states forward-biased, as
/// their acceptance names them; each estimate that what follows its rating
/// rests on among those that checked it; its items' figures, its worst,
/// what accepts each item, with its reason and bound (`items_problems`);
/// each clause of what follows its rating its kind's (`resting_problems`);
/// and what it leaves unchecked, and whose reason that is
/// (`left_out_problems`).
pub fn inconsistent(line: &Line) -> Vec<String> {
    let mut found = Vec::new();
    if line.check != format!("Voltages: {}", line.part) {
        found.push("its check isn't its part's".to_string());
    }
    if !line.by.starts_with(&evidence_of(&line.checked_by)) {
        found.push("what checked it isn't its structure's".to_string());
    }
    let stated = line.sentences.iter().any(|s| match &s.of {
        Some(Says::Acceptance(acceptance)) if acceptance.statement == FORWARD_BIAS => {
            let items: Vec<&str> = acceptance.items.iter().map(|i| i.item.as_str()).collect();
            s.words
                != format!(
                    "{} stated forward-biased, marked and ringed",
                    named(&items, 3)
                )
        }
        _ => false,
    });
    if stated {
        found.push("its stated junctions' words aren't their acceptance's".to_string());
    }
    let checked: HashSet<&str> = line
        .checked_by
        .estimates
        .iter()
        .map(|e| e.estimate.as_str())
        .collect();
    if line
        .rests_on
        .iter()
        .any(|r| !r.estimate.is_empty() && !checked.contains(r.estimate.as_str()))
    {
        found.push("what follows its rating names an estimate that didn't check it".to_string());
    }
    found.extend(items_problems(line));
    found.extend(resting_problems(line));
    found.extend(left_out_problems(line));
    found
}

/// A bound as the check marks an item with it: the entry's, 0 of one that
/// states none or states 0 (`or_zero`).
fn marked_bound(at_most: Option<f64>) -> f64 {
    match at_most {
        Some(value) if value != 0.0 => value,
        _ => 0.0,
    }
}

/// Whether a line is composed of its findings, a row's that neither fails,
/// nor opts out, nor has nothing at risk.
fn composed(line: &Line) -> bool {
    line.checked_by.inventory.is_empty()
        && !line.sentences.iter().any(|s| match &s.of {
            Some(Says::Failure(_)) => true,
            Some(Says::LeftOut(left_out)) => left_out.what == [CHECK],
            _ => false,
        })
}

/// What is inconsistent in a row's items, which it builds of its report's
/// findings: each figure a most, in volts, held where it has one and no
/// reason it hasn't, and over it only where held and above it; its worst,
/// where the row is composed of its items, theirs as `worst_of_items`
/// derives it, every field; each item that an entry of the block's accepts,
/// its bound the entry's, to the bit, as the check marks it, and its reason
/// the acceptance's; and each that a statement or the block's own figure
/// accepts, with a reason and no bound.
fn items_problems(line: &Line) -> Vec<String> {
    let mut found = Vec::new();
    if line.items.iter().any(|i| i.least || i.unit != VOLTS) {
        found.push("an item's figure isn't a most in volts".to_string());
    }
    if line
        .items
        .iter()
        .any(|i| i.held != (i.unchecked.is_empty() && i.limit != 0.0))
    {
        found.push("an item is held where no figure holds it, or not where one does".to_string());
    }
    if line
        .items
        .iter()
        .any(|i| i.over && !(i.held && i.ratio > 1.0))
    {
        found.push("an item is over a figure that doesn't hold it, or within it".to_string());
    }
    let worsts: Vec<&WorstData> = line
        .sentences
        .iter()
        .filter_map(|s| match &s.of {
            Some(Says::Worst(worst)) => Some(worst.as_ref()),
            _ => None,
        })
        .collect();
    if composed(line) {
        let said = match worst_of_items(&line.items) {
            Ok(Some((worst, of))) => {
                worsts.len() == 1 && {
                    let w = worsts[0];
                    w.items == worst.items
                        && w.within == worst.within
                        && w.ratio.to_bits() == worst.value.to_bits()
                        && w.ratio_words == worst.top
                        && w.figure_words == of.words
                        && w.figure.to_bits() == of.figure.to_bits()
                        && w.unit == of.unit
                        && w.least == of.least
                }
            }
            Ok(None) => worsts.is_empty(),
            Err(_) => false,
        };
        if !said {
            found.push("its worst isn't its items'".to_string());
        }
    }
    let mut stated: BTreeSet<&str> = BTreeSet::new();
    for sentence in &line.sentences {
        let Some(Says::Acceptance(acceptance)) = &sentence.of else {
            continue;
        };
        let statement = acceptance.statement.as_str();
        for entry in &acceptance.items {
            // The items that it accepts: of a statement, its junction's, by
            // it; of an entry, those of another name by it, and its own
            // name's, by none.
            let (why, bound) = if statement == FORWARD_BIAS {
                stated.insert(&entry.item);
                (entry.why.as_str(), None)
            } else if statement == crate::accepts::KNOWN_VIOLATION {
                let bound = marked_bound(entry.at_most).to_bits();
                (acceptance.why.as_str(), Some(bound))
            } else {
                continue;
            };
            let marked = line.items.iter().filter(|i| {
                if statement == FORWARD_BIAS {
                    i.accepted_by == FORWARD_BIAS && i.item == entry.item
                } else {
                    i.accepted_by == entry.item
                        || (i.accepted_by.is_empty() && i.at_most.is_some() && i.item == entry.item)
                }
            });
            if marked
                .clone()
                .any(|i| i.accepted != why || i.at_most.map(f64::to_bits) != bound)
            {
                found.push(format!(
                    "an item that `{}` accepts isn't of its reason and bound",
                    entry.item
                ));
            }
            if statement == FORWARD_BIAS && marked.count() == 0 {
                found.push(format!(
                    "its stated junction `{}` isn't an item's of its reason",
                    entry.item
                ));
            }
        }
    }
    // Each item that a bound or another name's entry accepts is accepted by
    // an entry of the row's listing, of a row composed of its findings,
    // which says what it accepts: its own name's, or the one that
    // `accepted_by` names, whose bound the cross-check above holds.
    if composed(line) {
        let entries: BTreeSet<&str> = line
            .sentences
            .iter()
            .filter_map(|s| match &s.of {
                Some(Says::Acceptance(a)) if a.statement == crate::accepts::KNOWN_VIOLATION => {
                    Some(a)
                }
                _ => None,
            })
            .flat_map(|a| a.items.iter().map(|i| i.item.as_str()))
            .collect();
        for i in &line.items {
            let by = i.accepted_by.as_str();
            let entry = by != FORWARD_BIAS && by != OWN_FIGURE;
            if !entry || (by.is_empty() && i.at_most.is_none()) {
                continue;
            }
            let name = if by.is_empty() { i.item.as_str() } else { by };
            if !entries.contains(name) {
                found.push(format!(
                    "an item's bound is no entry's of the row, `{}`'s",
                    i.item
                ));
            }
        }
    }
    // Of each item its judged finding's, as the row names them.
    let accepted: BTreeSet<&str> = judged_items(&line.items)
        .into_iter()
        .filter(|i| i.accepted_by == FORWARD_BIAS)
        .map(|i| i.item.as_str())
        .collect();
    if composed(line) && accepted != stated {
        found.push("its stated junctions' items aren't their acceptance's".to_string());
    }
    // Each kind's shape: a reason only where something accepts it, the
    // source's, which may be empty, as a report may carry one though the
    // listings and the circuit's validation refuse it; a bound of an
    // entry's alone; and an item that meets the block's own figure no
    // longer over it.
    if line.items.iter().any(|i| {
        let by = i.accepted_by.as_str();
        let entry = by != FORWARD_BIAS && by != OWN_FIGURE;
        let accepted = !by.is_empty() || i.at_most.is_some();
        (!accepted && !i.accepted.is_empty())
            || (entry && !by.is_empty() && i.at_most.is_none())
            || (!entry && i.at_most.is_some())
            || (by == OWN_FIGURE && i.over)
    }) {
        found.push("an item's acceptance isn't of its kind".to_string());
    }
    found
}

/// What is inconsistent in what follows a row's rating: each clause's words
/// its kind's, of its estimate as that checked the row, "<holds> against
/// <its firmness>" of Ledare's figures (`AS_LEDARES`), "<holds> against the
/// block's own figure, in place of Ledare's estimate" of the block's
/// (`OVERRIDDEN`), and the block's own figures for its classes' transients.
fn resting_problems(line: &Line) -> Vec<String> {
    let mut found = Vec::new();
    for clause in &line.rests_on {
        let taken = |kind: held_estimate::Taken| {
            line.checked_by.estimates.iter().find(|e| {
                e.estimate == clause.estimate && e.holds == clause.holds && e.taken == kind
            })
        };
        let said = match clause.kind.as_known() {
            Some(resting::Kind::OWN_TRANSIENTS) => clause
                .estimate
                .is_empty()
                .then(|| OWN_TRANSIENTS.to_string()),
            Some(resting::Kind::AGAINST_ESTIMATE) => taken(held_estimate::Taken::AS_LEDARES)
                .map(|e| strip(&format!("{} against {}", clause.holds, e.firmness)).to_string()),
            Some(resting::Kind::AGAINST_OWN_FIGURE) => {
                taken(held_estimate::Taken::OVERRIDDEN).map(|_| {
                    strip(&format!(
                        "{} against the block's own figure, in place of Ledare's estimate",
                        clause.holds
                    ))
                    .to_string()
                })
            }
            _ => None,
        };
        if said.as_deref() != Some(clause.words.as_str()) {
            found.push(format!(
                "what follows its rating, `{}`, isn't its kind's",
                clause.words
            ));
        }
    }
    found
}

/// What is inconsistent in what a row leaves unchecked: each quantity that
/// no figure holds "<quantities> unchecked: <why>", the report's reason, or
/// the block's where an item of the reason carries an estimate that the
/// block declines, as what checked the row says it (`HeldEstimate`'s
/// `DECLINED`).
fn left_out_problems(line: &Line) -> Vec<String> {
    let mut found = Vec::new();
    for sentence in &line.sentences {
        let Some(Says::LeftOut(left_out)) = &sentence.of else {
            continue;
        };
        let whose = left_out.whose.as_known();
        // The spec's refusals are `gate::consistent`'s, and the check's
        // opt-out, of the check, `accepts::opted_out`'s.
        if whose == Some(Whose::SPEC) || left_out.what == [CHECK] {
            continue;
        }
        let coded: Vec<String> = left_out.what.iter().map(|q| code(q)).collect();
        if sentence.words != format!("{} unchecked: {}", and(&coded), left_out.why) {
            found.push("what it leaves unchecked isn't its structure's".to_string());
        }
        let declined: BTreeSet<&str> = line
            .checked_by
            .estimates
            .iter()
            .filter(|e| e.taken.as_known() == Some(held_estimate::Taken::DECLINED))
            .map(|e| e.estimate.as_str())
            .collect();
        let declined = line.items.iter().any(|i| {
            i.unchecked == left_out.why
                && !i.estimate.is_empty()
                && declined.contains(i.estimate.as_str())
        });
        let expected = if declined {
            Whose::BLOCK
        } else {
            Whose::REPORT
        };
        if whose != Some(expected) {
            found.push(format!("`{}` unchecked isn't {expected:?}'s", and(&coded)));
        }
    }
    found
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Figures by name, as the proto keeps them.
fn figures(found: &[(String, f64)]) -> Vec<Figure> {
    found
        .iter()
        .map(|(name, value)| Figure {
            name: name.clone(),
            value: *value,
            ..Figure::default()
        })
        .collect()
}
