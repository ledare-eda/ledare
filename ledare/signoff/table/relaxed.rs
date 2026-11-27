//! The lines of what Ledare draws beyond the PDK's least, as table.py
//! writes them (proposals/signoff_table_in_rust.md, MR 4): G13's check of
//! the block's cells, a line of each kind of its findings, counted by what
//! explains them (`_g13_line`); the rows' figures that a `least_spaces`
//! statement keeps at the least (`_rows_line`); and the gaps between native
//! rows that the block's cells state held equal (`gaps_alike_line`). Each
//! finding, statement or gap is an item of its line.

use std::collections::{BTreeMap, BTreeSet};

use guidelines::Decline;
use python_format::{format_g, true_divide};
use report_rust_proto::ledare::{G13LineFinding, SignoffReport};
use signoff_table_rust_proto::ledare::signoff::table::{
    Acceptance, AcceptedItem, Basis, Box as BoxNm, CheckedBy, Family, Item, Line, Place, Rating,
    Sentence, Source,
};

use crate::words::{UNLISTED, and, line, note, sentence, single};

#[cfg(test)]
#[path = "relaxed_tests.rs"]
mod tests;

/// G13's findings by kind (`G13Line.kind`), in their order (`_G13`): the
/// line's key, its title, what its figure relaxes, the statement that keeps
/// the minimum, what a finding is, one and many, and what the pass left of
/// one that it explains.
pub struct G13Kind {
    pub kind: &'static str,
    pub key: &'static str,
    pub title: &'static str,
    pub least: &'static str,
    pub statement: &'static str,
    pub one: &'static str,
    pub many: &'static str,
    pub left: &'static str,
}

pub const G13: [G13Kind; 4] = [
    G13Kind {
        kind: "",
        key: "g13",
        title: "Relaxed metal line width",
        least: "the least width",
        statement: "least_widths",
        one: "line",
        many: "lines",
        left: "with room left at the least width",
    },
    G13Kind {
        kind: "end_cap",
        key: "g13_end_cap",
        title: "Relaxed gate end cap",
        least: "the least end cap past the diffusion",
        statement: "least_end_caps",
        one: "end cap",
        many: "end caps",
        left: "with room left at the least",
    },
    G13Kind {
        kind: "enclosure",
        key: "g13_enclosure",
        title: "Relaxed cut enclosure",
        least: "the least metal enclosure of a cut, at its sides and its ends,",
        statement: "least_enclosures",
        one: "cut",
        many: "cuts",
        left: "with room left at the least enclosure",
    },
    G13Kind {
        kind: "space",
        key: "g13_space",
        title: "Relaxed metal space",
        least: "the least space between two nets' metal",
        statement: "least_spaces",
        one: "pair",
        many: "pairs",
        left: "nearer than the relaxed space",
    },
];

/// The rows' figures that Ledare draws beyond the PDK's least, by the layer
/// of the `least_spaces` statement that keeps them at it, in their order
/// (`_ROWS`): the layer, the line's key, its title and what its figure
/// relaxes.
pub const ROWS: [(&str, &str, &str, &str); 2] = [
    (
        "poly",
        "rows_poly",
        "Relaxed poly-to-diffusion space",
        "the least space from poly to diffusion and to taps",
    ),
    (
        "diff",
        "rows_diff",
        "Relaxed step gate end",
        "the least end of the wider gate where a row steps between widths",
    ),
];

/// The block's decline of `name`, why, where it declines it.
pub fn declined<'a>(accepted: &'a [Decline], name: &str) -> Option<&'a str> {
    accepted
        .iter()
        .find(|(declined, _, _)| declined == name)
        .map(|(_, _, why)| why.as_str())
}

/// A count of what explains the findings, `count` of `statement`, why:
/// "Accepts least_widths (2): <why>".
pub fn counted(statement: &str, count: i64, why: &str) -> Sentence {
    sentence(
        format!("Accepts {statement} ({count}): {why}"),
        Acceptance {
            statement: statement.to_string(),
            why: why.to_string(),
            count,
            ..Acceptance::default()
        },
    )
}

