// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lines of the hazards that the sign-off checks' action answers, as
//! table.py writes them (`signoff_line`, `_stated`, `_stated_enclosures`,
//! `_NONE_HELD`): the tap distance, the well bias, the tap contacts, the
//! contact coverage, the redundant and matched cuts, the device sizes and
//! every other hazard that the PDK answers by its figures or rules, not a
//! deck, whose check the sign-off report holds. A check that the PDK's list
//! leaves unimplemented, or that its descriptor doesn't answer, has its line
//! from the dispatcher (lines.rs, `slots`).
//!
//! A hazard's line is its test's verdict: the report of its hazard alone,
//! as the block takes Ledare's estimates there (`answers_reading`'s
//! `apply_taken`, which applies `as_taken`'s marks as answers_reading.py
//! replays them), judged by `signoff_problems`, as the sign-off test judges
//! it. A line that table.py's `lines` makes a guideline's gets its basis
//! and its purposes in the dispatcher's hazard loop, not here.

use std::collections::{HashMap, HashSet};

pub use answers_reading::Section;
use answers_reading::{
    InheritanceInputs, InheritedEntry, Items, Known, apply_inheritance, apply_taken, falls_short,
    signoff_problems_with_inheritance,
};
use buffa::Message;
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use listing::{Dict, Entry};
use pool_reading::first_upper;
use python_format::format_g;
use report_rust_proto::ledare::{SignoffFinding, SignoffReport, StatedSingleCuts};
use signoff_table_rust_proto::ledare::signoff::table::{
    Acceptance, AcceptedItem, Box as BoxNm, CheckedBy, Family, Figure, Inherited, Item, Line,
    Place, Rating, Resting, Sentence, estimate_note, held_estimate, resting, sentence::Of as Says,
};

use crate::accepts::{
    ENTRIES, GUIDELINE_DECLINE, INHERITED, KNOWN_VIOLATION, listing_as, same_bound,
};
use crate::arguments::Block;
use crate::estimates::{declined, estimate, figure_of, given, held, rests_on, taken};
use crate::inputs::Listed;
use crate::relaxed::statement_name;
use crate::words::{
    and, code, failing, fails, line, natural, natural_set, note, python_min, qualified, ratio,
    sentence, single, title, unit,
};
use crate::worst::{Of, Worst, at_worst, limit_holds, worst};

#[cfg(test)]
#[path = "signoff_tests.rs"]
mod tests;

/// What a check's line says where it has no finding, by hazard, where that
/// means that it holds nothing rather than that nothing falls short: the
/// matched cuts' check finds the nearest item where none falls short, so it
/// has none where the cell has no matched device, the MOS capacitors' where
/// the circuit has no MOSFET wired as a capacitor, and the speed-critical
/// fanout's where the block states no net speed-critical (`_NONE_HELD`).
const NONE_HELD: [(&str, &str); 3] = [
    ("matched_cuts", "No matched devices"),
    ("mos_capacitor_area", "No MOSFET wired as a capacitor"),
    ("speed_critical_fanout", "No net stated speed-critical"),
];

/// The reader of the estimates that the sign-off checks hold, by its
/// `--estimate-reader` (`signoff_estimates_listing`).
const READER: &str = "signoff";

/// The redundant cuts' statement, by which a block states that its nets
/// keep single cuts.
const SINGLE_CUTS: &str = "redundant_cuts";

/// The matched cuts' statement, by which a block states that its matched
/// devices' cuts keep their layers' own least enclosures.
const NO_MATCHED_ENCLOSURES: &str = "no_matched_enclosures";

/// The kinds of a sign-off hazard's items (`Item.role`): a finding of its
/// check's, and a statement of the block's, of single cuts or of matched
/// cuts, which its `quantity` names.
pub const FINDING: &str = "finding";
pub const STATEMENT: &str = "statement";

/// The words of the redundant cuts' statements of a reason, `acceptance`:
/// "Accepts `inn: via1` (2) and `f1: via2` (1, at `via.E.f1+1`): <why>"
/// (`_stated`).
pub fn stated_words(acceptance: &Acceptance) -> String {
    let items: Vec<String> = acceptance
        .items
        .iter()
        .map(|item| {
            let at = if item.at.is_empty() {
                String::new()
            } else {
                let vias: Vec<String> = item.at.iter().map(|via| code(via)).collect();
                format!(", at {}", and(&vias))
            };
            format!("{} ({}{at})", code(&item.item), item.cuts)
        })
        .collect();
    format!("Accepts {}: {}", and(&items), acceptance.why)
}

/// Why the block accepts a statement's single cuts: the statement's, or, of
/// a block on a stick diagram or one that places such a block (`diagram`),
/// the exceptions file's entry's for the item, of `entries`, where it lists
/// it (`_stated`).
fn single_cut_reason(found: &StatedSingleCuts, entries: &Dict<Entry>, diagram: bool) -> String {
    match entries.get(&found.item) {
        Some(entry) if diagram => entry.why.clone(),
        _ => found.why.clone(),
    }
}

/// The redundant cuts' stated answers, the single cuts on nets that the
/// block states keep them, which it accepts, each with how many, and each
/// via that drew them where the statement names the vias: a sentence a
/// reason (`_stated`). The reason is the statement's, or, of a block on a
/// stick diagram or one that places such a block, its exceptions file's
/// entry's for the item (`Listed::diagram`).
pub fn stated(report: &SignoffReport, listed: &Listed) -> Vec<Sentence> {
    let entries = listed.entries(SINGLE_CUTS);
    let mut keyed: Vec<_> = report
        .stated
        .iter()
        .map(|found| (natural(&found.item), found))
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    let mut by_why: Vec<(String, Vec<AcceptedItem>)> = Vec::new();
    for (_, found) in keyed {
        let why = single_cut_reason(found, &entries, listed.diagram);
        let item = AcceptedItem {
            item: found.item.clone(),
            at_most: entries.get(&found.item).and_then(|entry| entry.at_most),
            cuts: i64::from(found.cuts),
            at: found.at.clone(),
            ..AcceptedItem::default()
        };
        match by_why.iter_mut().find(|(known, _)| *known == why) {
            Some((_, items)) => items.push(item),
            None => by_why.push((why, vec![item])),
        }
    }
    by_why
        .into_iter()
        .map(|(why, items)| {
            let acceptance = Acceptance {
                statement: SINGLE_CUTS.to_string(),
                why,
                items,
                ..Acceptance::default()
            };
            sentence(stated_words(&acceptance), acceptance)
        })
        .collect()
}

