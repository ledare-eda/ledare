// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! DRC's line and the lines of the hazards that a deck answers, as table.py
//! writes them (proposals/done/signoff_table_in_rust.md, MR 4): the DRC test's
//! verdict by key (`drc_verdict`), which both read; the DRC line, of the
//! decks that ran but those of a hazard alone and the rules of no hazard
//! that a deck answers, with what the decks as they ran leave out
//! (`drc_line`, `left_out`); and a decked hazard's line, by its deck and
//! the rules that its answer claims (`deck_line`). Each failing rule is an
//! item of its line, and each antenna violation of a hazard's deck too,
//! placed at its gate and its antenna.
//!
//! The verdict and the findings are the crate `answers_reading`'s, which
//! the DRC test's binding calls: so a line says what the test decides, and
//! refuses where it raises, in its words.

use std::collections::HashMap;

use answers_reading::{DRC, Decked, DrcFinding, Items, Known, Raised, describe_antenna};
use catalogue::{Answer, WHOLE, source_of};
use drc_report_rust_proto::ledare::{DrcDeck, DrcReport};
use signoff_rust_proto::ledare::{Omission, Signoff};
use signoff_table_rust_proto::ledare::signoff::table::{
    Box as BoxNm, CheckedBy, Deck, Family, Item, LeftOut, Line, Place, Rating, Sentence,
    left_out::Whose,
};

use crate::accepts::{KNOWN_VIOLATION, listing};
use crate::inputs::Listed;
use crate::places::{box_of, unless_top};
use crate::words::{and, code, fails, join, line, note, qualified, sentence, title, words};

#[cfg(test)]
#[path = "drc_tests.rs"]
mod tests;

/// The words of a tool that runs a deck, by its kind (`_TOOLS`); "The
/// deck" of a kind that it doesn't name.
pub fn tool(kind: i32) -> &'static str {
    match kind {
        catalogue::MAGIC_DRC | catalogue::MAGIC_ANTENNA => "Magic's",
        catalogue::KLAYOUT_DRC => "KLayout's",
        catalogue::OWN => "the DRC package's",
        _ => "The deck",
    }
}

/// A deck that ran, as what checked a line names it, with its options
/// (`Deck`).
pub fn deck_of(deck: &DrcDeck) -> Deck {
    Deck {
        tool: tool(deck.kind.to_i32()).to_string(),
        deck: deck.deck.clone(),
        options: deck.options.clone(),
        ..Deck::default()
    }
}

/// A deck that ran, with its options, in words: "KLayout's
/// `sky130A_mr.drc` with `feol=true` and `beol=true`" (`_deck`).
pub fn deck_words(deck: &Deck) -> String {
    let mut text = format!("{} {}", deck.tool, code(&deck.deck));
    if !deck.options.is_empty() {
        let options: Vec<String> = deck.options.iter().map(|o| code(o)).collect();
        text.push_str(&format!(" with {}", and(&options)));
    }
    text
}

/// The words of what the crate `answers_reading` raised.
fn raised(raised: Raised) -> String {
    raised.words
}

/// What the block lists of `key`, as the DRC test's binding takes it.
fn items(listed: &Listed, key: &str) -> Items {
    let mut found = Items::new();
    for (item, entry) in &listed.entries(key).items {
        found.set(item, (entry.why.clone(), entry.at_most));
    }
    found
}

/// What fails `report` by what the block lists for `drc` and for each
/// hazard that a deck of the catalogue answers, `decked`, by key, as the
/// DRC test judges it, with `rules`, every rule that a deck checked
/// (`drc_verdict`); refused where the test raises, in its words.
pub fn drc_verdict(
    report: &DrcReport,
    decked: &Decked<'_>,
    listed: &Listed,
    rules: &[String],
) -> Result<Vec<(String, Vec<String>)>, String> {
    let mut known = Known::new();
    for key in std::iter::once(DRC).chain(decked.iter().map(|(hazard, _)| *hazard)) {
        let found = items(listed, key);
        if !found.is_empty() {
            known.set(key, found);
        }
    }
    let checked: Vec<&str> = rules.iter().map(String::as_str).collect();
    answers_reading::drc_problems(report, decked, &known, &checked).map_err(raised)
}

/// What the verdict says fails `key`, none where nothing does.
fn problems_of<'a>(verdict: &'a [(String, Vec<String>)], key: &str) -> &'a [String] {
    verdict
        .iter()
        .find(|(k, _)| k == key)
        .map_or(&[], |(_, problems)| problems.as_slice())
}

