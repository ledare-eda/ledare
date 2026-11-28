//! The package's guideline findings judged by what a block declines, as
//! guidelines.py judged them (proposals/layout_in_rust.md, step 16i): a
//! DRC report's findings by guideline ID (`grouped`), their output counts
//! (`output_counts`) and places (`places`); why a block keeps a finding's
//! least-width line or an end without a pad, as it states or G13's end-pad
//! pass measured (`stated_width_why`, `stated_pad_why`,
//! `measured_pad_blocker`, `stated_fill_why`, `unflagged_ends`); what is
//! wrong with a file of declines (`declines`); the matched cuts' markers
//! outside the check's intent (`scope`); and the verdict (`problems`). A
//! judge's crate (decisions/verification.md, "No action's program contains
//! a test's judging code"), which the answers program links
//! (signoff/answers_tests); its binding went with guidelines.py, which gave
//! it (16i-15i).
//!
//! A str that a caller gives, a guideline ID, a finding's output, or a
//! file's path, is its code points (`listing::code_points`), and so are the
//! words that hold one; a report's strs are UTF-8, as protobuf holds them,
//! and their bytes are their code points too. Of either, bytes sort as
//! their code points do.

use std::collections::{HashMap, HashSet};

use cell_rust_proto::ledare::Rect;
use drc_proto::drc::Place;
use exceptions_rust_proto::ledare::ExtractedGuideline;
use listing::Bytes;
use report_rust_proto::ledare::{EndPadFinding, StatedLeastWidth, StatedNoEndPad};

// The messages that the binding decodes, of crates that it doesn't name.
pub use drc_proto::drc::Violation;
pub use drc_report_rust_proto::ledare::DrcReport;
pub use exceptions_rust_proto::ledare::GuidelineDeclines;
pub use report_rust_proto::ledare::SignoffReport;

#[path = "python_casing.rs"]
mod python_casing;

#[cfg(test)]
#[path = "guidelines_tests.rs"]
mod tests;

/// The blocker that G13's end-pad pass records where a block's
/// `no_notch_fill` statement keeps out a pad that needs a same-net fill.
pub const NO_NOTCH_FILL: &str = "no_notch_fill";
/// The blocker that it records where the metal there already covers the
/// pad: the end is padded.
pub const ALREADY_COVERED: &str = "already covered";

/// What explains a finding of G13's check of the finished cell
/// (`G13Line.statement`): a block's statement of its kind's minimum, or the
/// pass's recorded outcome.
pub const G13_EXPLAINED: [&str; 5] = [
    "least_widths",
    "least_end_caps",
    "least_enclosures",
    "least_spaces",
    "outcome",
];

/// G13's findings by kind (`G13Line.kind`), as a report counts them, in
/// their order.
pub const G13_KINDS: [(&str, &str); 4] = [
    ("", "line(s) with room for the relaxed figure"),
    (
        "end_cap",
        "gate end cap(s) with room for the relaxed figure",
    ),
    (
        "enclosure",
        "cut enclosure(s) with room for the relaxed figure",
    ),
    (
        "space",
        "pair(s) of nets' metal nearer than the relaxed space",
    ),
];

/// The `RuleKind` of a guideline (rules.proto's `guideline`).
const GUIDELINE: i32 = 1;

/// `Shape.Source`'s values (cell.proto).
pub const UNKNOWN: i64 = 0;
pub const GENERATED: i64 = 1;
pub const BLOCK: i64 = 2;

/// One package guideline marker and its recorded landing's source
/// (`Finding`): its output's name, its code points, its violation, and the
/// source, a `Shape.Source`'s number.
#[derive(Clone, Copy, Debug)]
pub struct Finding<'a> {
    pub output: &'a [u8],
    pub violation: &'a Violation,
    pub source: i64,
}

