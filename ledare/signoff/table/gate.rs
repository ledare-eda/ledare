// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The consistency of a table's data with its words (`consistent`): each
//! line's structure held to the words that the markdown has, kind by kind
//! of sentence and family by family, so that a reader of the data, as the
//! sign-off view, which reads the structure and never the words, reads
//! what the table says (decisions/signoff.md, "The sign-off table is
//! data: ..."). The markdown can't show a field that contradicts its
//! words, so this is the one check of what the view reads; each table's
//! consistency test runs it on the table's real inputs (table.bzl).

use std::collections::HashMap;

use buffa::Message;
use list_rust_proto::ledare::PdkList;
use signoff_table_rust_proto::ledare::signoff::table::{
    Acceptance, AcceptedItem, Bound, CheckedBy, Family, Item, Line, Place, SignoffTable,
    Worst as WorstData, left_out::Whose, sentence::Of as Says,
};

use crate::accepts::{
    ACCEPTED_BY, GUIDELINE_DECLINE, INHERITED, KNOWN_VIOLATION, accepting, accepts_item, bound,
    bounds, inherits_item, of_entries, same_bound,
};
use crate::drc::deck_words;
use crate::relaxed::counted;

use crate::heading::summary;
use crate::render::render;
use crate::words::{and, code, fails, hooks, join, ratio, words};
use crate::worst::{Of, Worst, at_worst};

#[cfg(test)]
#[path = "gate_tests.rs"]
mod tests;

/// The families whose "What checked it" says the DC states and the
/// activities that they read, both, as `_hooks` writes them, which
/// `consistent` holds there: the voltages' rows (MR 10). The drops name
/// their typical state otherwise (`_drops_line`), and the electromigration
/// check's pool's lines, whose words `_hooks` writes too, hold theirs in
/// their own checks (`electromigration::problems`, `poly::problems`).
const HOOKED: [Family; 1] = [Family::VOLTAGES];

/// What is inconsistent in a worst ratio's sentence, `words` of `worst`:
/// its words must be `_at_worst`'s of its structure, in one of table.py's
/// four forms (worst.rs's `Of`), which keep the words' "at least " apart
/// from the structure's `least`: said only of a least, and a least not said
/// only of several figures named in words, "their figures", whose figure
/// is 0 and unit ""; its rounded ratio its ratio's; and the items that meet
/// their figure within a tolerance among those at it.
fn worst_problems(words: &str, worst: &WorstData) -> Vec<String> {
    let mut found = Vec::new();
    let at = Worst {
        top: worst.ratio_words.clone(),
        value: worst.ratio,
        items: worst.items.clone(),
        within: worst.within.clone(),
    };
    let of = |said_least: bool| Of {
        words: worst.figure_words.clone(),
        said_least,
        least: worst.least,
        figure: worst.figure,
        unit: worst.unit.clone(),
    };
    let said = at_worst(&at, &of(true)).words == words;
    if !said && at_worst(&at, &of(false)).words != words {
        found.push("its worst's words aren't its structure's".to_string());
    }
    if said && !worst.least {
        found.push("its worst says \"at least\" of a figure that isn't a least".to_string());
    }
    if !said && worst.least && (worst.figure != 0.0 || !worst.unit.is_empty()) {
        found.push("its worst's least figure is one, but not said \"at least\"".to_string());
    }
    match ratio(worst.ratio) {
        Ok(top) if top == worst.ratio_words => {}
        Ok(_) => found.push("its worst's ratio isn't its rounded ratio's".to_string()),
        Err(why) => found.push(format!("its worst's ratio has no words: {why}")),
    }
    if !worst.within.iter().all(|item| worst.items.contains(item)) {
        found.push("its worst's items within a tolerance aren't among its items".to_string());
    }
    found
}

/// What is inconsistent in an acceptance of what the block's exceptions
/// file lists by item, `words` of `acceptance` (`_accepts`) on a line of
/// `family`, a known violation's, or a sign-off check's guideline's decline
/// (`accepts::of_entries`): its words must be "Accepts <clauses>: <why>" of
/// its structure, a clause each run of items that accept one bound, "<item>
/// (<detail>)" each, and "(each <bound>)" after them where they state one;
/// and each item's bound in words its bound's (`accepts::bound`): of a
/// least, "at least <ratio> of the figure", else "at most <bound>" or a
/// count of what a check counts. The acceptances of the families' own
/// statements, and the declines that count their findings, are their MRs'
/// (proposals/done/signoff_table_in_rust.md, "Words from structure").
fn acceptance_problems(
    words: &str,
    acceptance: &Acceptance,
    family: Option<Family>,
) -> Vec<String> {
    let mut found = Vec::new();
    if !of_entries(family, acceptance) {
        return found;
    }
    let mut clauses: Vec<String> = Vec::new();
    let mut at = 0;
    let items = &acceptance.items;
    while at < items.len() {
        let first = &items[at];
        // Two NaN bounds are two clauses, as `accepts` gives them.
        let alike = |item: &AcceptedItem| match (first.at_most, item.at_most) {
            (None, None) => true,
            (Some(a), Some(b)) => a == b,
            _ => false,
        };
        let mut end = at + 1;
        while end < items.len() && alike(&items[end]) {
            end += 1;
        }
        let texts: Vec<String> = items[at..end]
            .iter()
            .map(|item| {
                if item.detail.is_empty() {
                    code(&item.item)
                } else {
                    format!("{} ({})", code(&item.item), item.detail)
                }
            })
            .collect();
        let mut clause = and(&texts);
        if first.at_most.is_some() {
            let each = if end - at > 1 { "each " } else { "" };
            clause = format!("{clause} ({each}{})", first.bound_words);
        }
        clauses.push(clause);
        // The clause's bound, its first item's, in words, as `accepts`
        // writes it once of the bound that keys the clause, a 0 and a -0
        // alike; every item of it with those words.
        let said = match first.at_most {
            None => first.bound_words.is_empty(),
            Some(at_most) if first.least => {
                bound(at_most, true, "").is_ok_and(|words| words == first.bound_words)
            }
            Some(at_most) => std::iter::once("")
                .chain(signoff_checks::finding_counted_nouns())
                .any(|counted| {
                    bound(at_most, false, counted).is_ok_and(|words| words == first.bound_words)
                }),
        };
        for item in &items[at..end] {
            if !said || item.bound_words != first.bound_words || item.least != first.least {
                found.push(format!(
                    "its acceptance's bound of `{}` isn't its bound's words",
                    item.item
                ));
            }
        }
        at = end;
    }
    if format!("Accepts {}: {}", and(&clauses), acceptance.why) != words {
        found.push("its acceptance's words aren't its structure's".to_string());
    }
    found
}

/// What is inconsistent in a line's sentences, of the kinds whose words
/// their structure says whole: a failure's words must be `_fails`' of its
/// problems; a worst's `worst_problems`'; an acceptance of the exceptions
/// file's `acceptance_problems`'; a listing that marks the block
/// unfinished `_unfinished`'s, and what the spec's checks leave out
/// `spec_line`'s; and what the spec refuses `_refusals`'.
fn sentence_problems(line: &Line) -> Vec<String> {
    let mut found = Vec::new();
    for sentence in &line.sentences {
        match &sentence.of {
            Some(Says::Failure(failure)) => {
                if fails(&failure.problems).words != sentence.words {
                    found.push("its failure's words aren't its problems'".to_string());
                }
            }
            Some(Says::Worst(worst)) => found.extend(worst_problems(&sentence.words, worst)),
            // A spec-held guideline's shortfall that the exceptions file
            // accepts says so in its own words, which its family's block
            // holds (`spec_held_problems`).
            Some(Says::Acceptance(acceptance))
                if line.family.as_known() == Some(Family::SPEC_HELD) =>
            {
                let _ = acceptance;
            }
            Some(Says::Acceptance(acceptance)) => {
                found.extend(acceptance_problems(
                    &sentence.words,
                    acceptance,
                    line.family.as_known(),
                ));
            }
            Some(Says::Unfinishing(unfinishing)) => {
                let said = if unfinishing.check == "unsimulated" {
                    // What the spec's checks leave out (`spec_line`).
                    sentence.words
                        == "Leaving them out marks the block unfinished: no other block can use it"
                } else {
                    ["it", "them"].iter().any(|them| {
                        sentence.words
                            == format!(
                                "Listing {them} marks the block unfinished: no other block can \
                                 use it"
                            )
                    })
                };
                if !said {
                    found.push("its unfinishing's words aren't its kind's".to_string());
                }
            }
            Some(Says::LeftOut(left_out)) if left_out.whose == Whose::SPEC => {
                let said = match left_out.what.as_slice() {
                    [what] => format!("No {what}: \"{}\", as the spec says", left_out.why),
                    _ => String::new(),
                };
                if said != sentence.words {
                    found.push("its spec's refusal's words aren't its structure's".to_string());
                }
            }
            Some(Says::Inherited(inherited)) => {
                if inherited.target.is_empty()
                    || inherited.instances.is_empty()
                    || inherited.count <= 0
                {
                    found.push("its inheritance sentence is incomplete".to_string());
                }
                if crate::signoff::inherited_words(inherited) != sentence.words {
                    found.push(
                        "its inheritance sentence's words aren't its structure's".to_string(),
                    );
                }
            }
            _ => {}
        }
    }
    found
}