/// Each rule of `report` that found violations under `key`, as the DRC
/// test finds them (`drc_findings`); refused where it raises.
fn findings<'a>(
    report: &'a DrcReport,
    decked: &Decked<'a>,
    key: &str,
) -> Result<Vec<DrcFinding<'a>>, String> {
    Ok(answers_reading::drc_findings(report, decked)
        .map_err(raised)?
        .into_iter()
        .map(|(_, _, finding)| finding)
        .filter(|finding| finding.key == key)
        .collect())
}

/// The role of a deck hazard's items (`Item.role`): a rule of the
/// hazard's that found violations, and a violation of Magic's antenna
/// check, which its plane's rule reports. The DRC line's items are rules
/// alone, of no role.
pub const RULE: &str = "rule";
pub const ANTENNA: &str = "antenna";

/// The most places that a failing rule's item keeps of its rule's, its
/// first in the report's order (`rule_item`): a deck can report thousands
/// of violations of one rule, every one of whose places the report keeps
/// (`DrcRule.places`), and a view shows a rule's first hundred as well as
/// all of them, while the item's words count every violation ("N
/// violation(s)"). Where it leaves some out, the item says how many places
/// with a box the rule has in all (`Item.places_in_all`), as places can
/// outnumber violations.
pub const RULE_PLACES: usize = 100;

/// A place of a deck's report as an item's (`Place`): its box in nm, a
/// KLayout marker's outward-rounded bounds (`bounds_nm`) or, where it has
/// none, Magic's rectangle (`rect`), both in integer nm in the frame of
/// the place's cell, which names the cell where it isn't the top cell,
/// `top` (`Place.frame`); and its role, the report's word for it.
///
/// A hierarchical KLayout run may report a marker in a variant of a cell
/// (`variant`), which holds at that variant's placements alone, not at
/// every placement of the cell, and the DRC package's report lists one of
/// them (`first_placement`). Such a place is the box at that placement, in
/// the top cell's frame (`at_placement`), with the cell and the variant
/// that it is of (`Place.variant_cell`, `Place.variant`), so that a view
/// can say that it is at one placement of a variant that may be placed
/// elsewhere too; one whose report lists no placement has no box, and its
/// item counts it without placing it.
pub fn deck_place(place: &drc_proto::drc::Place, top: &str) -> Place {
    let rect = place
        .bounds_nm
        .as_option()
        .or(place.rect.as_option())
        .map(|r| (r.x0, r.y0, r.x1, r.y1));
    if !place.variant.is_empty() {
        let placed = place
            .first_placement
            .as_option()
            .zip(rect)
            .and_then(|(placement, rect)| at_placement(rect, placement));
        let Some((x0, y0, x1, y1)) = placed else {
            return Place {
                role: place.role.clone(),
                ..Place::default()
            };
        };
        return Place {
            role: place.role.clone(),
            box_nm: Some(BoxNm {
                x0,
                y0,
                x1,
                y1,
                ..BoxNm::default()
            })
            .into(),
            variant_cell: place.cell.clone(),
            variant: place.variant.clone(),
            ..Place::default()
        };
    }
    Place {
        frame: unless_top(&place.cell, top),
        role: place.role.clone(),
        box_nm: rect
            .map(|(x0, y0, x1, y1)| BoxNm {
                x0,
                y0,
                x1,
                y1,
                ..BoxNm::default()
            })
            .into(),
        ..Place::default()
    }
}

