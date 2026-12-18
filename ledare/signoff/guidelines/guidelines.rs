// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The package's guideline findings judged by what a block declines, as
//! guidelines.py judged them (proposals/done/layout_in_rust.md, step 16i): a
//! DRC report's findings by guideline ID (`grouped`), their output counts
//! (`output_counts`) and places (`places`); why a block keeps a finding's
//! least-width line or an end without a pad, as it states or G13's end-pad
//! pass measured (`stated_width_why`, `stated_pad_why`,
//! `measured_pad_blocker`, `stated_fill_why`, `classify_end_pad`,
//! `EndPadVerdict`, `unflagged_ends`); what is
//! wrong with a file of declines (`declines`); the matched cuts' markers
//! outside the check's intent (`scope`); and the verdict (`problems`). A
//! judge's crate (decisions/signoff.md, "No action's program contains
//! a test's judging code"), which the answers program links
//! (signoff/answers_tests); its binding went with guidelines.py, which gave
//! it (16i-15i).
//!
//! A str that a caller gives, a guideline ID, a finding's output, or a
//! file's path, is UTF-8, and so are the words that hold one.

use std::collections::{HashMap, HashSet};

use buffa::EnumValue;
use cell_rust_proto::ledare::Rect;
use drc_proto::drc::Place;
use exceptions_rust_proto::ledare::ExtractedGuideline;
use report_rust_proto::ledare::{EndPadFinding, StatedLeastWidth, StatedNoEndPad};
use rules_rust_proto::drc::RuleKind;

// The messages that the binding decodes, of crates that it doesn't name.
pub use cell_rust_proto::ledare::{EndPadStatus, RelaxedExplanation, RelaxedKind, shape::Source};
pub use drc_proto::drc::Violation;
pub use drc_report_rust_proto::ledare::DrcReport;
pub use exceptions_rust_proto::ledare::GuidelineDeclines;
pub use report_rust_proto::ledare::SignoffReport;

#[path = "inheritance.rs"]
pub mod inheritance;
#[path = "python_casing.rs"]
mod python_casing;

pub use inheritance::{
    CanonicalGeom, GuidelineChildBaseline, GuidelineInheritanceInputs, GuidelineInheritanceOutcome,
    InheritedChildSummary, InheritedG13, InheritedMarker, apply_placement_transform_rect,
    inherit_g13, inherit_guidelines, inv_transform_pt, is_unexplained_g13, natural_set,
    parse_and_canonicalize, parse_um_to_fm,
};

#[cfg(test)]
#[path = "guidelines_tests.rs"]
mod tests;

/// Returns the known, non-unspecified [`RelaxedKind`] of a wire enum value, or
/// `None` for `RELAXED_KIND_UNSPECIFIED` or unrecognized wire values.
pub(crate) fn known_relaxed_kind(kind: EnumValue<RelaxedKind>) -> Option<RelaxedKind> {
    match kind.as_known() {
        Some(RelaxedKind::RELAXED_KIND_UNSPECIFIED) | None => None,
        known => known,
    }
}

/// The `G13` decline output key for a known [`RelaxedKind`] and layer.
fn g13_output_key(kind: RelaxedKind, layer: &str) -> String {
    match kind {
        RelaxedKind::RELAXED_WIDTH => format!("G13_{layer}"),
        RelaxedKind::RELAXED_END_CAP => format!("G13_end_cap_{layer}"),
        RelaxedKind::RELAXED_ENCLOSURE => format!("G13_enclosure_{layer}"),
        RelaxedKind::RELAXED_SPACE => format!("G13_space_{layer}"),
        RelaxedKind::RELAXED_KIND_UNSPECIFIED => unreachable!("filtered by known_relaxed_kind"),
    }
}

/// G13's findings by kind (`G13Line.kind`), as a report counts them, in
/// their order.
pub const G13_KINDS: [(RelaxedKind, &str); 4] = [
    (
        RelaxedKind::RELAXED_WIDTH,
        "line(s) with room for the relaxed figure",
    ),
    (
        RelaxedKind::RELAXED_END_CAP,
        "gate end cap(s) with room for the relaxed figure",
    ),
    (
        RelaxedKind::RELAXED_ENCLOSURE,
        "cut enclosure(s) with room for the relaxed figure",
    ),
    (
        RelaxedKind::RELAXED_SPACE,
        "pair(s) of nets' metal nearer than the relaxed space",
    ),
];

/// One package guideline marker and its recorded landing's source
/// (`Finding`): its output's name, its violation, and its `Shape.Source`.
#[derive(Clone, Copy, Debug)]
pub struct Finding<'a> {
    pub output: &'a str,
    pub violation: &'a Violation,
    pub source: EnumValue<Source>,
}

/// Where a finding is in a report: its output's index among the report's
/// guidelines, its violation's among the output's, and its source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct At {
    pub output: usize,
    pub violation: usize,
    pub source: EnumValue<Source>,
}

/// The findings of each guideline ID that the report gives, in the order
/// that it first gives each, where each is (`grouped`); a ValueError's
/// words of an output that isn't a guideline's or names no ID, or of
/// origins that don't count the findings, or a count that doesn't.
pub fn grouped_at(report: &DrcReport) -> Result<Vec<(&str, Vec<At>)>, String> {
    let mut found: Vec<(&str, Vec<At>)> = Vec::new();
    let mut at: HashMap<&str, usize> = HashMap::new();
    let mut position = 0usize;
    for (o, output) in report.guidelines.iter().enumerate() {
        if output.kind.as_known() != Some(RuleKind::guideline) {
            return Err(format!("{} is not a guideline output", output.name));
        }
        if output.guideline.is_empty() {
            return Err(format!("{} names no guideline ID", output.name));
        }
        let k = *at.entry(output.guideline.as_str()).or_insert_with(|| {
            found.push((output.guideline.as_str(), Vec::new()));
            found.len() - 1
        });
        for v in 0..output.violations.len() {
            let Some(origin) = report.guideline_origins.get(position) else {
                return Err("guideline origins are shorter than findings".into());
            };
            found[k].1.push(At {
                output: o,
                violation: v,
                source: origin.source,
            });
            position += 1;
        }
    }
    if position != report.guideline_origins.len() {
        return Err("guideline origins are longer than findings".into());
    }
    if i64::try_from(position).ok() != Some(report.guideline_findings) {
        return Err("guideline count differs from its output markers".into());
    }
    Ok(found)
}