/// What is inconsistent in the structure of a line of MR 4's families: the
/// DRC line's "What checked it" its decks' words (`drc::deck_words`); a
/// guideline deck output's its ID's and purposes'; and an acceptance that
/// counts what G13's or the deck's line accepts, but a decline's, "Accepts
/// <statement> (<count>): <why>" of its structure (`relaxed::counted`), a
/// deck output's decline its count's and why's, and the rows' statement its
/// layer's, scopes' and why's; each item that an acceptance names accepted
/// so, with DRC's listed bound, and each item of its kind, accepted by what
/// its line's acceptances state (`contract_problems` holds what they count
/// and name); a failing rule's places its report's boxes, at most
/// `RULE_PLACES`, and an item that says how many places it left out
/// (`Item.places_in_all`) a failing rule's that carries exactly
/// `RULE_PLACES` of more, of any family's line; and a G13 item that a
/// figure holds a least's comparison of it.
pub(crate) fn drc_family_problems(line: &Line) -> Vec<String> {
    let mut found = Vec::new();
    let by = line.checked_by.as_option().cloned().unwrap_or_default();
    match line.family.as_known() {
        Some(Family::DRC) => {
            let decks: Vec<String> = by.decks.iter().map(deck_words).collect();
            if decks.join("; ") != line.by {
                found.push("its \"What checked it\" isn't its decks'".to_string());
            }
        }
        Some(Family::PACKAGE_GUIDELINE) => {
            let purposes: Vec<&str> = by.purposes.iter().map(|p| p.words.as_str()).collect();
            let mut words = format!("The DRC package's guideline deck ({})", by.deck_guideline);
            if !purposes.is_empty() {
                words.push_str(&format!("; for {}", and(&purposes)));
            }
            if words != line.by {
                found.push("its \"What checked it\" isn't its ID's and purposes'".to_string());
            }
        }
        _ => {}
    }
    let family = line.family.as_known();
    for sentence in &line.sentences {
        let Some(Says::Acceptance(accepted)) = &sentence.of else {
            continue;
        };
        let why = &accepted.why;
        let said = match family {
            // A deck output's decline: of its end pads, or of its findings
            // by their count, their places after it.
            Some(Family::PACKAGE_GUIDELINE) if accepted.statement == GUIDELINE_DECLINE => {
                sentence.words == format!("Declined by the block: {why}")
                    || (sentence
                        .words
                        .starts_with(&format!("{} finding", accepted.count))
                        && sentence
                            .words
                            .contains(&format!("; declined by the block: {why}; at ")))
            }
            // What the finishing pass recorded of G13's findings, and what
            // the end-pad pass measured, in their own words.
            Some(Family::G13) if accepted.statement == crate::relaxed::OUTCOME => {
                guidelines::relaxed_spec_by_key(&line.key).is_some_and(|spec| {
                    crate::relaxed::outcome_words(spec, accepted.count, why) == sentence.words
                })
            }
            Some(Family::PACKAGE_GUIDELINE) if accepted.statement == "pad_blocker" => {
                crate::deck_guidelines::blocker_words(accepted.count, why) == sentence.words
            }
            Some(Family::G13 | Family::PACKAGE_GUIDELINE) => {
                counted(&accepted.statement, accepted.count, why).words == sentence.words
            }
            Some(Family::ROWS) => {
                let scopes: Vec<String> = accepted
                    .items
                    .iter()
                    .map(|i| crate::relaxed::rows_of(&i.path))
                    .collect();
                let named = accepted
                    .items
                    .iter()
                    .all(|i| i.item == crate::relaxed::statement_name(&i.path));
                if !named {
                    found.push("its rows' statement isn't named by its cell".to_string());
                }
                guidelines::rows_spec_by_key(&line.key).is_some_and(|spec| {
                    sentence.words
                        == format!(
                            "Accepts {} (layers={}, {}): {why}",
                            accepted.statement,
                            spec.layer,
                            scopes.join(", ")
                        )
                })
            }
            _ => true,
        };
        if !said {
            found.push("its acceptance's words aren't its structure's".to_string());
        }
        // Each item that the acceptance names says so (what an acceptance
        // counts, `contract_problems` holds).
        if let Some(Family::DRC | Family::DECK) = family {
            // A bound is the same value where it has the same bits: the
            // item's and the acceptance's are both copies of the one
            // float that the listing's reading gives its entry, so a NaN
            // is alike with itself and a 0 apart from a -0, as the
            // listing reads them (`same_bound`).
            for accepted_item in &accepted.items {
                // Every item of the name, a later duplicate's too, and
                // every antenna violation that its rule's entry accepts.
                let wrong = line.items.iter().any(|i| {
                    let named = if i.accepted_as.is_empty() {
                        i.item == accepted_item.item
                    } else {
                        i.accepted_as == accepted_item.item
                    };
                    named
                        && (i.accepted_by != KNOWN_VIOLATION
                            || i.accepted != *why
                            || !same_bound(i.at_most, accepted_item.at_most))
                });
                if wrong {
                    found.push(format!(
                        "its item `{}` isn't accepted as its listing says",
                        accepted_item.item
                    ));
                }
            }
        }
    }
    // Each item of its kind: of LVS's, a size that differs or a warning of
    // the extraction's, over; of DRC's and a deck hazard's lines, a failing
    // rule or an antenna violation, by its role, over, accepted by the
    // exceptions file's entry alone, a rule by its own name's; of G13's,
    // over, accepted by its kind's statement, the pass's outcome or the
    // block's decline of G13, its detail no code; of a guideline deck
    // output's, a finding, over, accepted by a statement of its line's, the
    // pass's blocker or a decline; of both, placed in a cell's own frame or
    // the top cell's, never at an instance; of the rows', a statement, over,
    // accepted by it, named by its cell.
    for item in &line.items {
        let by = item.accepted_by.as_str();
        let fits = match family {
            Some(Family::LVS) => item.role.is_empty() && by.is_empty() && item.places.is_empty(),
            Some(Family::DRC) => item.role.is_empty() && (by.is_empty() || by == KNOWN_VIOLATION),
            Some(Family::DECK) => {
                matches!(item.role.as_str(), crate::drc::RULE | crate::drc::ANTENNA)
                    && (by.is_empty() || by == KNOWN_VIOLATION)
                    && (item.role == crate::drc::ANTENNA || item.accepted_as.is_empty())
            }
            Some(Family::G13) => {
                let spec = guidelines::relaxed_spec_by_key(&line.key);
                item.detail.is_empty()
                    && spec.is_some_and(|spec| {
                        [
                            spec.statement,
                            crate::relaxed::OUTCOME,
                            GUIDELINE_DECLINE,
                            INHERITED,
                            "",
                        ]
                        .contains(&by)
                    })
            }
            Some(Family::PACKAGE_GUIDELINE) => [
                "",
                "no_widening",
                "no_end_pads",
                "no_notch_fill",
                "pad_blocker",
                GUIDELINE_DECLINE,
                INHERITED,
            ]
            .contains(&by),
            Some(Family::ROWS) => guidelines::rows_spec_by_key(&line.key).is_some_and(|spec| {
                by == spec.statement
                    && item.places.first().is_some_and(|p| {
                        crate::relaxed::statement_name(&p.cell) == item.item
                            && crate::relaxed::rows_of(&p.cell) == item.detail
                    })
            }),
            _ => true,
        };
        // Of G13's and a guideline deck's, each non-inherited place is in a
        // cell's own frame or the top cell's, never at an instance; an
        // inherited item carries top-frame places naming its direct child
        // instance and target, linked to a `Says::Inherited` sentence.
        let framed = match family {
            Some(Family::G13 | Family::PACKAGE_GUIDELINE) if by == INHERITED => {
                !item.places.is_empty()
                    && item
                        .places
                        .iter()
                        .all(|p| !p.cell.is_empty() && !p.child.is_empty() && p.frame.is_empty())
                    && accepting(line, item).is_some()
            }
            Some(Family::G13 | Family::PACKAGE_GUIDELINE) => {
                item.places.iter().all(|p| p.cell.is_empty())
            }
            _ => true,
        };
        let over = match family {
            Some(
                Family::LVS | Family::DRC | Family::DECK | Family::PACKAGE_GUIDELINE | Family::ROWS,
            ) => item.over,
            Some(Family::G13) if !item.held => item.over,
            _ => true,
        };
        if !fits || !over || !framed {
            found.push(format!(
                "its item `{}` isn't of its line's kinds, or accepted so",
                item.item
            ));
        }
        // A failing rule's places are its report's boxes alone, in a cell's
        // own frame or the top cell's, a box set and its corners in order
        // (an edge's bounds may be a line), and at most the composer's
        // first `RULE_PLACES`: a violation may have several places, so
        // their number isn't held to the violations'.
        let rule = match family {
            Some(Family::DRC) => true,
            Some(Family::DECK) => item.role == crate::drc::RULE,
            _ => false,
        };
        let boxes_alone = item.places.iter().all(|p| {
            p.devices.is_empty()
                && p.nets.is_empty()
                && p.layer.is_empty()
                && p.cell.is_empty()
                && p.child.is_empty()
                && p.drawing.is_empty()
                && p.x_um.is_none()
                && p.y_um.is_none()
                && p.box_nm
                    .as_option()
                    .is_some_and(|b| b.x0 <= b.x1 && b.y0 <= b.y1)
        });
        if rule && (!boxes_alone || item.places.len() > crate::drc::RULE_PLACES) {
            found.push(format!(
                "its rule `{}` is placed by other than at most {} of its report's boxes",
                item.item,
                crate::drc::RULE_PLACES
            ));
        }
        // Places left out are a failing rule's alone, which the composer
        // caps: its item then carries the first `RULE_PLACES` exactly, of
        // more in all. Another item carries every place of its record.
        let carried = u64::try_from(item.places.len()).unwrap_or(u64::MAX);
        if item.places_in_all != 0
            && (!rule
                || item.places.len() != crate::drc::RULE_PLACES
                || item.places_in_all <= carried)
        {
            found.push(format!(
                "its item `{}` says that places were left out, but isn't a rule's first {} of \
                 more",
                item.item,
                crate::drc::RULE_PLACES
            ));
        }
    }
    // A G13 item that a figure holds is a least's comparison: the target's
    // ratio to the drawn width, short of it where the drawn is narrower.
    if family == Some(Family::G13) {
        for item in line.items.iter().filter(|i| i.held) {
            let (ratio, short) = crate::relaxed::short_of(item.value, item.limit);
            let alike =
                item.ratio.to_bits() == ratio.to_bits() || (item.ratio.is_nan() && ratio.is_nan());
            if !item.least || !alike || item.over != short {
                found.push(format!(
                    "its item `{}` isn't a least's comparison of its figure",
                    item.item
                ));
            }
        }
    }
    found
}

