// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lines of the DRC package's guideline deck, as table.py writes them
//! (proposals/done/signoff_table_in_rust.md, MR 4): one line per published ID,
//! but those that Ledare's checks judge, each by the package's title of
//! its outputs, rated by what the block states and declines, and, of the
//! guidelines that G13 answers, by its statements and the blockers that
//! its end-pad pass recorded (`_package_guidelines`); and what the matched
//! cuts' line says of the deck's findings outside its intent scope
//! (`lines`, `guidelines.scope`). Each finding is an item of its line, at
//! its places.
//!
//! The findings, their places, statements and blockers are the crate
//! `guidelines`', which the DRC test's binding calls, so that a line reads
//! them as the test does, and refuses where it raises, in its words.

use std::collections::{BTreeMap, BTreeSet};

use guidelines::{BLOCK, Decline, Finding, GENERATED, UNKNOWN, grouped, places};
use judge_config_rust_proto::ledare::DrcJudgeConfig;
use rules_rust_proto::drc::GuidelinePurpose;
use signoff_table_rust_proto::ledare::signoff::table::{
    Acceptance, Basis, CheckedBy, Family, Item, Line, Place, Purpose, Rating, Sentence,
};

use crate::relaxed::{counted, declined};
use crate::words::{and, join, line, note, purpose_name, sentence, single, words};
use drc_report_rust_proto::ledare::DrcReport;
use report_rust_proto::ledare::SignoffReport;

#[cfg(test)]
#[path = "deck_guidelines_tests.rs"]
mod tests;

/// The PDK's guideline IDs that the table reads (`DrcJudgeConfig.
/// package_guidelines`): those that Ledare's checks judge, the matched
/// cuts' among them, and those that G13 answers, of relaxed widths and of
/// end pads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Package {
    pub judged: BTreeSet<String>,
    pub matched: BTreeSet<String>,
    pub relaxed_widths: Vec<String>,
    pub end_pads: Vec<String>,
}

/// What the table reads of the guideline IDs of the DRC tool's judge
/// configuration (`lines`).
pub fn package_of(judge: &DrcJudgeConfig) -> Package {
    let Some(package) = judge.package_guidelines.as_option() else {
        return Package::default();
    };
    let matched: BTreeSet<String> = package
        .matched_cuts
        .iter()
        .map(|item| item.guideline.clone())
        .collect();
    let mut judged = matched.clone();
    judged.extend(package.redundant_cuts.iter().cloned());
    Package {
        judged,
        matched,
        relaxed_widths: package.relaxed_widths.clone(),
        end_pads: package.end_pads.clone(),
    }
}

/// What the matched cuts' line adds where the PDK's matched cuts' guideline
/// IDs, `matched`, are among the deck's outputs (`lines`): the intent's
/// scope, and the deck's findings of each outside it; None where none is.
/// Refused where `guidelines.scope` raises, of the report's guidelines.
pub fn intent_scope(
    report: &DrcReport,
    signoff: &SignoffReport,
    matched: &BTreeSet<String>,
) -> Result<Option<String>, String> {
    Ok(intent_scope_and_disagreements(report, signoff, matched)?.0)
}

/// Like [`intent_scope`], also returning any deck/Ledare disagreements from
/// `guidelines::scope` on the full unfiltered `signoff` report so the table
/// and view surface shared-cut reconciliation failures alongside the judge.
pub fn intent_scope_and_disagreements(
    report: &DrcReport,
    signoff: &SignoffReport,
    matched: &BTreeSet<String>,
) -> Result<(Option<String>, Vec<String>), String> {
    let ids: Vec<&str> = matched.iter().map(String::as_str).collect();
    let (outside, disagreements) = guidelines::scope(report, signoff, &ids)?;
    let scoped: BTreeSet<&str> = report
        .guidelines
        .iter()
        .map(|output| output.guideline.as_str())
        .filter(|id| matched.contains(*id))
        .collect();
    let scope = if scoped.is_empty() {
        None
    } else {
        let counts: Vec<String> = scoped
            .iter()
            .map(|name| {
                let count = outside
                    .iter()
                    .find(|(n, _)| n == name)
                    .map_or(0, |(_, count)| *count);
                format!("{name} {count}")
            })
            .collect();
        Some(format!(
            "Intent scope: matched devices' contacts and first vias, where resistance \
             variation matters to matching; guideline-deck findings outside it: {}",
            counts.join(", ")
        ))
    };
    Ok((scope, disagreements))
}