/// Where a finding is in a report: its output's index among the report's
/// guidelines, its violation's among the output's, and its source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct At {
    pub output: usize,
    pub violation: usize,
    pub source: i32,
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
        if output.kind.to_i32() != GUIDELINE {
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
                source: origin.source.to_i32(),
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
        output: output.name.as_bytes(),
        violation: &output.violations[at.violation],
        source: i64::from(at.source),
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
pub fn output_counts<'a>(findings: &[Finding<'a>]) -> Vec<(&'a [u8], i64)> {
    let mut counts: Vec<(&[u8], i64)> = Vec::new();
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
pub fn places(findings: &[Finding<'_>]) -> Bytes {
    let mut all: Vec<Bytes> = findings
        .iter()
        .flat_map(|finding| {
            finding.violation.places.iter().map(|place| {
                cat(&[
                    finding.output,
                    b": ",
                    place.cell.as_bytes(),
                    b" ",
                    place.role.as_bytes(),
                    b" ",
                    place.value.as_bytes(),
                ])
            })
        })
        .collect();
    all.sort();
    all.join(&b"; "[..])
}

/// Where `needle` is last in `haystack`.
fn rfind(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).rposition(|w| w == needle)
}

/// What follows the last "Metal" of `name`, or all of it, as
/// `name.rsplit("Metal", 1)[-1]` gives it.
fn after_metal(name: &[u8]) -> &[u8] {
    rfind(name, b"Metal").map_or(name, |at| &name[at + b"Metal".len()..])
}

/// Why a DFM.2 marker's line keeps the least width, if stated
/// (`stated_width_why`): the reason of a stated line that the marker meets,
/// where each drawing whose least-width line meets it, a line that it drew
/// unstated among them, states a line that it meets; "" where none does.
pub fn stated_width_why<'a>(finding: &Finding<'_>, signoff: Option<&'a SignoffReport>) -> &'a str {
    let Some(signoff) = signoff else {
        return "";
    };
    let layer = cat(&[b"m", after_metal(finding.output)]);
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
fn meets(line: &StatedLeastWidth, place: &Place, layer: &[u8]) -> bool {
    let r = place.bounds_nm.as_option().cloned().unwrap_or_default();
    let (sx0, sy0, sx1, sy1) = corners(line.line.as_option());
    line.cell == place.cell
        && line.layer.as_bytes() == layer
        && r.x0.max(sx0) < r.x1.min(sx1)
        && r.y0.max(sy0) < r.y1.min(sy1)
}

/// The conductor of a DMF.5 output: "DMF.5_Via1_Metal1"'s m1, and poly for
/// the contact's (`_pad_metal`).
fn pad_metal(finding: &Finding<'_>) -> Bytes {
    if rfind(finding.output, b"Metal").is_some() {
        cat(&[b"m", after_metal(finding.output)])
    } else {
        b"poly".to_vec()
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

/// The str of the code points `text` lower-cased as Python 3.12's
/// `str.lower` lowers it, its code points: a capital sigma final or not by
/// its context (`final_sigma`); a lone surrogate, which has no case, and a
/// character of `UNLOWERED_IN_PYTHON` as they are; and each other
/// character by Rust's lower case of it alone, its full mapping, as
/// Python's is.
pub fn python_lower(text: &[u8]) -> Bytes {
    let points = listing::code_points(text);
    let mut lowered = String::with_capacity(text.len());
    let mut bytes: Bytes = Vec::with_capacity(text.len());
    for (at, &p) in points.iter().enumerate() {
        match char::from_u32(p) {
            _ if p == CAPITAL_SIGMA => {
                lowered.push(if final_sigma(&points, at) { 'ς' } else { 'σ' });
            }
            Some(c) if within(&UNLOWERED_IN_PYTHON, p) => lowered.push(c),
            Some(c) => lowered.extend(c.to_lowercase()),
            None => {
                // A lone surrogate's three bytes, as surrogatepass writes
                // them.
                bytes.extend_from_slice(lowered.as_bytes());
                lowered.clear();
                bytes.extend([
                    0xE0 | (p >> 12) as u8,
                    0x80 | ((p >> 6) & 0x3F) as u8,
                    0x80 | (p & 0x3F) as u8,
                ]);
            }
        }
    }
    bytes.extend_from_slice(lowered.as_bytes());
    bytes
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
fn pad_cut(finding: &Finding<'_>) -> Bytes {
    let parts: Vec<&[u8]> = finding.output.split(|&b| b == b'_').collect();
    if parts.len() > 2 {
        python_lower(parts[1])
    } else {
        Vec::new()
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
            stated.metal.as_bytes() == metal
                && cut.map_or(&b""[..], |c| c.layer.as_bytes()) == layer
                && at_cut(finding, &stated.cell, cut.and_then(|c| c.rect.as_option()))
        })
        .collect()
}

/// An end at a marker's cut and its reason: whether a statement's, the
/// reason, and the outcome that it is of, if any.
type Reason<'a> = (bool, &'a str, Option<&'a EndPadFinding>);

/// Each end at a DMF.5 marker's cut, of its layer, on its metal, that the
/// marker may be of, with its own reason, whether a statement's and which;
/// None where an end says no reason (`_end_reasons`).
fn end_reasons<'a>(finding: &Finding<'_>, signoff: &'a SignoffReport) -> Option<Vec<Reason<'a>>> {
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
        metal_of.as_bytes() == metal
            && cut.map_or(&b""[..], |c| c.layer.as_bytes()) == layer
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
    let mut found: Vec<Reason<'a>> = Vec::new();
    for ((cell, _), outcomes, drawers) in &ends {
        if outcomes
            .iter()
            .any(|o| o.drawn || o.blocker == ALREADY_COVERED)
        {
            continue;
        }
        if let Some(blocker) = outcomes.iter().find(|o| !o.blocker.is_empty()) {
            found.push((false, &blocker.blocker, Some(blocker)));
            continue;
        }
        let mut own: HashMap<&str, &str> = HashMap::new();
        for o in outcomes.iter().filter(|o| !o.statement_why.is_empty()) {
            own.insert(&o.scope, &o.statement_why);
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
        found.push((true, why, outcomes.first().copied()));
    }
    Some(found)
}

/// Why a DMF.5 marker's cut keeps its end without a pad, as a block's
/// `no_end_pads` statement says; "" where none covers each end that the
/// marker may be of (`stated_pad_why`).
pub fn stated_pad_why<'a>(finding: &Finding<'_>, signoff: Option<&'a SignoffReport>) -> &'a str {
    let Some(signoff) = signoff else {
        return "";
    };
    match end_reasons(finding, signoff) {
        Some(reasons) if !reasons.is_empty() && reasons.iter().all(|(stated, _, _)| *stated) => {
            reasons[0].1
        }
        _ => "",
    }
}

/// What G13's end-pad pass recorded as keeping a pad from a generated
/// DMF.5 marker's cut; "" where it recorded none, or where an end at the
/// cut says no reason of its own (`measured_pad_blocker`).
pub fn measured_pad_blocker<'a>(
    finding: &Finding<'_>,
    signoff: Option<&'a SignoffReport>,
) -> &'a str {
    let Some(signoff) = signoff else {
        return "";
    };
    end_reasons(finding, signoff)
        .unwrap_or_default()
        .into_iter()
        .find(|(stated, _, _)| !stated)
        .map_or("", |(_, why, _)| why)
}

/// Why a generated DMF.5 marker's cut keeps its end without a pad that
/// needs G13's same-net fill, as a block's `no_notch_fill` statement says;
/// "" where none keeps it out (`stated_fill_why`).
pub fn stated_fill_why<'a>(finding: &Finding<'_>, signoff: Option<&'a SignoffReport>) -> &'a str {
    let Some(signoff) = signoff else {
        return "";
    };
    end_reasons(finding, signoff)
        .unwrap_or_default()
        .into_iter()
        .find_map(|(stated, why, outcome)| match outcome {
            Some(o) if !stated && why == NO_NOTCH_FILL => Some(o.statement_why.as_str()),
            _ => None,
        })
        .unwrap_or("")
}

/// The ends in `cell` that G13's end-pad pass left without a pad, but for
/// those that it found already covered, where `findings` have no marker
/// of the end's cut layer on its metal at its cut, by their indices in
/// `signoff.end_pads` (`unflagged_ends`).
pub fn unflagged_ends(findings: &[Finding<'_>], signoff: &SignoffReport, cell: &str) -> Vec<usize> {
    let flagged: Vec<(&Finding<'_>, Bytes, Bytes)> = findings
        .iter()
        .map(|f| (f, pad_cut(f), pad_metal(f)))
        .collect();
    signoff
        .end_pads
        .iter()
        .enumerate()
        .filter(|(_, outcome)| {
            let cut = outcome.cut.as_option();
            let cut_layer = cut.map_or(&b""[..], |c| c.layer.as_bytes());
            let rect = cut.and_then(|c| c.rect.as_option());
            outcome.cell == cell
                && !outcome.drawn
                && outcome.blocker != ALREADY_COVERED
                && !flagged.iter().any(|(finding, layer, metal)| {
                    layer.as_slice() == cut_layer
                        && metal.as_slice() == outcome.metal.as_bytes()
                        && at_cut(finding, cell, rect)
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
            let why = if o.blocker.is_empty() {
                format!("no_end_pads, {}", o.statement_why)
            } else {
                o.blocker.clone()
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

fn cat(parts: &[&[u8]]) -> Bytes {
    parts.concat()
}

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
    path: &[u8],
    declines: &[ExtractedGuideline],
    earlier: &[&str],
) -> Result<Vec<Decline>, Bytes> {
    let mut found: Vec<Decline> = Vec::new();
    for entry in declines {
        let name = &entry.guideline;
        if blank(name) || blank(&entry.why) || entry.outputs.is_empty() {
            return Err(cat(&[
                b"invalid guideline decline in ",
                path,
                b": ",
                listing::repr(name.as_bytes()).as_bytes(),
            ]));
        }
        if earlier.contains(&name.as_str()) || found.iter().any(|(n, _, _)| n == name) {
            return Err(format!("duplicate guideline decline: {name}").into_bytes());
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
                    return Err(cat(&[
                        format!("invalid guideline output count for {name} in ").as_bytes(),
                        path,
                        format!(": {output_name}={}", output.count.unwrap_or(0)).as_bytes(),
                    ]));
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
    matched: &[&[u8]],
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
        if !matched.contains(&name.as_bytes()) {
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

/// A dict of counts as Python writes it, `{'a': 1}`, its keys the code
/// points of strs.
fn dict(counts: &[(&[u8], i64)]) -> Bytes {
    let mut written = b"{".to_vec();
    for (k, (name, count)) in counts.iter().enumerate() {
        if k > 0 {
            written.extend_from_slice(b", ");
        }
        written.extend_from_slice(listing::repr(name).as_bytes());
        written.extend_from_slice(format!(": {count}").as_bytes());
    }
    written.push(b'}');
    written
}

/// Whether two dicts of counts are equal, as Python's `==` compares them.
fn same_counts(a: &[(&[u8], i64)], b: &[(&[u8], i64)]) -> bool {
    a.len() == b.len() && a.iter().all(|entry| b.contains(entry))
}

/// What the package guidelines that a test reads are: the guideline IDs
/// that Ledare's checks judge, `judged`, the matched cuts' among them,
/// `matched`, and those of relaxed widths and of end pads, each the code
/// points of a str, as the PDK's answer gives them.
#[derive(Clone, Copy, Debug, Default)]
pub struct Package<'a> {
    pub judged: &'a [&'a [u8]],
    pub matched: &'a [&'a [u8]],
    pub relaxed_widths: &'a [&'a [u8]],
    pub end_pads: &'a [&'a [u8]],
}

/// A block's decline of a guideline ID, with the counts of its outputs,
/// each the code points of a str.
pub type Pinned<'a> = (&'a [u8], Vec<(&'a [u8], i64)>);

/// A block's declines by guideline ID.
pub type Accepted<'a> = [Pinned<'a>];

/// Unaccepted findings, changed pins and obsolete declines, but of the
/// guideline IDs that Ledare's checks judge; and G13's findings that
/// nothing explains, or that differ from the block's decline of `G13`
/// (`problems`): each the code points of its words; a ValueError's words of
/// the report's guidelines (`grouped_at`).
pub fn problems(
    report: &DrcReport,
    accepted: &Accepted<'_>,
    package: Package<'_>,
    signoff: Option<&SignoffReport>,
) -> Result<Vec<Bytes>, String> {
    let has = |all: &[&[u8]], name: &[u8]| all.contains(&name);
    let found = grouped(report)?;
    let groups: Vec<(&str, Vec<Finding<'_>>)> = found
        .iter()
        .map(|(name, findings)| {
            let kept = if has(package.relaxed_widths, name.as_bytes()) {
                findings
                    .iter()
                    .filter(|f| stated_width_why(f, signoff).is_empty())
                    .copied()
                    .collect()
            } else {
                findings.clone()
            };
            (*name, kept)
        })
        .collect();
    let mut errors: Vec<Bytes> = Vec::new();
    if let Some(signoff) = signoff {
        let (_, disagreements) = scope(report, signoff, package.matched)?;
        errors.extend(disagreements.into_iter().map(String::into_bytes));
        let mut end_pads = package.end_pads.to_vec();
        end_pads.sort_by_cached_key(|name| listing::code_points(name));
        for name in end_pads {
            let Some((_, findings)) = found.iter().find(|(n, _)| n.as_bytes() == name) else {
                continue;
            };
            let unflagged: Vec<&EndPadFinding> = unflagged_ends(findings, signoff, &report.cell)
                .into_iter()
                .map(|k| &signoff.end_pads[k])
                .collect();
            if !unflagged.is_empty() {
                errors.push(cat(&[
                    name,
                    format!(
                        ": {} end(s) that G13's end-pad pass left without a pad, where the \
                         deck finds none, where Ledare's end-pad reading and the deck's \
                         differ: {}",
                        unflagged.len(),
                        ends(&unflagged)
                    )
                    .as_bytes(),
                ]));
            }
        }
    }
    let group = |name: &[u8]| groups.iter().find(|(n, _)| n.as_bytes() == name);
    for (name, counts) in accepted {
        if *name == b"G13" {
            // G13's check is Ledare's, its outputs no deck's; it is held
            // below.
            continue;
        }
        let mut findings: Vec<Finding<'_>> =
            group(name).map(|(_, f)| f.clone()).unwrap_or_default();
        if has(package.end_pads, name) {
            findings.retain(|f| f.source == BLOCK && stated_pad_why(f, signoff).is_empty());
        }
        if findings.is_empty() || has(package.judged, name) {
            errors.push(cat(&[name, b": decline has no findings"]));
        }
        let outputs: HashSet<&[u8]> = report
            .guidelines
            .iter()
            .filter(|output| output.guideline.as_bytes() == *name)
            .map(|output| output.name.as_bytes())
            .collect();
        let mut named: Vec<&[u8]> = counts.iter().map(|(output, _)| *output).collect();
        named.sort_by_cached_key(|output| listing::code_points(output));
        for output in named {
            if !outputs.contains(output) {
                errors.push(cat(&[output, b" is not an output of ", name]));
            }
        }
    }
    for (name, findings) in &groups {
        if findings.is_empty() || has(package.judged, name.as_bytes()) {
            continue;
        }
        let mut findings: Vec<Finding<'_>> = findings.clone();
        if has(package.end_pads, name.as_bytes()) {
            findings.retain(|f| stated_pad_why(f, signoff).is_empty());
            let of = |source: i64| -> Vec<Finding<'_>> {
                findings
                    .iter()
                    .filter(|f| f.source == source)
                    .copied()
                    .collect()
            };
            let (block, unknown) = (of(BLOCK), of(UNKNOWN));
            let generated_unexplained: Vec<Finding<'_>> = findings
                .iter()
                .filter(|f| f.source == GENERATED && measured_pad_blocker(f, signoff).is_empty())
                .copied()
                .collect();
            if !unknown.is_empty() {
                errors.push(cat(&[
                    format!(
                        "{name}: {} landing(s) have no recorded source: ",
                        unknown.len()
                    )
                    .as_bytes(),
                    &places(&unknown),
                ]));
            }
            if !generated_unexplained.is_empty() {
                errors.push(cat(&[
                    format!(
                        "{name}: {} generated landing(s) with no recorded blocker, where \
                         Ledare's end-pad reading and the deck's differ: ",
                        generated_unexplained.len()
                    )
                    .as_bytes(),
                    &places(&generated_unexplained),
                ]));
            }
            findings = block;
            if findings.is_empty() {
                continue;
            }
        }
        let counted = output_counts(&findings);
        match accepted.iter().find(|(n, _)| *n == name.as_bytes()) {
            None => errors.push(cat(&[
                format!(
                    "{name}: {} undeclined guideline finding(s): ",
                    findings.len()
                )
                .as_bytes(),
                &places(&findings),
            ])),
            Some((_, counts)) if !same_counts(&counted, counts) => errors.push(cat(&[
                format!("{name}: findings differ from the block's pinned output counts ")
                    .as_bytes(),
                &dict(counts),
                b"; found ",
                &dict(&counted),
                b" at ",
                &places(&findings),
            ])),
            Some(_) => {}
        }
    }
    if let Some(signoff) = signoff {
        let unaccepted: Vec<_> = signoff
            .g13_lines
            .iter()
            .filter(|line| {
                !(!line.why.is_empty() && G13_EXPLAINED.contains(&line.statement.as_str()))
            })
            .collect();
        let mut by_layer: Vec<(String, i64)> = Vec::new();
        for line in &unaccepted {
            let key = if line.kind.is_empty() {
                format!("G13_{}", line.layer)
            } else {
                format!("G13_{}_{}", line.kind, line.layer)
            };
            match by_layer.iter_mut().find(|(k, _)| *k == key) {
                Some((_, n)) => *n += 1,
                None => by_layer.push((key, 1)),
            }
        }
        let by_layer: Vec<(&[u8], i64)> =
            by_layer.iter().map(|(k, n)| (k.as_bytes(), *n)).collect();
        match accepted.iter().find(|(n, _)| *n == b"G13") {
            None if !unaccepted.is_empty() => {
                for (kind, what) in G13_KINDS {
                    let found: Vec<_> =
                        unaccepted.iter().filter(|line| line.kind == kind).collect();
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
                    errors.push(
                        format!(
                            "G13: {} {what} and no statement, recorded outcome or decline: {}",
                            found.len(),
                            lines.join("; ")
                        )
                        .into_bytes(),
                    );
                }
            }
            Some((_, counts)) if !same_counts(&by_layer, counts) => errors.push(cat(&[
                b"G13: findings differ from the block's pinned output counts ",
                &dict(counts),
                b"; found ",
                &dict(&by_layer),
            ])),
            _ => {}
        }
    }
    Ok(errors)
}