/// What is inconsistent in a line's items with the items' contract for a
/// view, which every family keeps alike (signoff_table.proto's `Item`
/// and `Place`):
///
/// - what accepts an item (`accepted_by`) one of the words that name it
///   (`ACCEPTED_BY`), or ""; a reason, a bound, or the name that what
///   accepts it gives it (`accepted_as`) only where something accepts it;
///   a bound only of an entry, or of a sign-off check's finding's decline
///   (`accepts::bounds`);
/// - each item naming the sentence that accepts it, where one does, and a
///   sentence that does (`Item.acceptance`, `accepts::accepts_item`): of
///   its statement and reason, naming it with its bound at its place, or
///   counting it; each acceptance that counts what it accepts named by that
///   many items; and on a line that doesn't fail, no item that a statement
///   accepts named by name by an acceptance of it that it doesn't name;
/// - the name by which what accepts an item names it (`accepted_as`) one
///   that its family gives (`alias_fits`);
/// - no place empty, and none in a cell's own frame (`frame`) that names an
///   instance too;
/// - a place of a variant (`variant_cell`, `variant`) a deck rule's or a
///   guideline deck's finding's, with both set and a box in the top cell's
///   frame (`frame` ""), as `deck_place` places a marker at the placement
///   of its variant that the deck's report lists.
///
/// What a family's acceptances name, and which items each must name, is
/// the family's block's.
#[cfg(test)]
pub(crate) fn contract_problems(line: &Line) -> Vec<String> {
    contract_problems_with_list(line, None)
}

fn contract_problems_with_list(line: &Line, list: Option<&PdkList>) -> Vec<String> {
    let mut found = Vec::new();
    // Only a spec-held line's notes and declines say what they are of, and
    // only the diode bias's line names its rule.
    let spec_held = line.family.as_known() == Some(Family::SPEC_HELD);
    let voltages = line.family.as_known() == Some(Family::VOLTAGES);
    for sentence in &line.sentences {
        // A voltage row's stale statements of forward bias say theirs.
        if voltages
            && matches!(&sentence.of, Some(Says::Note(note)) if note.kind.as_known()
                == Some(signoff_table_rust_proto::ledare::signoff::table::note::Kind::STALE_FORWARD_BIAS))
        {
            continue;
        }
        let typed = match &sentence.of {
            Some(Says::Note(note)) => note.kind.as_known()
                != Some(
                    signoff_table_rust_proto::ledare::signoff::table::note::Kind::KIND_UNSPECIFIED,
                )
                || !note.items.is_empty()
                || !note.of.is_empty()
                || !note.stages.is_empty()
                || !note.how.is_empty()
                || !note.why.is_empty(),
            Some(Says::Estimate(note)) => {
                !note.device_class.is_empty() || !note.firmness.is_empty() || !note.why.is_empty()
            }
            _ => false,
        };
        if typed && !spec_held {
            found.push(format!(
                "{:?} says what it is of as only a spec-held line's sentences do",
                sentence.words
            ));
        }
    }
    if line.family.as_known() != Some(Family::DIODE_BIAS)
        && line
            .checked_by
            .as_option()
            .is_some_and(|by| !by.rule.is_empty())
    {
        found.push("what checked it names a rule, as only the diode bias's does".into());
    }
    // What each bound bounds, of the line's check (`Line.bound`, set by
    // `accepts::link_for` from `PdkList` and `signoff_checks::counted`), set
    // exactly where a bound is; each item's item of its acceptance, the first
    // and its bound in that item's words; and words of a bound only in an
    // acceptance whose words state them, the exceptions file's entries' by
    // item (`acceptance_problems` makes them again), but a spec's.
    let check = crate::accepts::check_of(line);
    let line_bound = line.bound.as_known();
    let (kind, counts) = match list {
        Some(pdk_list) => {
            let (expected_kind, expected_counts) = crate::accepts::bound_of_in(check, pdk_list);
            if line_bound != Some(expected_kind) {
                found.push(format!(
                    "its bound kind ({line_bound:?}) doesn't match its check ({expected_kind:?}) in the PDK list"
                ));
            }
            (expected_kind, expected_counts)
        }
        None => match crate::accepts::counted_singular(check) {
            Some(counted) => {
                if line_bound != Some(Bound::COUNT) {
                    found.push(format!(
                        "its bound kind ({line_bound:?}) isn't COUNT for counted check `{check}`"
                    ));
                }
                (Bound::COUNT, counted)
            }
            None => match line_bound {
                Some(kind @ (Bound::RATIO | Bound::UNREAD)) => (kind, ""),
                _ => {
                    found.push(format!(
                        "its bound kind ({line_bound:?}) isn't RATIO or UNREAD for `{check}`"
                    ));
                    (Bound::UNREAD, "")
                }
            },
        },
    };
    let bounded = |at_most: Option<f64>, bound: Option<Bound>, of: &str| match at_most {
        Some(_) => bound == Some(kind) && of == counts,
        None => bound == Some(Bound::BOUND_UNSPECIFIED) && of.is_empty(),
    };
    for item in &line.items {
        if !bounded(item.at_most, item.bound.as_known(), &item.counts) {
            found.push(format!(
                "its item `{}` has a bound of other than its check's kind",
                item.item
            ));
        }
        let accepted = item
            .acceptance
            .and_then(|at| line.sentences.get(at as usize))
            .and_then(|sentence| match &sentence.of {
                Some(Says::Acceptance(acceptance)) => crate::accepts::accepted_in(acceptance, item)
                    .flatten()
                    .map(|at| (at, &acceptance.items[at])),
                _ => None,
            });
        let at = accepted.and_then(|(at, _)| u32::try_from(at).ok());
        let words = accepted.map_or("", |(_, a)| a.bound_words.as_str());
        if item.accepted_item != at || item.bound_words != words {
            found.push(format!(
                "its item `{}` isn't its acceptance's item, in its bound's words",
                item.item
            ));
        }
    }
    let stated = |acceptance: &Acceptance| {
        of_entries(line.family.as_known(), acceptance)
            && line.family.as_known() != Some(Family::SPEC_HELD)
    };
    for sentence in &line.sentences {
        if let Some(Says::Acceptance(acceptance)) = &sentence.of {
            for accepted in &acceptance.items {
                if !bounded(
                    accepted.at_most,
                    accepted.bound.as_known(),
                    &accepted.counts,
                ) || (!accepted.bound_words.is_empty() && !stated(acceptance))
                {
                    found.push(format!(
                        "its acceptance's item `{}` has a bound of other than its check's kind",
                        accepted.item
                    ));
                }
            }
        }
    }
    // Only a gap's width is a whole number that its value may not hold.
    let gaps = line.family.as_known() == Some(Family::GAPS_ALIKE);
    for item in line.items.iter().filter(|i| i.whole.is_some()) {
        if !gaps || item.role != crate::relaxed::GAP {
            found.push(format!("its item `{}` is whole, but no gap", item.item));
        }
    }
    // Only a matched group falls short as in its holder's cell.
    let groups = line
        .checked_by
        .as_option()
        .map_or(&[][..], |by| &by.groups[..]);
    if line.family.as_known() != Some(Family::MATCHING)
        && groups.iter().any(|group| !group.inner.is_empty())
    {
        found.push("a group of it falls short as in its holder's cell, of no matching".into());
    }
    for item in &line.items {
        let at = &item.item;
        let by = item.accepted_by.as_str();
        if !by.is_empty() && !ACCEPTED_BY.contains(&by) {
            found.push(format!(
                "its item `{at}` is accepted by {by:?}, which no word names"
            ));
        }
        if by.is_empty()
            && (!item.accepted.is_empty() || item.at_most.is_some() || !item.accepted_as.is_empty())
        {
            found.push(format!(
                "its item `{at}` carries what accepts it, but nothing accepts it"
            ));
        }
        if item.at_most.is_some() && !bounds(line.family.as_known(), item) {
            found.push(format!("its item `{at}` has a bound of no entry's"));
        }
        if item.places.iter().any(|p| *p == Place::default()) {
            found.push(format!("its item `{at}` has an empty place"));
        }
        if item
            .places
            .iter()
            .any(|p| !p.frame.is_empty() && !p.cell.is_empty())
        {
            found.push(format!(
                "its item `{at}` is in a cell's own frame, but names an instance"
            ));
        }
        let decked = match line.family.as_known() {
            Some(Family::DRC | Family::PACKAGE_GUIDELINE) => true,
            Some(Family::DECK) => item.role == crate::drc::RULE,
            _ => false,
        };
        let variant_wrong = |p: &Place| {
            let of_variant = !p.variant_cell.is_empty() || !p.variant.is_empty();
            of_variant
                && (!decked
                    || p.variant_cell.is_empty()
                    || p.variant.is_empty()
                    || !p.frame.is_empty()
                    || !p.box_nm.is_set())
        };
        if item.places.iter().any(variant_wrong) {
            found.push(format!(
                "its item `{at}` has a place of a variant other than a deck's box at its listed \
                 placement in the top cell's frame"
            ));
        }
    }
    // Each item names the sentence that accepts it, where one does, and
    // only one that does (`Item.acceptance`, `accepts::accepts_item`).
    for item in &line.items {
        let at = &item.item;
        match item.acceptance {
            Some(index) => {
                let accepts = usize::try_from(index)
                    .ok()
                    .and_then(|index| line.sentences.get(index))
                    .is_some_and(|s| match &s.of {
                        Some(Says::Acceptance(a)) => accepts_item(a, item),
                        Some(Says::Inherited(inh)) => inherits_item(inh, item),
                        _ => false,
                    });
                if !accepts {
                    found.push(format!(
                        "its item `{at}` names a sentence that doesn't accept it"
                    ));
                }
            }
            None if accepting(line, item).is_some() => found.push(format!(
                "its item `{at}` doesn't name the sentence that accepts it"
            )),
            None => {}
        }
        if !item.accepted_as.is_empty() && !alias_fits(line, item) {
            found.push(format!(
                "its item `{at}` is named {:?} by what accepts it, which its family names \
                 no item so",
                item.accepted_as
            ));
        }
    }
    // Each acceptance that counts what it accepts is named by that many
    // items, and each inheritance sentence is named by `count` items whose
    // direct instances match `instances`.
    for (index, sentence) in line.sentences.iter().enumerate() {
        match &sentence.of {
            Some(Says::Acceptance(acceptance)) => {
                if acceptance.count == 0 {
                    continue;
                }
                let naming = line
                    .items
                    .iter()
                    .filter(|i| i.acceptance.and_then(|at| usize::try_from(at).ok()) == Some(index))
                    .count();
                if i64::try_from(naming).ok() != Some(acceptance.count) {
                    found.push("its acceptance doesn't count its items".to_string());
                }
            }
            Some(Says::Inherited(inherited)) => {
                let matching: Vec<&Item> = line
                    .items
                    .iter()
                    .filter(|i| i.acceptance.and_then(|at| usize::try_from(at).ok()) == Some(index))
                    .collect();
                if i64::try_from(matching.len()).ok() != Some(inherited.count) {
                    found.push("its inheritance sentence doesn't count its items".to_string());
                }
                let direct_instances = crate::words::natural_set(
                    matching
                        .iter()
                        .flat_map(|i| &i.places)
                        .filter_map(|p| p.cell.split('/').next())
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned),
                );
                if direct_instances != inherited.instances {
                    found
                        .push("its inheritance sentence's instances aren't its items'".to_string());
                }
            }
            _ => {}
        }
    }
    // On a line that doesn't fail, an item that a statement accepts, whose
    // acceptance names its items, is named by one of the line's acceptances
    // of it, which it names: none names it otherwise.
    let failing = line
        .sentences
        .iter()
        .any(|s| matches!(s.of, Some(Says::Failure(_))));
    if failing {
        return found;
    }
    for item in line.items.iter().filter(|i| i.acceptance.is_none()) {
        let by = item.accepted_by.as_str();
        if by.is_empty() || by == crate::voltages::FORWARD_BIAS {
            continue;
        }
        let name = if item.accepted_as.is_empty() {
            &item.item
        } else {
            &item.accepted_as
        };
        let named = line.sentences.iter().any(|s| {
            matches!(&s.of, Some(Says::Acceptance(a))
                if a.statement == by && a.items.iter().any(|i| i.item == *name))
        });
        if named {
            found.push(format!(
                "its item `{}` is accepted by {by}, but no acceptance of it names it so",
                item.item
            ));
        }
    }
    found
}

