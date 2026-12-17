// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a block lists of a check and what that says, as table.py writes
//! it: what it accepts, by reason and bound (`_bound`, `_accepts`,
//! `_listing`), that listing it marks the block unfinished
//! (`_unfinished`), the line of a check that the block opts out of
//! (`_opted_out`), and the line of a check with nothing at risk
//! (`_absent`).

use std::collections::HashMap;

use answers_reading::COUNTED;
use list_rust_proto::ledare::{CheckEntry, PdkList};
use listing::{Dict, Entry};
use python_format::format_g;
use signoff_table_rust_proto::ledare::signoff::table::{
    Acceptance, AcceptedItem, Bound, CheckedBy, Family, Inherited, Item, LeftOut, Line, Rating,
    Sentence, Unfinishing, left_out::Whose, sentence::Of as Says,
};
use voltages_reading::python_sort;

use crate::inputs::Listed;
use crate::words::{UNLISTED, and, code, note, ratio, sentence, single};

#[cfg(test)]
#[path = "accepts_tests.rs"]
mod tests;

/// What a known violation's entries state, as an acceptance names it: an
/// entry of the exceptions file, of a sign-off check's item one in its
/// `known_violations`, of every other family's either part's.
pub const KNOWN_VIOLATION: &str = "known_violation";

/// What a guideline's decline states, as an acceptance names it: an entry
/// in the exceptions file's `guideline_declines`, of a sign-off check's
/// items by item, with their reason and bound, as `accepts_as` writes them,
/// and of G13's and a guideline deck's findings by their count, in their
/// families' words.
pub const GUIDELINE_DECLINE: &str = "guideline_decline";

/// The statements of the exceptions file's entries that accept a sign-off
/// check's items by name, with their reason and bound, as `accepts_as`
/// writes them.
pub const ENTRIES: [&str; 2] = [KNOWN_VIOLATION, GUIDELINE_DECLINE];

/// What an inherited shortfall's item names as accepting it (`Item.accepted_by`):
/// excised from the parent's own findings because a verified direct child's own
/// sign-off judges the same finding under the same effective inputs at a value
/// no better.
pub const INHERITED: &str = "inherited";

/// Every word of what accepts an item (signoff_table.proto's
/// `Item.accepted_by`), in every family: the exceptions file's entries,
/// the block's statements, its decline of a guideline, its own figure for a
/// class's transients, what the finishing passes recorded, and what a placed
/// child's own sign-off judges (`INHERITED`).
pub const ACCEPTED_BY: [&str; 16] = [
    KNOWN_VIOLATION,
    "redundant_cuts",
    "no_matched_enclosures",
    "least_widths",
    "least_end_caps",
    "least_enclosures",
    "least_spaces",
    "no_end_pads",
    "no_notch_fill",
    "forward_bias",
    "waiver",
    GUIDELINE_DECLINE,
    "transient_figure",
    "outcome",
    "pad_blocker",
    INHERITED,
];

/// What accepts an item whose entry may state a bound (`Item.at_most`) in
/// every family: an entry of the exceptions file, and a pinned count of
/// single cuts. A sign-off check's finding's decline may too (`bounds`).
pub const BOUNDED: [&str; 2] = [KNOWN_VIOLATION, "redundant_cuts"];

/// The statement of the entry that lists an item, by the item's name, as
/// `accepts_as` names each acceptance.
pub type Statement<'a> = dyn Fn(&str) -> &'static str + 'a;

/// Whether what accepts `item`, of a line of `family`, may state a bound
/// (`Item.at_most`): what `BOUNDED` names, and of a sign-off check's
/// finding, its guideline's decline, an entry by item (`ENTRIES`). G13's
/// and a guideline deck's declines count their findings and bound none.
pub fn bounds(family: Option<Family>, item: &Item) -> bool {
    let by = item.accepted_by.as_str();
    BOUNDED.contains(&by)
        || family == Some(Family::SIGNOFF)
            && item.role == crate::signoff::FINDING
            && ENTRIES.contains(&by)
}