/// A finding where `at` says it is in `report`.
pub fn finding<'a>(report: &'a DrcReport, at: At) -> Finding<'a> {
    let output = &report.guidelines[at.output];
    Finding {
        output: output.name.as_str(),
        violation: &output.violations[at.violation],
        source: at.source,
    }
}

/// The findings of each guideline ID (`grouped_at`).
pub fn grouped(report: &DrcReport) -> Result<Vec<(&str, Vec<Finding<'_>>)>, String> {
    Ok(grouped_at(report)?
        .into_iter()
        .map(|(name, all)| {
            (
                name,
                all.into_iter().map(|at| finding(report, at)).collect(),
            )
        })
        .collect())
}

/// The number of markers of each output, in the order of each's first,
/// repeated places included (`output_counts`).
pub fn output_counts<'a>(findings: &[Finding<'a>]) -> Vec<(&'a str, i64)> {
    let mut counts: Vec<(&str, i64)> = Vec::new();
    for finding in findings {
        match counts.iter_mut().find(|(name, _)| *name == finding.output) {
            Some((_, count)) => *count += 1,
            None => counts.push((finding.output, 1)),
        }
    }
    counts
}

/// Each finding's output and typed place, for a reviewer, sorted
/// (`places`).
pub fn places(findings: &[Finding<'_>]) -> String {
    let mut all: Vec<String> = findings
        .iter()
        .flat_map(|finding| {
            finding.violation.places.iter().map(|place| {
                format!(
                    "{}: {} {} {}",
                    finding.output, place.cell, place.role, place.value
                )
            })
        })
        .collect();
    all.sort();
    all.join("; ")
}

/// What follows the last "Metal" of `name`, or all of it, as
/// `name.rsplit("Metal", 1)[-1]` gives it.
fn after_metal(name: &str) -> &str {
    name.rsplit_once("Metal").map_or(name, |(_, tail)| tail)
}

/// Why a DFM.2 marker's line keeps the least width, if stated
/// (`stated_width_why`): the reason of a stated line that the marker meets,
/// where each drawing whose least-width line meets it, a line that it drew
/// unstated among them, states a line that it meets; "" where none does.
pub fn stated_width_why<'a>(finding: &Finding<'_>, signoff: Option<&'a SignoffReport>) -> &'a str {
    let Some(signoff) = signoff else {
        return "";
    };
    let layer = format!("m{}", after_metal(finding.output));
    for place in &finding.violation.places {
        if place.bounds_nm.as_option().is_none() {
            continue;
        }
        let stated: Vec<&StatedLeastWidth> = signoff
            .stated_least_widths
            .iter()
            .filter(|line| meets(line, place, &layer))
            .collect();
        let scopes: HashSet<&str> = stated.iter().map(|line| line.scope.as_str()).collect();
        let unstated_beyond = signoff
            .unstated_least_widths
            .iter()
            .any(|line| meets(line, place, &layer) && !scopes.contains(line.scope.as_str()));
        if let Some(first) = stated.first()
            && !unstated_beyond
        {
            return &first.why;
        }
    }
    ""
}

/// A rect's corners, an unset one's zeros, as Python reads an unset field.
fn corners(rect: Option<&Rect>) -> (i64, i64, i64, i64) {
    rect.map_or((0, 0, 0, 0), |r| (r.x0, r.y0, r.x1, r.y1))
}

/// Whether `line`, of `layer`, shares area with a marker's `place`, in its
/// cell (`_meets`).
fn meets(line: &StatedLeastWidth, place: &Place, layer: &str) -> bool {
    let r = place.bounds_nm.as_option().cloned().unwrap_or_default();
    let (sx0, sy0, sx1, sy1) = corners(line.line.as_option());
    line.cell == place.cell
        && line.layer == layer
        && r.x0.max(sx0) < r.x1.min(sx1)
        && r.y0.max(sy0) < r.y1.min(sy1)
}

/// The conductor of a DMF.5 output: "DMF.5_Via1_Metal1"'s m1, and poly for
/// the contact's (`_pad_metal`).
fn pad_metal(finding: &Finding<'_>) -> String {
    if finding.output.contains("Metal") {
        format!("m{}", after_metal(finding.output))
    } else {
        "poly".to_string()
    }
}

/// Whether a DMF.5 marker stands on `cut` in `cell`, within a nanometre at
/// each edge (`_at_cut`).
fn at_cut(finding: &Finding<'_>, cell: &str, cut: Option<&Rect>) -> bool {
    let cut = corners(cut);
    finding.violation.places.iter().any(|place| {
        let Some(b) = place.bounds_nm.as_option() else {
            return false;
        };
        let near = |a: i64, b: i64| (i128::from(a) - i128::from(b)).abs() <= 1;
        place.cell == cell
            && near(b.x0, cut.0)
            && near(b.y0, cut.1)
            && near(b.x1, cut.2)
            && near(b.y1, cut.3)
    })
}

/// The characters that Python 3.12's Unicode, 15.0, has no lower case of,
/// and that Rust's, newer, has, by their ranges: Python's `str.lower`
/// leaves them as they are. python_lower_test.py holds the crate's lower
/// case of every code point to the interpreter's, so that an upgrade of
/// either that moves one fails there.
const UNLOWERED_IN_PYTHON: [(u32, u32); 9] = [
    (0x1C89, 0x1C89),
    (0xA7CB, 0xA7CC),
    (0xA7CE, 0xA7CE),
    (0xA7D2, 0xA7D2),
    (0xA7D4, 0xA7D4),
    (0xA7DA, 0xA7DA),
    (0xA7DC, 0xA7DC),
    (0x10D50, 0x10D65),
    (0x16EA0, 0x16EB8),
];

/// Code points from the first to the last.
pub type Range = (u32, u32);

/// Whether the code point `p` is of `ranges`, sorted.
fn within(ranges: &[(u32, u32)], p: u32) -> bool {
    let at = ranges.partition_point(|&(_, last)| last < p);
    ranges.get(at).is_some_and(|&(first, _)| first <= p)
}

/// The capital sigma, which Python lowers by its context.
const CAPITAL_SIGMA: u32 = 0x3A3;

/// Whether the capital sigma at `at` of `points` is final, as CPython's
/// `handle_capital_sigma` reads it: a cased character before it, past any
/// case-ignorable ones, and none after it, past any case-ignorable ones,
/// by Python 3.12's Unicode (python_casing.rs).
fn final_sigma(points: &[u32], at: usize) -> bool {
    let ignorable = |p: &&u32| within(&python_casing::CASE_IGNORABLE, **p);
    let cased = |p: &u32| within(&python_casing::CASED, *p);
    let before = points[..at].iter().rev().find(|p| !ignorable(p));
    let after = points[at + 1..].iter().find(|p| !ignorable(p));
    before.is_some_and(cased) && !after.is_some_and(cased)
}

/// `text` lower-cased as Python 3.12's `str.lower` lowers it: a capital
/// sigma final or not by its context (`final_sigma`), a character of
/// `UNLOWERED_IN_PYTHON` as it is, and each other character by Rust's
/// lower case of it alone, its full mapping, as Python's is.
pub fn python_lower(text: &str) -> String {
    let points: Vec<u32> = text.chars().map(u32::from).collect();
    let mut lowered = String::with_capacity(text.len());
    for (at, c) in text.chars().enumerate() {
        let p = u32::from(c);
        if p == CAPITAL_SIGMA {
            lowered.push(if final_sigma(&points, at) { 'ς' } else { 'σ' });
        } else if within(&UNLOWERED_IN_PYTHON, p) {
            lowered.push(c);
        } else {
            lowered.extend(c.to_lowercase());
        }
    }
    lowered
}

/// Python's Unicode properties by which it lowers a capital sigma, for
/// python_lower_test.py, which holds them to the interpreter's through
/// python_lower_probe.rs: the case-ignorable characters, and the cased
/// ones that aren't, by their ranges.
pub fn casing() -> (&'static [Range], &'static [Range]) {
    (&python_casing::CASE_IGNORABLE, &python_casing::CASED)
}

/// The cut layer of a DMF.5 output: "DMF.5_Via1_Metal1"'s via1, and the
/// contact's for "DMF.5_Contact_Poly2"; "" where it names none
/// (`_pad_cut`).
fn pad_cut(finding: &Finding<'_>) -> String {
    let parts: Vec<&str> = finding.output.split('_').collect();
    if parts.len() > 2 {
        python_lower(parts[1])
    } else {
        String::new()
    }
}

/// The `no_end_pads` statements at a DMF.5 marker's cut, of its layer, on
/// its metal, of whichever drawing drew the cut (`_stated_at`).
fn stated_at<'a>(finding: &Finding<'_>, signoff: &'a SignoffReport) -> Vec<&'a StatedNoEndPad> {
    let (layer, metal) = (pad_cut(finding), pad_metal(finding));
    signoff
        .stated_no_end_pads
        .iter()
        .filter(|stated| {
            let cut = stated.cut.as_option();
            stated.metal == metal
                && cut.map_or("", |c| c.layer.as_str()) == layer
                && at_cut(finding, &stated.cell, cut.and_then(|c| c.rect.as_option()))
        })
        .collect()
}

/// Whether `status` represents an end that has a pad (drawn or already covered
/// by existing metal). Unspecified and unrecognized wire values return `false`
/// so they fail closed as padless.
fn is_padded(status: EnumValue<EndPadStatus>) -> bool {
    matches!(
        status.as_known(),
        Some(EndPadStatus::END_PAD_DRAWN | EndPadStatus::END_PAD_ALREADY_COVERED)
    )
}

/// Why one padless end at a marker's cut went without a pad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EndReason<'a> {
    /// Covered by a `no_end_pads` statement (for every drawing landing there).
    StatedNoEndPads(&'a str),
    /// Kept out because a `no_notch_fill` statement declined the required fill.
    StatedNoNotchFill(&'a str),
    /// Stopped by a measured geometric or symmetry blocker.
    MeasuredBlocker(&'a str),
}

/// Each end at a DMF.5 marker's cut, of its layer, on its metal, that the
/// marker may be of, with its own [`EndReason`]; `None` where any padless end
/// has no recorded reason (`_end_reasons`).
fn end_reasons<'a>(
    finding: &Finding<'_>,
    signoff: &'a SignoffReport,
) -> Option<Vec<EndReason<'a>>> {
    let (layer, metal) = (pad_cut(finding), pad_metal(finding));
    let mut stated: HashMap<(&str, &str), &str> = HashMap::new();
    for s in stated_at(finding, signoff) {
        stated
            .entry((s.cell.as_str(), s.scope.as_str()))
            .or_insert(s.why.as_str());
    }
    // The ends by cell and direction, in the order first met: each with
    // the pass's outcomes and the drawings whose metal lands there.
    type End<'a> = ((&'a str, &'a str), Vec<&'a EndPadFinding>, HashSet<&'a str>);
    let mut ends: Vec<End<'a>> = Vec::new();
    let mut end_at: HashMap<(&str, &str), usize> = HashMap::new();
    let mut end = |key: (&'a str, &'a str), ends: &mut Vec<End<'a>>| -> usize {
        *end_at.entry(key).or_insert_with(|| {
            ends.push((key, Vec::new(), HashSet::new()));
            ends.len() - 1
        })
    };
    let here = |cell: &str, metal_of: &str, cut: Option<&cell_rust_proto::ledare::Shape>| {
        metal_of == metal
            && cut.map_or("", |c| c.layer.as_str()) == layer
            && at_cut(finding, cell, cut.and_then(|c| c.rect.as_option()))
    };
    for outcome in &signoff.end_pads {
        if here(&outcome.cell, &outcome.metal, outcome.cut.as_option()) {
            let k = end((&outcome.cell, &outcome.along), &mut ends);
            ends[k].1.push(outcome);
        }
    }
    for landing in &signoff.end_pad_landings {
        if here(&landing.cell, &landing.metal, landing.cut.as_option()) {
            let k = end((&landing.cell, &landing.along), &mut ends);
            ends[k].2.insert(&landing.scope);
        }
    }
    let mut found: Vec<EndReason<'a>> = Vec::new();
    for ((cell, _), outcomes, drawers) in &ends {
        if outcomes.iter().any(|o| is_padded(o.status)) {
            continue;
        }
        if let Some(reason) = outcomes.iter().find_map(|o| match o.status.as_known() {
            Some(EndPadStatus::END_PAD_STATED_NO_NOTCH_FILL) if !o.why.is_empty() => {
                Some(EndReason::StatedNoNotchFill(&o.why))
            }
            Some(EndPadStatus::END_PAD_BLOCKED) if !o.why.is_empty() => {
                Some(EndReason::MeasuredBlocker(&o.why))
            }
            _ => None,
        }) {
            found.push(reason);
            continue;
        }
        let mut own: HashMap<&str, &str> = HashMap::new();
        for o in outcomes.iter().filter(|o| {
            o.status.as_known() == Some(EndPadStatus::END_PAD_STATED_NO_END_PADS)
                && !o.why.is_empty()
        }) {
            own.insert(&o.scope, &o.why);
        }
        let mut by: Vec<&str> = if drawers.is_empty() {
            outcomes.iter().map(|o| o.scope.as_str()).collect()
        } else {
            drawers.iter().copied().collect()
        };
        by.sort_unstable();
        by.dedup();
        let whys: Vec<&str> = by
            .iter()
            .map(|d| match stated.get(&(*cell, *d)) {
                Some(why) if !why.is_empty() => why,
                _ => own.get(d).copied().unwrap_or(""),
            })
            .collect();
        let why = match whys.first() {
            Some(first) if whys.iter().all(|w| !w.is_empty()) => *first,
            _ => "",
        };
        if why.is_empty() {
            return None;
        }
        found.push(EndReason::StatedNoEndPads(why));
    }
    Some(found)
}