/// `line` with the matched cuts' intent scope after its result, where it is
/// the matched cuts' (`lines`): table.py's `_join` of its result and the
/// scope, the scope a sentence of its own. Dispatches on `line.key` so a
/// custom `PdkList` title on `matched_cuts` keeps its intent scope.
pub fn scoped(mut line: Line, scope: &str) -> Line {
    if line.key != "matched_cuts" {
        return line;
    }
    let result = join(&[line.result.as_str(), scope]);
    line.sentences.push(note(scope));
    line.joined = join(&words(&line.sentences)) == result;
    line.result = result;
    line
}

/// A finding as an item of its line, over as every finding is: its output,
/// each of its places, in the frame of the cell that KLayout gives it in,
/// the top cell's of `top` (`Place.frame`), and what drew its landing; and
/// what accepts it, `by`, why.
fn finding_item(finding: &Finding<'_>, by: &str, accepted: &str, top: &str) -> Item {
    let source = match finding.source {
        UNKNOWN => "unknown",
        GENERATED => "generated",
        BLOCK => "block",
        _ => "",
    };
    Item {
        item: finding.output.to_string(),
        detail: source.to_string(),
        over: true,
        accepted: accepted.to_string(),
        accepted_by: by.to_string(),
        places: finding
            .violation
            .places
            .iter()
            .map(|place| crate::drc::deck_place(place, top))
            .filter(|place| *place != Place::default())
            .collect(),
        ..Item::default()
    }
}

/// What accepts a finding that the block's decline of its guideline,
/// `decline`, alone may: the decline, where the block declines it.
fn declined_by(decline: Option<&str>) -> &'static str {
    if decline.is_some() {
        "guideline_decline"
    } else {
        ""
    }
}

/// `findings`' places in words (`guidelines.places`).
fn at(findings: &[Finding<'_>]) -> String {
    places(findings)
}

/// Counts by reason, sorted by reason, as table.py's `sorted(dict.items())`
/// gives them.
fn tally<'a>(whys: impl IntoIterator<Item = &'a str>) -> BTreeMap<&'a str, i64> {
    let mut counts = BTreeMap::new();
    for why in whys {
        *counts.entry(why).or_default() += 1;
    }
    counts
}

/// "s" where `count` isn't one.
fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