/// Whether `acceptance`, of a line of `family`, is of the exceptions file's
/// entries by item, whose words `accepts_as` writes: a known violation's of
/// every family, and a guideline's decline of a sign-off check's line. G13's
/// and a guideline deck's declines count their findings, in their families'
/// words.
pub fn of_entries(family: Option<Family>, acceptance: &Acceptance) -> bool {
    acceptance.statement == KNOWN_VIOLATION
        || family == Some(Family::SIGNOFF) && acceptance.statement == GUIDELINE_DECLINE
}

/// The checks whose entries pin the exact count of what their items name,
/// with one of what they count as the words name it (ledare/exceptions's
/// `COUNTED`, of its plural, which a test of this crate holds it to).
pub const COUNTS: [(&str, &str); 2] = [
    ("redundant_cuts", "stated single cut"),
    ("u_shaped_diffusion", "U"),
];

/// What a counted check counts in the singular, or `None` if `check` doesn't
/// pin an exact count.
pub fn counted_singular(check: &str) -> Option<&'static str> {
    COUNTS
        .iter()
        .find_map(|&(key, noun)| (key == check).then_some(noun))
}

/// What an entry of `check` bounds (signoff_table.proto's `Bound`), and of
/// a count what it counts: a count of a check that pins one (`COUNTS`), a
/// ratio of one whose PDK list entry states `shortfall_uses_figure`, else
/// nothing that a test reads.
pub fn bound_for(check: &str, entry: Option<&CheckEntry>) -> (Bound, &'static str) {
    if let Some(counts) = counted_singular(check) {
        return (Bound::COUNT, counts);
    }
    if entry.is_some_and(|e| e.shortfall_uses_figure) {
        return (Bound::RATIO, "");
    }
    (Bound::UNREAD, "")
}

/// Like [`bound_for`], looking up `check` in `list.checks`.
pub fn bound_of_in(check: &str, list: &PdkList) -> (Bound, &'static str) {
    let entry = list.checks.iter().find(|e| e.key == check);
    bound_for(check, entry)
}

/// The check whose entries accept `line`'s items: its key's, but of the
/// spec's lines, the spec's after layout (`postlayout`).
pub fn check_of(line: &Line) -> &str {
    match line.family.as_known() {
        Some(Family::SPEC | Family::SPEC_HELD) => crate::spec_listing::POSTLAYOUT,
        _ => &line.key,
    }
}

/// `value` rounded to the nearest whole number, a tie to the even, in its
/// decimal digits, as Python's `round(value)` gives an int and an f-string
/// writes it; refused of a NaN or an infinity, in Python's words.
fn whole(value: f64) -> Result<String, String> {
    if value.is_nan() {
        return Err("cannot convert float NaN to integer".to_string());
    }
    if value.is_infinite() {
        return Err("cannot convert float infinity to integer".to_string());
    }
    let rounded = value.round_ties_even();
    if rounded == 0.0 {
        // An int has no negative zero.
        return Ok("0".to_string());
    }
    Ok(format!("{rounded:.0}"))
}

/// The bound that an entry accepts, `at_most`, the worst ratio to the
/// check's figure, in words (`_bound`): of a figure that is a least
/// (`least`), whose ratio is the figure's to the value, as the value's
/// least ratio to the figure, "at least 0.89 of the figure"; of a check
/// whose entries pin a count of what it counts, `counted`, that count, "2
/// Us"; else "at most 1.25". Refused where table.py raises: a count of a
/// NaN or an infinity, and a least of a bound of 0, or one whose ratio is
/// refused (`ratio`).
pub fn bound(at_most: f64, least: bool, counted: &str) -> Result<String, String> {
    if !counted.is_empty() {
        let count = whole(at_most)?;
        let s = if count == "1" { "" } else { "s" };
        return Ok(format!("{count} {counted}{s}"));
    }
    if least {
        if at_most == 0.0 {
            return Err("float division by zero".to_string());
        }
        return Ok(format!("at least {} of the figure", ratio(1.0 / at_most)?));
    }
    Ok(format!("at most {}", format_g(at_most)))
}