/// The box `rect`, (x0, y0, x1, y1) in nm in a cell's frame, at
/// `placement`, in the top cell's frame: each corner mirrored at the x axis
/// where the placement mirrors, rotated counterclockwise by its angle,
/// scaled by its magnification and displaced, as KLayout transforms a
/// point; the bounds of the four, rounded outward to the nanometre where
/// an angle off a quarter turn or a magnification takes them off it, by
/// however little (`outward`). A quarter turn's sine and cosine are exact,
/// so that a box placed by one stays on its nanometres. None where a corner lands past what a nm in
/// 64 bits holds, or the placement's figures aren't finite, or its
/// magnification isn't above 0.
pub(crate) fn at_placement(
    rect: (i64, i64, i64, i64),
    placement: &drc_proto::drc::Placement,
) -> Option<(i64, i64, i64, i64)> {
    let angle = placement.angle_degrees;
    let magnification = placement.magnification;
    if !angle.is_finite() || !magnification.is_finite() || magnification <= 0.0 {
        return None;
    }
    let (sin, cos) = if angle.rem_euclid(90.0) == 0.0 {
        match (angle.rem_euclid(360.0) / 90.0) as i64 {
            0 => (0.0, 1.0),
            1 => (1.0, 0.0),
            2 => (0.0, -1.0),
            _ => (-1.0, 0.0),
        }
    } else {
        angle.to_radians().sin_cos()
    };
    let (x0, y0, x1, y1) = rect;
    // What the arithmetic's own rounding can leave a coordinate off by: a few
    // units in the last place of the largest figure that makes it.
    let reach = [x0, y0, x1, y1]
        .into_iter()
        .map(|v| v.unsigned_abs() as f64)
        .fold(0.0, f64::max)
        * magnification
        + placement
            .dx_nm
            .unsigned_abs()
            .max(placement.dy_nm.unsigned_abs()) as f64;
    let noise = reach.max(1.0) * 1e-12;
    let mut corners = Vec::new();
    for (x, y) in [(x0, y0), (x0, y1), (x1, y0), (x1, y1)] {
        let (x, y) = (x as f64, y as f64);
        let y = if placement.mirror { -y } else { y };
        corners.push((
            magnification * (x * cos - y * sin) + placement.dx_nm as f64,
            magnification * (x * sin + y * cos) + placement.dy_nm as f64,
        ));
    }
    let low = |values: &mut dyn Iterator<Item = f64>| values.fold(f64::INFINITY, f64::min);
    let high = |values: &mut dyn Iterator<Item = f64>| values.fold(f64::NEG_INFINITY, f64::max);
    Some((
        outward(low(&mut corners.iter().map(|c| c.0)), noise, f64::floor)?,
        outward(low(&mut corners.iter().map(|c| c.1)), noise, f64::floor)?,
        outward(high(&mut corners.iter().map(|c| c.0)), noise, f64::ceil)?,
        outward(high(&mut corners.iter().map(|c| c.1)), noise, f64::ceil)?,
    ))
}

/// `value`, a transformed coordinate in nm, rounded outward by `round`,
/// `floor` or `ceil`, but to the nanometre that it is within `noise` of,
/// what the arithmetic's own rounding can leave it off by (a 45° turn's
/// sine isn't exact): a part in 10^12 of the figures that made it, so that
/// a real fraction of a nanometre, however small a magnification makes it,
/// still rounds outward. None where it isn't finite or is past what an i64
/// holds.
fn outward(value: f64, noise: f64, round: fn(f64) -> f64) -> Option<i64> {
    let nearest = value.round();
    let rounded = if (value - nearest).abs() < noise {
        nearest
    } else {
        round(value)
    };
    // i64::MAX as f64 rounds up to 2^63, which no i64 holds.
    (rounded.is_finite() && rounded >= i64::MIN as f64 && rounded < i64::MAX as f64)
        .then_some(rounded as i64)
}

/// A failing rule as an item of its line, of `role`: its item, its rule's
/// name and description, how many violations, over as every failing rule
/// is, the first `RULE_PLACES` of its places that have a box, of a report
/// whose top cell is `top`, with how many have one in all where it leaves
/// some out (`places_in_all`), and what accepts it, the entry that the
/// block lists of it under `key`, with its reason and the bound that it
/// states.
fn rule_item(finding: &DrcFinding<'_>, listed: &Listed, key: &str, role: &str, top: &str) -> Item {
    let entries = listed.entries(key);
    let entry = entries.get(finding.item);
    let mut boxed = finding
        .rule
        .places
        .iter()
        .map(|place| deck_place(place, top))
        .filter(|place| place.box_nm.is_set());
    let places: Vec<Place> = boxed.by_ref().take(RULE_PLACES).collect();
    let left_out = boxed.count();
    Item {
        places_in_all: if left_out == 0 {
            0
        } else {
            u64::try_from(places.len() + left_out).unwrap_or(u64::MAX)
        },
        places,
        at_most: entry.and_then(|entry| entry.at_most),
        item: finding.item.to_string(),
        quantity: finding.rule.name.clone(),
        role: role.to_string(),
        over: true,
        detail: format!(
            "{} violation(s) of {}: {}",
            finding.rule.violations, finding.deck, finding.rule.description
        ),
        accepted: entry.map_or(String::new(), |entry| entry.why.clone()),
        accepted_by: entry.map_or(String::new(), |_| KNOWN_VIOLATION.to_string()),
        ..Item::default()
    }
}