/// Extracts the covering `no_end_pads` reason when every padless end at the cut
/// is covered by a statement.
fn pad_why_from<'a>(reasons: &[EndReason<'a>]) -> Option<&'a str> {
    match reasons {
        [EndReason::StatedNoEndPads(why), rest @ ..]
            if rest
                .iter()
                .all(|r| matches!(r, EndReason::StatedNoEndPads(_))) =>
        {
            Some(why)
        }
        _ => None,
    }
}

/// Extracts the first `no_notch_fill` statement reason among padless ends.
fn fill_why_from<'a>(reasons: &[EndReason<'a>]) -> Option<&'a str> {
    reasons.iter().find_map(|r| match *r {
        EndReason::StatedNoNotchFill(why) => Some(why),
        _ => None,
    })
}

/// Extracts the first measured blocker reason among padless ends.
fn measured_blocker_from<'a>(reasons: &[EndReason<'a>]) -> Option<&'a str> {
    reasons.iter().find_map(|r| match *r {
        EndReason::MeasuredBlocker(why) => Some(why),
        _ => None,
    })
}

/// Why a DMF.5 marker's cut keeps its end without a pad, as a block's
/// `no_end_pads` statement says; "" where none covers each end that the
/// marker may be of (`stated_pad_why`).
pub fn stated_pad_why<'a>(finding: &Finding<'_>, signoff: Option<&'a SignoffReport>) -> &'a str {
    signoff
        .and_then(|s| end_reasons(finding, s))
        .and_then(|reasons| pad_why_from(&reasons))
        .unwrap_or("")
}