/// A group of entries by their bound, as table.py's dict keys them by
/// `at_most`: None apart, two floats alike where they are equal, as a 0 and
/// a -0 are, and a NaN alike with none. A Python dict keys two NaNs alike
/// where they are one object, which no entry's bound is: the listing's
/// reading gives each entry a float of its own (`accepts`).
fn same(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// Whether an item's bound and its acceptance's are alike: by their bits,
/// as gate.rs compares a DRC or deck item's bound with its acceptance's,
/// both copies of the one float that the listing's reading gives an entry,
/// to its acceptance and its items alike, so that a NaN is alike with
/// itself and a 0 apart from a -0; none alike with none. Of the sign-off
/// hazards' lines and of the electromigration check's pool.
pub(crate) fn same_bound(a: Option<f64>, b: Option<f64>) -> bool {
    a.map(f64::to_bits) == b.map(f64::to_bits)
}

/// What the block accepts of a check, `entries` by item, a sentence a
/// reason, in the order that the reasons first come in the items' order,
/// its items by the bound that they accept (`bound`), the bounds in their
/// order, each item with its `detail`: "Accepts `M3: V_DS` and `M4: V_DS`
/// (each at most 1.09): kicked past the rail" (`_accepts`). Refused where
/// a bound is. Each item's structure says that its bound is of a least
/// where its words read so: of a least, `least`, but not where the entries
/// pin a count, `counted`, whose words are the count (`bound`).
///
/// Its entries are as the listing's reading gives them (`Listed::entries`),
/// each bound a float of its own: so two NaN bounds are two clauses, as
/// table.py's `_accepts` gives them of the listing's entries, where a dict
/// of entries that share one NaN object, `{s: Entry("w", math.nan) for s
/// in ["M1", "M2"]}`, which no reading gives, is one clause in Python,
/// "Accepts `M1` and `M2` (each at most nan): w".
pub fn accepts(
    entries: &Dict<Entry>,
    detail: &HashMap<String, String>,
    least: bool,
    counted: &str,
) -> Result<Vec<Sentence>, String> {
    accepts_as(entries, detail, least, counted, &|_| KNOWN_VIOLATION)
}

/// What the block accepts of a check, as `accepts` writes it, each item's
/// acceptance of the statement of the entry that lists it, `statement`, by
/// its name: a sentence a statement and a reason, in the order that they
/// first come in the items' order.
pub fn accepts_as(
    entries: &Dict<Entry>,
    detail: &HashMap<String, String>,
    least: bool,
    counted: &str,
    statement: &Statement<'_>,
) -> Result<Vec<Sentence>, String> {
    let mut sorted: Vec<(&str, &Entry)> = entries
        .items
        .iter()
        .map(|(item, entry)| (item.as_str(), entry))
        .collect();
    sorted.sort_by(|a, b| a.0.cmp(b.0));
    type Bounds = Vec<(Option<f64>, Vec<(String, AcceptedItem)>)>;
    let mut by_why: Vec<((&str, &str), Bounds)> = Vec::new();
    for (item, entry) in sorted {
        let note = detail.get(item).map_or("", String::as_str);
        let text = if note.is_empty() {
            code(item)
        } else {
            format!("{} ({note})", code(item))
        };
        let accepted = AcceptedItem {
            item: item.to_string(),
            at_most: entry.at_most,
            least: least && counted.is_empty(),
            detail: note.to_string(),
            ..AcceptedItem::default()
        };
        let key = (statement(item), entry.why.as_str());
        let at = match by_why.iter().position(|(of, _)| *of == key) {
            Some(at) => at,
            None => {
                by_why.push((key, Vec::new()));
                by_why.len() - 1
            }
        };
        let bounds = &mut by_why[at].1;
        match bounds.iter().position(|(b, _)| same(*b, entry.at_most)) {
            Some(b) => bounds[b].1.push((text, accepted)),
            None => bounds.push((entry.at_most, vec![(text, accepted)])),
        }
    }
    let mut sentences = Vec::new();
    for ((statement, why), mut bounds) in by_why {
        // `bound[0] or 0.0`: None and a zero as 0, a NaN as itself.
        let key = |at_most: Option<f64>| match at_most {
            Some(value) if value != 0.0 => value,
            _ => 0.0,
        };
        python_sort::sort(&mut bounds, |a, b| key(a.0) < key(b.0));
        let mut clauses = Vec::new();
        let mut items = Vec::new();
        for (at_most, accepted) in bounds {
            let texts: Vec<&str> = accepted.iter().map(|(text, _)| text.as_str()).collect();
            let mut clause = and(&texts);
            let mut words = String::new();
            if let Some(at_most) = at_most {
                words = bound(at_most, least, counted)?;
                let each = if accepted.len() > 1 { "each " } else { "" };
                clause = format!("{clause} ({each}{words})");
            }
            clauses.push(clause);
            items.extend(accepted.into_iter().map(|(_, mut item)| {
                item.bound_words = words.clone();
                item
            }));
        }
        sentences.push(sentence(
            format!("Accepts {}: {why}", and(&clauses)),
            Acceptance {
                statement: statement.to_string(),
                why: why.to_string(),
                items,
                ..Acceptance::default()
            },
        ));
    }
    Ok(sentences)
}

/// The count that a check's entries pin, in words, "U", where its entries
/// pin a count of what it counts rather than a ratio
/// (`answers_reading.COUNTED`); "" else.
pub fn counted(check: &str) -> &'static str {
    COUNTED
        .iter()
        .find(|(key, _)| *key == check)
        .map_or("", |(_, words)| words)
}

