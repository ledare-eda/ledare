// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lines of what Ledare draws beyond the PDK's least, as table.py
//! writes them (proposals/done/signoff_table_in_rust.md, MR 4): G13's check of
//! the block's cells, a line of each kind of its findings, counted by what
//! explains them (`_g13_line`); the rows' figures that a `least_spaces`
//! statement keeps at the least (`_rows_line`); and the gaps between native
//! rows that the block's cells state held equal (`gaps_alike_line`). Each
//! finding, statement or gap is an item of its line.

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::{RelaxedExplanation, RelaxedKind};
use drc_report_rust_proto::ledare::DrcReport;
use guidelines::{Decline, GuidelineInheritanceInputs, InheritedG13, inherit_g13};
use python_format::{format_g, true_divide};
use report_rust_proto::ledare::{G13LineFinding, SignoffReport};
use signoff_table_rust_proto::ledare::signoff::table::{
    Acceptance, AcceptedItem, Basis, CheckedBy, Family, Inherited, Item, Line, Place, Rating,
    Sentence, Source, sentence::Of as Says,
};

use crate::accepts::INHERITED;
use crate::arguments::Block;
use crate::places::{box_of, unless_top};
use crate::signoff::{inherited_table_link, inherited_words};
use crate::words::{UNLISTED, and, line, natural_set, note, sentence, single};

#[cfg(test)]
#[path = "relaxed_tests.rs"]
mod tests;

/// G13's findings by kind (`G13Line.kind`), in their order (`_G13`): the
/// line's key, its title, what its figure relaxes, the statement that keeps
/// the minimum, what a finding is, one and many, and what the pass left of
/// one that it explains.
pub struct G13Kind {
    pub kind: RelaxedKind,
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
        kind: RelaxedKind::RELAXED_WIDTH,
        key: "g13",
        title: "Relaxed metal line width",
        least: "the least width",
        statement: "least_widths",
        one: "line",
        many: "lines",
        left: "with room left at the least width",
    },
    G13Kind {
        kind: RelaxedKind::RELAXED_END_CAP,
        key: "g13_end_cap",
        title: "Relaxed gate end cap",
        least: "the least end cap past the diffusion",
        statement: "least_end_caps",
        one: "end cap",
        many: "end caps",
        left: "with room left at the least",
    },
    G13Kind {
        kind: RelaxedKind::RELAXED_ENCLOSURE,
        key: "g13_enclosure",
        title: "Relaxed cut enclosure",
        least: "the least metal enclosure of a cut, at its sides and its ends,",
        statement: "least_enclosures",
        one: "cut",
        many: "cuts",
        left: "with room left at the least enclosure",
    },
    G13Kind {
        kind: RelaxedKind::RELAXED_SPACE,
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

/// What explains a finding of G13's, as its line counts it: the block's
/// statement of its kind's minimum, the pass's recorded outcome, the
/// block's decline of G13, or nothing; its statement and why.
fn explained<'a>(
    finding: &'a G13LineFinding,
    statement: &'static str,
    decline: Option<&'a str>,
) -> (&'a str, &'a str) {
    match finding.explanation.as_known() {
        Some(RelaxedExplanation::RELAXED_EXPLANATION_STATED) if !finding.why.is_empty() => {
            (statement, &finding.why)
        }
        Some(RelaxedExplanation::RELAXED_EXPLANATION_OUTCOME) if !finding.why.is_empty() => {
            ("outcome", &finding.why)
        }
        _ => match decline {
            Some(why) => ("guideline_decline", why),
            None => ("", ""),
        },
    }
}