/// What G13's end-pad pass recorded as keeping a pad from a generated
/// DMF.5 marker's cut; "" where it recorded none, or where an end at the
/// cut says no reason of its own (`measured_pad_blocker`).
pub fn measured_pad_blocker<'a>(
    finding: &Finding<'_>,
    signoff: Option<&'a SignoffReport>,
) -> &'a str {
    signoff
        .and_then(|s| end_reasons(finding, s))
        .and_then(|reasons| measured_blocker_from(&reasons))
        .unwrap_or("")
}

/// Why a generated DMF.5 marker's cut keeps its end without a pad that
/// needs G13's same-net fill, as a block's `no_notch_fill` statement says;
/// "" where none keeps it out (`stated_fill_why`).
pub fn stated_fill_why<'a>(finding: &Finding<'_>, signoff: Option<&'a SignoffReport>) -> &'a str {
    signoff
        .and_then(|s| end_reasons(finding, s))
        .and_then(|reasons| fill_why_from(&reasons))
        .unwrap_or("")
}

/// How a `package.end_pads` (e.g. DMF.5) finding is classified against the
/// block's `SignoffReport` and landing provenance, shared identically by the
/// sign-off judge (`problems_with_inheritance`) and the sign-off table
/// (`deck_guidelines`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndPadVerdict<'a> {
    /// Every padless end at the cut is covered by a `no_end_pads` statement.
    StatedNoEndPads(&'a str),
    /// A generated landing whose padless end is kept out by a `no_notch_fill`
    /// statement (with a non-empty `why`).
    StatedNoNotchFill(&'a str),
    /// A generated landing whose padless end recorded a measured blocker.
    MeasuredBlocker(&'a str),
    /// A generated landing with no recorded blocker or statement (judge
    /// failure: Ledare's reading and the deck's differ).
    GeneratedUnexplained,
    /// A landing with untraceable (`Source::UNKNOWN`) or unrecognized wire
    /// `Shape.Source` provenance (judge failure; never accepted by a block
    /// decline).
    UnknownProvenance,
    /// A block-drawn landing without a covering `no_end_pads` statement
    /// (requires a block decline).
    BlockDrawn,
}

/// Classifies one `package.end_pads` marker once in the precedence shared by
/// the DRC judge and the sign-off table:
///
/// 1. A covering `no_end_pads` statement on every padless end (any `Source`).
/// 2. `Source::GENERATED`: a non-empty `no_notch_fill` statement reason, else
///    a measured blocker, else `GeneratedUnexplained`.
/// 3. `Source::BLOCK`: `BlockDrawn`.
/// 4. `Source::UNKNOWN` or any unrecognized wire enum value: `UnknownProvenance`.
pub fn classify_end_pad<'a>(
    finding: &Finding<'_>,
    signoff: Option<&'a SignoffReport>,
) -> EndPadVerdict<'a> {
    let reasons = signoff.and_then(|s| end_reasons(finding, s));
    if let Some(why) = reasons.as_deref().and_then(pad_why_from) {
        return EndPadVerdict::StatedNoEndPads(why);
    }
    match finding.source.as_known() {
        Some(Source::GENERATED) => {
            if let Some(reasons) = reasons.as_deref() {
                if let Some(why) = fill_why_from(reasons) {
                    return EndPadVerdict::StatedNoNotchFill(why);
                }
                if let Some(blocker) = measured_blocker_from(reasons) {
                    return EndPadVerdict::MeasuredBlocker(blocker);
                }
            }
            EndPadVerdict::GeneratedUnexplained
        }
        Some(Source::BLOCK) => EndPadVerdict::BlockDrawn,
        Some(Source::UNKNOWN) | None => EndPadVerdict::UnknownProvenance,
    }
}