/// What the block lists of `check`: what it accepts (`accepts`, of a
/// figure that is a least where `least`), and that listing it marks the
/// block unfinished, where it does (`unfinished`) (`_listing`).
pub fn listing(
    check: &str,
    listed: &Listed,
    detail: &HashMap<String, String>,
    least: bool,
) -> Result<Vec<Sentence>, String> {
    listing_as(check, listed, detail, least, &|_| KNOWN_VIOLATION)
}

/// What the block lists of `check`, as `listing` says it, each item's
/// acceptance of the statement of the entry that lists it, `statement`, by
/// its name (`accepts_as`).
pub fn listing_as(
    check: &str,
    listed: &Listed,
    detail: &HashMap<String, String>,
    least: bool,
    statement: &Statement<'_>,
) -> Result<Vec<Sentence>, String> {
    let entries = listed.entries(check);
    let mut sentences = accepts_as(&entries, detail, least, counted(check), statement)?;
    sentences.extend(unfinished(check, &entries, listed));
    Ok(sentences)
}

/// That listing `entries` of `check` marks the block unfinished, where it
/// does: "Listing it marks the block unfinished: no other block can use
/// it" (`_unfinished`).
pub fn unfinished(check: &str, entries: &Dict<Entry>, listed: &Listed) -> Vec<Sentence> {
    if entries.is_empty() || !listed.unfinishing.contains(check) {
        return Vec::new();
    }
    let them = if entries.len() == 1 { "it" } else { "them" };
    vec![sentence(
        format!("Listing {them} marks the block unfinished: no other block can use it"),
        Unfinishing {
            check: check.to_string(),
            ..Unfinishing::default()
        },
    )]
}