/// The words of a matched cuts' statement, `acceptance`, of one item:
/// "Accepts no_matched_enclosures of X1 (4 cuts of 2 devices): <why>"
/// (`_stated_enclosures`).
pub fn enclosures_words(acceptance: &Acceptance) -> String {
    let item = acceptance.items.first().cloned().unwrap_or_default();
    let of = if item.path.is_empty() {
        String::new()
    } else {
        format!(" of {}", item.path)
    };
    let devices = item.devices.len();
    format!(
        "Accepts {NO_MATCHED_ENCLOSURES}{of} ({} cut{} of {devices} device{}): {}",
        item.cuts,
        if item.cuts > 1 { "s" } else { "" },
        if devices > 1 { "s" } else { "" },
        acceptance.why
    )
}

/// The matched cuts' stated answers, the cuts of the matched devices that
/// the block states keep their layers' own least enclosures, which it
/// accepts: a sentence a statement that waives a cut, a placed block's with
/// its path, with how many cuts it waives of how many devices
/// (`_stated_enclosures`).
pub fn stated_enclosures(report: &SignoffReport) -> Vec<Sentence> {
    report
        .stated_matched_cuts
        .iter()
        .filter(|found| found.cuts != 0)
        .map(|found| {
            let acceptance = Acceptance {
                statement: NO_MATCHED_ENCLOSURES.to_string(),
                why: found.why.clone(),
                items: vec![AcceptedItem {
                    item: statement_name(&found.path),
                    cuts: i64::from(found.cuts),
                    path: found.path.clone(),
                    devices: found.devices.clone(),
                    ..AcceptedItem::default()
                }],
                ..Acceptance::default()
            };
            sentence(enclosures_words(&acceptance), acceptance)
        })
        .collect()
}

/// Parses a Bazel label (`//pkg:name`, `@@//pkg:name`, `@repo//pkg:name`, or
/// `//pkg`) into `(normalized_repo, package, target_name)`.
fn parse_bazel_label(label: &str) -> Option<(&str, &str, &str)> {
    let (raw_repo, rest) = label.split_once("//")?;
    let repo = match raw_repo {
        "" | "@" | "@@" => "",
        other => other.trim_start_matches('@'),
    };
    let (pkg, name) = match rest.split_once(':') {
        Some((pkg, name)) => (pkg, name),
        None => (rest, rest.rsplit('/').next()?),
    };
    if name.is_empty() {
        return None;
    }
    Some((repo, pkg, name))
}

/// Computes the POSIX relative path from `parent_label`'s sign-off table
/// (`<parent_pkg>/<parent_name>_signoff.md`) to `child_label`'s sign-off table
/// (`<child_pkg>/<child_name>_signoff.md`) when both reside in the same
/// repository; returns `""` otherwise.
pub fn inherited_table_link(parent_label: &str, child_label: &str) -> String {
    let Some((p_repo, p_pkg, _)) = parse_bazel_label(parent_label) else {
        return String::new();
    };
    let Some((c_repo, c_pkg, c_name)) = parse_bazel_label(child_label) else {
        return String::new();
    };
    if p_repo != c_repo {
        return String::new();
    }
    let p_segs: Vec<&str> = p_pkg.split('/').filter(|s| !s.is_empty()).collect();
    let c_segs: Vec<&str> = c_pkg.split('/').filter(|s| !s.is_empty()).collect();
    let common = p_segs
        .iter()
        .zip(&c_segs)
        .take_while(|(a, b)| a == b)
        .count();
    let mut parts: Vec<String> = Vec::new();
    for _ in common..p_segs.len() {
        parts.push("..".to_string());
    }
    for seg in &c_segs[common..] {
        parts.push((*seg).to_string());
    }
    parts.push(format!("{c_name}_signoff.md"));
    parts.join("/")
}

/// The words of a line's inheritance sentence, `inherited`, grouping all
/// placements of one direct child target into one sentence and linking that
/// child's sign-off table where `inherited.table` is set:
/// `"Inherits from [\`//blocks/inverter:inverter\`](../inverter/inverter_signoff.md) (X1, X2), as its own sign-off judges them: 2 findings"`.
pub fn inherited_words(inherited: &Inherited) -> String {
    let who = if inherited.table.is_empty() {
        code(&inherited.target)
    } else {
        format!("[{}]({})", code(&inherited.target), inherited.table)
    };
    let placements = match inherited.instances.len() {
        0 => String::new(),
        1..=3 => format!(" ({})", inherited.instances.join(", ")),
        n => format!(" ({n} placements)"),
    };
    let pronoun = if inherited.count == 1 { "it" } else { "them" };
    let findings = if inherited.count == 1 {
        "finding"
    } else {
        "findings"
    };
    format!(
        "Inherits from {who}{placements}, as its own sign-off judges {pronoun}: {} {findings}",
        inherited.count
    )
}