/// A finding of G13's as an item of its line: its net on its layer; of a
/// line's width, which the relaxed figure holds at least, its drawn width
/// against that target, a least's comparison, the target's ratio to the
/// drawn width, short of it where the drawn is narrower, and of the other
/// kinds, which no figure holds, short of the relaxed figure, as every
/// finding is; what accepts it, its statement and why, as its line counts
/// it (`explained`); and where it is: its line's box in the frame of the
/// cell that found it, `frame`'s, the top cell's of `top`, by the drawing
/// that drew it.
fn g13_item(
    finding: &G13LineFinding,
    statement: &'static str,
    decline: Option<&str>,
    top: &str,
) -> Item {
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
        ratio: if held { short_of(value, limit).0 } else { 0.0 },
        least: held,
        over: !held || short_of(value, limit).1,
        unit: if held {
            "nm".to_string()
        } else {
            String::new()
        },
        accepted: why.to_string(),
        accepted_by: explanation.to_string(),
        places: vec![Place {
            nets: vec![finding.net.clone()],
            layer: finding.layer.clone(),
            frame: unless_top(&finding.cell, top),
            drawing: finding.scope.clone(),
            box_nm: box_of(finding.line.as_option()).into(),
            ..Place::default()
        }],
        ..Item::default()
    }
}