/// The ends in `cell` that G13's end-pad pass left without a pad, but for
/// those that it found already covered, where `findings` have no marker
/// of the end's cut layer on its metal at its cut, by their indices in
/// `signoff.end_pads` (`unflagged_ends`).
pub fn unflagged_ends(findings: &[Finding<'_>], signoff: &SignoffReport, cell: &str) -> Vec<usize> {
    let flagged: Vec<(&Finding<'_>, String, String)> = findings
        .iter()
        .map(|f| (f, pad_cut(f), pad_metal(f)))
        .collect();
    signoff
        .end_pads
        .iter()
        .enumerate()
        .filter(|(_, outcome)| {
            let cut = outcome.cut.as_option();
            let cut_layer = cut.map_or("", |c| c.layer.as_str());
            let rect = cut.and_then(|c| c.rect.as_option());
            outcome.cell == cell
                && !is_padded(outcome.status)
                && !flagged.iter().any(|(finding, layer, metal)| {
                    layer == cut_layer && metal == &outcome.metal && at_cut(finding, cell, rect)
                })
        })
        .map(|(k, _)| k)
        .collect()
}

/// Each end that G13's end-pad pass left without a pad, for a reviewer:
/// its cut, metal, place and why (`_ends`).
fn ends(outcomes: &[&EndPadFinding]) -> String {
    outcomes
        .iter()
        .map(|o| {
            let cut = o.cut.as_option().cloned().unwrap_or_default();
            let (x0, y0, x1, y1) = corners(cut.rect.as_option());
            let along = if o.along.is_empty() {
                String::new()
            } else {
                format!(" along {}", o.along)
            };
            let by = if o.scope.is_empty() {
                String::new()
            } else {
                format!(" by {}", o.scope)
            };
            let why = match o.status.as_known() {
                Some(EndPadStatus::END_PAD_STATED_NO_END_PADS) => format!("no_end_pads, {}", o.why),
                Some(EndPadStatus::END_PAD_STATED_NO_NOTCH_FILL) => {
                    format!("no_notch_fill, {}", o.why)
                }
                Some(EndPadStatus::END_PAD_BLOCKED) => o.why.clone(),
                Some(EndPadStatus::END_PAD_DRAWN) => "drawn".to_string(),
                Some(EndPadStatus::END_PAD_ALREADY_COVERED) => "already covered".to_string(),
                Some(EndPadStatus::END_PAD_STATUS_UNSPECIFIED) | None => "unexplained".to_string(),
            };
            format!(
                "{} {} of {} on {} at ({x0}, {y0}, {x1}, {y1}) nm{along}{by}: {why}",
                o.cell, cut.layer, cut.net, o.metal
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// A guideline's decline: the counts of its outputs, in the file's order,
/// and why.
pub type Decline = (String, Vec<(String, i32)>, String);

/// Whether `text` is empty or Python's spaces alone: `not text.strip()`.
fn blank(text: &str) -> bool {
    text.chars().all(python_format::is_space)
}

/// The declines of a file of `GuidelineDeclines`, `path`'s, after those of
/// the files before it, `earlier`, by guideline ID (`listed_declines`): a
/// ValueError's words of a decline without an ID, why or outputs, or of an
/// ID declined already, or of an output without a name or a count of at
/// least 1, or named twice.
pub fn declines(
    path: &str,
    declines: &[ExtractedGuideline],
    earlier: &[&str],
) -> Result<Vec<Decline>, String> {
    let mut found: Vec<Decline> = Vec::new();
    for entry in declines {
        let name = &entry.guideline;
        if blank(name) || blank(&entry.why) || entry.outputs.is_empty() {
            return Err(format!(
                "invalid guideline decline in {path}: {}",
                ledare_literals::quoted(name)
            ));
        }
        if earlier.contains(&name.as_str()) || found.iter().any(|(n, _, _)| n == name) {
            return Err(format!("duplicate guideline decline: {name}"));
        }
        let mut counts: Vec<(String, i32)> = Vec::new();
        for output in &entry.outputs {
            let output_name = output.name.as_deref().unwrap_or("");
            let named_twice = counts.iter().any(|(n, _)| n == output_name);
            match (output.name.as_deref(), output.count) {
                (Some(n), Some(count)) if !n.is_empty() && count >= 1 && !named_twice => {
                    counts.push((n.to_owned(), count));
                }
                _ => {
                    return Err(format!(
                        "invalid guideline output count for {name} in {path}: {output_name}={}",
                        output.count.unwrap_or(0)
                    ));
                }
            }
        }
        found.push((name.clone(), counts, entry.why.clone()));
    }
    Ok(found)
}

/// The markers outside the matching intent, by guideline ID, and the
/// disagreements of the deck and the matched cuts' check.
pub type Scoped<'a> = (Vec<(&'a str, i64)>, Vec<String>);

/// A judged cut's key: its output and corners.
type CutKey<'a> = (&'a str, i64, i64, i64, i64);

/// The deck's markers outside the matching intent, by guideline ID, and
/// where the deck and the matched cuts' check disagree, of the IDs that
/// the matched cuts' check judges, `matched` (`scope`); a ValueError's
/// words of the report's guidelines (`grouped_at`).
pub fn scope<'a>(
    report: &'a DrcReport,
    signoff: &'a SignoffReport,
    matched: &[&str],
) -> Result<Scoped<'a>, String> {
    let mut judged: Vec<(
        CutKey<'a>,
        &'a report_rust_proto::ledare::MatchedCutJudgement,
    )> = Vec::new();
    let mut judged_at: HashMap<CutKey<'a>, usize> = HashMap::new();
    for item in &signoff.matched_cut_guidelines {
        let (x0, y0, x1, y1) = corners(item.cut.as_option());
        let key = (item.output.as_str(), x0, y0, x1, y1);
        match judged_at.get(&key) {
            Some(&k) => judged[k].1 = item,
            None => {
                judged_at.insert(key, judged.len());
                judged.push((key, item));
            }
        }
    }
    let mut deck: HashSet<CutKey<'a>> = HashSet::new();
    let mut outside: Vec<(&str, i64)> = Vec::new();
    let count = |name: &'a str, outside: &mut Vec<(&'a str, i64)>| match outside
        .iter_mut()
        .find(|(n, _)| *n == name)
    {
        Some((_, n)) => *n += 1,
        None => outside.push((name, 1)),
    };
    for (name, findings) in grouped(report)? {
        if !matched.contains(&name) {
            continue;
        }
        for finding in findings {
            for place in &finding.violation.places {
                let Some(rect) = place.bounds_nm.as_option() else {
                    count(name, &mut outside);
                    continue;
                };
                if place.cell != report.cell {
                    count(name, &mut outside);
                    continue;
                }
                let key = (name, rect.x0, rect.y0, rect.x1, rect.y1);
                if judged_at.contains_key(&key) {
                    deck.insert(key);
                } else {
                    count(name, &mut outside);
                }
            }
        }
    }
    let errors = judged
        .iter()
        .filter(|(key, item)| (item.enclosure_nm < item.required_nm) != deck.contains(key))
        .map(|(key, _)| {
            format!(
                "{} at ({}, {}) nm: deck and matched_cuts disagree",
                key.0, key.1, key.2
            )
        })
        .collect();
    Ok((outside, errors))
}