/// Each item of a hazard's line: its parent-owned findings, its inherited
/// findings, its parent-owned statements, and its inherited statements.
fn items(
    hazard: &str,
    findings: &[SignoffFinding],
    report: &SignoffReport,
    inherited: &[InheritedEntry],
    listed: &Listed,
    section: &dyn Fn(&str) -> Section,
) -> Vec<Item> {
    let entries = listed.entries(hazard);
    let mut found: Vec<Item> = findings
        .iter()
        .map(|f| {
            // A redundant cut's finding is a single cut that no statement
            // covers, which a listing accepts none of: the judge fails it
            // (`answers_reading::ProblemKind::UnstatedCuts`), so the item
            // names no acceptance, whatever entry lists it; the entry's
            // pin is its stated cuts', which their own item carries.
            let entry = if hazard == SINGLE_CUTS {
                None
            } else {
                entries.get(&f.item)
            };
            // One place of what the finding is of, its devices and its
            // nets, and where it is, as the report gives them: what a view
            // lights and the point that it marks are one place's, as the
            // point is where on them the finding is.
            let place = Place {
                devices: f.devices.clone(),
                nets: f.nets.clone(),
                x_um: f.x_um,
                y_um: f.y_um,
                ..Place::default()
            };
            let places = if place == Place::default() {
                Vec::new()
            } else {
                vec![place]
            };
            Item {
                item: f.item.clone(),
                role: FINDING.to_string(),
                held: limit_holds(f.limit),
                value: f.value,
                limit: f.limit,
                ratio: f.ratio,
                unit: f.unit.clone(),
                least: f.at_least,
                over: falls_short(f),
                state: f.state.clone(),
                condition: f.condition.clone(),
                accepted: entry.map(|e| e.why.clone()).unwrap_or_default(),
                accepted_by: entry
                    .map_or(String::new(), |_| section(&f.item).statement().to_string()),
                at_most: entry.and_then(|e| e.at_most),
                estimate: f.estimate.clone(),
                places,
                detail: f.context.clone(),
                ..Item::default()
            }
        })
        .collect();
    // Inherited findings: carry the child target and direct instance on `Place`,
    // marked accepted by `INHERITED`.
    for entry in inherited {
        if let InheritedEntry::Finding {
            instance,
            child,
            finding: f,
        } = entry
        {
            let place = Place {
                devices: f.devices.clone(),
                nets: f.nets.clone(),
                x_um: f.x_um,
                y_um: f.y_um,
                cell: instance.clone(),
                child: child.clone(),
                ..Place::default()
            };
            found.push(Item {
                item: f.item.clone(),
                role: FINDING.to_string(),
                held: limit_holds(f.limit),
                value: f.value,
                limit: f.limit,
                ratio: f.ratio,
                unit: f.unit.clone(),
                least: f.at_least,
                over: falls_short(f),
                state: f.state.clone(),
                condition: f.condition.clone(),
                accepted: String::new(),
                accepted_by: INHERITED.to_string(),
                at_most: None,
                estimate: f.estimate.clone(),
                places: vec![place],
                detail: f.context.clone(),
                ..Item::default()
            });
        }
    }
    // A statement's item: what it states, how many cuts, a shortfall that
    // the block states and accepts by it, with why and, of single cuts, the
    // count that its exceptions file pins and a box of each cut in the top
    // cell's frame, as the report gives them. A report that gives fewer
    // boxes than cuts composes them as they are, and the gate refuses it
    // (`problems`), since the check counts the cuts that it gives. A
    // matched cuts' statement that waives no cut accepts nothing, as its
    // line says none of it.
    if hazard == SINGLE_CUTS {
        let entries = listed.entries(SINGLE_CUTS);
        found.extend(report.stated.iter().map(|s| {
            Item {
                item: s.item.clone(),
                role: STATEMENT.to_string(),
                quantity: SINGLE_CUTS.to_string(),
                value: f64::from(s.cuts),
                over: true,
                accepted: single_cut_reason(s, &entries, listed.diagram),
                accepted_by: SINGLE_CUTS.to_string(),
                at_most: entries.get(&s.item).and_then(|e| e.at_most),
                detail: statement_detail(SINGLE_CUTS, s.cuts, 0),
                places: s
                    .singles
                    .iter()
                    .map(|r| Place {
                        box_nm: BoxNm {
                            x0: r.x0,
                            y0: r.y0,
                            x1: r.x1,
                            y1: r.y1,
                            ..BoxNm::default()
                        }
                        .into(),
                        ..Place::default()
                    })
                    .collect(),
                ..Item::default()
            }
        }));
        for entry in inherited {
            if let InheritedEntry::StatedSingleCuts { item, child, cuts } = entry {
                let count = i32::try_from(cuts.len()).unwrap_or(i32::MAX);
                found.push(Item {
                    item: item.clone(),
                    role: STATEMENT.to_string(),
                    quantity: SINGLE_CUTS.to_string(),
                    value: f64::from(count),
                    over: true,
                    accepted: String::new(),
                    accepted_by: INHERITED.to_string(),
                    at_most: None,
                    detail: statement_detail(SINGLE_CUTS, count, 0),
                    places: cuts
                        .iter()
                        .map(|(instance, r)| Place {
                            cell: instance.clone(),
                            child: child.clone(),
                            box_nm: BoxNm {
                                x0: r.x0,
                                y0: r.y0,
                                x1: r.x1,
                                y1: r.y1,
                                ..BoxNm::default()
                            }
                            .into(),
                            ..Place::default()
                        })
                        .collect(),
                    ..Item::default()
                });
            }
        }
    }
    if hazard == "matched_cuts" {
        found.extend(report.stated_matched_cuts.iter().map(|s| {
            let waives = s.cuts != 0;
            let place = Place {
                devices: s.devices.clone(),
                cell: s.path.clone(),
                ..Place::default()
            };
            Item {
                item: statement_name(&s.path),
                role: STATEMENT.to_string(),
                quantity: NO_MATCHED_ENCLOSURES.to_string(),
                value: f64::from(s.cuts),
                over: waives,
                accepted: if waives { s.why.clone() } else { String::new() },
                accepted_by: if waives {
                    NO_MATCHED_ENCLOSURES.to_string()
                } else {
                    String::new()
                },
                detail: statement_detail(NO_MATCHED_ENCLOSURES, s.cuts, s.devices.len()),
                places: if place == Place::default() {
                    Vec::new()
                } else {
                    vec![place]
                },
                ..Item::default()
            }
        }));
        for entry in inherited {
            if let InheritedEntry::StatedMatchedCuts {
                child,
                statement: s,
                ..
            } = entry
            {
                let place = Place {
                    devices: s.devices.clone(),
                    cell: s.path.clone(),
                    child: child.clone(),
                    ..Place::default()
                };
                found.push(Item {
                    item: statement_name(&s.path),
                    role: STATEMENT.to_string(),
                    quantity: NO_MATCHED_ENCLOSURES.to_string(),
                    value: f64::from(s.cuts),
                    over: true,
                    accepted: String::new(),
                    accepted_by: INHERITED.to_string(),
                    detail: statement_detail(NO_MATCHED_ENCLOSURES, s.cuts, s.devices.len()),
                    places: vec![place],
                    ..Item::default()
                });
            }
        }
    }
    found
}

/// A statement's item's detail: "2 single cuts", "4 cuts of 2 devices".
fn statement_detail(statement: &str, cuts: i32, devices: usize) -> String {
    if statement == SINGLE_CUTS {
        format!("{cuts} single cut{}", if cuts == 1 { "" } else { "s" })
    } else {
        format!("{cuts} cuts of {devices} devices")
    }
}

/// What of a finding its line's worst reads, of the report's finding or of
/// the line's item, so that the gate derives the worst from the items as
/// the line did from the findings.
struct Held<'a> {
    item: &'a str,
    value: f64,
    limit: f64,
    ratio: f64,
    unit: &'a str,
    least: bool,
    over: bool,
}