/// What G13's check holds a figure by, in words, and its source.
fn relaxed_by(check: &str, percent: i32, least: &str, source: &str) -> (String, CheckedBy) {
    let by = format!(
        "{check}: {percent} % above {least} (Ledare's reading of {source}), rounded up to the grid"
    );
    let checked = CheckedBy {
        sources: vec![Source {
            words: source.to_string(),
            ..Source::default()
        }],
        measured: format!("{percent} % above {least}"),
        ..CheckedBy::default()
    };
    (by, checked)
}

/// A box of a report's in nanometres, as a place's.
fn box_of(rect: Option<&cell_rust_proto::ledare::Rect>) -> Option<BoxNm> {
    rect.map(|r| BoxNm {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..BoxNm::default()
    })
}

/// What explains a finding of G13's, as its line counts it: the block's
/// statement of its kind's minimum, the pass's recorded outcome, the
/// block's decline of G13, or nothing; its statement and why.
fn explained<'a>(
    finding: &'a G13LineFinding,
    statement: &'static str,
    decline: Option<&'a str>,
) -> (&'a str, &'a str) {
    if !finding.why.is_empty() && finding.statement == statement {
        (statement, &finding.why)
    } else if !finding.why.is_empty() && finding.statement == "outcome" {
        ("outcome", &finding.why)
    } else if let Some(why) = decline {
        ("guideline_decline", why)
    } else {
        ("", "")
    }
}

/// A finding of G13's as an item of its line: its net on its layer; of a
/// line's width, which the relaxed figure holds at least, its drawn width
/// against that target, a least's comparison, the target's ratio to the
/// drawn width, short of it where the drawn is narrower; what explains it,
/// its statement and why, as its line counts it (`explained`); and where
/// it is.
fn g13_item(finding: &G13LineFinding, statement: &'static str, decline: Option<&str>) -> Item {
    let held = finding.target_width_nm != 0;
    let (value, limit) = (
        finding.drawn_width_nm as f64,
        finding.target_width_nm as f64,
    );
    let (explanation, why) = explained(finding, statement, decline);
    Item {
        item: finding.net.clone(),
        quantity: finding.layer.clone(),
        held,
        value,
        limit,
        // A drawn width of 0 under a target is infinitely short of it,
        // which is true of the line that table.py renders: no reader of
        // the finishing pass's findings refuses one.
        ratio: if held { limit / value } else { 0.0 },
        least: held,
        over: held && value < limit,
        unit: if held {
            "nm".to_string()
        } else {
            String::new()
        },
        accepted: why.to_string(),
        detail: explanation.to_string(),
        places: vec![Place {
            nets: vec![finding.net.clone()],
            layer: finding.layer.clone(),
            cell: finding.cell.clone(),
            box_nm: box_of(finding.line.as_option()).into(),
            ..Place::default()
        }],
        ..Item::default()
    }
}