/// The guideline deck's outputs, one line per published ID, in the IDs'
/// order, but those that Ledare's checks judge, `package.judged`
/// (`_package_guidelines`): the findings of the guidelines that G13
/// answers, `package.relaxed_widths` and `package.end_pads`, read with
/// `signoff`, the block's sign-off report: its `least_widths` and
/// `no_end_pads` statements and the blockers that the end-pad pass
/// recorded, of which a `no_notch_fill` statement's show with its reason;
/// a block's decline, `accepted`, of any. Refused where the report's
/// guidelines are (`guidelines.grouped`), or a purpose that the enum
/// doesn't name.
pub fn package_guidelines(
    report: &DrcReport,
    accepted: &[Decline],
    package: &Package,
    signoff: Option<&SignoffReport>,
) -> Result<Vec<Line>, String> {
    let mut groups = grouped(report)?;
    groups.sort_by(|a, b| a.0.cmp(b.0));
    let mut found = Vec::new();
    for (name, findings) in groups {
        if package.judged.contains(name) {
            // Matched cuts and redundant cuts have Ledare judges whose
            // intent and block statements the raw deck cannot see.
            continue;
        }
        let outputs: Vec<_> = report
            .guidelines
            .iter()
            .filter(|output| output.guideline == name)
            .collect();
        let titles: BTreeSet<&str> = outputs
            .iter()
            .map(|output| output.title.as_str())
            .filter(|title| !title.is_empty())
            .collect();
        let descriptions: BTreeSet<&str> = outputs
            .iter()
            .map(|output| output.description.as_str())
            .filter(|description| !description.is_empty())
            .collect();
        let mut check = join(&titles.into_iter().collect::<Vec<_>>());
        if check.is_empty() {
            check = join(&descriptions.into_iter().collect::<Vec<_>>());
        }
        if check.is_empty() {
            check = name.to_string();
        }
        let mut names: BTreeSet<String> = BTreeSet::new();
        for output in &outputs {
            for purpose in &output.purposes {
                let known: GuidelinePurpose = purpose.as_known().ok_or_else(|| {
                    format!(
                        "Enum GuidelinePurpose has no name defined for value {}",
                        purpose.to_i32()
                    )
                })?;
                names.insert(purpose_name(known).to_string());
            }
        }
        let purposes: Vec<String> = names.into_iter().collect();
        let mut by = format!("The DRC package's guideline deck ({name})");
        if !purposes.is_empty() {
            by.push_str(&format!("; for {}", and(&purposes)));
        }
        let decline = declined(accepted, name);
        let checked = CheckedBy {
            deck_guideline: name.to_string(),
            purposes: purposes
                .iter()
                .map(|words| Purpose {
                    words: words.clone(),
                    ..Purpose::default()
                })
                .collect(),
            ..CheckedBy::default()
        };
        let lined = |made: Line, items: Vec<Item>| Line {
            family: Family::PACKAGE_GUIDELINE.into(),
            key: name.to_string(),
            basis: Basis::GUIDELINE.into(),
            checked_by: checked.clone().into(),
            items,
            ..made
        };
        if findings.is_empty() {
            found.push(lined(
                single(&check, &by, note("No findings"), Rating::OK),
                Vec::new(),
            ));
            continue;
        }
        let unexplained = decline.unwrap_or("");
        if package.relaxed_widths.iter().any(|id| id == name) && signoff.is_some() {
            let mut stated: Vec<&str> = Vec::new();
            let mut remaining: Vec<Finding<'_>> = Vec::new();
            let mut items = Vec::new();
            for finding in &findings {
                let why = guidelines::stated_width_why(finding, signoff);
                if why.is_empty() {
                    remaining.push(*finding);
                    items.push(finding_item(
                        finding,
                        declined_by(decline),
                        unexplained,
                        &report.cell,
                    ));
                } else {
                    stated.push(why);
                    items.push(finding_item(finding, "least_widths", why, &report.cell));
                }
            }
            let mut parts: Vec<Sentence> = tally(stated)
                .into_iter()
                .map(|(why, count)| counted("least_widths", count, why))
                .collect();
            if !remaining.is_empty() {
                let declined_words = match decline {
                    Some(why) => format!("; declined by the block: {why}"),
                    None => "; no block decline".to_string(),
                };
                parts.push(declining(
                    format!(
                        "{} finding(s) without a statement{declined_words}; at {}",
                        remaining.len(),
                        at(&remaining)
                    ),
                    decline,
                    remaining.len(),
                ));
            }
            found.push(lined(line(&check, &by, parts, Rating::NOT_FOLLOWED), items));
            continue;
        }
        if package.end_pads.iter().any(|id| id == name) {
            // Each finding's item, in the report's order, by what keeps
            // its end without a pad, as the sentences below count them.
            let items: Vec<Item> = findings
                .iter()
                .map(|finding| {
                    let stated = guidelines::stated_pad_why(finding, signoff);
                    let (by, why) = if !stated.is_empty() {
                        ("no_end_pads", stated)
                    } else if finding.source == GENERATED {
                        let fill = guidelines::stated_fill_why(finding, signoff);
                        let blocker = guidelines::measured_pad_blocker(finding, signoff);
                        if !fill.is_empty() {
                            ("no_notch_fill", fill)
                        } else if !blocker.is_empty() {
                            ("pad_blocker", blocker)
                        } else {
                            ("", "")
                        }
                    } else {
                        (declined_by(decline), unexplained)
                    };
                    finding_item(finding, by, why, &report.cell)
                })
                .collect();
            let mut stated: Vec<&str> = Vec::new();
            let mut remaining: Vec<Finding<'_>> = Vec::new();
            for finding in &findings {
                let why = guidelines::stated_pad_why(finding, signoff);
                if why.is_empty() {
                    remaining.push(*finding);
                } else {
                    stated.push(why);
                }
            }
            let mut parts: Vec<Sentence> = tally(stated)
                .into_iter()
                .map(|(why, count)| counted("no_end_pads", count, why))
                .collect();
            let generated: Vec<Finding<'_>> = remaining
                .iter()
                .filter(|f| f.source == GENERATED)
                .copied()
                .collect();
            let unknown = remaining.iter().filter(|f| f.source == UNKNOWN).count();
            let block = remaining.len() - generated.len() - unknown;
            if !generated.is_empty() {
                let mut unfilled: Vec<&str> = Vec::new();
                let mut measured: Vec<&str> = Vec::new();
                for finding in &generated {
                    let why = guidelines::stated_fill_why(finding, signoff);
                    if !why.is_empty() {
                        unfilled.push(why);
                        continue;
                    }
                    measured.push(guidelines::measured_pad_blocker(finding, signoff));
                }
                parts.extend(
                    tally(unfilled)
                        .into_iter()
                        .map(|(why, count)| counted("no_notch_fill", count, why)),
                );
                let measured = tally(measured);
                // What the end-pad pass measured at a landing, which
                // accepts its finding: an acceptance of their count.
                parts.extend(
                    measured
                        .iter()
                        .filter(|(reason, _)| !reason.is_empty())
                        .map(|(reason, count)| {
                            sentence(
                                blocker_words(*count, reason),
                                Acceptance {
                                    statement: "pad_blocker".to_string(),
                                    why: reason.to_string(),
                                    count: *count,
                                    ..Acceptance::default()
                                },
                            )
                        }),
                );
                if let Some(count) = measured.get("") {
                    let blockless: Vec<Finding<'_>> = generated
                        .iter()
                        .filter(|f| guidelines::measured_pad_blocker(f, signoff).is_empty())
                        .copied()
                        .collect();
                    parts.push(note(format!(
                        "{count} on generated landings with no recorded blocker, where \
                         Ledare's reading and the deck's differ: {}",
                        at(&blockless)
                    )));
                }
            }
            if unknown != 0 {
                let of: Vec<Finding<'_>> = remaining
                    .iter()
                    .filter(|f| f.source == UNKNOWN)
                    .copied()
                    .collect();
                parts.push(note(format!(
                    "{unknown} finding{} have untraceable landing provenance: {}",
                    plural(unknown),
                    at(&of)
                )));
            }
            if block != 0 {
                let of: Vec<Finding<'_>> = remaining
                    .iter()
                    .filter(|f| f.source == BLOCK)
                    .copied()
                    .collect();
                parts.push(note(format!(
                    "{block} finding{} on block-drawn landings: {}",
                    plural(block),
                    at(&of)
                )));
            }
            if let Some(why) = decline {
                parts.push(declining(
                    format!("Declined by the block: {why}"),
                    decline,
                    0,
                ));
            }
            found.push(lined(line(&check, &by, parts, Rating::NOT_FOLLOWED), items));
            continue;
        }
        let mut description = format!("{} finding{}", findings.len(), plural(findings.len()));
        if let Some(why) = decline {
            description.push_str(&format!("; declined by the block: {why}"));
            description.push_str(&format!("; at {}", at(&findings)));
        } else {
            description.push_str(&format!("; no block decline; at {}", at(&findings)));
        }
        let items = findings
            .iter()
            .map(|finding| finding_item(finding, declined_by(decline), unexplained, &report.cell))
            .collect();
        found.push(lined(
            single(
                &check,
                &by,
                declining(description, decline, findings.len()),
                Rating::NOT_FOLLOWED,
            ),
            items,
        ));
    }
    Ok(found)
}

/// The words of the blockers that the end-pad pass measured at `count`
/// generated landings, for `reason`.
pub fn blocker_words(count: i64, reason: &str) -> String {
    format!("{count} on generated landings left without a pad: {reason}")
}

/// A sentence of findings that the block declines, `decline`'s why, as an
/// acceptance of their `count`; a note where it declines none.
fn declining(words: String, decline: Option<&str>, count: usize) -> Sentence {
    match decline {
        Some(why) => sentence(
            words,
            Acceptance {
                statement: "guideline_decline".to_string(),
                why: why.to_string(),
                count: i64::try_from(count).unwrap_or(i64::MAX),
                ..Acceptance::default()
            },
        ),
        None => note(words),
    }
}