/// A dict of counts as Python writes it, `{'a': 1}`.
fn dict(counts: &[(&str, i64)]) -> String {
    let mut written = "{".to_string();
    for (k, (name, count)) in counts.iter().enumerate() {
        if k > 0 {
            written.push_str(", ");
        }
        written.push_str(&format!("{}: {count}", ledare_literals::quoted(name)));
    }
    written.push('}');
    written
}

/// Whether two dicts of counts are equal, as Python's `==` compares them.
fn same_counts(a: &[(&str, i64)], b: &[(&str, i64)]) -> bool {
    a.len() == b.len() && a.iter().all(|entry| b.contains(entry))
}

/// What the package guidelines that a test reads are: the guideline IDs
/// that Ledare's checks judge, `judged`, the matched cuts' among them,
/// `matched`, and those of relaxed widths and of end pads, as the PDK's
/// answer gives them.
#[derive(Clone, Copy, Debug, Default)]
pub struct Package<'a> {
    pub judged: &'a [&'a str],
    pub matched: &'a [&'a str],
    pub relaxed_widths: &'a [&'a str],
    pub end_pads: &'a [&'a str],
}

/// A block's decline of a guideline ID, with the counts of its outputs.
pub type Pinned<'a> = (&'a str, Vec<(&'a str, i64)>);

/// A block's declines by guideline ID.
pub type Accepted<'a> = [Pinned<'a>];