/// A G13 finding inherited from a verified direct child target: marked
/// `accepted_by = "inherited"` with top-frame places naming each direct
/// placement (`cell = instance`, `child = target`) and omitting child-local
/// `nets` so layout focus never treats a child net name as a top-cell net.
fn inherited_g13_item(finding: &G13LineFinding, inh: &InheritedG13) -> Item {
    let held = finding.target_width_nm != 0;
    let (value, limit) = (
        finding.drawn_width_nm as f64,
        finding.target_width_nm as f64,
    );
    let places: Vec<Place> = inh
        .top_boxes
        .iter()
        .map(|(instance, top_box)| Place {
            cell: instance.clone(),
            child: inh.child.clone(),
            layer: finding.layer.clone(),
            drawing: finding.scope.clone(),
            box_nm: box_of(top_box.as_ref()).into(),
            ..Place::default()
        })
        .collect();
    Item {
        item: finding.net.clone(),
        quantity: finding.layer.clone(),
        held,
        value,
        limit,
        ratio: if held { short_of(value, limit).0 } else { 0.0 },
        least: held,
        over: !held || short_of(value, limit).1,
        unit: if held {
            "nm".to_string()
        } else {
            String::new()
        },
        accepted: String::new(),
        accepted_by: INHERITED.to_string(),
        places,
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
    kind: RelaxedKind,
) -> Result<Line, String> {
    g13_line_with_inheritance(
        report,
        None,
        accepted,
        percent,
        source,
        kind,
        &Block::default(),
        &GuidelineInheritanceInputs::default(),
    )
}

/// Like [`g13_line`], applying the shared G13 inheritance comparison against
/// verified direct child baselines (`inheritance`) so unexplained child G13
/// findings are attributed via `Says::Inherited` and `accepted_by =
/// "inherited"` identically to the sign-off judge.
#[allow(clippy::too_many_arguments)]
pub fn g13_line_with_inheritance(
    report: &SignoffReport,
    drc: Option<&DrcReport>,
    accepted: &[Decline],
    percent: i32,
    source: &str,
    kind: RelaxedKind,
    block: &Block,
    inheritance: &GuidelineInheritanceInputs<'_>,
) -> Result<Line, String> {
    let of = G13
        .iter()
        .find(|of| of.kind == kind)
        .ok_or_else(|| format!("unspecified RelaxedKind: {kind:?}"))?;
    let (by, checked) = relaxed_by("Ledare's G13 check", percent, of.least, source);
    let (inherited_map, _) = inherit_g13(report, drc, inheritance);
    // Findings with `RELAXED_KIND_UNSPECIFIED` or an unrecognized wire value
    // are intentionally omitted from per-kind table lines and fail closed in
    // `guidelines::problems_with_inheritance`.
    let findings: Vec<(usize, &G13LineFinding)> = report
        .g13_lines
        .iter()
        .enumerate()
        .filter(|(_, finding)| finding.kind.as_known() == Some(kind))
        .collect();
    let decline = declined(accepted, "G13");
    let items: Vec<Item> = findings
        .iter()
        .map(|&(idx, f)| match inherited_map.get(&idx) {
            Some(inh) => inherited_g13_item(f, inh),
            None => g13_item(f, of.statement, decline, &report.cell),
        })
        .collect();
    let lined = |made: Line| Line {
        family: Family::G13.into(),
        key: of.key.to_string(),
        basis: Basis::GUIDELINE.into(),
        checked_by: checked.clone().into(),
        items,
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
    let mut inherited_by_target: BTreeMap<String, (Vec<String>, i64)> = BTreeMap::new();
    for &(idx, finding) in &findings {
        if let Some(inh) = inherited_map.get(&idx) {
            let slot = inherited_by_target
                .entry(inh.child.clone())
                .or_insert_with(|| (Vec::new(), 0));
            slot.0.extend(inh.instances.iter().cloned());
            slot.1 += 1;
        } else if !finding.why.is_empty()
            && finding.explanation.as_known()
                == Some(RelaxedExplanation::RELAXED_EXPLANATION_STATED)
        {
            *stated.entry(&finding.why).or_default() += 1;
        } else if !finding.why.is_empty()
            && finding.explanation.as_known()
                == Some(RelaxedExplanation::RELAXED_EXPLANATION_OUTCOME)
        {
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
    // What the pass recorded of a finding, which accepts it: an acceptance
    // of its count, in the words of what it left (`outcome_words`).
    parts.extend(explained.iter().map(|(why, count)| {
        sentence(
            outcome_words(of, *count, why),
            Acceptance {
                statement: "outcome".to_string(),
                why: why.to_string(),
                count: *count,
                ..Acceptance::default()
            },
        )
    }));
    match decline {
        Some(why) if unexplained != 0 => parts.push(counted("guideline_decline", unexplained, why)),
        _ if unexplained != 0 => {
            let room = if kind == RelaxedKind::RELAXED_SPACE {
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
    for (target, (instances, count)) in inherited_by_target {
        let inherited = Inherited {
            target: target.clone(),
            instances: natural_set(instances),
            count,
            table: inherited_table_link(&block.label, &target),
            ..Inherited::default()
        };
        parts.push(Sentence {
            words: inherited_words(&inherited),
            of: Some(Says::Inherited(Box::new(inherited))),
            ..Sentence::default()
        });
    }
    Ok(lined(line(of.title, &by, parts, Rating::NOT_FOLLOWED)))
}

/// The words of the outcomes that the pass recorded of `count` findings of
/// a kind, `of`, for `why`: "2 lines with room left at the least width:
/// <why>".
pub fn outcome_words(of: &G13Kind, count: i64, why: &str) -> String {
    let what = if count == 1 { of.one } else { of.many };
    format!("{count} {what} {}: {why}", of.left)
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
        .ok_or_else(|| ledare_literals::quoted(layer))?;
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
                item: statement_name(&stated.path),
                quantity: layer.to_string(),
                over: true,
                accepted: stated.why.clone(),
                accepted_by: "least_spaces".to_string(),
                detail: rows_of(&stated.path),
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
                            item: statement_name(path),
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

/// A statement of the cell at `path` by its name, as a list shows it: its
/// instance path, "X1", or "the block" of the block's own (`Item.item` of
/// the rows' and the matched cuts' statements).
pub fn statement_name(path: &str) -> String {
    if path.is_empty() {
        "the block".to_string()
    } else {
        path.to_string()
    }
}

/// The rows of the cell at `path`, in words: "the block's rows", "X1's
/// rows".
pub fn rows_of(path: &str) -> String {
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

/// A drawn width, `value`, against its target, a least, `limit`: the
/// target's ratio to it, and whether it falls short, narrower than the
/// target; of a G13 item that a figure holds, of the composer and of the
/// gate.
pub fn short_of(value: f64, limit: f64) -> (f64, bool) {
    (limit / value, value < limit)
}

/// `nm` in µm, as table.py writes `nm / 1000` by `:g`.
pub fn um(nm: i64) -> String {
    format_g(true_divide(nm, 1000))
}

/// The kinds of the gaps' line's items (`Item.role`): a cell's statement
/// that its gaps are held equal, by its cell ("X1", "the block"), its
/// reason in `detail`, over where its gaps stand apart; and each of its
/// gaps after it, by its rows, "a to b", its width in nm.
pub const STATEMENT: &str = "statement";
pub const GAP: &str = "gap";

/// A statement of gaps held equal as its line's words are made of it: its
/// cell's path, its reason, and its gaps, each by its rows and its width in
/// nm, in the cell's order.
pub struct Gaps<'a> {
    pub path: &'a str,
    pub why: &'a str,
    pub gaps: Vec<(String, i64)>,
}

impl Gaps<'_> {
    /// Whether its gaps stand apart: they hold other than one width.
    pub fn apart(&self) -> bool {
        self.gaps
            .iter()
            .map(|(_, width)| *width)
            .collect::<BTreeSet<i64>>()
            .len()
            != 1
    }
}

/// The gaps' line's sentences and rating, of its statements in their
/// order (`gaps_alike_line`): those that stand apart first, then those
/// held equal, each a sentence of a cell and reason, its statements' gaps
/// joined, the cell's path before them; Not OK where any stands apart.
/// The composer makes its words by it, and the gate makes them again by it
/// of the line's items (`gaps_problems`).
pub fn gaps_words(statements: &[Gaps<'_>]) -> (Vec<Sentence>, Rating) {
    type Sets<'a> = Vec<((&'a str, &'a str), Vec<String>)>;
    let mut held: Sets<'_> = Vec::new();
    let mut apart: Sets<'_> = Vec::new();
    fn add<'a>(sets: &mut Sets<'a>, key: (&'a str, &'a str), found: String) {
        match sets.iter_mut().find(|(k, _)| *k == key) {
            Some((_, found_sets)) => found_sets.push(found),
            None => sets.push((key, vec![found])),
        }
    }
    for stated in statements {
        let key = (stated.path, stated.why);
        if stated.apart() {
            let gaps: Vec<String> = stated
                .gaps
                .iter()
                .map(|(rows, width)| format!("{rows} {} um", um(*width)))
                .collect();
            add(&mut apart, key, and(&gaps));
        } else {
            let gaps: Vec<String> = stated.gaps.iter().map(|(rows, _)| rows.clone()).collect();
            let width = stated.gaps.first().map_or(0, |(_, width)| *width);
            add(&mut held, key, format!("{}, {} um", and(&gaps), um(width)));
        }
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
    if apart.is_empty() {
        (listed(&held, ""), Rating::OK)
    } else {
        let mut parts = listed(&apart, " stand apart");
        parts.extend(listed(&held, ""));
        (parts, Rating::NOT_OK)
    }
}

/// The gaps between native rows that the block's cells state held equal
/// (`stated_gaps_alike`), as their cells record them (`gaps_alike_line`):
/// OK where each statement's gaps stand equal, Not OK where a statement's
/// don't, and Unlisted where no cell states one. Each statement is listed
/// with its gaps, their width and its reason, the cell's path before them,
/// those of one cell and reason together (`gaps_words`); each statement is
/// an item, and each of its gaps an item after it.
pub fn gaps_alike_line(report: &SignoffReport) -> Line {
    let keyed = |made: Line| Line {
        family: Family::GAPS_ALIKE.into(),
        key: "gaps_alike".to_string(),
        ..made
    };
    if report.stated_gaps_alike.is_empty() {
        return keyed(single("Gaps held equal", "", note(""), UNLISTED));
    }
    let statements: Vec<Gaps<'_>> = report
        .stated_gaps_alike
        .iter()
        .map(|stated| Gaps {
            path: &stated.path,
            why: &stated.why,
            gaps: stated
                .gaps
                .iter()
                .map(|g| (format!("{} to {}", g.upper, g.lower), g.width))
                .collect(),
        })
        .collect();
    let mut items = Vec::new();
    for stated in &statements {
        // The cell that states them, a placed one's; none of the block's
        // own, as a place says nothing more.
        let places = if stated.path.is_empty() {
            Vec::new()
        } else {
            vec![Place {
                cell: stated.path.to_string(),
                ..Place::default()
            }]
        };
        // Held equal, not accepted: the statement's reason is why its cell
        // holds them so, which its words give.
        items.push(Item {
            item: statement_name(stated.path),
            role: STATEMENT.to_string(),
            detail: stated.why.to_string(),
            over: stated.apart(),
            places: places.clone(),
            ..Item::default()
        });
        items.extend(stated.gaps.iter().map(|(rows, width)| Item {
            item: rows.clone(),
            role: GAP.to_string(),
            value: *width as f64,
            whole: Some(*width),
            unit: "nm".to_string(),
            detail: stated.why.to_string(),
            over: stated.apart(),
            places: places.clone(),
            ..Item::default()
        }));
    }
    let (sentences, rating) = gaps_words(&statements);
    keyed(Line {
        items,
        ..line("Gaps held equal", GAPS_BY, sentences, rating)
    })
}

/// What is inconsistent in the gaps' line, of its items, which say all that
/// its words are made of: each statement an item ("statement"), by its
/// cell's name and place, its reason in `detail`, followed by its gaps
/// ("gap"), each by its rows, its width, its statement's place and reason;
/// the line's sentences and rating those that `gaps_words` makes of them,
/// whole, by their words; and each item over where its statement's gaps
/// stand apart. No word of a sentence is read for a name. Each gap's width
/// is its item's `whole`, exactly, of every int64, its `value` the nearest
/// double to it.
pub fn gaps_problems(line: &Line) -> Vec<String> {
    let mut found = Vec::new();
    if line.family.as_known() != Some(Family::GAPS_ALIKE) || line.items.is_empty() {
        return found;
    }
    let mut statements: Vec<(Gaps<'_>, &Item, Vec<&Item>)> = Vec::new();
    for item in &line.items {
        match item.role.as_str() {
            STATEMENT => {
                let path = item.places.first().map_or("", |p| p.cell.as_str());
                let placed = item.places.len() <= 1
                    && item.places.iter().all(|p| {
                        *p == Place {
                            cell: p.cell.clone(),
                            ..Place::default()
                        } && !p.cell.is_empty()
                    });
                if item.item != statement_name(path) || !placed {
                    found.push(format!(
                        "its statement `{}` isn't named by its cell",
                        item.item
                    ));
                }
                statements.push((
                    Gaps {
                        path,
                        why: &item.detail,
                        gaps: Vec::new(),
                    },
                    item,
                    Vec::new(),
                ));
            }
            GAP => match statements.last_mut() {
                Some((stated, statement, gaps)) => {
                    if item.places != statement.places || item.detail != statement.detail {
                        found.push(format!("its gap `{}` isn't of its statement", item.item));
                    }
                    let width = item.whole.unwrap_or_default();
                    if item.whole.is_none() || item.value.to_bits() != (width as f64).to_bits() {
                        found.push(format!("its gap `{}` isn't of a whole width", item.item));
                    }
                    stated.gaps.push((item.item.clone(), width));
                    gaps.push(item);
                }
                None => found.push(format!("its gap `{}` follows no statement", item.item)),
            },
            role => found.push(format!(
                "its item `{}` is of a role, {role:?}, of no gap's",
                item.item
            )),
        }
    }
    for (stated, statement, gaps) in &statements {
        let apart = stated.apart();
        if statement.over != apart || gaps.iter().any(|g| g.over != apart) {
            found.push(format!(
                "its statement `{}` is over where its gaps don't stand apart, or not where they do",
                statement.item
            ));
        }
    }
    let bare: Vec<Gaps<'_>> = statements
        .into_iter()
        .map(|(stated, _, _)| stated)
        .collect();
    let (sentences, rating) = gaps_words(&bare);
    let said: Vec<&str> = line.sentences.iter().map(|s| s.words.as_str()).collect();
    let made: Vec<&str> = sentences.iter().map(|s| s.words.as_str()).collect();
    if said != made || line.rating.as_known() != Some(rating) {
        found.push("its words and rating aren't its items' statements'".to_string());
    }
    found
}