impl<'a> Held<'a> {
    fn of_finding(f: &'a SignoffFinding) -> Held<'a> {
        Held {
            item: &f.item,
            value: f.value,
            limit: f.limit,
            ratio: f.ratio,
            unit: &f.unit,
            least: f.at_least,
            over: falls_short(f),
        }
    }

    fn of_item(f: &'a Item) -> Held<'a> {
        Held {
            item: &f.item,
            value: f.value,
            limit: f.limit,
            ratio: f.ratio,
            unit: &f.unit,
            least: f.least,
            over: f.over,
        }
    }
}

/// The worst sentence of a hazard's findings, `found`, those that a figure
/// holds (`limit`): the most of their ratios, or, where a figure is a
/// least, the least of their values' ratios to it, against its figure, or
/// "their figures" where those at the worst have several (`signoff_line`);
/// and whether any is a least. Refused where table.py raises.
fn worst_part(found: &[Held<'_>]) -> Result<(Option<Sentence>, bool), String> {
    let measured: Vec<&Held<'_>> = found.iter().filter(|f| f.limit != 0.0).collect();
    let ratios: Vec<(&str, f64, bool)> =
        measured.iter().map(|f| (f.item, f.ratio, f.over)).collect();
    let mut at = worst(&ratios)?;
    let least: Vec<&&Held<'_>> = measured.iter().filter(|f| f.least).collect();
    if !least.is_empty() {
        // A least, the value's ratio to it, the worst the lowest.
        let value = python_min(least.iter().map(|f| f.value / f.limit))?;
        let top = ratio(value)?;
        let mut items = Vec::new();
        for f in &least {
            if ratio(f.value / f.limit)? == top {
                items.push(f.item.to_string());
            }
        }
        at = Some(Worst {
            top,
            value,
            items: natural_set(items),
            within: Vec::new(),
        });
    }
    let Some(at) = at else {
        return Ok((None, !least.is_empty()));
    };
    let mut limits_at: Vec<(f64, &str, bool)> = Vec::new();
    for f in measured
        .iter()
        .filter(|f| at.items.iter().any(|i| i == f.item))
    {
        let key = (f.limit, f.unit, f.least);
        // As a set of tuples keys them: a NaN apart from every other.
        if !limits_at.contains(&key) {
            limits_at.push(key);
        }
    }
    let of = match limits_at[..] {
        [(limit, of, at_least)] => {
            let words = format!("{} {}", format_g(limit), unit(of));
            if at_least {
                Of::least_figure(words, limit, of)
            } else {
                Of::figure(words, limit, of)
            }
        }
        _ if !least.is_empty() => Of::least_words("their figures"),
        _ => Of::words("their figures"),
    };
    Ok((Some(at_worst(&at, &of)), !least.is_empty()))
}

/// A hazard that a check of the sign-off checks' action answers by the PDK's
/// figures or rules, of `source`, a guideline where `guideline`, from the cell
/// and the circuit (`signoff_line`), each of whose items the exceptions file
/// lists in the part that `section` gives of its name, as the PDK's list gives
/// its basis (`Section::listed`), whose entry, `known_violation` or
/// `guideline_decline`, accepts it: its worst item against its figure, or what
/// breaks its rule, as the sign-off test holds them. Where the figure or the
/// rule is Ledare's estimate, which the report names, the rating is against it,
/// what checked the block is the estimate, and the block's decline or its own
/// figure is as its test takes it: declined, the line is Unchecked. Refused
/// where table.py raises, in Python's words and its order: what as the block
/// takes the estimates divides by nought, what the sign-off test's verdict
/// raises, a statement's or an item's natural order, a ratio, and what the
/// block lists.
pub fn signoff_line(
    hazard: &str,
    source: &str,
    guideline: bool,
    section: &dyn Fn(&str) -> Section,
    report: &SignoffReport,
    listed: &Listed,
    block: &Block,
) -> Result<Line, String> {
    signoff_line_with_inheritance(
        hazard,
        source,
        guideline,
        section,
        report,
        listed,
        block,
        &InheritanceInputs::default(),
    )
}

/// Like [`signoff_line`], applying the shared inheritance comparison against
/// `inheritance` after `apply_taken` so the table and view share the sign-off
/// test's exact ownership split and child-naming diagnostics.
#[allow(clippy::too_many_arguments)]
pub fn signoff_line_with_inheritance(
    hazard: &str,
    source: &str,
    guideline: bool,
    section: &dyn Fn(&str) -> Section,
    report: &SignoffReport,
    listed: &Listed,
    block: &Block,
    inheritance: &InheritanceInputs<'_>,
) -> Result<Line, String> {
    signoff_line_with_inheritance_and_problems(
        hazard,
        source,
        guideline,
        section,
        report,
        listed,
        block,
        inheritance,
        &[],
    )
}

/// Like [`signoff_line_with_inheritance`], appending `extra_problems` (such as
/// shared-cut deck reconciliation disagreements when `drc` is omitted from the
/// PDK's list) to the hazard's verdict problems.
#[allow(clippy::too_many_arguments)]
pub fn signoff_line_with_inheritance_and_problems(
    hazard: &str,
    source: &str,
    guideline: bool,
    section: &dyn Fn(&str) -> Section,
    report: &SignoffReport,
    listed: &Listed,
    block: &Block,
    inheritance: &InheritanceInputs<'_>,
    extra_problems: &[String],
) -> Result<Line, String> {
    let name = title(hazard)?;
    let (mut by, source) = qualified(source, guideline);
    let mut checked_by = CheckedBy {
        sources: vec![source],
        ..CheckedBy::default()
    };
    let raw_findings: Vec<SignoffFinding> = report
        .findings
        .iter()
        .filter(|f| f.hazard == hazard)
        .cloned()
        .collect();
    let estimated: Vec<EstimatedFigure> = report
        .estimated
        .iter()
        .filter(|e| e.hazard == hazard)
        .cloned()
        .collect();
    let entries = listed.entries(hazard);
    let mut one = SignoffReport {
        cell: report.cell.clone(),
        pdk: report.pdk.clone(),
        findings: raw_findings.clone(),
        errors: report
            .errors
            .iter()
            .filter(|e| e.hazard == hazard)
            .cloned()
            .collect(),
        checked: report
            .checked
            .iter()
            .filter(|c| c.as_str() == hazard)
            .cloned()
            .collect(),
        estimated: estimated.clone(),
        stated: if hazard == SINGLE_CUTS {
            report.stated.clone()
        } else {
            Vec::new()
        },
        stated_matched_cuts: if hazard == "matched_cuts" {
            report.stated_matched_cuts.clone()
        } else {
            Vec::new()
        },
        removed_fill: report.removed_fill.clone(),
        tested_children: report.tested_children.clone(),
        ..SignoffReport::default()
    };
    // Each estimate's figure, as its check held it, the last finding's.
    let mut limits: HashMap<&str, f64> = HashMap::new();
    for f in raw_findings.iter().filter(|f| !f.estimate.is_empty()) {
        limits.insert(&f.estimate, f.limit);
    }
    // What the block takes of the estimates of this hazard alone, on the
    // report's PDK, as its test takes it of the sign-off checks' every
    // hazard.
    let taken = taken(listed, block, READER, &report.pdk, hazard);
    let mut problems: Vec<String> = apply_taken(&mut one, &taken).map_err(|raised| raised.words)?;
    let outcome = apply_inheritance(&one, inheritance);
    let own_findings = &outcome.residual.findings;
    let mut all_findings: Vec<SignoffFinding> = own_findings.clone();
    for entry in &outcome.inherited_entries {
        if let InheritedEntry::Finding { finding, .. } = entry {
            all_findings.push((**finding).clone());
        }
    }
    let mut given_sentence = None;
    for found in &estimated {
        let words = estimate(found);
        if taken.overridden.contains(&found.estimate) && found.held != 0 {
            by = format!("The block's own figure, in place of {words}");
            let of = unit(all_findings.first().map_or("", |f| f.unit.as_str()));
            let figure = limits.get(found.estimate.as_str()).copied().unwrap_or(0.0);
            given_sentence = Some(given(found, &taken, &[("", figure)], of)?);
        } else {
            by = first_upper(&words);
        }
    }
    // The estimates of which an item (own or inherited) falls short, as the
    // block takes them.
    let short: HashSet<&str> = all_findings
        .iter()
        .filter(|f| !f.estimate.is_empty() && falls_short(f))
        .map(|f| f.estimate.as_str())
        .collect();
    let short: Vec<&str> = short.into_iter().collect();
    checked_by.estimates = estimated
        .iter()
        .map(|found| {
            let mut kept = held(found, "", &taken);
            if let Some(&value) = limits.get(found.estimate.as_str()) {
                kept.ledares = vec![Figure {
                    value,
                    ..Figure::default()
                }];
            }
            kept.unit = all_findings
                .iter()
                .find(|f| f.estimate == found.estimate)
                .map(|f| f.unit.clone())
                .unwrap_or_default();
            kept.short = short.contains(&found.estimate.as_str());
            kept
        })
        .collect();
    let mut known = Known::new();
    if !entries.is_empty() {
        let mut items = Items::new();
        for (item, entry) in &entries.items {
            items.set(item, (entry.why.clone(), entry.at_most));
        }
        known.set(hazard, items);
    }
    problems.extend(
        signoff_problems_with_inheritance(
            &outcome.residual,
            &known,
            &|_, item| section(item),
            &outcome,
        )
        .map_err(|raised| raised.words)?,
    );
    problems.extend(extra_problems.iter().cloned());
    let inherited_sentences: Vec<Sentence> = outcome
        .inherited_children
        .iter()
        .map(|child| {
            let inh = Inherited {
                target: child.target.clone(),
                instances: child.instances.clone(),
                count: child.count,
                table: inherited_table_link(&block.label, &child.target),
                ..Inherited::default()
            };
            sentence(inherited_words(&inh), inh)
        })
        .collect();
    let held_pairs: Vec<(&str, &EstimatedFigure)> = estimated.iter().map(|f| ("", f)).collect();
    let rests = |rating: Rating| rests_on(&held_pairs, &taken, rating, &short);
    let made = |line: Line, resting: (String, Vec<Resting>)| Line {
        family: Family::SIGNOFF.into(),
        key: hazard.to_string(),
        resting: resting.0,
        rests_on: resting.1,
        checked_by: checked_by.clone().into(),
        items: items(
            hazard,
            own_findings,
            &outcome.residual,
            &outcome.inherited_entries,
            listed,
            section,
        ),
        ..line
    };
    let none = (String::new(), Vec::new());
    if !problems.is_empty() {
        let built = if inherited_sentences.is_empty() {
            single(&name, &by, fails(&problems), Rating::NOT_OK)
        } else {
            let mut parts = vec![fails(&problems)];
            parts.extend(inherited_sentences);
            line(&name, &by, parts, Rating::NOT_OK)
        };
        return Ok(made(built, rests(Rating::NOT_OK)));
    }
    if !report.checked.iter().any(|checked| checked == hazard) {
        let problem = format!("the report says that {hazard} didn't run");
        let built = if inherited_sentences.is_empty() {
            failing(&name, &by, &[problem])
        } else {
            let mut parts = vec![fails(&[problem])];
            parts.extend(inherited_sentences);
            line(&name, &by, parts, Rating::NOT_OK)
        };
        return Ok(made(built, none));
    }
    if let Some(found) = estimated
        .iter()
        .find(|e| taken.declined.contains(&e.estimate))
    {
        let declined_sentence = declined(found, &taken)?;
        let built = if inherited_sentences.is_empty() {
            single(&name, &by, declined_sentence, Rating::UNCHECKED)
        } else {
            let mut parts = vec![declined_sentence];
            parts.extend(inherited_sentences);
            line(&name, &by, parts, Rating::UNCHECKED)
        };
        return Ok(made(built, none));
    }
    let own_stated = match hazard {
        SINGLE_CUTS => stated(&outcome.residual, listed),
        "matched_cuts" => stated_enclosures(&outcome.residual),
        _ => Vec::new(),
    };
    if all_findings.is_empty()
        && (!own_stated.is_empty() || !inherited_sentences.is_empty())
        && hazard == "matched_cuts"
    {
        // Every matched device's cuts that the check holds are waived (by the
        // block and/or inherited from children): Not OK.
        let mut parts = own_stated;
        parts.extend(inherited_sentences);
        return Ok(made(
            line(&name, &by, parts, Rating::NOT_OK),
            rests(Rating::NOT_OK),
        ));
    }
    if all_findings.is_empty() {
        if !own_stated.is_empty() || !inherited_sentences.is_empty() {
            // Stated single cuts (own and/or inherited): Not OK, as an
            // accepted shortfall is.
            let mut parts = vec![note("Every other connection holds two cuts")];
            parts.extend(own_stated);
            parts.extend(inherited_sentences);
            return Ok(made(
                line(&name, &by, parts, Rating::NOT_OK),
                rests(Rating::NOT_OK),
            ));
        }
        let lead = NONE_HELD
            .iter()
            .find(|(key, _)| *key == hazard)
            .map_or("None falls short", |(_, lead)| lead);
        let mut parts = vec![note(lead)];
        parts.extend(given_sentence);
        return Ok(made(line(&name, &by, parts, Rating::OK), rests(Rating::OK)));
    }
    let mut parts: Vec<Sentence> = Vec::new();
    let held: Vec<Held<'_>> = all_findings.iter().map(Held::of_finding).collect();
    let (at, least) = worst_part(&held)?;
    parts.extend(at);
    parts.extend(listing_as(
        hazard,
        listed,
        &HashMap::new(),
        least,
        &|item| section(item).statement(),
    )?);
    let any_stated = !own_stated.is_empty();
    let any_inherited = !inherited_sentences.is_empty();
    parts.extend(own_stated);
    parts.extend(inherited_sentences);
    parts.extend(given_sentence);
    let falling = all_findings.iter().any(falls_short);
    let rating = if falling || any_stated || any_inherited {
        Rating::NOT_OK
    } else {
        Rating::OK
    };
    Ok(made(line(&name, &by, parts, rating), rests(rating)))
}

/// Whether two figures are alike, a NaN alike with a NaN.
fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits()
}

/// Whether `names` are members of `item`, names joined by "/", each whole
/// and after the one before it. A name that holds a "/" is found as it is
/// where it stands between the item's own "/"s.
fn members_in_order(names: &[String], item: &str) -> bool {
    let mut from = 0;
    for name in names {
        let mut at = from;
        let end = loop {
            let Some(found) = item.get(at..).and_then(|rest| rest.find(name.as_str())) else {
                return false;
            };
            let (start, end) = (at + found, at + found + name.len());
            let whole = (start == 0 || item.as_bytes()[start - 1] == b'/')
                && (end == item.len() || item.as_bytes()[end] == b'/');
            if whole {
                break end;
            }
            // On to the next character, which a name may start at.
            at = start + item[start..].chars().next().map_or(1, char::len_utf8);
        };
        from = end;
    }
    true
}

/// What is inconsistent in the place of a sign-off finding's `item` on the
/// line of hazard `key`, of what its words or its other structure decide:
/// one place at most, of the finding's devices, its nets and its point
/// alone, each name given once; and, where it names a
/// device or a net, what its check names, as its item, its value or its
/// detail says it: the well bias's one net, a body's of its device, its
/// item, a second ring's of none; the device sizes', the butted taps', a
/// source's distance's, the tap distance's and the routing over resistors'
/// its device, its item, and no net; the matched cuts' its device, its
/// item's before ": " and its cut's layer, and no net; the MOS
/// capacitors' no more devices than its detail counts, which counts the
/// cells' dummies that it doesn't name, and no net; a
/// speed-critical net's one net and as many devices as its fanout; a
/// U-shaped diffusion's nets, joined by "/" its item, or its devices, not
/// both, each a member of its item in the item's order (the item also names
/// the dummies that a cell draws, which are no devices of the circuit);
/// every other hazard's none. A finding that names neither, as a report
/// before them gave, is held to nothing more, as the report decides what
/// it gives.
fn finding_place_problem(key: &str, item: &Item) -> Option<&'static str> {
    let inherited = item.accepted_by == INHERITED;
    let place = match item.places.as_slice() {
        [] if inherited => return Some("an inherited finding has no child place"),
        [] => return None,
        [place] => place,
        _ => return Some("a finding has more than one place"),
    };
    // Field by field, as a point of NaN is no copy's equal.
    let (devices, nets) = (place.devices.as_slice(), place.nets.as_slice());
    let others = if inherited {
        if place.cell.is_empty() || place.child.is_empty() {
            return Some("an inherited finding's place doesn't name its instance and child");
        }
        Place {
            devices: Vec::new(),
            nets: Vec::new(),
            x_um: None,
            y_um: None,
            cell: String::new(),
            child: String::new(),
            ..place.clone()
        }
    } else {
        Place {
            devices: Vec::new(),
            nets: Vec::new(),
            x_um: None,
            y_um: None,
            ..place.clone()
        }
    };
    let given = inherited
        || !devices.is_empty()
        || !nets.is_empty()
        || place.x_um.is_some()
        || place.y_um.is_some();
    if others != Place::default() || !given {
        return Some("a finding's place isn't its devices, its nets and its point");
    }
    let named_once = |names: &[String]| {
        let distinct: HashSet<&str> = names.iter().map(String::as_str).collect();
        distinct.len() == names.len() && !distinct.contains("")
    };
    if !named_once(&place.devices) || !named_once(&place.nets) {
        return Some("a finding's place names a device or a net twice, or none by its name");
    }
    if devices.is_empty() && nets.is_empty() {
        return None;
    }
    let its_item = || devices == [item.item.clone()];
    let held = match key {
        "well_bias" => nets.len() == 1 && (devices.is_empty() || its_item()),
        "device_sizes"
        | "butted_taps"
        | "source_tap_distance"
        | "tap_distance"
        | "routing_over_resistors" => nets.is_empty() && its_item(),
        "matched_cuts" => {
            let layer = match devices {
                [device] => item
                    .item
                    .strip_prefix(device.as_str())
                    .and_then(|rest| rest.strip_prefix(": ")),
                _ => None,
            };
            nets.is_empty() && layer.is_some_and(|layer| !layer.is_empty())
        }
        "mos_capacitor_area" => {
            let counted = item.detail.split(' ').next().and_then(|n| n.parse().ok());
            nets.is_empty() && counted.is_some_and(|n: usize| devices.len() <= n)
        }
        "speed_critical_fanout" => nets.len() == 1 && devices.len() as f64 == item.value,
        "u_shaped_diffusion" => {
            if devices.is_empty() {
                nets.join("/") == item.item
            } else {
                nets.is_empty() && members_in_order(devices, &item.item)
            }
        }
        _ => false,
    };
    (!held).then_some("a finding's devices and nets aren't what its check names")
}

/// What is inconsistent in a sign-off hazard's line, beside what every
/// line holds (gate.rs, `consistent`), of what its words or its other
/// structure decide:
///
/// - each item a finding (`FINDING`) or a statement (`STATEMENT`), which
///   its quantity names, accepted by an entry or by its statement alone;
/// - each finding's item: held where a figure holds it, over as its ratio
///   says (of a least at its figure exactly, either, as the report's
///   `may_equal` decides), nothing of a voltage's, and its place what its
///   check gives (`finding_place_problem`);
/// - each statement's item: its detail its count's, nothing measured, a
///   shortfall that its statement accepts where it waives a cut, of matched
///   cuts named by its cell (`statement_name`), of single cuts placed at as
///   many boxes as it has cuts, each a box in the top cell's frame alone;
/// - its worst, derived again from its items as `signoff_line` derives it
///   from the findings, words and structure; none on a line that fails or
///   that the block declines;
/// - each acceptance: a statement that the family writes; the exceptions
///   file's, a known violation's or a guideline's decline, naming its
///   items and counting none, each item that it names carrying its
///   statement, reason and bound, and each finding that carries a reason
///   named by one; a statement's, its
///   words, and its items the line's statements' with their counts,
///   reasons, bounds and devices, every statement accepted on a line that
///   neither fails nor is declined;
/// - what checked it: its source, or its last estimate's words, the
///   block's own figure only where the block overrides it (or declines it,
///   whose taking hides an override beside it), then at most the
///   guideline's purposes;
/// - each estimate: its unit, figure and shortfall its items', the block's
///   figure on its items where the block gives one; each clause of what
///   its rating rests on its estimate's words and taking, of a Not OK line
///   only an estimate that an item falls short of; and its notes, declined
///   or given, their words.
///
/// What only the report decides (a finding's value, state, condition,
/// estimate, context and point, which devices and nets it names, of the
/// circuit or the layout, and whether it names any, a single cut's box, a
/// least's `may_equal` at its figure) its tests hold instead.
pub fn problems(line: &Line) -> Vec<String> {
    let mut found = Vec::new();
    let mut say = |problem: &str| found.push(problem.to_string());
    let findings: Vec<&Item> = line.items.iter().filter(|i| i.role == FINDING).collect();
    for item in &line.items {
        if (item.role == FINDING) != item.quantity.is_empty()
            || !matches!(item.role.as_str(), FINDING | STATEMENT)
        {
            say("an item's role isn't a finding's or a statement's");
        }
        if !item.accepted_by.is_empty()
            && !ENTRIES.contains(&item.accepted_by.as_str())
            && item.accepted_by != item.quantity
            && item.accepted_by != INHERITED
        {
            say("an item is accepted by what its line doesn't state");
        }
        match item.quantity.as_str() {
            "" => {
                if item.held != limit_holds(item.limit) {
                    say("an item's held isn't its figure's");
                }
                let over = if item.limit == 0.0 {
                    item.over
                } else if item.least {
                    !(item.ratio > 1.0 && !item.over || item.ratio < 1.0 && item.over)
                } else {
                    item.over == (item.ratio > 1.0)
                };
                if !over {
                    say("an item's over isn't its ratio's");
                }
                if !item.unchecked.is_empty() || item.time_s.is_some() {
                    say("an item has what no sign-off finding gives");
                }
                if let Some(problem) = finding_place_problem(&line.key, item) {
                    say(problem);
                }
            }
            statement @ (SINGLE_CUTS | NO_MATCHED_ENCLOSURES) => {
                let devices = item.places.first().map_or(0, |p| p.devices.len());
                let cuts = item.value as i32;
                if f64::from(cuts) != item.value
                    || item.detail != statement_detail(statement, cuts, devices)
                {
                    say("a statement's detail isn't its count's");
                }
                if item.held || item.limit != 0.0 || item.ratio != 0.0 {
                    say("a statement's item has what a finding has");
                }
                // A statement is a shortfall that the block accepts by it (or
                // inherits from a child), of matched cuts where it waives one.
                let waives = statement == SINGLE_CUTS || item.value != 0.0;
                let inherited = item.accepted_by == INHERITED;
                let by_matches = if waives {
                    item.accepted_by == statement || inherited
                } else {
                    item.accepted_by.is_empty()
                };
                if item.over != waives || !by_matches {
                    say("a statement's item isn't the shortfall that it accepts");
                }
                // Single cuts' places are their cuts, a box of each in the
                // top cell's frame (plus instance and child when inherited).
                let cut = |place: &Place| {
                    place.box_nm.is_set()
                        && if inherited {
                            !place.cell.is_empty()
                                && !place.child.is_empty()
                                && *place
                                    == Place {
                                        box_nm: place.box_nm.clone(),
                                        cell: place.cell.clone(),
                                        child: place.child.clone(),
                                        ..Place::default()
                                    }
                        } else {
                            *place
                                == Place {
                                    box_nm: place.box_nm.clone(),
                                    ..Place::default()
                                }
                        }
                };
                let placed = match statement {
                    SINGLE_CUTS => {
                        usize::try_from(cuts).is_ok_and(|n| n == item.places.len())
                            && item.places.iter().all(cut)
                    }
                    _ => match item.places.as_slice() {
                        [place] => {
                            item.item == statement_name(&place.cell)
                                && if inherited {
                                    !place.cell.is_empty() && !place.child.is_empty()
                                } else {
                                    place.child.is_empty()
                                }
                        }
                        [] => !inherited && item.item == statement_name(""),
                        _ => false,
                    },
                };
                if !placed {
                    say(if statement == SINGLE_CUTS {
                        "a single cuts' statement's places aren't its cuts' boxes"
                    } else {
                        "a statement's place isn't its statement's"
                    });
                }
            }
            _ => say("an item's quantity is no statement's"),
        }
    }
    let failing = line
        .sentences
        .iter()
        .any(|s| matches!(s.of, Some(Says::Failure(_))));
    let declining = line.sentences.iter().any(|s| {
        matches!(&s.of, Some(Says::Estimate(note))
            if note.kind.as_known() == Some(estimate_note::Kind::DECLINED))
    });
    let held: Vec<Held<'_>> = findings.iter().map(|item| Held::of_item(item)).collect();
    let derived = if failing || declining {
        Ok(None)
    } else {
        worst_part(&held).map(|(at, _)| at)
    };
    let worst_said = line
        .sentences
        .iter()
        .find(|s| matches!(s.of, Some(Says::Worst(_))));
    match derived {
        // By their bytes, so that a figure of NaN is its own copy's equal.
        Ok(at)
            if at.as_ref().map(Message::encode_to_vec)
                == worst_said.map(Message::encode_to_vec) => {}
        Ok(_) => say("its worst isn't its items'"),
        Err(_) => say("its items' worst is refused"),
    }
    // Each parent-owned statement's item, as an acceptance takes it.
    let mut unaccepted: Vec<&Item> = line
        .items
        .iter()
        .filter(|i| {
            i.accepted_by != INHERITED
                && (i.quantity == SINGLE_CUTS
                    || i.quantity == NO_MATCHED_ENCLOSURES && i.value != 0.0)
        })
        .collect();
    let mut named: HashSet<&str> = HashSet::new();
    for sentence in &line.sentences {
        let Some(Says::Acceptance(acceptance)) = &sentence.of else {
            continue;
        };
        match acceptance.statement.as_str() {
            entry @ (KNOWN_VIOLATION | GUIDELINE_DECLINE) => {
                // A sign-off entry's acceptance names its items, as
                // `accepts_as` writes it, and counts none (`count == 0`),
                // unlike G13's and a guideline deck's declines, which count
                // their findings.
                if acceptance.items.is_empty() || acceptance.count != 0 {
                    say("an entry's acceptance doesn't name its items alone");
                }
                for accepted in &acceptance.items {
                    named.insert(&accepted.item);
                    let of: Vec<&Item> = line
                        .items
                        .iter()
                        .filter(|i| i.item == accepted.item && i.accepted_by != INHERITED)
                        .collect();
                    if of.is_empty() {
                        say("an acceptance names no item");
                    }
                    let carried = of.iter().all(|i| {
                        same_bound(i.at_most, accepted.at_most)
                            && (!i.quantity.is_empty()
                                || i.accepted == acceptance.why && i.accepted_by == entry)
                    });
                    if !carried {
                        say("an accepted item doesn't carry its acceptance's reason and bound");
                    }
                }
            }
            statement @ (SINGLE_CUTS | NO_MATCHED_ENCLOSURES) => {
                let words = if statement == SINGLE_CUTS {
                    stated_words(acceptance)
                } else {
                    enclosures_words(acceptance)
                };
                if words != sentence.words {
                    say("a statement's acceptance isn't its words");
                }
                for accepted in &acceptance.items {
                    let matches = |i: &&Item| {
                        i.quantity == statement
                            && i.value == accepted.cuts as f64
                            && i.accepted_by == statement
                            && i.accepted == acceptance.why
                            && same_bound(i.at_most, accepted.at_most)
                            && i.item == accepted.item
                            && (statement == SINGLE_CUTS || {
                                let place = i.places.first().cloned().unwrap_or_default();
                                place.cell == accepted.path && place.devices == accepted.devices
                            })
                    };
                    match unaccepted.iter().position(matches) {
                        Some(at) => {
                            unaccepted.remove(at);
                        }
                        None => say("a statement's acceptance isn't its items'"),
                    }
                }
            }
            _ => say("an acceptance's statement is none that the family writes"),
        }
    }
    if line
        .items
        .iter()
        .any(|i| i.accepted_by == INHERITED && crate::accepts::accepting(line, i).is_none())
    {
        say("an inherited item is named by no inheritance sentence");
    }
    if !failing && !declining {
        if !unaccepted.is_empty() {
            say("a statement's item isn't accepted");
        }
        if findings.iter().any(|i| {
            i.accepted_by != INHERITED
                && (!i.accepted_by.is_empty() || !i.accepted.is_empty() || i.at_most.is_some())
                && !named.contains(i.item.as_str())
        }) {
            say("an item's reason is named by no acceptance");
        }
    }
    let by = line.checked_by.as_option().cloned().unwrap_or_default();
    // What checked it, then at most a guideline's purposes.
    let follows = |base: &str| {
        line.by
            .strip_prefix(base)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with("; "))
    };
    match by.estimates.last() {
        None => match by.sources.as_slice() {
            [source] => {
                let base = qualified(&source.words, source.guideline).0;
                if !base.is_empty() && !follows(&base) {
                    say("what checked it isn't its source");
                }
            }
            _ => say("it names no one source"),
        },
        Some(last) => {
            let (figure, _) = figure_of(last);
            let words = estimate(&figure);
            let base = first_upper(&words);
            let own = format!("The block's own figure, in place of {words}");
            // The block's own figure where it overrides the estimate, which
            // a decline of it too hides in its taking (`HeldEstimate.taken`
            // says the decline), as `signoff_line` writes it of either.
            let overridden = matches!(
                last.taken.as_known(),
                Some(held_estimate::Taken::OVERRIDDEN | held_estimate::Taken::DECLINED)
            );
            if !(follows(&base) || overridden && follows(&own)) {
                say("what checked it isn't its estimate's");
            }
        }
    }
    let first_unit = findings.first().map_or("", |i| i.unit.as_str());
    for held in &by.estimates {
        let of: Vec<&&Item> = findings
            .iter()
            .filter(|i| i.estimate == held.estimate)
            .collect();
        if held.short != of.iter().any(|i| i.over) {
            say("an estimate's shortfall isn't its items'");
        }
        if held.unit != of.first().map_or("", |i| i.unit.as_str()) {
            say("an estimate's unit isn't its items'");
        }
        let taking = held.taken.as_known();
        if let (Some(held_estimate::Taken::AS_LEDARES), [figure], Some(last)) =
            (taking, held.ledares.as_slice(), of.last())
            && !same(figure.value, last.limit)
        {
            say("an estimate's figure isn't its items'");
        }
        if taking == Some(held_estimate::Taken::OVERRIDDEN)
            && let Some(own) = held.blocks.iter().find(|f| f.name.is_empty())
            && !of.iter().all(|i| same(i.limit, own.value))
        {
            say("the block's figure isn't on its items");
        }
    }
    let rated = line.rating.as_known();
    let not_ok = matches!(rated, Some(Rating::NOT_OK | Rating::NOT_FOLLOWED));
    for clause in &line.rests_on {
        let Some(held) = by.estimates.iter().find(|h| h.estimate == clause.estimate) else {
            say("a clause names no estimate that it held");
            continue;
        };
        let overridden = held.taken.as_known() == Some(held_estimate::Taken::OVERRIDDEN);
        let against = if overridden {
            "against the block's own figure, in place of the PDK package's estimate".to_string()
        } else {
            format!("against {}", held.firmness)
        };
        let kind = if overridden {
            resting::Kind::AGAINST_OWN_FIGURE
        } else {
            resting::Kind::AGAINST_ESTIMATE
        };
        if held.taken.as_known() == Some(held_estimate::Taken::DECLINED)
            || clause.words != crate::words::strip(&format!("{} {against}", clause.holds))
            || clause.kind.as_known() != Some(kind)
            || not_ok && !held.short
        {
            say("a clause isn't its estimate's");
        }
    }
    for sentence in &line.sentences {
        let Some(Says::Estimate(note)) = &sentence.of else {
            continue;
        };
        let Some(held) = by.estimates.iter().find(|h| h.estimate == note.estimate) else {
            say("a note names no estimate that it held");
            continue;
        };
        let (figure, taken) = figure_of(held);
        let said = match note.kind.as_known() {
            Some(estimate_note::Kind::DECLINED) => declined(&figure, &taken),
            Some(estimate_note::Kind::GIVEN) => {
                let ledares = held.ledares.first().map_or(0.0, |f| f.value);
                given(&figure, &taken, &[("", ledares)], unit(first_unit))
            }
            _ => Err(String::new()),
        };
        if !said.is_ok_and(|said| said.words == sentence.words) {
            say("a note isn't its estimate's");
        }
    }
    found
}