/// Whether the name by which what accepts an item names it
/// (`Item.accepted_as`) is one that its family gives, of what that names:
/// a voltage finding's node's entry by its cause, "fn: overshoot"; an
/// antenna violation's plane's rule, a rule of its line's that the same
/// entry accepts (which rule reports its plane only the rule's words say,
/// and no rule reads names out of words); a matched group's rule or drops
/// as the block lists it, its members in the block's order, which the test
/// normalizes to the item's, and a group alone that the symmetry check
/// doesn't compare, both by one name of their members' every order
/// (`symmetry::report_name`); a waiver's group, of the crossing of that
/// group's keep-off; a spec-held expectation as the block lists it. Never
/// the item's own name.
fn alias_fits(line: &Line, item: &Item) -> bool {
    let alias = item.accepted_as.as_str();
    if alias == item.item {
        return false;
    }
    let known = item.accepted_by == KNOWN_VIOLATION;
    match line.family.as_known() {
        Some(Family::VOLTAGES) => known && voltages_reading::node_entry(alias).is_some(),
        Some(Family::DECK) => {
            known
                && item.role == crate::drc::ANTENNA
                && line.items.iter().any(|rule| {
                    // Accepted as that rule is, by its entry.
                    rule.role == crate::drc::RULE
                        && rule.item == alias
                        && rule.accepted_by == item.accepted_by
                        && rule.accepted == item.accepted
                        && same_bound(rule.at_most, item.at_most)
                })
        }
        Some(Family::MATCHING) => match item.role.as_str() {
            crate::matching::RULE => {
                known && crate::matching::normal_item(alias).as_deref() == Some(item.item.as_str())
            }
            crate::matching::CROSSING => {
                item.accepted_by == crate::matching::WAIVER
                    && item.item == format!("{alias}: {}", crate::matching::NO_UNRELATED)
            }
            _ => false,
        },
        Some(family @ (Family::SYMMETRY | Family::DROPS)) => {
            let drops = family == Family::DROPS;
            known
                && crate::symmetry::report_name(alias, drops)
                    == crate::symmetry::report_name(&item.item, drops)
        }
        Some(Family::SPEC_HELD) => {
            known
                && alias.split_once(": ").is_some_and(|(test, label)| {
                    reading::words::item(&format!("test_{test}"), label) == item.item
                })
        }
        _ => false,
    }
}

/// Names and reasons that a sentence's words could be read wrongly of, as
/// the tests give a family's report and listing them (the third re-check
/// of C1): " and ", ", ", "; ", ": ", " to ", "'s " and "`" in them, a
/// name that is another cell's path and its prefix ("X11's a" beside
/// X11), the composers' own words ("stand apart", "accepts",
/// "unchecked", the spec-held notes' words that the gate classified them
/// by before it read their structure, the re-check's two first, and the
/// words that the guideline deck's decline of findings is searched for),
/// and an empty name.
#[cfg(test)]
pub(crate) const HOSTILE: [&str; 30] = [
    "a and z",
    "a, z",
    "a; z",
    "a: z",
    "a to z",
    "X11's a",
    "`a`",
    "stand apart",
    "accepts",
    "unchecked",
    "X11",
    "",
    "a",
    "x, a spread of Monte Carlo samples that vary z",
    "x` falls short y",
    "Held by x",
    "x` isn't evaluated after layout",
    "x varies none of its resistors",
    "w; declined by the block: v; at x",
    // The gate-words review's, of the words that kept rules read by.
    " leading",
    "trailing ",
    "åäö 漢字",
    "with ",
    "without ",
    "before layout, ",
    "after layout, ",
    "; at ",
    "its limits at",
    "none every one some no limit",
    " — ",
];