/// Verdict of [`problems_with_inheritance`]: the failure messages together
/// with the shared inheritance outcome (so the judge can print `"takes ..."`
/// lines from the exact same comparison).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProblemsOutcome {
    pub problems: Vec<String>,
    pub inheritance: GuidelineInheritanceOutcome,
}

/// Unaccepted findings, changed pins and obsolete declines, but of the
/// guideline IDs that Ledare's checks judge; and G13's findings that
/// nothing explains, or that differ from the block's decline of `G13`
/// (`problems`); a ValueError's words of the report's guidelines
/// (`grouped_at`).
pub fn problems(
    report: &DrcReport,
    accepted: &Accepted<'_>,
    package: Package<'_>,
    signoff: Option<&SignoffReport>,
) -> Result<Vec<String>, String> {
    Ok(problems_with_inheritance(
        report,
        accepted,
        package,
        signoff,
        &GuidelineInheritanceInputs::default(),
    )?
    .problems)
}

/// Like [`problems`], applying Rules 1–6 package-deck guideline and G13
/// inheritance from verified direct child baselines (`inheritance`) so the
/// parent pins only its own residual findings and stale declines of wholly-
/// inherited guidelines name their owning child target(s). Per Open Question 1,
/// unexplained `package.relaxed_widths` (`DFM.2`) and `package.end_pads`
/// (`DMF.5`) markers stay parent-owned, and full-evidence invariants (`scope`
/// disagreements, `unflagged_ends`, `DMF.5` `UNKNOWN` landings, and `DMF.5`
/// unexplained `GENERATED` landings) are never inherited.
pub fn problems_with_inheritance(
    report: &DrcReport,
    accepted: &Accepted<'_>,
    package: Package<'_>,
    signoff: Option<&SignoffReport>,
    inheritance_inputs: &GuidelineInheritanceInputs<'_>,
) -> Result<ProblemsOutcome, String> {
    let has = |all: &[&str], name: &str| all.contains(&name);
    let found_at = grouped_at(report)?;
    let inheritance = inherit_guidelines(report, signoff, package, inheritance_inputs);
    let found: Vec<(&str, Vec<(At, Finding<'_>)>)> = found_at
        .iter()
        .map(|(name, ats)| {
            (
                *name,
                ats.iter().map(|&at| (at, finding(report, at))).collect(),
            )
        })
        .collect();
    let groups: Vec<(&str, Vec<(At, Finding<'_>)>)> = found
        .iter()
        .map(|(name, findings)| {
            let kept = if has(package.relaxed_widths, name) {
                findings
                    .iter()
                    .filter(|(_, f)| stated_width_why(f, signoff).is_empty())
                    .copied()
                    .collect()
            } else {
                findings.clone()
            };
            (*name, kept)
        })
        .collect();
    let mut errors: Vec<String> = Vec::new();
    if let Some(signoff) = signoff {
        let (_, disagreements) = scope(report, signoff, package.matched)?;
        errors.extend(disagreements);
        let mut end_pads = package.end_pads.to_vec();
        end_pads.sort_unstable();
        for name in end_pads {
            let Some((_, findings)) = found.iter().find(|(n, _)| *n == name) else {
                continue;
            };
            let plain: Vec<Finding<'_>> = findings.iter().map(|(_, f)| *f).collect();
            let unflagged: Vec<&EndPadFinding> = unflagged_ends(&plain, signoff, &report.cell)
                .into_iter()
                .map(|k| &signoff.end_pads[k])
                .collect();
            if !unflagged.is_empty() {
                errors.push(format!(
                    "{name}: {} end(s) that G13's end-pad pass left without a pad, where the \
                     deck finds none, where Ledare's end-pad reading and the deck's differ: {}",
                    unflagged.len(),
                    ends(&unflagged)
                ));
            }
        }
    }
    let is_inherited = |at: At| {
        inheritance
            .inherited_markers
            .contains_key(&(at.output, at.violation))
    };
    let group = |name: &str| groups.iter().find(|(n, _)| *n == name);
    for (name, counts) in accepted {
        if *name == "G13" {
            // G13's check is Ledare's, its outputs no deck's; it is held
            // below.
            continue;
        }
        let mut findings: Vec<(At, Finding<'_>)> =
            group(name).map(|(_, f)| f.clone()).unwrap_or_default();
        if has(package.end_pads, name) {
            findings
                .retain(|(_, f)| matches!(classify_end_pad(f, signoff), EndPadVerdict::BlockDrawn));
        }
        findings.retain(|(at, _)| !is_inherited(*at));
        if findings.is_empty() || has(package.judged, name) {
            if !has(package.judged, name)
                && let Some(children) = inheritance.inherited_by_guideline.get(*name)
                && !children.is_empty()
            {
                let targets: Vec<String> = children.iter().map(|c| c.target.clone()).collect();
                errors.push(inheritance::stale_inherited_decline(name, &targets));
            } else {
                errors.push(format!("{name}: decline has no findings"));
            }
        }
        let outputs: HashSet<&str> = report
            .guidelines
            .iter()
            .filter(|output| output.guideline == *name)
            .map(|output| output.name.as_str())
            .collect();
        let mut named: Vec<&str> = counts.iter().map(|(output, _)| *output).collect();
        named.sort_unstable();
        for output in named {
            if !outputs.contains(output) {
                errors.push(format!("{output} is not an output of {name}"));
            }
        }
    }
    for (name, findings) in &groups {
        if findings.is_empty() || has(package.judged, name) {
            continue;
        }
        let mut findings: Vec<(At, Finding<'_>)> = findings.clone();
        if has(package.end_pads, name) {
            let mut block: Vec<(At, Finding<'_>)> = Vec::new();
            let mut unknown: Vec<Finding<'_>> = Vec::new();
            let mut generated_unexplained: Vec<Finding<'_>> = Vec::new();
            for (at, f) in findings {
                match classify_end_pad(&f, signoff) {
                    EndPadVerdict::StatedNoEndPads(_)
                    | EndPadVerdict::StatedNoNotchFill(_)
                    | EndPadVerdict::MeasuredBlocker(_) => {}
                    EndPadVerdict::GeneratedUnexplained => generated_unexplained.push(f),
                    EndPadVerdict::UnknownProvenance => unknown.push(f),
                    EndPadVerdict::BlockDrawn => block.push((at, f)),
                }
            }
            if !unknown.is_empty() {
                errors.push(format!(
                    "{name}: {} landing(s) have no recorded source: {}",
                    unknown.len(),
                    places(&unknown)
                ));
            }
            if !generated_unexplained.is_empty() {
                errors.push(format!(
                    "{name}: {} generated landing(s) with no recorded blocker, where Ledare's \
                     end-pad reading and the deck's differ: {}",
                    generated_unexplained.len(),
                    places(&generated_unexplained)
                ));
            }
            block.retain(|(at, _)| !is_inherited(*at));
            findings = block;
            if findings.is_empty() {
                continue;
            }
        } else {
            findings.retain(|(at, _)| !is_inherited(*at));
            if findings.is_empty() {
                continue;
            }
        }
        let plain: Vec<Finding<'_>> = findings.iter().map(|(_, f)| *f).collect();
        let counted = output_counts(&plain);
        match accepted.iter().find(|(n, _)| n == name) {
            None => errors.push(format!(
                "{name}: {} undeclined guideline finding(s): {}",
                plain.len(),
                places(&plain)
            )),
            Some((_, counts)) if !same_counts(&counted, counts) => errors.push(format!(
                "{name}: findings differ from the block's pinned output counts {}; found {} at {}",
                dict(counts),
                dict(&counted),
                places(&plain)
            )),
            Some(_) => {}
        }
    }
    if let Some(signoff) = signoff {
        let invalid_kind: Vec<String> = signoff
            .g13_lines
            .iter()
            .filter(|line| known_relaxed_kind(line.kind).is_none())
            .map(|line| {
                let (x0, y0, _, _) = corners(line.line.as_option());
                format!(
                    "{} {} {} at ({x0}, {y0}) nm (kind={})",
                    line.cell,
                    line.net,
                    line.layer,
                    line.kind.to_i32()
                )
            })
            .collect();
        if !invalid_kind.is_empty() {
            errors.push(format!(
                "G13: {} finding(s) have an unspecified or unrecognized kind: {}",
                invalid_kind.len(),
                invalid_kind.join("; ")
            ));
        }
        let unaccepted: Vec<(RelaxedKind, _)> = signoff
            .g13_lines
            .iter()
            .enumerate()
            .filter_map(|(idx, line)| {
                let kind = known_relaxed_kind(line.kind)?;
                (is_unexplained_g13(line) && !inheritance.inherited_g13.contains_key(&idx))
                    .then_some((kind, line))
            })
            .collect();
        let mut by_layer: Vec<(String, i64)> = Vec::new();
        for &(kind, line) in &unaccepted {
            let key = g13_output_key(kind, &line.layer);
            match by_layer.iter_mut().find(|(k, _)| *k == key) {
                Some((_, n)) => *n += 1,
                None => by_layer.push((key, 1)),
            }
        }
        let by_layer: Vec<(&str, i64)> = by_layer.iter().map(|(k, n)| (k.as_str(), *n)).collect();
        match accepted.iter().find(|(n, _)| *n == "G13") {
            None if !unaccepted.is_empty() => {
                for (kind, what) in G13_KINDS {
                    let found: Vec<_> = unaccepted
                        .iter()
                        .filter(|&&(k, _)| k == kind)
                        .map(|&(_, line)| line)
                        .collect();
                    if found.is_empty() {
                        continue;
                    }
                    let lines: Vec<String> = found
                        .iter()
                        .map(|line| {
                            let (x0, y0, _, _) = corners(line.line.as_option());
                            format!(
                                "{} {} {} at ({x0}, {y0}) nm",
                                line.cell, line.net, line.layer
                            )
                        })
                        .collect();
                    errors.push(format!(
                        "G13: {} {what} and no statement, recorded outcome or decline: {}",
                        found.len(),
                        lines.join("; ")
                    ));
                }
            }
            Some((_, _))
                if by_layer.is_empty() && !inheritance.inherited_g13_children.is_empty() =>
            {
                let targets: Vec<String> = inheritance
                    .inherited_g13_children
                    .iter()
                    .map(|c| c.target.clone())
                    .collect();
                errors.push(inheritance::stale_inherited_decline("G13", &targets));
            }
            Some((_, counts)) if !same_counts(&by_layer, counts) => errors.push(format!(
                "G13: findings differ from the block's pinned output counts {}; found {}",
                dict(counts),
                dict(&by_layer)
            )),
            _ => {}
        }
    } else if accepted.iter().any(|(n, _)| *n == "G13") {
        errors.push("G13: the geometric sign-off it needs has no report".to_string());
    }
    Ok(ProblemsOutcome {
        problems: errors,
        inheritance,
    })
}