/// The line `name` of `check`, which has nothing to read (`_opted_out`):
/// the block's reason, as its exceptions file lists it in `unchecked`,
/// said so, Unchecked, its words kept as they are, a final full stop too;
/// else the report's own reason, `unchecked`, alone, Unlisted (`UNLISTED`),
/// which is the PDK's, as each test fails a block with nothing of its own
/// to read that its exceptions file doesn't list.
pub fn opted_out(name: &str, check: &str, listed: &Listed, unchecked: &str) -> Line {
    let why = listed.why_unchecked(check);
    let (words, why, whose, rating) = if why.is_empty() {
        (unchecked.to_string(), unchecked, Whose::PDK, UNLISTED)
    } else {
        (
            format!("Unchecked, as its exceptions file lists: {why}"),
            why,
            Whose::BLOCK,
            Rating::UNCHECKED,
        )
    };
    let left_out = LeftOut {
        what: vec![check.to_string()],
        why: why.to_string(),
        whose: whose.into(),
        ..LeftOut::default()
    };
    let mut line = single(name, "", sentence(words, left_out), rating);
    line.key = check.to_string();
    line
}

/// The line of a check of the electromigration check's pool where the
/// block has none of what it holds, as its report counts it: OK, as
/// nothing is at risk, `result`, checked by that count, `inventory`,
/// "Circuit inventory: no diode", which names where it counted and what,
/// not by the hazard's source, whose figure held nothing (`_absent`).
pub fn absent(name: &str, inventory: &str, result: &str) -> Line {
    let mut line = single(name, inventory, note(result), Rating::OK);
    line.checked_by = CheckedBy {
        inventory: inventory.to_string(),
        ..CheckedBy::default()
    }
    .into();
    line
}

/// The place of an item that an acceptance names it at, by the acceptance's
/// statement (`AcceptedItem.path`): a waiver's drawing, of the crossing that
/// it allows, "" of the cell's own, which has no place; a matched cuts' or
/// the rows' statement's cell; None of every other statement, whose
/// acceptance names its items by name alone.
fn place_named(item: &Item, statement: &str) -> Option<String> {
    let first = item.places.first();
    match statement {
        "waiver" => Some(first.map_or(String::new(), |p| p.drawing.clone())),
        "no_matched_enclosures" | "least_spaces" => {
            Some(first.map_or(String::new(), |p| p.cell.clone()))
        }
        _ => None,
    }
}

/// Whether `acceptance` accepts `item` (signoff_table.proto's
/// `Item.acceptance`): of the item's statement and reason, naming the item
/// by its name as the acceptance gives it (`accepted_as`, else `item`), its
/// bound to the bit and its place, or counting what it accepts.
pub fn accepts_item(acceptance: &Acceptance, item: &Item) -> bool {
    accepted_in(acceptance, item).is_some()
}

/// Where `acceptance` accepts `item` (`accepts_item`): None where it
/// doesn't; of an acceptance that counts what it accepts, Some(None); else
/// the index of its first item that names `item` (`Item.accepted_item`).
pub fn accepted_in(acceptance: &Acceptance, item: &Item) -> Option<Option<usize>> {
    if acceptance.statement != item.accepted_by || item.accepted_by.is_empty() {
        return None;
    }
    if acceptance.items.is_empty() {
        return (acceptance.why == item.accepted).then_some(None);
    }
    let name = if item.accepted_as.is_empty() {
        &item.item
    } else {
        &item.accepted_as
    };
    let bits = |at_most: Option<f64>| at_most.map(f64::to_bits);
    let at = place_named(item, &acceptance.statement);
    acceptance
        .items
        .iter()
        .position(|accepted| {
            let why = if accepted.why.is_empty() {
                &acceptance.why
            } else {
                &accepted.why
            };
            accepted.item == *name
                && *why == item.accepted
                && bits(accepted.at_most) == bits(item.at_most)
                && at.as_ref().is_none_or(|at| *at == accepted.path)
        })
        .map(Some)
}