/// G13's check of the block's cells for one kind of its findings, `kind`
/// (`_g13_line`): each a least-width metal line, a gate's least end cap, a
/// cut's least enclosure or two nets' metal at the least space that had
/// room for the PDK's relaxed figure, `percent` above the least, Ledare's
/// reading of `source` (the descriptor's), counted by what explains them,
/// the block's statement, the pass's outcome, or the block's pinned decline
/// of G13, and those that nothing explains, which fail the block's DRC
/// test. Its key's is the kind's (`G13`); None of a kind that it doesn't
/// name, which table.py's `_G13[kind]` raises of.
pub fn g13_line(
    report: &SignoffReport,
    accepted: &[Decline],
    percent: i32,
    source: &str,
    kind: &str,
) -> Result<Line, String> {
    let of = G13
        .iter()
        .find(|of| of.kind == kind)
        .ok_or_else(|| python_format::repr(kind))?;
    let (by, checked) = relaxed_by("Ledare's G13 check", percent, of.least, source);
    let findings: Vec<&G13LineFinding> = report
        .g13_lines
        .iter()
        .filter(|finding| finding.kind == kind)
        .collect();
    let lined = |made: Line| Line {
        family: Family::G13.into(),
        key: of.key.to_string(),
        basis: Basis::GUIDELINE.into(),
        checked_by: checked.clone().into(),
        items: findings
            .iter()
            .map(|f| g13_item(f, of.statement, declined(accepted, "G13")))
            .collect(),
        ..made
    };
    if findings.is_empty() {
        return Ok(lined(single(
            of.title,
            &by,
            note("No findings"),
            Rating::OK,
        )));
    }
    let mut stated: BTreeMap<&str, i64> = BTreeMap::new();
    let mut explained: BTreeMap<&str, i64> = BTreeMap::new();
    let mut unexplained: i64 = 0;
    for finding in &findings {
        if !finding.why.is_empty() && finding.statement == of.statement {
            *stated.entry(&finding.why).or_default() += 1;
        } else if !finding.why.is_empty() && finding.statement == "outcome" {
            *explained.entry(&finding.why).or_default() += 1;
        } else {
            unexplained += 1;
        }
    }
    let what = |count: i64| if count == 1 { of.one } else { of.many };
    let mut parts: Vec<Sentence> = stated
        .iter()
        .map(|(why, count)| counted(of.statement, *count, why))
        .collect();
    parts.extend(
        explained
            .iter()
            .map(|(why, count)| note(format!("{count} {} {}: {why}", what(*count), of.left))),
    );
    match declined(accepted, "G13") {
        Some(why) if unexplained != 0 => parts.push(counted("guideline_decline", unexplained, why)),
        _ if unexplained != 0 => {
            let room = if kind == "space" {
                "nearer than the relaxed space"
            } else {
                "with room"
            };
            parts.push(note(format!(
                "{unexplained} {} {room} and no recorded outcome",
                what(unexplained)
            )));
        }
        _ => {}
    }
    Ok(lined(line(of.title, &by, parts, Rating::NOT_FOLLOWED)))
}

/// The rows' figure that `layer`'s `least_spaces` statements keep at the
/// PDK's least ("poly" or "diff", `ROWS`), which Ledare draws `percent`
/// above it, its reading of `source` (the descriptor's) (`_rows_line`): OK
/// where no cell of the block states it, and otherwise each statement's
/// scope, the cells whose rows it keeps at the least, and its reason. None
/// of a layer that it doesn't name, which table.py's `_ROWS[layer]` raises
/// of.
pub fn rows_line(
    report: &SignoffReport,
    percent: i32,
    source: &str,
    layer: &str,
) -> Result<Line, String> {
    let (_, key, title, least) = ROWS
        .iter()
        .find(|(of, _, _, _)| *of == layer)
        .ok_or_else(|| python_format::repr(layer))?;
    let (by, checked) = relaxed_by("Ledare's rows", percent, least, source);
    let mut paths: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for stated in &report.stated_least_rows {
        if stated.layers.iter().any(|l| l == layer) {
            paths.entry(&stated.why).or_default().insert(&stated.path);
        }
    }
    let lined = |made: Line| Line {
        family: Family::ROWS.into(),
        key: key.to_string(),
        basis: Basis::GUIDELINE.into(),
        checked_by: checked.clone().into(),
        items: report
            .stated_least_rows
            .iter()
            .filter(|stated| stated.layers.iter().any(|l| l == layer))
            .map(|stated| Item {
                item: rows_of(&stated.path),
                quantity: layer.to_string(),
                accepted: stated.why.clone(),
                places: vec![Place {
                    cell: stated.path.clone(),
                    layer: layer.to_string(),
                    ..Place::default()
                }],
                ..Item::default()
            })
            .collect(),
        ..made
    };
    if paths.is_empty() {
        let result = "No least_spaces statement: the rows draw the relaxed figure";
        return Ok(lined(single(title, &by, note(result), Rating::OK)));
    }
    let parts: Vec<Sentence> = paths
        .iter()
        .map(|(why, paths)| {
            let scopes: Vec<String> = paths.iter().map(|path| rows_of(path)).collect();
            sentence(
                format!(
                    "Accepts least_spaces (layers={layer}, {}): {why}",
                    scopes.join(", ")
                ),
                Acceptance {
                    statement: "least_spaces".to_string(),
                    why: why.to_string(),
                    items: paths
                        .iter()
                        .map(|path| AcceptedItem {
                            item: rows_of(path),
                            path: path.to_string(),
                            ..AcceptedItem::default()
                        })
                        .collect(),
                    ..Acceptance::default()
                },
            )
        })
        .collect();
    Ok(lined(line(title, &by, parts, Rating::NOT_FOLLOWED)))
}