/// Every word that a kept rule's tests put in each text field that lands
/// in or before what the rule reads: `HOSTILE`, and each character that
/// Python's `str.isspace` counts as space, and some that it doesn't
/// (`words::tests::PYTHON_SPACES`, `PYTHON_NON_SPACES`), at the start, at
/// the end and inside a word ("{c}x", "x{c}", "x{c}y").
#[cfg(test)]
pub(crate) fn hostile_text() -> Vec<String> {
    use crate::words::tests::{PYTHON_NON_SPACES, PYTHON_SPACES};
    let mut found: Vec<String> = HOSTILE.iter().map(|w| w.to_string()).collect();
    for c in PYTHON_SPACES.iter().chain(&PYTHON_NON_SPACES) {
        found.extend([format!("{c}x"), format!("x{c}"), format!("x{c}y")]);
    }
    found
}

/// What sets a text field of a report to a word.
#[cfg(test)]
pub(crate) type Setter<R> = Box<dyn Fn(&mut R, &str)>;

/// A setter of a text field of a report, by the field's name.
#[cfg(test)]
pub(crate) type Field<R> = (&'static str, Setter<R>);

/// The text fields of a report's estimates (`EstimatedFigure`'s phrase,
/// firmness, estimated, basis, source, missing), each set of every one of
/// them, by `of`.
#[cfg(test)]
pub(crate) fn estimate_fields<R: 'static>(
    of: fn(&mut R) -> &mut Vec<estimated_figure_rust_proto::ledare::EstimatedFigure>,
) -> Vec<Field<R>> {
    type Figure = estimated_figure_rust_proto::ledare::EstimatedFigure;
    let each = move |set: fn(&mut Figure, &str)| -> Setter<R> {
        Box::new(move |report: &mut R, word: &str| {
            for figure in of(report) {
                set(figure, word);
            }
        })
    };
    vec![
        ("an estimate's phrase", each(|f, w| f.phrase = w.into())),
        ("an estimate's firmness", each(|f, w| f.firmness = w.into())),
        (
            "an estimate's estimated",
            each(|f, w| f.estimated = w.into()),
        ),
        ("an estimate's basis", each(|f, w| f.basis = w.into())),
        ("an estimate's source", each(|f, w| f.source = w.into())),
        ("an estimate's missing", each(|f, w| f.missing = w.into())),
    ]
}

/// Each of `fields` of `base`, set to each word of `hostile_text`, the
/// lines that `lines` composes of it, each through the whole gate, which
/// finds nothing; a report that the composer refuses, as table.py raises
/// of it, composes no line. Each field composes some line.
#[cfg(test)]
pub(crate) fn holds_of_every_field<R: Clone>(
    base: &R,
    fields: &[Field<R>],
    lines: impl Fn(&R) -> Result<Vec<Line>, String>,
) {
    let words = hostile_text();
    for (field, set) in fields {
        let mut composed = 0;
        for word in &words {
            let mut report = base.clone();
            set(&mut report, word);
            let Ok(found) = lines(&report) else {
                continue;
            };
            for line in &found {
                composed += 1;
                assert_eq!(
                    consistent_line(line),
                    Vec::<String>::new(),
                    "{field} {word:?}: {} | {}",
                    line.by,
                    line.result
                );
            }
        }
        assert!(composed > 0, "{field}: no line composed");
    }
}

/// The doubles that a numeric rule's tests set each field to: NaN, -0, 0
/// and both infinities.
#[cfg(test)]
pub(crate) const SPECIAL: [f64; 5] = [f64::NAN, -0.0, 0.0, f64::INFINITY, f64::NEG_INFINITY];