/// The rule of `deck` that reports antenna violations on `plane`, as the
/// DRC test reads them under it (answers_reading.py's `check_drc`), of the
/// hazard's failing rules, `found`; None where none is.
fn plane_rule<'a>(
    found: &'a [DrcFinding<'a>],
    deck: &DrcDeck,
    plane: &str,
) -> Option<&'a DrcFinding<'a>> {
    let description = format!("Antenna violation detected at plane {plane}");
    found.iter().find(|f| {
        f.rule.description == description && deck.rules.iter().any(|r| std::ptr::eq(r, f.rule))
    })
}

/// What came of a key's rules: its sentences, its rating, and its words,
/// as table.py's `_rules_result` gives them, the test's failure or a lead
/// as they are, the block's listing joined.
struct Rules {
    sentences: Vec<Sentence>,
    rating: Rating,
    words: String,
}

/// What came of the rules of `key`, `drc` or a decked hazard's, that fail,
/// `found`, by what the block lists of them, and what fails them,
/// `problems`, the DRC test's under the key, and its rating: Not OK where a
/// rule fails, whether the block lists it or not (`_rules_result`).
fn rules_result(
    key: &str,
    found: &[DrcFinding<'_>],
    problems: &[String],
    listed: &Listed,
) -> Result<Rules, String> {
    let alone = |sentence: Sentence, rating: Rating| Rules {
        words: sentence.words.clone(),
        sentences: vec![sentence],
        rating,
    };
    if !problems.is_empty() {
        return Ok(alone(fails(problems), Rating::NOT_OK));
    }
    let mut counts: Vec<(&str, i128)> = Vec::new();
    for finding in found {
        let violations = i128::from(finding.rule.violations);
        match counts.iter_mut().find(|(item, _)| *item == finding.item) {
            Some((_, count)) => *count += violations,
            None => counts.push((finding.item, violations)),
        }
    }
    if counts.is_empty() {
        return Ok(alone(note("No violations"), Rating::OK));
    }
    let detail: HashMap<String, String> = counts
        .iter()
        .map(|(item, count)| {
            let s = if *count == 1 { "" } else { "s" };
            (item.to_string(), format!("{count} violation{s}"))
        })
        .collect();
    let sentences = listing(key, listed, &detail, false)?;
    Ok(Rules {
        words: join(&words(&sentences)),
        sentences,
        rating: Rating::NOT_OK,
    })
}

/// What a check leaves out of the PDK's sources, as its answers say
/// (`LeftOut`), a sentence each, its `what` the subject of its `reason`:
/// "Density isn't checked: its rules are a die's, ..." (`left_out`).
pub fn left_out(omissions: &[Omission]) -> Vec<Sentence> {
    omissions
        .iter()
        .map(|o| {
            sentence(
                format!("{} {}", o.what, o.reason),
                LeftOut {
                    what: vec![o.what.clone()],
                    why: o.reason.clone(),
                    whose: Whose::PDK.into(),
                    ..LeftOut::default()
                },
            )
        })
        .collect()
}

/// A line whose result is `result`, as table.py composes it, of its
/// `sentences`: `joined` where joining their words gives it.
fn composed(mut made: Line, result: String) -> Line {
    made.joined = join(&words(&made.sentences)) == result;
    made.result = result;
    made
}

/// DRC (`drc_line`): the decks that ran, but those of a hazard alone
/// (`WHOLE`), and the rules of no hazard that a deck answers, by the DRC
/// test's `verdict` (`drc_verdict`), with what the decks as they ran leave
/// out, as the PDK's answers say (`LeftOut.drc`).
pub fn drc_line(
    report: &DrcReport,
    decked: &Decked<'_>,
    answers: &Signoff,
    listed: &Listed,
    verdict: &[(String, Vec<String>)],
) -> Result<Line, String> {
    let omissions = answers
        .left_out
        .as_option()
        .map_or(&[][..], |left| left.drc.as_slice());
    drc_line_with_omissions(report, decked, omissions, listed, verdict)
}

/// DRC (`drc_line`), taking its PDK omissions directly (from `PdkList`).
pub fn drc_line_with_omissions(
    report: &DrcReport,
    decked: &Decked<'_>,
    omissions: &[Omission],
    listed: &Listed,
    verdict: &[(String, Vec<String>)],
) -> Result<Line, String> {
    let found = findings(report, decked, DRC)?;
    let decks: Vec<Deck> = report
        .decks
        .iter()
        .filter(|deck| !WHOLE.contains(&deck.kind.to_i32()))
        .map(deck_of)
        .collect();
    let by: Vec<String> = decks.iter().map(deck_words).collect();
    let rules = rules_result(DRC, &found, problems_of(verdict, DRC), listed)?;
    let omitted = left_out(omissions);
    let mut parts = vec![rules.words];
    parts.extend(omitted.iter().map(|s| s.words.clone()));
    let mut sentences = rules.sentences;
    sentences.extend(omitted);
    let made = line("DRC", &by.join("; "), sentences, rules.rating);
    Ok(composed(
        Line {
            family: Family::DRC.into(),
            key: DRC.to_string(),
            checked_by: CheckedBy {
                decks,
                ..CheckedBy::default()
            }
            .into(),
            items: found
                .iter()
                .map(|f| rule_item(f, listed, DRC, "", &report.cell))
                .collect(),
            ..made
        },
        join(&parts),
    ))
}

/// A hazard that a deck answers (`answer.deck`), as DRC's action ran it
/// (`deck_line`): the deck, a deck of the hazard alone with its options,
/// another by the rules of it that report the hazard, and the rules that
/// the answer claims that fail, by the DRC test's `verdict`. Its items are
/// the failing rules and each antenna violation of its decks.
pub fn deck_line(
    hazard: &str,
    answer: &Answer<'_>,
    report: &DrcReport,
    decked: &Decked<'_>,
    listed: &Listed,
    verdict: &[(String, Vec<String>)],
) -> Result<Line, String> {
    let rules = decked
        .iter()
        .find(|(name, _)| *name == hazard)
        .map(|(_, rules)| rules.clone())
        .unwrap_or_default();
    let kind = rules.deck.to_i32();
    let ran: Vec<&DrcDeck> = report
        .decks
        .iter()
        .filter(|deck| deck.kind.to_i32() == kind)
        .collect();
    let whole = WHOLE.contains(&kind);
    let decks: Vec<Deck> = ran
        .iter()
        .map(|deck| Deck {
            rules: if whole {
                0
            } else {
                i32::try_from(rules.rules.len()).unwrap_or(i32::MAX)
            },
            ..deck_of(deck)
        })
        .collect();
    let mut by = if whole {
        decks.iter().map(deck_words).collect::<Vec<_>>().join("; ")
    } else {
        decks
            .iter()
            .map(|deck| {
                format!(
                    "{} {}, by the {} of its rules that report the hazard",
                    deck.tool,
                    code(&deck.deck),
                    rules.rules.len()
                )
            })
            .collect::<Vec<_>>()
            .join("; ")
    };
    let (source, guideline) = source_of(answer);
    let mut sources = Vec::new();
    if !source.is_empty() {
        let (words, structure) = qualified(source, guideline);
        by.push_str(&format!(" ({words})"));
        sources.push(structure);
    }
    let found = findings(report, decked, hazard)?;
    let mut items: Vec<Item> = found
        .iter()
        .map(|f| rule_item(f, listed, hazard, RULE, &report.cell))
        .collect();
    let entries = listed.entries(hazard);
    for deck in &ran {
        for violation in &deck.antennas {
            // Accepted as its plane's rule is, by that rule's entry.
            let rule = plane_rule(&found, deck, &violation.plane);
            let entry = rule.and_then(|rule| entries.get(rule.item));
            let cell = unless_top(&violation.cell, &report.cell);
            let place = |rect: Option<&cell_rust_proto::ledare::Rect>, role: &str| Place {
                cell: cell.clone(),
                box_nm: box_of(rect).into(),
                role: role.to_string(),
                ..Place::default()
            };
            items.push(Item {
                item: violation.cell.clone(),
                quantity: violation.plane.clone(),
                role: ANTENNA.to_string(),
                held: true,
                value: violation.ratio,
                limit: violation.limit,
                ratio: violation.figure,
                over: true,
                detail: describe_antenna(violation),
                accepted: entry.map_or(String::new(), |entry| entry.why.clone()),
                accepted_by: entry.map_or(String::new(), |_| KNOWN_VIOLATION.to_string()),
                accepted_as: match (rule, entry) {
                    (Some(rule), Some(_)) if rule.item != violation.cell => rule.item.to_string(),
                    _ => String::new(),
                },
                at_most: entry.and_then(|entry| entry.at_most),
                places: vec![
                    place(violation.gate.as_option(), "gate"),
                    place(violation.antenna.as_option(), "antenna"),
                ],
                ..Item::default()
            });
        }
    }
    let rules = rules_result(hazard, &found, problems_of(verdict, hazard), listed)?;
    let made = composed(
        line(&title(hazard)?, &by, rules.sentences, rules.rating),
        rules.words,
    );
    Ok(Line {
        family: Family::DECK.into(),
        key: hazard.to_string(),
        checked_by: CheckedBy {
            decks,
            sources,
            ..CheckedBy::default()
        }
        .into(),
        items,
        ..made
    })
}