/// The rows of the cell at `path`, in words: "the block's rows", "X1's
/// rows".
fn rows_of(path: &str) -> String {
    if path.is_empty() {
        "the block's rows".to_string()
    } else {
        format!("{path}'s rows")
    }
}

/// What checked the gaps held equal (`gaps_alike_line`).
const GAPS_BY: &str = "The rows' gaps as drawn, between the rows' envelopes in the cell, which \
                       the routing's lowering holds equal where the layout states so (`alike`), \
                       as the drawing step states for the gaps that a stick diagram's symmetry \
                       statements keep each other's images";

/// `nm` in µm, as table.py writes `nm / 1000` by `:g`.
fn um(nm: i64) -> String {
    format_g(true_divide(nm, 1000))
}

/// The gaps between native rows that the block's cells state held equal
/// (`stated_gaps_alike`), as their cells record them (`gaps_alike_line`):
/// OK where each statement's gaps stand equal, Not OK where a statement's
/// don't, and Unlisted where no cell states one. Each statement is listed
/// with its gaps, their width and its reason, the cell's path before them,
/// those of one cell and reason together; each gap is an item.
pub fn gaps_alike_line(report: &SignoffReport) -> Line {
    let keyed = |made: Line| Line {
        family: Family::GAPS_ALIKE.into(),
        key: "gaps_alike".to_string(),
        ..made
    };
    if report.stated_gaps_alike.is_empty() {
        return keyed(single("Gaps held equal", "", note(""), UNLISTED));
    }
    type Sets<'a> = Vec<((&'a str, &'a str), Vec<String>)>;
    let mut held: Sets<'_> = Vec::new();
    let mut apart: Sets<'_> = Vec::new();
    fn add<'a>(sets: &mut Sets<'a>, key: (&'a str, &'a str), found: String) {
        match sets.iter_mut().find(|(k, _)| *k == key) {
            Some((_, found_sets)) => found_sets.push(found),
            None => sets.push((key, vec![found])),
        }
    }
    let mut items = Vec::new();
    for stated in &report.stated_gaps_alike {
        let widths: BTreeSet<i64> = stated.gaps.iter().map(|g| g.width).collect();
        let key = (stated.path.as_str(), stated.why.as_str());
        if widths.len() == 1 {
            let gaps: Vec<String> = stated
                .gaps
                .iter()
                .map(|g| format!("{} to {}", g.upper, g.lower))
                .collect();
            let width = widths.iter().next().copied().unwrap_or_default();
            add(&mut held, key, format!("{}, {} um", and(&gaps), um(width)));
        } else {
            let gaps: Vec<String> = stated
                .gaps
                .iter()
                .map(|g| format!("{} to {} {} um", g.upper, g.lower, um(g.width)))
                .collect();
            add(&mut apart, key, and(&gaps));
        }
        items.extend(stated.gaps.iter().map(|g| Item {
            item: format!("{} to {}", g.upper, g.lower),
            value: g.width as f64,
            unit: "nm".to_string(),
            accepted: stated.why.clone(),
            over: widths.len() != 1,
            places: vec![Place {
                cell: stated.path.clone(),
                ..Place::default()
            }],
            ..Item::default()
        }));
    }
    let listed = |sets: &Sets<'_>, verb: &str| -> Vec<Sentence> {
        sets.iter()
            .map(|((path, why), found)| {
                let at = if path.is_empty() {
                    String::new()
                } else {
                    format!("{path}'s ")
                };
                note(format!("{at}{}{verb}: {why}", found.join("; ")))
            })
            .collect()
    };
    let made = if apart.is_empty() {
        line("Gaps held equal", GAPS_BY, listed(&held, ""), Rating::OK)
    } else {
        let mut parts = listed(&apart, " stand apart");
        parts.extend(listed(&held, ""));
        line("Gaps held equal", GAPS_BY, parts, Rating::NOT_OK)
    };
    keyed(Line { items, ..made })
}