/// Whether `inherited` accepts `item`: `item` is marked `INHERITED`, carries
/// no own reason/bound/alias, and every one of its places names `inherited.target`
/// and a non-empty instance/cell path.
pub fn inherits_item(inherited: &Inherited, item: &Item) -> bool {
    item.accepted_by == INHERITED
        && item.accepted.is_empty()
        && item.at_most.is_none()
        && item.accepted_as.is_empty()
        && !item.places.is_empty()
        && item
            .places
            .iter()
            .all(|p| p.child == inherited.target && !p.cell.is_empty())
}

/// The sentence of `line` that accepts `item`, by its index: the first
/// whose acceptance or inheritance does (`accepts_item`, `inherits_item`);
/// None where none does.
pub fn accepting(line: &Line, item: &Item) -> Option<u32> {
    line.sentences
        .iter()
        .position(|sentence| match &sentence.of {
            Some(Says::Acceptance(acceptance)) => accepts_item(acceptance, item),
            Some(Says::Inherited(inherited)) => inherits_item(inherited, item),
            _ => false,
        })
        .and_then(|at| u32::try_from(at).ok())
}

/// `line` with each item naming the sentence that accepts it
/// (`Item.acceptance`) and its item there (`Item.accepted_item`), with the
/// bound in that item's words (`Item.bound_words`), and each bound, of the
/// line, its items, and its acceptances' items, saying what it bounds
/// (`Bound`, `counts`, from `entry`'s `shortfall_uses_figure` and `COUNTS`).
pub fn link_for(line: Line, entry: Option<&CheckEntry>) -> Line {
    let (kind, counts) = bound_for(check_of(&line), entry);
    link_with_bound(line, kind, counts)
}

/// Like [`link_for`], using the `Bound` already set on `line` when present
/// (for standalone family lines and fixtures without a `PdkList`), or
/// `Bound::COUNT` for counted checks, else `Bound::UNREAD`.
pub fn link(line: Line) -> Line {
    let check = check_of(&line);
    let (kind, counts) = if let Some(counts) = counted_singular(check) {
        (Bound::COUNT, counts)
    } else {
        match line.bound.as_known() {
            Some(Bound::RATIO) => (Bound::RATIO, ""),
            Some(Bound::UNREAD) => (Bound::UNREAD, ""),
            _ => (Bound::UNREAD, ""),
        }
    };
    link_with_bound(line, kind, counts)
}

fn link_with_bound(mut line: Line, kind: Bound, counts: &str) -> Line {
    line.bound = kind.into();
    let bounding = |at_most: Option<f64>| match at_most {
        Some(_) => (kind, counts.to_string()),
        None => (Bound::BOUND_UNSPECIFIED, String::new()),
    };
    for sentence in &mut line.sentences {
        if let Some(Says::Acceptance(acceptance)) = &mut sentence.of {
            for accepted in &mut acceptance.items {
                let (bound, counts) = bounding(accepted.at_most);
                accepted.bound = bound.into();
                accepted.counts = counts;
            }
        }
    }
    let found: Vec<(Option<u32>, Option<u32>, String)> = line
        .items
        .iter()
        .map(|item| {
            let at = accepting(&line, item);
            let accepted = at.and_then(|at| match &line.sentences[at as usize].of {
                Some(Says::Acceptance(acceptance)) => accepted_in(acceptance, item)
                    .flatten()
                    .map(|i| (i, &acceptance.items[i])),
                _ => None,
            });
            (
                at,
                accepted.and_then(|(i, _)| u32::try_from(i).ok()),
                accepted.map_or(String::new(), |(_, a)| a.bound_words.clone()),
            )
        })
        .collect();
    for (item, (at, accepted_item, words)) in line.items.iter_mut().zip(found) {
        let (bound, counts) = bounding(item.at_most);
        item.acceptance = at;
        item.accepted_item = accepted_item;
        item.bound_words = words;
        item.bound = bound.into();
        item.counts = counts;
    }
    line
}