/// A setter of a double of a report, by the field's name.
#[cfg(test)]
pub(crate) type Double<R> = (&'static str, Box<dyn Fn(&mut R, f64)>);

/// Each of `fields` of `base`, set to each of `SPECIAL` alone, the lines
/// that `lines` composes of it, each through the whole gate, which finds
/// nothing; a report that the composer refuses, as table.py raises of it,
/// composes none. How many lines it composed of each field.
#[cfg(test)]
pub(crate) fn holds_of_every_double<R: Clone>(
    base: &R,
    fields: &[Double<R>],
    lines: impl Fn(&R) -> Result<Vec<Line>, String>,
) -> Vec<(&'static str, usize)> {
    let mut composed = Vec::new();
    for (field, set) in fields {
        let mut count = 0;
        for value in SPECIAL {
            let mut report = base.clone();
            set(&mut report, value);
            let Ok(found) = lines(&report) else {
                continue;
            };
            for line in &found {
                count += 1;
                assert_eq!(
                    consistent_line(line),
                    Vec::<String>::new(),
                    "{field} {value:?}: {} | {}",
                    line.by,
                    line.result
                );
            }
        }
        composed.push((*field, count));
    }
    composed
}

/// Each change of what `line`'s bounds say (`Bound`, `counts`, the item's
/// bound's words, its acceptance's item), its words left alone, refused by
/// the whole gate; `line` itself passes. How many bounds it changed.
#[cfg(test)]
pub(crate) fn bounds_are_held(line: &Line) -> usize {
    assert_eq!(
        consistent_line(line),
        Vec::<String>::new(),
        "{}",
        line.result
    );
    let refused = |problem: &str, change: &dyn Fn(&mut Line)| {
        let found = consistent_changed(line, change);
        assert!(
            found.iter().any(|p| p.contains(problem)),
            "{problem}: {found:?} of {}",
            line.result
        );
    };
    const KIND: &str = "has a bound of other than its check's kind";
    const ITEM: &str = "isn't its acceptance's item, in its bound's words";
    let kinds = [
        Bound::BOUND_UNSPECIFIED,
        Bound::RATIO,
        Bound::COUNT,
        Bound::UNREAD,
    ];
    // As the dispatcher takes it, which sets what each bound bounds.
    let linked = crate::accepts::link(line.clone());
    let mut changed = 0;
    for (at, item) in linked.items.iter().enumerate() {
        if item.at_most.is_none() {
            continue;
        }
        changed += 1;
        for other in kinds
            .into_iter()
            .filter(|k| Some(*k) != item.bound.as_known())
        {
            refused(KIND, &|l: &mut Line| l.items[at].bound = other.into());
        }
        refused(KIND, &|l: &mut Line| l.items[at].counts.push('s'));
        refused(ITEM, &|l: &mut Line| l.items[at].bound_words.push('!'));
        refused(ITEM, &|l: &mut Line| {
            let item = &mut l.items[at];
            item.accepted_item = Some(item.accepted_item.map_or(0, |i| i + 1));
        });
    }
    for (s, sentence) in linked.sentences.iter().enumerate() {
        let Some(Says::Acceptance(acceptance)) = &sentence.of else {
            continue;
        };
        for (i, accepted) in acceptance.items.iter().enumerate() {
            if accepted.at_most.is_none() {
                continue;
            }
            changed += 1;
            for other in kinds
                .into_iter()
                .filter(|k| Some(*k) != accepted.bound.as_known())
            {
                refused(KIND, &|l: &mut Line| {
                    if let Some(Says::Acceptance(a)) = &mut l.sentences[s].of {
                        a.items[i].bound = other.into();
                    }
                });
            }
        }
    }
    changed
}

/// What `consistent` finds of a table of `line` alone, on sky130A, with
/// its introduction as `compose` fills it: the tests' way to hold a
/// composed line to the whole gate. The dispatcher takes the line
/// (`Slot::line`), which names each item's acceptance.
#[cfg(test)]
pub(crate) fn consistent_line(line: &Line) -> Vec<String> {
    consistent_changed(line, |_| {})
}

/// What `consistent` finds of a table of `line` alone, as
/// `consistent_line` makes it, its line changed by `change` after the
/// dispatcher took it: a test's mutation of what the dispatcher sets.
#[cfg(test)]
pub(crate) fn consistent_changed(line: &Line, change: impl Fn(&mut Line)) -> Vec<String> {
    let mut processes = vec![crate::table::process_table(
        "sky130A",
        &[crate::lines::Slot::line(line.clone())],
    )];
    for part in &mut processes[0].parts {
        for line in &mut part.lines {
            change(line);
        }
    }
    let introduction = crate::render::introduction(&processes);
    consistent(&SignoffTable {
        target: "//t:t_signoff_table".into(),
        block: "//t:t".into(),
        processes,
        introduction,
        ..SignoffTable::default()
    })
}

/// The items' contract of `line` as the dispatcher takes it, each item
/// naming its acceptance (`accepts::link`), alone of the gate's blocks.
#[cfg(test)]
pub(crate) fn contract_of(line: &Line) -> Vec<String> {
    contract_problems(&crate::accepts::link(line.clone()))
}

/// What is inconsistent in a table's data, whose words and structure are
/// kept side by side: its introduction (`render::introduction`) its lines';
/// each part's basis and its lines', and its heading's counts its lines'
/// (`heading::summary`); each line's result where it is its sentences' words
/// joined (`words::join`); each sentence that its structure says whole, a
/// failure's or a worst's (`sentence_problems`); what follows its rating,
/// its clauses' words joined by "; " where it has clauses; the DC states and
/// the activities that it read said in what checked it (`_hooks`), and a
/// voltage row's own structure (`voltages::inconsistent`); the flags that
/// its heading and the introduction read, as table.py reads them of its words;
/// and the data rendered.
pub fn consistent(table: &SignoffTable) -> Vec<String> {
    consistent_inner(table, None)
}

/// Like [`consistent`], additionally verifying every line's `Line.bound`
/// against each process's `PdkList` (`shortfall_uses_figure`).
pub fn consistent_with_lists(
    table: &SignoffTable,
    lists: &HashMap<String, PdkList>,
) -> Vec<String> {
    consistent_inner(table, Some(lists))
}

fn consistent_inner(table: &SignoffTable, lists: Option<&HashMap<String, PdkList>>) -> Vec<String> {
    let mut found = Vec::new();
    if table.introduction != crate::render::introduction(&table.processes) {
        found.push("its introduction isn't its lines'".to_string());
    }
    for process in &table.processes {
        let mut unimpl_keys: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for entry in &process.unimplemented {
            if entry.key.trim().is_empty() {
                found.push(format!(
                    "{}: an unimplemented entry has an empty key",
                    process.pdk
                ));
            } else if !unimpl_keys.insert(entry.key.as_str()) {
                found.push(format!(
                    "{}: duplicate unimplemented entry {:?}",
                    process.pdk, entry.key
                ));
            }
            if entry.check.trim().is_empty() {
                found.push(format!(
                    "{} {}: unimplemented entry has an empty title",
                    process.pdk, entry.key
                ));
            }
            if entry.reason.trim().is_empty() {
                found.push(format!(
                    "{} {}: unimplemented entry has an empty reason",
                    process.pdk, entry.key
                ));
            }
        }
        for part in &process.parts {
            if summary(&part.lines) != (part.summary.clone(), part.counts.clone()) {
                found.push(format!(
                    "{} {:?}: its heading's counts aren't its lines'",
                    process.pdk, part.basis
                ));
            }
            for line in &part.lines {
                let at = format!("{} {}", process.pdk, line.check);
                if unimpl_keys.contains(line.key.as_str()) {
                    found.push(format!(
                        "{at}: unimplemented entry {:?} must not appear as a row among findings",
                        line.key
                    ));
                }
                if line.basis != part.basis {
                    found.push(format!("{at}: its basis isn't its part's"));
                }
                if line.joined && join(&words(&line.sentences)) != line.result {
                    found.push(format!("{at}: its result isn't its sentences joined"));
                }
                for problem in sentence_problems(line) {
                    found.push(format!("{at}: {problem}"));
                }
                let process_list = match lists {
                    Some(map) => match map.get(&process.pdk) {
                        Some(list) => Some(list),
                        None => {
                            found.push(format!("{at}: no PdkList given for {}", process.pdk));
                            None
                        }
                    },
                    None => None,
                };
                for problem in contract_problems_with_list(line, process_list) {
                    found.push(format!("{at}: {problem}"));
                }
                for problem in drc_family_problems(line) {
                    found.push(format!("{at}: {problem}"));
                }
                for problem in crate::relaxed::gaps_problems(line) {
                    found.push(format!("{at}: {problem}"));
                }
                // MR 6: what a matching line's words and its other
                // structure decide of it.
                for problem in crate::matching::problems_of_line(line) {
                    found.push(format!("{at}: {problem}"));
                }
                for problem in spec_problems(line) {
                    found.push(format!("{at}: {problem}"));
                }
                for problem in spec_held_problems(line) {
                    found.push(format!("{at}: {problem}"));
                }
                let clauses: Vec<&str> = line.rests_on.iter().map(|r| r.words.as_str()).collect();
                if !clauses.is_empty() && clauses.join("; ") != line.resting {
                    found.push(format!("{at}: what follows its rating isn't its clauses"));
                }
                // MR 5's: what a sign-off hazard's line holds of its own;
                // and the PDK's omissions on DRC's line, each "<what>
                // <reason>" (`left_out`).
                if line.family.as_known() == Some(Family::SIGNOFF) {
                    for problem in crate::signoff::problems(line) {
                        found.push(format!("{at}: {problem}"));
                    }
                }
                // MR 7: the Symmetry and the Drops lines' items, acceptances,
                // order, clauses and what checked them.
                for problem in crate::symmetry::problems_of_line(line) {
                    found.push(format!("{at}: {problem}"));
                }
                // MR 13's: what an electromigration or poly line holds of
                // its own.
                let own = match line.family.as_known() {
                    Some(Family::ELECTROMIGRATION) => crate::electromigration::problems(line),
                    Some(Family::POLY_CURRENTS) => crate::poly::problems(line),
                    _ => Vec::new(),
                };
                for problem in own {
                    found.push(format!("{at}: {problem}"));
                }
                // MR 12's: what a line of the resistor currents, the
                // high-voltage wells, hot carriers or diode bias holds of
                // its own.
                for problem in crate::pool_shared::problems(line) {
                    found.push(format!("{at}: {problem}"));
                }
                if line.family.as_known() == Some(Family::DRC) {
                    for sentence in &line.sentences {
                        if let Some(Says::LeftOut(left_out)) = &sentence.of
                            && left_out.whose == Whose::PDK
                            && !matches!(left_out.what.as_slice(),
                                [what] if format!("{what} {}", left_out.why) == sentence.words)
                        {
                            found.push(format!("{at}: an omission isn't its words"));
                        }
                    }
                }
                // The DC states and the activities that a line read, which
                // `_hooks` says in what checked it of the families that write
                // it so (`HOOKED`), and a voltage row's own structure (MR 10).
                let read = &line.checked_by;
                let hooked = line.family.as_known().is_some_and(|f| HOOKED.contains(&f));
                if hooked && !(read.states.is_empty() && read.activities.is_empty()) {
                    let hooks = hooks(&read.states, &read.activities, &mut CheckedBy::default());
                    if !line.by.contains(&hooks) {
                        found.push(format!("{at}: what checked it doesn't say its hooks"));
                    }
                }
                if line.family.as_known() == Some(Family::VOLTAGES) {
                    for problem in crate::voltages::inconsistent(line) {
                        found.push(format!("{at}: {problem}"));
                    }
                }
                let mut marked = line.clone();
                crate::heading::marked(&mut marked);
                if (
                    line.against_estimate,
                    line.own_transients,
                    line.rests_on_figure,
                ) != (
                    marked.against_estimate,
                    marked.own_transients,
                    marked.rests_on_figure,
                ) {
                    found.push(format!("{at}: its flags aren't its resting's"));
                }
            }
        }
    }
    if let Err(why) = render(table) {
        found.push(format!("it doesn't render: {why}"));
    }
    found
}

/// What is inconsistent in the spec's line (MR 8; spec.rs): each clause
/// after its rating a mismatch of Ledare's choosing in `_resting`'s words,
/// "with ..." or "without ...", or a run's netlist, said of its run, the
/// mismatches first and each run once in its order; each sentence of what its checks leave out, the
/// block's, `describe_unsimulated`'s words of its kinds and why; and no
/// item, as the spec view shows its expectations. Of any other line,
/// nothing.
fn spec_problems(line: &Line) -> Vec<String> {
    use signoff_table_rust_proto::ledare::signoff::table::{Family, resting};
    let mut found = Vec::new();
    if line.family.as_known() != Some(Family::SPEC) || line.check != "Spec" {
        return found;
    }
    // The runs whose netlists a clause may be of, in their order; a
    // mismatch's clause, as `_resting` writes it, "with ..." or "without
    // ...", comes before them, each run's once after its heading, and at
    // most one post-layout subset clause after them ("after layout, ...").
    const RUNS: [&str; 2] = ["before layout, ", "after layout, "];
    let mut after: Option<usize> = None;
    let mut saw_subset = false;
    for clause in &line.rests_on {
        let run = RUNS.iter().position(|run| clause.words.starts_with(run));
        let fits = match (clause.kind.as_known(), run) {
            (Some(resting::Kind::MISMATCH), None) => {
                after.is_none()
                    && !saw_subset
                    && ["with ", "without "]
                        .iter()
                        .any(|lead| clause.words.starts_with(lead))
            }
            (Some(resting::Kind::NETLIST), Some(run)) => {
                let later = !saw_subset && after.is_none_or(|last| run > last);
                after = Some(run);
                later
            }
            (Some(resting::Kind::POSTLAYOUT_SUBSET), Some(1)) => {
                let ok = !saw_subset && clause.words.len() > RUNS[1].len();
                saw_subset = true;
                ok
            }
            _ => false,
        };
        if !fits {
            found.push(format!(
                "a clause after its rating, {:?}, isn't a mismatch's or a run's netlist's, or a \
                 post-layout subset's, in their order",
                clause.words
            ));
        }
    }
    found.extend(unsimulated_problems(line));
    if !line.items.is_empty() {
        found.push("it has items, which the spec view shows".to_string());
    }
    found
}

/// What is inconsistent in what a line says that the spec's checks leave
/// out: each `LeftOut` the block's, in `describe_unsimulated`'s words of
/// its kinds and why (`spec::unsimulated_words`).
fn unsimulated_problems(line: &Line) -> Vec<String> {
    let mut found = Vec::new();
    for sentence in &line.sentences {
        if let Some(Says::LeftOut(left)) = &sentence.of {
            let said = crate::spec::unsimulated_words(&left.what, &left.why);
            if left.whose.as_known() != Some(Whose::BLOCK)
                || said.as_deref() != Some(sentence.words.as_str())
            {
                found.push(format!(
                    "what its checks leave out, {:?}, isn't its kinds' and why",
                    sentence.words
                ));
            }
        }
    }
    found
}

/// What is inconsistent in a guideline that only a limit of the spec holds
/// (MR 9; spec_held.rs), as its words decide it:
///
/// - its key the kind of what holds it, which its "What checked it" names,
///   `holds=<key>`; what checked it the guideline's one source, a
///   guideline's, and its purposes, alone, which its words end with;
/// - what follows its rating, of the resistors' line alone, clauses of the
///   mismatches of Ledare's choosing ("with ..." or "without ..."), of every
///   line then the wiring that a `pex` reduced and a post-layout subset, each
///   at most once ("after layout, ..."), and an estimate that the block
///   declines, a
///   `DECLINED` note of the words of its decline, the one that the clause
///   of what it declines names, where that clause names one;
/// - what its checks leave out the block's, as the spec's line says it;
/// - Unchecked of a supply's wiring that was simulated without its
///   resistance (`WITHOUT_RESISTANCE`), whose limits hold nothing;
/// - its items, each a holding limit's at a stage that holds it, once, and
///   of no other field;
/// - each of its notes of a kind (`Note.kind`), its words those that
///   `spec_held::note_words` makes of its structure, whole, but a test's
///   error's, whose words its report gives, of a stage that holds it; a
///   shortfall's, an error's and a limit's stated at only some evaluations
///   on a line Not followed, and none else there;
/// - each item that falls short its one sentence: of no entry, a note of
///   its shortfall by its name and stage, each such note an item's; of an
///   entry, an acceptance whose words are its shortfall's with the entry's
///   reason; and of a line that no shortfall rates, every limit that it is
///   held by (a `HELD_BY` note's) an item at each stage, unless a note says
///   that the stage doesn't evaluate it (`UNEVALUATED`), and every item's
///   limit one that it is held by or that a stage doesn't evaluate, but of
///   a line that says only what a stage doesn't evaluate, whose notes name
///   no other limit.
///
/// No rule reads a name out of a sentence's words, nor tells a sentence's
/// kind by them: a note's kind is its structure's. Of any other line,
/// nothing.
fn spec_held_problems(line: &Line) -> Vec<String> {
    use holds_rust_proto::ledare::Holds;
    use signoff_table_rust_proto::ledare::signoff::table::{
        CheckedBy, Family, Item, Note, Rating, Source, estimate_note, note::Kind as NoteKind,
        resting,
    };
    let mut found = Vec::new();
    if line.family.as_known() != Some(Family::SPEC_HELD) {
        return found;
    }
    let resistors = line.key == "RESISTOR_SIZE";
    let (stages, held_kind): (&[&str], Option<Holds>) = match line.key.as_str() {
        "RESISTOR_SIZE" => (
            &[crate::spec_held::BEFORE, crate::spec_held::AFTER],
            Some(Holds::RESISTOR_SIZE),
        ),
        "SUPPLY_WIRING" => (&[crate::spec_held::AFTER], Some(Holds::SUPPLY_WIRING)),
        _ => (&[], None),
    };
    if held_kind.is_none() {
        found.push(format!(
            "its key, {:?}, isn't the guideline's that it holds",
            line.key
        ));
    }
    // What checked it: the guideline's source and its purposes, alone, its
    // words theirs (`spec_held::by_words`), whole.
    let by = line.checked_by.as_option().cloned().unwrap_or_default();
    let said_by = match (by.sources.as_slice(), held_kind) {
        ([source], Some(kind)) if source.guideline => {
            let purposes = crate::words::purpose_words(&by.purposes);
            let alone = CheckedBy {
                sources: vec![Source {
                    words: source.words.clone(),
                    guideline: true,
                    ..Source::default()
                }],
                purposes: by.purposes.clone(),
                ..CheckedBy::default()
            };
            alone == by && line.by == crate::spec_held::by_words(kind, &source.words, &purposes)
        }
        _ => false,
    };
    if !said_by {
        found.push("its source isn't one guideline's, with its purposes, as it says".to_string());
    }
    // What follows its rating: on the resistors' line, any mismatch clauses
    // ("with " or "without "), followed on either spec-held guideline by at
    // most one clause of the netlist after layout and then one of a
    // post-layout subset (each "after layout, ...").
    const AFTER_LEAD: &str = "after layout, ";
    let mut saw_netlist = false;
    let mut saw_subset = false;
    for clause in &line.rests_on {
        let fits = match clause.kind.as_known() {
            Some(resting::Kind::MISMATCH) => {
                resistors
                    && !saw_netlist
                    && !saw_subset
                    && clause.holds.is_empty()
                    && (clause.words.starts_with("with ") || clause.words.starts_with("without "))
            }
            Some(resting::Kind::NETLIST) => {
                let ok = !saw_netlist
                    && !saw_subset
                    && clause.holds.is_empty()
                    && clause.words.starts_with(AFTER_LEAD)
                    && clause.words.len() > AFTER_LEAD.len();
                saw_netlist = true;
                ok
            }
            Some(resting::Kind::POSTLAYOUT_SUBSET) => {
                let ok = !saw_subset
                    && clause.holds.is_empty()
                    && clause.words.starts_with(AFTER_LEAD)
                    && clause.words.len() > AFTER_LEAD.len();
                saw_subset = true;
                ok
            }
            _ => false,
        };
        if !fits {
            found.push(format!(
                "a clause after its rating, {:?}, isn't a resistor's mismatch, the netlist \
                 after layout or a post-layout subset, in their order",
                clause.words
            ));
        }
    }
    if !line.resting.is_empty() && line.rests_on.is_empty() {
        found.push("what follows its rating has no clause".to_string());
    }
    // Each estimate that the block declines, of the resistors' line, which
    // it leaves Unchecked: its words those that its structure makes
    // (`spec_held::decline_words`), whole.
    for sentence in &line.sentences {
        if let Some(Says::Estimate(note)) = &sentence.of {
            let declines = resistors
                && note.kind.as_known() == Some(estimate_note::Kind::DECLINED)
                && line.rating.as_known() == Some(Rating::UNCHECKED)
                && crate::spec_held::decline_words(note) == sentence.words;
            if !declines {
                found.push(format!(
                    "{:?} isn't a decline of the estimate that it names",
                    sentence.words
                ));
            }
        }
    }
    found.extend(unsimulated_problems(line));
    // Its items.
    let mut seen: Vec<(&str, &str)> = Vec::new();
    for item in &line.items {
        let bare = Item {
            item: item.item.clone(),
            state: item.state.clone(),
            over: item.over,
            accepted: item.accepted.clone(),
            accepted_by: item.accepted_by.clone(),
            // The entry's name and bound, of an item that it accepts.
            accepted_as: if item.accepted_by.is_empty() {
                String::new()
            } else {
                item.accepted_as.clone()
            },
            at_most: if item.accepted_by.is_empty() {
                None
            } else {
                item.at_most
            },
            acceptance: item.acceptance,
            // What its bound bounds, its acceptance's item and its words,
            // which `contract_problems` holds.
            bound: item.bound,
            counts: item.counts.clone(),
            bound_words: item.bound_words.clone(),
            accepted_item: item.accepted_item,
            ..Item::default()
        };
        let at = stages.iter().position(|stage| *stage == item.state);
        let ordered = seen
            .last()
            .is_none_or(|(_, last)| stages.iter().position(|s| s == last) <= at);
        // By their bytes, so that a bound of NaN is its own copy's equal
        // ("the same double to the bit").
        let alone = bare.encode_to_vec() == item.encode_to_vec();
        if at.is_none() || !alone || !ordered || seen.contains(&(&item.item, &item.state)) {
            found.push(format!(
                "{:?} isn't an item of a stage that holds it, once, alone, but of {:?}",
                item.item, item.state
            ));
        }
        seen.push((&item.item, &item.state));
        if !item.over && !(item.accepted.is_empty() && item.accepted_by.is_empty()) {
            found.push(format!(
                "{:?} is accepted, but doesn't fall short",
                item.item
            ));
        }
        if !item.accepted_by.is_empty()
            && (item.accepted_by != KNOWN_VIOLATION || item.state != crate::spec_held::AFTER)
        {
            found.push(format!(
                "{:?} is accepted, but not after layout by an entry",
                item.item
            ));
        }
    }
    // Each note of its kind, its words those that its structure makes
    // (`spec_held::note_words`), whole. Each kind holds
    // the fields that it uses, of their counts, the others empty, its stages
    // the line's, and sits on a line of the ratings that table.py gives it
    // (signoff_table.proto's `Note.Kind`).
    let rating = line.rating.as_known();
    let mut noted: Vec<&Note> = Vec::new();
    for sentence in &line.sentences {
        let Some(Says::Note(note)) = &sentence.of else {
            continue;
        };
        let words = sentence.words.as_str();
        // How many of a field a kind holds: none, one, or one or more.
        #[derive(Clone, Copy)]
        enum Count {
            None,
            One,
            Many,
        }
        let counted = |n: usize, count: Count| match count {
            Count::None => n == 0,
            Count::One => n == 1,
            Count::Many => n >= 1,
        };
        use Count::{Many, None as Empty, One};
        use Rating::{NOT_FOLLOWED, OK, UNCHECKED};
        let (items, of, staged, ratings): (Count, Count, Count, &[Rating]) = match note
            .kind
            .as_known()
        {
            Some(NoteKind::FALLS_SHORT) => (One, Empty, One, &[NOT_FOLLOWED]),
            Some(NoteKind::HELD_BY) if resistors => (Many, Many, Empty, &[OK, UNCHECKED]),
            Some(NoteKind::HELD_BY) => (Many, Empty, Empty, &[OK]),
            Some(NoteKind::UNEVALUATED) => (One, Empty, One, &[UNCHECKED]),
            Some(NoteKind::UNUSED) if resistors => (Many, Empty, Empty, &[OK, UNCHECKED]),
            Some(NoteKind::NO_LIMIT) => (Empty, Many, Empty, &[UNCHECKED]),
            Some(NoteKind::MIXED) => (One, Empty, Many, &[NOT_FOLLOWED]),
            Some(NoteKind::ERRS) => (One, Empty, One, &[NOT_FOLLOWED]),
            Some(NoteKind::NO_SPEC) => (Empty, Empty, Empty, &[UNCHECKED]),
            Some(NoteKind::WITHOUT_RESISTANCE) if !resistors => (Many, Empty, Empty, &[UNCHECKED]),
            Some(NoteKind::POSTLAYOUT_SUBSET) => (Many, One, Empty, &[OK, NOT_FOLLOWED, UNCHECKED]),
            _ => (Empty, Empty, Empty, &[]),
        };
        let mixed = note.kind.as_known() == Some(NoteKind::MIXED);
        let how_fits = if mixed {
            note.how.len() == note.stages.len()
                && note
                    .how
                    .iter()
                    .all(|how| ["every one", "some", "none"].contains(&how.as_str()))
        } else {
            note.how.is_empty()
        };
        let errs = note.kind.as_known() == Some(NoteKind::ERRS);
        let subset = note.kind.as_known() == Some(NoteKind::POSTLAYOUT_SUBSET);
        let fields = counted(note.items.len(), items)
            && (counted(note.of.len(), of) || (errs && note.of.len() == 1))
            && (errs || subset || note.why.is_empty())
            && counted(note.stages.len(), staged)
            // A limit stated at only some evaluations names each stage that
            // evaluates it, of either line; every other note one of its
            // line's.
            && note.stages.iter().all(|stage| {
                if mixed {
                    [crate::spec_held::BEFORE, crate::spec_held::AFTER].contains(&stage.as_str())
                } else {
                    stages.contains(&stage.as_str())
                }
            })
            && how_fits;
        match note.kind.as_known() {
            None | Some(NoteKind::KIND_UNSPECIFIED) => {
                found.push(format!("{words:?} is a note of no kind"));
            }
            Some(_) => {
                let made = held_kind.and_then(|kind| crate::spec_held::note_words(note, kind));
                if made.as_deref() != Some(words) {
                    found.push(format!("{words:?} isn't its note's words"));
                }
            }
        }
        if !fields {
            found.push(format!("{words:?} holds other fields than its kind's"));
        }
        if !rating.is_some_and(|rating| ratings.contains(&rating)) {
            found.push(format!("{words:?} isn't a note of its rating"));
        }
        noted.push(note);
    }
    // Its rating, of what its sentences say: Not followed of a shortfall, a
    // test's error, a limit stated at only some evaluations; Unchecked of a
    // stage that doesn't evaluate a limit, no limit, no spec, a decline or
    // what its checks leave out; OK of nothing of those.
    let of_kinds = |kinds: &[NoteKind]| {
        noted
            .iter()
            .any(|n| n.kind.as_known().is_some_and(|k| kinds.contains(&k)))
    };
    let failing = of_kinds(&[NoteKind::FALLS_SHORT, NoteKind::MIXED, NoteKind::ERRS])
        || line
            .sentences
            .iter()
            .any(|s| matches!(s.of, Some(Says::Acceptance(_))));
    let unchecking = of_kinds(&[
        NoteKind::UNEVALUATED,
        NoteKind::NO_LIMIT,
        NoteKind::NO_SPEC,
        NoteKind::WITHOUT_RESISTANCE,
    ]) || line
        .sentences
        .iter()
        .any(|s| matches!(s.of, Some(Says::Estimate(_)) | Some(Says::LeftOut(_))));
    let rated = match rating {
        Some(Rating::NOT_FOLLOWED) => failing,
        Some(Rating::UNCHECKED) => !failing && unchecking,
        Some(Rating::OK) => !failing && !unchecking,
        _ => false,
    };
    if !rated {
        found.push(format!(
            "its rating, {:?}, isn't what its sentences say",
            line.result
        ));
    }
    let kind_of = |kind: NoteKind| {
        noted
            .iter()
            .copied()
            .filter(move |n| n.kind.as_known() == Some(kind))
    };
    let short_of = |item: &Item| {
        let mut words = format!("{} falls short {}", code(&item.item), item.state);
        if !item.accepted.is_empty() {
            words.push_str(&format!(
                ", which its exceptions file accepts: {}",
                item.accepted
            ));
        }
        words
    };
    // Each item that falls short its one sentence of it: of no entry, a
    // note of its shortfall, of its name and stage; of an entry, an
    // acceptance whose words are its shortfall's with the entry's reason.
    for item in line.items.iter().filter(|i| i.over) {
        let sentences = if item.accepted_by.is_empty() {
            kind_of(NoteKind::FALLS_SHORT)
                .filter(|n| n.items == [item.item.as_str()] && n.stages == [item.state.as_str()])
                .count()
        } else {
            line.sentences
                .iter()
                .filter(|s| {
                    matches!(&s.of, Some(Says::Acceptance(a)) if a.statement == KNOWN_VIOLATION
                        && a.items.len() == 1)
                        && s.words == short_of(item)
                })
                .count()
        };
        if sentences == 0 {
            found.push(format!(
                "{:?} falls short, which its words don't say",
                item.item
            ));
        }
    }
    for note in kind_of(NoteKind::FALLS_SHORT) {
        let of_item = line.items.iter().any(|i| {
            i.over
                && i.accepted_by.is_empty()
                && note.items == [i.item.as_str()]
                && note.stages == [i.state.as_str()]
        });
        if !of_item {
            found.push(format!("the shortfall of {:?} is no item's", note.items));
        }
    }
    // Each acceptance of a shortfall that the exceptions file accepts, of
    // the entry.
    for sentence in &line.sentences {
        if let Some(Says::Acceptance(acceptance)) = &sentence.of {
            let accepting = line
                .items
                .iter()
                .filter(|i| i.over && !i.accepted_by.is_empty() && short_of(i) == sentence.words)
                .count();
            if acceptance.statement != KNOWN_VIOLATION
                || acceptance.items.len() != 1
                || accepting == 0
            {
                found.push(format!(
                    "{:?} isn't an acceptance of the shortfall that it accepts",
                    sentence.words
                ));
            }
        }
    }
    if !failing {
        // Of a line that no shortfall rates: every limit that it is held by,
        // at every stage, unless a stage doesn't evaluate it, by the notes'
        // structure.
        let unevaluated = |name: &str, stage: &str| {
            kind_of(NoteKind::UNEVALUATED).any(|n| n.items == [name] && n.stages == [stage])
        };
        let mut names: Vec<&str> = Vec::new();
        for item in &line.items {
            if !names.contains(&item.item.as_str()) {
                names.push(&item.item);
            }
        }
        // The limits that would hold it but for the wiring's resistance count
        // as those that hold it.
        let holding = || kind_of(NoteKind::HELD_BY).chain(kind_of(NoteKind::WITHOUT_RESISTANCE));
        for note in holding() {
            if note.items.is_empty() || !note.items.iter().all(|n| names.contains(&n.as_str())) {
                found.push(format!(
                    "its holding by {:?} isn't of its items' limits",
                    note.items
                ));
            }
        }
        // Its words name what holds it where they say what does ("Held by
        // ..."); a line Unchecked by what a stage doesn't evaluate alone
        // names only those, as table.py's says them alone; one that says
        // neither, of no limit that holds it, has no item.
        let held_by = holding().next().is_some();
        let unevaluated_any = kind_of(NoteKind::UNEVALUATED).next().is_some();
        for name in &names {
            let named = holding().any(|n| n.items.iter().any(|i| i == name))
                || stages.iter().any(|stage| unevaluated(name, stage))
                || (!held_by && unevaluated_any);
            if !named {
                found.push(format!("{name:?} is an item of no limit that holds it"));
            }
            for stage in stages {
                let item = line
                    .items
                    .iter()
                    .any(|i| i.item == *name && i.state == *stage);
                if !item && !unevaluated(name, stage) {
                    found.push(format!("{name:?} has no item {stage}"));
                }
            }
        }
    }
    found
}
