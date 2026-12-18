// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The matching test's lines, as table.py writes them (`matching_line`,
//! `_matching_basis_lines`, `_waived`, `matching_left_out`): the Matching
//! line, of the rules that intent requires, and, where the PDK's sign-off
//! file names some of the check's rules or its non-minimum size as
//! guidelines, the line of those, "Matching guidance" of several or
//! "Matched pair size" of the size alone, in Guidelines. Each says the rules
//! met, what the block accepts and why, the groups whose intents checked it,
//! what the PDK's sources state no threshold for, and, of the guidance, the
//! intent scope; and keeps each group and rule as an item.
//!
//! The report is taken as the matching test takes it: as the block takes
//! Ledare's estimates (`matching_reading::as_taken`) and with the rules that
//! it lists marked (`mark_known`), each set on the line's own copy of the
//! report by the judging crate's `apply_taking` and `apply_known`, as
//! matching_reading.py sets them on table.py's. A guideline's line gets its
//! basis here, as `_matching_basis_lines` gives it, not in the hazard loop.

use circuit_rust_proto::ledare::match_group::Geometry;
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use listing::{Dict, Entry, Taken};
use matching_reading::{CHECK, apply_known, apply_taking, as_taken, mark_known, rules_of};
use matching_report_rust_proto::ledare::{MatchingGroup, MatchingReport};
use matching_rules::{normal_name, three_digits};
use python_format::format_g;
use signoff_rust_proto::ledare::{MatchingFigures, Omission, matched_sizes};
use signoff_table_rust_proto::ledare::signoff::table::{
    Acceptance, AcceptedItem, Basis, CheckedBy, Family, Figure, Group, Item, LeftOut, Line, Place,
    Purpose, Rating, Sentence, Source, estimate_note, held_estimate, left_out::Whose, resting,
    sentence::Of,
};

use crate::accepts::{KNOWN_VIOLATION, listing, same_bound};
use crate::arguments::Block;
use crate::estimates::{declined, estimate, given, held, meeting, rests_on, taken, taken_of_held};
use crate::inputs::Listed;
use crate::words::{and, code, fails, join, line, note, qualified, sentence, strip, words};

#[cfg(test)]
#[path = "matching_tests.rs"]
mod tests;

/// The matching rule that a group's waivers of the keep-off concern,
/// GF180MCU's MP.10 (`_NO_UNRELATED`).
pub(crate) const NO_UNRELATED: &str =
    match_properties::geometry(Geometry::NO_UNRELATED_CONDUCTORS).word;

/// The reader of Ledare's estimates whose listing the line's are
/// (`matching_estimates_listing`), as `--estimate-reader` names it.
const READER: &str = "matching";

/// What a matching waiver's acceptance states (signoff_table.proto's
/// `Acceptance.statement`).
pub const WAIVER: &str = "waiver";

/// The kinds of the matching lines' items (`Item.role`): a matched group
/// that isn't checked, one of a group's rules, and the conductors of one
/// drawing over or under a group's units, beside the rule that holds them,
/// no unrelated conductors, whose name it shares.
pub const GROUP: &str = "group";
pub const RULE: &str = "rule";
pub const CROSSING: &str = "crossing";

/// The non-minimum size, as what the PDK's sources say of it is named.
const SIZES: &str = "Non-minimum size";

/// The rule that the non-minimum size is, and that an estimate holds.
const SIZE_RULE: &str = match_properties::geometry(Geometry::NON_MINIMUM_SIZE).word;

/// What the guideline line adds of its scope (`_matching_basis_lines`).
const SCOPE: &str =
    "Intent scope: devices in matched groups; other devices are outside this guideline check";

/// What the matching line says of a PDK's sources beside its rules
/// (`matching_left_out`), each with whose reason it is where it says what
/// they leave out: what they leave out (the PDK's list's
/// `invariant_left_out` of `matching`), the PDK's; and the non-minimum size
/// by the PDK's figures (`MatchingFigures.sizes`): why it
/// isn't checked, the PDK's, or the multiple that it holds, from its source
/// or by Ledare's estimate that the report names, which says what the rule
/// holds, not what is left out, of no one's (`whose` None): a note.
#[derive(Clone, Debug, PartialEq)]
pub struct Omitted {
    pub omission: Omission,
    pub whose: Option<Whose>,
}

/// What the matching line says of the PDK's sources beside its rules
/// (`matching_left_out`): `omissions`, what they leave out, from the PDK's
/// list, and the non-minimum size by `figures`, the PDK's matching figures.
pub fn matching_left_out(
    omissions: &[Omission],
    figures: &MatchingFigures,
    estimated: &[EstimatedFigure],
) -> Vec<Omitted> {
    let mut found: Vec<Omitted> = omissions
        .iter()
        .map(|omission| Omitted {
            omission: omission.clone(),
            whose: Some(Whose::PDK),
        })
        .collect();
    let sizes = &figures.sizes;
    let omitted = |reason: String, whose: Option<Whose>| Omitted {
        omission: Omission {
            what: SIZES.to_string(),
            reason,
            guideline: sizes.guideline,
            ..Omission::default()
        },
        whose,
    };
    match &sizes.answer {
        Some(matched_sizes::Answer::Unchecked(unchecked)) => {
            found.push(omitted(
                format!("isn't checked: {}", unchecked.reason),
                Some(Whose::PDK),
            ));
        }
        Some(matched_sizes::Answer::LeastMultiple(multiple)) => {
            let by = match estimated.iter().find(|e| e.field == "sizes") {
                Some(e) => format!("by {}", estimate(e)),
                None => format!("from {}", qualified(&sizes.source, sizes.guideline).0),
            };
            found.push(omitted(
                format!(
                    "holds {} times each class's least L and W, {by}",
                    format_g(*multiple)
                ),
                None,
            ));
        }
        None => {}
    }
    found
}

/// A matching waiver's words, of its structure: "Allows unrelated
/// conductors over or under `M1+M2` in `first`'s own drawing (0.25 % of a
/// member's area): its columns" (`_waived`). Its one item is the group, its
/// `path` the drawing that the waiver is of, "" of the cell's own, and its
/// `detail` the share of a member's area that the drawing's conductors
/// cover, "" where they cover none. The drawing isn't named where it is the
/// cell that holds the group, the group's own.
pub fn waiver_words(acceptance: &Acceptance) -> Option<String> {
    let [item] = acceptance.items.as_slice() else {
        return None;
    };
    let name = &item.item;
    let drawing = &item.path;
    let where_ = if drawing == holder_of(name) {
        String::new()
    } else {
        format!(" in {}", own(drawing))
    };
    let share = if item.detail.is_empty() {
        String::new()
    } else {
        format!(" ({})", item.detail)
    };
    Some(format!(
        "Allows unrelated conductors over or under {}{where_}{share}: {}",
        code(name),
        acceptance.why
    ))
}

/// The cell that holds a group as its waivers name it: a placed block's
/// path, "X1" of "X1/M1+M2", "X1/X3" of "X1/X3/M1+M2"; "" of the block's
/// own group.
fn holder_of(name: &str) -> &str {
    name.rsplit_once(circuit_references::INSIDE)
        .map_or("", |(path, _)| path)
}

/// A drawing in words: "`first`'s own drawing", "the cell's own drawing".
fn own(drawing: &str) -> String {
    if drawing.is_empty() {
        "the cell's own drawing".to_string()
    } else {
        format!("{}'s own drawing", code(drawing))
    }
}

/// The matching line's sentences of the waivers of `group`'s keep-off,
/// where a drawing states one (`_waived`): each waiver with its reason and
/// the share of a member's area that its own drawing's conductors cover
/// there (`MatchingRule.crossings`), an acceptance; and each other
/// drawing's conductors over or under the group, which no waiver covers.
fn waived(group: &MatchingGroup) -> Vec<Sentence> {
    let mut waivers: Dict<String> = Dict::new();
    for waiver in &group.waivers {
        waivers.set(&waiver.drawing, waiver.why.clone());
    }
    if waivers.is_empty() {
        return Vec::new();
    }
    let mut shares: Dict<f64> = Dict::new();
    for rule in &group.rules {
        for crossing in &rule.crossings {
            shares.set(&crossing.drawing, crossing.percent);
        }
    }
    let mut drawings: Vec<&str> = waivers
        .items
        .iter()
        .map(|(d, _)| d.as_str())
        .chain(shares.items.iter().map(|(d, _)| d.as_str()))
        .collect();
    drawings.sort();
    drawings.dedup();
    let units = format!("over or under {}", code(&group.name));
    let mut found = Vec::new();
    for drawing in drawings {
        let share = shares
            .get(drawing)
            .map(|percent| format!("{} % of a member's area", three_digits(*percent)));
        match waivers.get(drawing) {
            Some(why) => {
                let acceptance = Acceptance {
                    statement: WAIVER.to_string(),
                    why: why.clone(),
                    items: vec![AcceptedItem {
                        item: group.name.clone(),
                        path: drawing.to_string(),
                        detail: share.unwrap_or_default(),
                        ..AcceptedItem::default()
                    }],
                    ..Acceptance::default()
                };
                let words = waiver_words(&acceptance).expect("one item");
                found.push(sentence(words, acceptance));
            }
            None => {
                let share = share.map_or_else(String::new, |share| format!(" ({share})"));
                found.push(note(format!(
                    "Unrelated conductors {units} in {}{share}, which no waiver covers",
                    own(drawing)
                )));
            }
        }
    }
    found
}

/// What the PDK's sources say of the check, `<what> <reason>`, a sentence:
/// what they leave out, with whose reason it is, or, of none's, what the
/// rule holds, a note.
fn left_sentence(omitted: &Omitted) -> Sentence {
    let omission = &omitted.omission;
    let words = format!("{} {}", omission.what, omission.reason);
    match omitted.whose {
        Some(whose) => sentence(
            words,
            LeftOut {
                what: vec![omission.what.clone()],
                why: omission.reason.clone(),
                whose: whose.into(),
                ..LeftOut::default()
            },
        ),
        None => note(words),
    }
}

/// A listed item, "M2+M1: end_dummies", as the report names its group's
/// rule, "M1+M2: end_dummies": its group's name normalized as the test reads it
/// (`matching_rules::normal_name`); None of one that isn't a group and a
/// rule.
pub(crate) fn normal_item(item: &str) -> Option<String> {
    let (group, rule) = item.rsplit_once(": ")?;
    Some(signoff_checks::item_keys::format_group_rule(
        &normal_name(group),
        rule,
    ))
}

/// A rule's ratio to its figure, as signoff_table.proto's `Item.ratio`
/// holds it: of the least that it may be (`least`), the figure's to the
/// value, infinite of a value of 0 under a figure other than 0; else the
/// value's to the figure. Of no figure, 0.
fn ratio_of(held: bool, least: bool, value: f64, limit: f64) -> f64 {
    match (held, least) {
        (false, _) => 0.0,
        (true, true) if value == 0.0 && limit != 0.0 => f64::INFINITY,
        (true, true) => limit / value,
        (true, false) => value / limit,
    }
}

/// Whether a figure holds a rule of `quantity` whose report gives `limit`,
/// where it applies (`unchecked` empty, its `inapplicable`): the
/// non-minimum size always, whose limit is the multiple that it must reach
/// (`matching_measures::non_minimum`'s `sizes.multiple`, or the block's own
/// figure in its place, `matching_reading::as_taken`, which nothing
/// requires to be above 0); every other rule where its limit isn't 0. The checks' rules
/// of a limit of 0 (`matching_measures.rs` and `passives.rs`: unit
/// devices, gate direction, same well, current direction, dummies, no MIM
/// above) state none: each is passed on a count or a spread of none, or of
/// one within 1e-9, not on a value against its limit, and a ratio to 0
/// means nothing (`Item.held`, `SignoffFinding`'s convention).
fn holds(quantity: &str, limit: f64, unchecked: &str) -> bool {
    unchecked.is_empty() && (quantity == SIZE_RULE || limit != 0.0)
}

/// What the block lists of the matching check, by an entry's item with its
/// group normalized (`normal_item`): the entry's item as it lists it, and
/// its bound.
type Listings = Dict<(String, Option<f64>)>;

/// Each group's rules as items, "M1+M2: end_dummies" each (`RULE`), with what
/// the report measured of it, and each drawing's conductors over or under
/// it (`CROSSING`); a group that isn't checked an item of its own, with why
/// (`GROUP`). A figure holds a rule as `holds` says; its ratio is to that
/// figure, the non-minimum size's a least's; and whether it falls short is
/// its test's verdict, which holds some rules within a tolerance of their
/// figures. An accepted rule, which the test marks (`mark_known`), is
/// accepted by the entry that names it, with the entry's why and its bound,
/// `listings` by the entry's item with its group normalized
/// (`normal_item`), looked up by the report's item as the report names it,
/// and the entry's own name where it differs (`accepted_as`): the test
/// accepts a rule only where the listed group, normalized, is the report's
/// group as written, so that the two are one name wherever a rule is
/// accepted. matching.py names every group so
/// (`matching_rules.group_name`). A drawing's crossing is accepted by its
/// waiver of the group's keep-off, where the group has one of the drawing
/// (`MatchingGroup.waivers`). Each item is placed by its group's members
/// (`MatchingGroup.members`), as the report names them, a crossing by the
/// drawing too, the cell's own "": so that a view lights the group, not the
/// units that break the rule, which the report doesn't say.
fn items(report: &MatchingReport, listings: &Listings) -> Vec<Item> {
    let mut found = Vec::new();
    for group in &report.groups {
        let placed = |drawing: &str| {
            vec![Place {
                devices: group.members.clone(),
                drawing: drawing.to_string(),
                ..Place::default()
            }]
        };
        if !group.unchecked.is_empty() {
            found.push(Item {
                item: group.name.clone(),
                role: GROUP.to_string(),
                unchecked: group.unchecked.clone(),
                places: placed(""),
                ..Item::default()
            });
        }
        let mut waivers: Dict<String> = Dict::new();
        for waiver in &group.waivers {
            waivers.set(&waiver.drawing, waiver.why.clone());
        }
        for rule in &group.rules {
            let item = signoff_checks::item_keys::format_group_rule(&group.name, &rule.rule);
            let held = holds(&rule.rule, rule.limit, &rule.inapplicable);
            let least = rule.rule == SIZE_RULE;
            let accepted = !rule.known.is_empty();
            let listing = if accepted {
                listings.get(&item).cloned()
            } else {
                None
            };
            found.push(Item {
                item: item.clone(),
                role: RULE.to_string(),
                quantity: rule.rule.clone(),
                held,
                value: rule.value,
                limit: rule.limit,
                ratio: ratio_of(held, least, rule.value, rule.limit),
                unit: rule.unit.clone(),
                least,
                over: !rule.passed,
                accepted: rule.known.clone(),
                accepted_by: if accepted {
                    KNOWN_VIOLATION.to_string()
                } else {
                    String::new()
                },
                accepted_as: listing
                    .as_ref()
                    .map(|(listed, _)| listed.clone())
                    .filter(|listed| *listed != item)
                    .unwrap_or_default(),
                at_most: listing.and_then(|(_, at_most)| at_most),
                estimate: rule.estimate.clone(),
                unchecked: rule.inapplicable.clone(),
                detail: rule.detail.clone(),
                places: placed(""),
                ..Item::default()
            });
            for crossing in &rule.crossings {
                let waiver = waivers.get(&crossing.drawing);
                found.push(Item {
                    item: item.clone(),
                    role: CROSSING.to_string(),
                    quantity: rule.rule.clone(),
                    value: crossing.percent,
                    unit: "%".to_string(),
                    accepted: waiver.cloned().unwrap_or_default(),
                    accepted_by: waiver.map_or(String::new(), |_| WAIVER.to_string()),
                    accepted_as: waiver.map_or(String::new(), |_| group.name.clone()),
                    places: placed(&crossing.drawing),
                    ..Item::default()
                });
            }
        }
    }
    found
}

/// The notes of the rules that `groups` fall short of as in their holders'
/// cells by themselves (`Group.inner`), one of each holder in the order
/// that its first group comes, "`X1/M1+M2` (end dummies) falls short as in
/// X1's cell by itself, which its block's own test checks", each rule by
/// its label (`label`), as table.py's `matching_line` words them: the
/// line's words of them, and the gate's.
/// The holder is the first instance of the group's path (X1 of
/// "X1/X3/M1+M2").
pub fn inner_notes(groups: &[Group]) -> Vec<String> {
    let mut inner: Vec<(&str, Vec<String>)> = Vec::new();
    for group in groups.iter().filter(|group| !group.inner.is_empty()) {
        let name = group.name.as_str();
        let reference = circuit_references::Reference::split(name);
        let holder = reference.path.first().copied().unwrap_or(name);
        let rules: Vec<&str> = group.inner.iter().map(|rule| label(rule)).collect();
        let words = format!("{} ({})", code(name), and(&rules));
        match inner.iter_mut().find(|(h, _)| *h == holder) {
            Some((_, found)) => found.push(words),
            None => inner.push((holder, vec![words])),
        }
    }
    inner
        .iter()
        .map(|(holder, held)| {
            let s = if held.len() == 1 { "s" } else { "" };
            format!(
                "{} fall{s} short as in {holder}'s cell by itself, which its block's own test checks",
                and(held)
            )
        })
        .collect()
}

/// A rule in prose, its label: "end dummies" of `end_dummies`, as a level's
/// label names it; a rule that names no property itself.
pub(crate) fn label(rule: &str) -> &str {
    match_properties::label_of(rule).unwrap_or(rule)
}

/// The drawing whose conductors a crossing's item is of: its place's, ""
/// of the cell's own.
fn drawing_of(item: &Item) -> &str {
    item.places
        .first()
        .map_or("", |place| place.drawing.as_str())
}

/// The matching test's line (`matching_line`): each matched group's
/// geometric intents at its level, as the drawn cell meets them, with what
/// its rules leave out of the PDK's sources, `omissions`, where they held a
/// group. Refused where table.py raises: of a listed group's name that
/// `int` refuses a number of, an entry that names no group and rule or a
/// rule listed twice, and the block's own figure or decline of an estimate
/// that it doesn't give or a reason (`_given`, `_declined`); and of a group
/// that names no members, which the check gives every group
/// (`MatchingGroup.members`), rather than items with no place, which the
/// gate would refuse less plainly.
pub fn matching_line(
    report: &MatchingReport,
    listed: &Listed,
    block: &Block,
    omissions: &[Omitted],
) -> Result<Line, String> {
    matching_line_with_guidelines(report, listed, block, omissions, &[])
}

/// Like [`matching_line`], naming `guideline_declines` in failure problems for
/// `non_minimum_size` and every rule in `guideline_rules`
/// (`PdkList.guideline_matching_rules`).
pub fn matching_line_with_guidelines(
    report: &MatchingReport,
    listed: &Listed,
    block: &Block,
    omissions: &[Omitted],
    guideline_rules: &[String],
) -> Result<Line, String> {
    if let Some(bare) = report.groups.iter().find(|g| g.members.is_empty()) {
        return Err(format!(
            "the matching report's group `{}` names no members",
            bare.name
        ));
    }
    let mut estimated: Dict<EstimatedFigure> = Dict::new();
    for e in &report.estimated {
        estimated.set(&e.estimate, e.clone());
    }
    let mut limits: Dict<f64> = Dict::new();
    for group in &report.groups {
        for rule in &group.rules {
            if !rule.estimate.is_empty() {
                limits.set(&rule.estimate, rule.limit);
            }
        }
    }
    let taken = taken(listed, block, READER, &report.pdk, "");
    let entries = listed.entries(CHECK);
    let mut report = report.clone();
    let mut taking: Vec<String> = Vec::new();
    let mut listings: Listings = Dict::new();
    if report.error.is_empty() {
        let (problems, groups) = as_taken(&report, &taken);
        taking = problems;
        // A refusal's words alone, as table.py's are its exception's.
        apply_taking(&mut report, &groups).map_err(|raised| raised.words)?;
        let listed_rules: Vec<(String, String)> = entries
            .items
            .iter()
            .map(|(item, entry)| (item.clone(), entry.why.clone()))
            .collect();
        let rules = rules_of(&listed_rules)?;
        let known = mark_known(&report, &rules);
        apply_known(&mut report, &known).map_err(|raised| raised.words)?;
        // Each entry's name and bound, by its item as the report names it,
        // which `rules_of` has read every one of.
        for (item, entry) in &entries.items {
            if let Some(normal) = normal_item(item) {
                listings.set(&normal, (item.clone(), entry.at_most));
            }
        }
    }
    let mut problems = taking;
    problems.extend(matching_reading::problems_with_guidelines(
        &report,
        guideline_rules,
    ));
    // The estimates of which a group's rule falls short, as the block takes
    // them.
    let short: Vec<&str> = report
        .groups
        .iter()
        .flat_map(|group| &group.rules)
        .filter(|rule| !rule.estimate.is_empty() && !rule.passed)
        .map(|rule| rule.estimate.as_str())
        .collect();
    let held_by: Vec<(&str, &EstimatedFigure)> = estimated
        .items
        .iter()
        .map(|(_, e)| (label(SIZE_RULE), e))
        .collect();
    let mut given_sentences = Vec::new();
    for (name, e) in &estimated.items {
        if taken.overridden.contains(name) && e.held != 0 {
            let limit = limits.get(name).copied().unwrap_or(0.0);
            given_sentences.push(given(e, &taken, &[("", limit)], "times the least")?);
        }
    }
    let mut declines = Vec::new();
    for (name, e) in &estimated.items {
        if taken.declined.contains(name) && e.held != 0 {
            declines.push(declined(e, &taken)?);
        }
    }
    let mut omissions: Vec<Omitted> = omissions.to_vec();
    if !declines.is_empty() {
        // The non-minimum size by Ledare's estimate, which the block
        // declines: unchecked, with its reason.
        omissions.retain(|o| o.omission.what != SIZES);
        omissions.extend(declines.iter().map(|why| Omitted {
            omission: Omission {
                what: SIZES.to_string(),
                reason: format!("isn't checked: {}", why.words),
                ..Omission::default()
            },
            whose: Some(Whose::BLOCK),
        }));
    }
    let mut left: Vec<Sentence> = omissions.iter().map(left_sentence).collect();

    let group_words: Vec<String> = report
        .groups
        .iter()
        .map(|group| format!("{} ({})", code(&group.name), group.level))
        .collect();
    let by = by_of(&group_words);
    let mut checked_by = CheckedBy {
        groups: report
            .groups
            .iter()
            .map(|group| Group {
                name: group.name.clone(),
                level: group.level.clone(),
                // Of a line that its test doesn't fail, as only those note
                // them.
                inner: group
                    .rules
                    .iter()
                    .filter(|rule| problems.is_empty() && !rule.passed && rule.inner)
                    .map(|rule| rule.rule.clone())
                    .collect(),
                ..Group::default()
            })
            .collect(),
        ..CheckedBy::default()
    };
    for (name, e) in &estimated.items {
        let mut found = held(e, label(SIZE_RULE), &taken);
        found.ledares = vec![Figure {
            name: String::new(),
            value: limits.get(name).copied().unwrap_or(0.0),
            ..Figure::default()
        }];
        found.unit = "times the least".to_string();
        found.short = short.contains(&e.estimate.as_str());
        checked_by.estimates.push(found);
    }
    let made = |sentences: Vec<Sentence>, rating: Rating| {
        let (resting, rests) = rests_on(&held_by, &taken, rating, &short);
        Line {
            family: Family::MATCHING.into(),
            key: "matching".to_string(),
            resting,
            rests_on: rests,
            checked_by: checked_by.clone().into(),
            items: items(&report, &listings),
            ..line("Matching", &by, sentences, rating)
        }
    };
    // The groups whose units a drawing of the block allows other nets'
    // conductors over or under, each waiver with its reason, said whether
    // the line fails or not.
    let waivers: Vec<Sentence> = report.groups.iter().flat_map(waived).collect();
    if !problems.is_empty() {
        let mut sentences = vec![fails(&problems)];
        sentences.extend(waivers);
        return Ok(made(sentences, Rating::NOT_OK));
    }
    if report.groups.is_empty() {
        let mut found = made(vec![note("No matched group")], Rating::OK);
        // table.py's line rests on nothing here.
        found.resting.clear();
        found.rests_on.clear();
        return Ok(found);
    }
    let mut parts = listing(CHECK, listed, &Default::default(), false)?;
    let inner = inner_notes(&checked_by.groups);
    parts.extend(inner.iter().cloned().map(note));
    parts.extend(
        report
            .groups
            .iter()
            .filter(|group| !group.unchecked.is_empty())
            .map(|group| {
                sentence(
                    format!("{} not checked: {}", code(&group.name), group.unchecked),
                    LeftOut {
                        what: vec![group.name.clone()],
                        why: group.unchecked.clone(),
                        whose: Whose::LEDARE.into(),
                        ..LeftOut::default()
                    },
                )
            }),
    );
    parts.extend(waivers);
    // A shortfall that a placed block's own test checks is an issue of the
    // cell too, which the child's listing accepts.
    let issue = !entries.is_empty() || !inner.is_empty();
    let mut rating = if issue { Rating::NOT_OK } else { Rating::OK };
    let mut lead = if issue {
        "Every other rule met"
    } else {
        "Every rule met"
    };
    // Unsupported only where nothing was found; Unchecked where the block
    // declines an estimate that held a group, as it leaves that rule out.
    if !issue
        && report
            .groups
            .iter()
            .all(|group| !group.unchecked.is_empty())
    {
        rating = Rating::UNSUPPORTED;
        lead = "No group checked";
        left.clear();
    } else if rating == Rating::OK && !declines.is_empty() {
        rating = Rating::UNCHECKED;
    }
    let mut meetings: Vec<Sentence> = estimated
        .items
        .iter()
        .filter(|(name, e)| {
            rating == Rating::NOT_OK
                && e.held != 0
                && !short.contains(&e.estimate.as_str())
                && !taken.declined.contains(name)
        })
        .map(|(_, e)| meeting(e, SIZES, "group"))
        .collect();
    if !meetings.is_empty()
        && let Some(size) = left.iter_mut().find(|s| s.words.starts_with(SIZES))
    {
        // The size's own sentence names the estimate: it says that every
        // group meets it, in place of a sentence of its own, what it leaves
        // out too where it says that.
        let meets = "; every group that it holds meets it";
        size.words.push_str(meets);
        if let Some(Of::LeftOut(left_out)) = &mut size.of {
            left_out.why.push_str(meets);
        }
        meetings.clear();
    }
    let mut sentences = vec![note(lead)];
    sentences.extend(parts);
    sentences.extend(given_sentences);
    sentences.extend(left);
    sentences.extend(meetings);
    Ok(made(sentences, rating))
}

/// What checked the Matching line: "The geometric intents of `M1+M2`
/// (precise) and `X1/M3+M4` (moderate)", or "The matched groups'
/// geometric intents" of none.
fn by_of(groups: &[String]) -> String {
    if groups.is_empty() {
        "The matched groups' geometric intents".to_string()
    } else {
        format!("The geometric intents of {}", and(groups))
    }
}

/// The matching test's lines (`_matching_basis_lines`): the Matching line
/// alone, where the PDK names none of the check's rules as a guideline and
/// none of what its sources leave out is one; else that line of the rules
/// that intent requires, and a line of the PDK's guidelines, of the rules
/// that its list names as guidelines (`guideline_rules`, its
/// `guideline_matching_rules`), with their sources in its matching figures
/// (`figures.guideline_rules`), and the non-minimum size where its answer is
/// a guideline's, in Guidelines: "Matching guidance" of several, "Matched
/// pair size" of the size alone, what checked it the groups' intents, its
/// sources and its purpose, its result the intent scope too, and its Not OK
/// Not followed. Each line has the block's entries of its rules alone, a
/// waiver of the keep-off the line of the rule that it waives, and the
/// estimates the guidelines'. `omissions` are what the PDK's sources leave
/// out of the check, of its list.
pub fn matching_lines_with_list(
    report: &MatchingReport,
    figures: &MatchingFigures,
    omissions: &[Omission],
    guideline_rules: &[String],
    listed: &Listed,
    block: &Block,
) -> Result<Vec<Line>, String> {
    let omissions = matching_left_out(omissions, figures, &report.estimated);
    let sizes = &figures.sizes;
    let mut guide_rules: Vec<&str> = Vec::new();
    for rule in guideline_rules {
        if !guide_rules.contains(&rule.as_str()) {
            guide_rules.push(rule.as_str());
        }
    }
    if sizes.guideline && !guide_rules.contains(&SIZE_RULE) {
        guide_rules.push(SIZE_RULE);
    }
    if guide_rules.is_empty() && !omissions.iter().any(|o| o.omission.guideline) {
        return Ok(vec![matching_line(report, listed, block, &omissions)?]);
    }
    let is_guide = |rule: &str| guide_rules.contains(&rule);
    let selected = |keep: bool| {
        let mut separate = report.clone();
        for group in &mut separate.groups {
            group.rules.retain(|rule| is_guide(&rule.rule) == keep);
            // A waiver of the keep-off goes with the rule that it waives, no
            // unrelated conductors, on that rule's line alone.
            if is_guide(NO_UNRELATED) != keep {
                group.waivers.clear();
            }
        }
        if keep {
            separate.untested.clear();
        } else {
            separate.estimated.clear();
        }
        let mut mine = listed.clone();
        if let Some(entries) = listed.listed_entries.get(CHECK) {
            let mut kept: Dict<Entry> = Dict::new();
            for (item, entry) in &entries.items {
                let rule = item
                    .rsplit_once(": ")
                    .map_or(item.as_str(), |(_, rule)| rule);
                if is_guide(rule) == keep {
                    kept.set(item, entry.clone());
                }
            }
            mine.listed_entries.set(CHECK, kept);
        }
        if !keep {
            mine.taken = Taken::default();
        }
        (separate, mine)
    };
    let (rules_report, rules_listed) = selected(false);
    let (guide_report, guide_listed) = selected(true);
    let of = |guideline: bool| -> Vec<Omitted> {
        omissions
            .iter()
            .filter(|o| o.omission.guideline == guideline)
            .cloned()
            .collect()
    };
    let rule_line = matching_line_with_guidelines(
        &rules_report,
        &rules_listed,
        block,
        &of(false),
        guideline_rules,
    )?;
    let guide_line = matching_line_with_guidelines(
        &guide_report,
        &guide_listed,
        block,
        &of(true),
        guideline_rules,
    )?;
    let mut sources: Vec<&str> = figures
        .guideline_rules
        .iter()
        .filter(|entry| guide_rules.contains(&entry.name.as_str()))
        .map(|entry| entry.source.as_str())
        .collect();
    if sizes.guideline && !sizes.source.is_empty() {
        sources.push(&sizes.source);
    }
    sources.sort();
    sources.dedup();
    let basis = and(&sources);
    let check = if guide_rules.as_slice() == [SIZE_RULE] {
        "Matched pair size"
    } else {
        "Matching guidance"
    };
    let mut sentences = guide_line.sentences.clone();
    sentences.push(note(SCOPE));
    let result = join(&[guide_line.result.as_str(), SCOPE]);
    let mut checked_by = guide_line
        .checked_by
        .as_option()
        .cloned()
        .unwrap_or_default();
    checked_by.sources = sources
        .iter()
        .map(|source| Source {
            words: (*source).to_string(),
            guideline: true,
            ..Source::default()
        })
        .collect();
    checked_by.purposes = vec![Purpose {
        words: "matching variation".to_string(),
        ..Purpose::default()
    }];
    let rating = match guide_line.rating.as_known() {
        Some(Rating::NOT_OK) => Rating::NOT_FOLLOWED.into(),
        _ => guide_line.rating,
    };
    let by = if basis.is_empty() {
        "The matched groups' intents; for matching variation".to_string()
    } else {
        format!("The matched groups' intents; {basis}; for matching variation")
    };
    let guidance = Line {
        key: "matching_guidance".to_string(),
        check: check.to_string(),
        by,
        joined: join(&words(&sentences)) == result,
        result,
        sentences,
        rating,
        basis: Basis::GUIDELINE.into(),
        checked_by: checked_by.into(),
        ..guide_line
    };
    Ok(vec![rule_line, guidance])
}

/// What is inconsistent in a matching line's words and its structure, for
/// the gate (gate.rs, `consistent`), of what its words or its other
/// structure decide; nothing of another family's line:
///
/// - its acceptances: each of the exceptions file's or a waiver;
///   a waiver's words its structure's (`waiver_words`), of one item, of a
///   group that checked it, with none of the fields that it doesn't use;
///   each entry of the exceptions file the why and the bound, by their
///   bits, of every item of its name that is accepted, and of one at
///   least; and, where the line doesn't fail, every accepted item named by
///   an entry;
/// - what it leaves out: each sentence's words its `what` and `why`, "<what>
///   <why>" or a group's "`<group>` not checked: <why>", Ledare's, of a
///   group that checked it; the block's that it declines Ledare's estimate
///   of the sizes, of an estimate that it declines (`_declined`);
/// - what checked it: the Matching line's words its groups', the guidance's
///   its sources', each a guideline's, and its one purpose; of neither any
///   other field;
/// - Ledare's estimates: each holds the non-minimum size, Ledare's figure
///   one in times the least, short where an item that it holds is over;
///   each clause of what its rating rests on an estimate's that it holds,
///   its words that estimate's (`_against`); each of its notes an
///   estimate's, a figure that the block gives of one that it overrides,
///   its words `_given`'s;
/// - its items: each a group's that checked it, or its rule's; a figure
///   holding a rule as `holds` says, its
///   ratio by its bits that figure's, a least the non-minimum size's; a
///   bound only of an accepted rule; a drawing's crossing a share in %, of
///   one cell; each item placed once by
///   its group's members, all of them in the name's order, a crossing by
///   its drawing too, with no box, point, net, layer or frame; none of the
///   fields that the report doesn't give.
///
/// Left to the matching tests' known reports, as the parity tests' words held
/// them until MR 14: the items' order and any item deleted,
/// whose report the line doesn't carry; the guidance line's groups, which
/// its words don't name; an estimate's basis, source and what the PDK
/// leaves out, which only a sentence of Ledare's sizes names; and the
/// drawing of a crossing's place where no waiver names it, as two crossings
/// of one drawing are no contradiction of the words.
pub fn problems_of_line(line: &Line) -> Vec<String> {
    let mut found = Vec::new();
    if line.family.as_known() != Some(Family::MATCHING) {
        return found;
    }
    let by = line.checked_by.as_option().cloned().unwrap_or_default();
    let group_named = |name: &str| by.groups.iter().any(|group| group.name == name);
    let fails = line
        .sentences
        .iter()
        .any(|s| matches!(s.of, Some(Of::Failure(_))));
    let mut named: Vec<String> = Vec::new();
    for sentence in &line.sentences {
        match &sentence.of {
            Some(Of::Acceptance(acceptance)) if acceptance.statement == WAIVER => {
                if waiver_words(acceptance).as_deref() != Some(sentence.words.as_str()) {
                    found.push("its waiver's words aren't its structure's".to_string());
                }
                let unused = acceptance.count != 0
                    || acceptance.items.iter().any(|item| {
                        item.at_most.is_some()
                            || item.least
                            || !item.bound_words.is_empty()
                            || item.cuts != 0
                            || !item.at.is_empty()
                            || !item.devices.is_empty()
                    });
                if unused {
                    found.push("its waiver has fields that a waiver doesn't use".to_string());
                }
                if !acceptance.items.iter().all(|item| group_named(&item.item)) {
                    found.push("its waiver is of no group that checked it".to_string());
                }
                // Each crossing of the drawing that it waives accepted by
                // it, with its reason, of a group whose name no other group
                // of the line's has, whose crossings the items tell apart by
                // their order alone.
                for accepted in acceptance
                    .items
                    .iter()
                    .filter(|item| by.groups.iter().filter(|g| g.name == item.item).count() == 1)
                {
                    let rule = format!("{}: {NO_UNRELATED}", accepted.item);
                    let wrong = line.items.iter().any(|item| {
                        item.role == CROSSING
                            && item.item == rule
                            && drawing_of(item) == accepted.path
                            && (item.accepted_by != WAIVER
                                || item.accepted != acceptance.why
                                || item.accepted_as != accepted.item)
                    });
                    if wrong {
                        found.push(format!(
                            "a crossing that its waiver of `{}` allows isn't accepted by it",
                            accepted.item
                        ));
                    }
                }
            }
            Some(Of::Acceptance(acceptance)) if acceptance.statement == KNOWN_VIOLATION => {
                for accepted in &acceptance.items {
                    let Some(normal) = normal_item(&accepted.item) else {
                        found.push(format!(
                            "it accepts `{}`, which isn't a group and a rule",
                            accepted.item
                        ));
                        continue;
                    };
                    named.push(normal.clone());
                    let of: Vec<&Item> = line
                        .items
                        .iter()
                        .filter(|item| {
                            item.role == RULE && item.item == normal && !item.accepted_by.is_empty()
                        })
                        .collect();
                    let alike = |item: &&Item| {
                        let as_listed = if item.accepted_as.is_empty() {
                            &item.item
                        } else {
                            &item.accepted_as
                        };
                        item.accepted_by == KNOWN_VIOLATION
                            && *as_listed == accepted.item
                            && item.accepted == acceptance.why
                            && same_bound(item.at_most, accepted.at_most)
                    };
                    if of.is_empty() || !of.iter().all(alike) {
                        found.push(format!(
                            "its acceptance of `{}` isn't its items' why and bound",
                            accepted.item
                        ));
                    }
                }
            }
            Some(Of::Acceptance(acceptance)) => found.push(format!(
                "its acceptance states {}, which a matching line doesn't",
                acceptance.statement
            )),
            Some(Of::LeftOut(left_out)) => {
                found.extend(left_out_problems(
                    &sentence.words,
                    left_out,
                    &by,
                    &group_named,
                ));
            }
            Some(Of::Estimate(note)) => {
                let held = by.estimates.iter().find(|e| e.estimate == note.estimate);
                let said = held.and_then(|held| {
                    let figure = EstimatedFigure {
                        estimate: held.estimate.clone(),
                        firmness: held.firmness.clone(),
                        ..EstimatedFigure::default()
                    };
                    let taken = taken_of_held(held);
                    match note.kind.as_known() {
                        Some(estimate_note::Kind::GIVEN) => {
                            let ledares: Vec<(&str, f64)> = held
                                .ledares
                                .iter()
                                .map(|f| (f.name.as_str(), f.value))
                                .collect();
                            given(&figure, &taken, &ledares, &held.unit)
                                .ok()
                                .map(|s| s.words)
                        }
                        Some(estimate_note::Kind::MET) => {
                            Some(meeting(&figure, SIZES, "group").words)
                        }
                        _ => None,
                    }
                });
                if said.as_deref() != Some(sentence.words.as_str()) {
                    found.push("its note of an estimate isn't the estimate's".to_string());
                }
            }
            _ => {}
        }
    }
    if !fails {
        for item in &line.items {
            if item.role != CROSSING
                && (!item.accepted_by.is_empty()
                    || !item.accepted.is_empty()
                    || item.at_most.is_some())
                && !named.iter().any(|n| n == &item.item)
            {
                found.push(format!("its item `{}` is accepted by no entry", item.item));
            }
        }
    }
    // Each rule that falls short, on a line that doesn't fail, as its test
    // passes it: accepted by the block's entry, or a shortfall as in a
    // placed block's cell by itself, which that block's own test checks, of
    // its group's `inner`, and the line's notes of them, "`X1/M1+M2`
    // (dummies) falls short as in X1's cell by itself, ...", are those that
    // `inner_notes` words of the groups, one after another.
    if fails && by.groups.iter().any(|group| !group.inner.is_empty()) {
        found.push("its test fails it, but a group falls short as in its holder's cell".into());
    }
    if !fails {
        let notes = inner_notes(&by.groups);
        let noted = notes.is_empty()
            || line.sentences.windows(notes.len()).any(|run| {
                run.iter()
                    .zip(&notes)
                    .all(|(s, words)| s.words == *words && matches!(s.of, Some(Of::Note(_))))
            });
        if !noted {
            found.push(
                "its notes of shortfalls as in placed blocks' cells aren't its groups'".into(),
            );
        }
        for group in &by.groups {
            for rule in &group.inner {
                let named = format!("{}: {rule}", group.name);
                let over = line
                    .items
                    .iter()
                    .any(|i| i.role == RULE && i.over && i.item == named && i.quantity == *rule);
                if !over {
                    found.push(format!(
                        "its group `{}` falls short of `{rule}` as in its holder's cell, of no over \
                         rule",
                        group.name
                    ));
                }
            }
        }
        // And the test fails an entry of a rule that meets it.
        for item in line.items.iter().filter(|i| i.role == RULE && !i.over) {
            if !item.accepted_by.is_empty() {
                found.push(format!(
                    "its rule `{}` is accepted, but doesn't fall short",
                    item.item
                ));
            }
        }
        for item in line.items.iter().filter(|i| i.role == RULE && i.over) {
            let inner = by.groups.iter().any(|group| {
                group.inner.iter().any(|rule| {
                    *rule == item.quantity && format!("{}: {rule}", group.name) == item.item
                })
            });
            if item.accepted_by.is_empty() && !inner {
                found.push(format!(
                    "its rule `{}` falls short, which its words neither accept nor name",
                    item.item
                ));
            }
        }
    }
    // Each crossing that a waiver accepts, the waiver of its drawing, of
    // its group.
    for item in line.items.iter().filter(|i| i.accepted_by == WAIVER) {
        let waived = line.sentences.iter().any(|s| match &s.of {
            Some(Of::Acceptance(a)) if a.statement == WAIVER => a.items.iter().any(|w| {
                w.item == item.accepted_as
                    && w.path == drawing_of(item)
                    && a.why == item.accepted
                    && item.item == format!("{}: {NO_UNRELATED}", w.item)
            }),
            _ => false,
        });
        if !waived {
            found.push(format!(
                "its crossing of `{}` is accepted by no waiver of its drawing",
                item.item
            ));
        }
    }
    found.extend(by_problems(line, &by));
    found.extend(estimate_problems(line, &by));
    for item in &line.items {
        found.extend(item_problems(item, &group_named));
    }
    found
}

/// What is inconsistent in a sentence of what a matching line leaves out.
fn left_out_problems(
    words: &str,
    left_out: &LeftOut,
    by: &CheckedBy,
    group_named: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    let mut found = Vec::new();
    let [what] = left_out.what.as_slice() else {
        return vec!["what it leaves out isn't one thing".to_string()];
    };
    let whose = left_out.whose.as_known();
    let group = format!("{} not checked: {}", code(what), left_out.why);
    if words == group {
        if whose != Some(Whose::LEDARE) || !group_named(what) {
            found.push(format!(
                "its group `{what}` not checked isn't Ledare's of a group"
            ));
        }
        return found;
    }
    if words != format!("{what} {}", left_out.why) {
        found.push("what it leaves out isn't its words".to_string());
    }
    match whose {
        Some(Whose::PDK) => {}
        Some(Whose::BLOCK) => {
            let declines: Vec<String> = by
                .estimates
                .iter()
                .filter(|e| e.taken.as_known() == Some(held_estimate::Taken::DECLINED))
                .filter_map(|held| {
                    let figure = EstimatedFigure {
                        estimate: held.estimate.clone(),
                        firmness: held.firmness.clone(),
                        ..EstimatedFigure::default()
                    };
                    declined(&figure, &taken_of_held(held))
                        .ok()
                        .map(|s| format!("isn't checked: {}", s.words))
                })
                .collect();
            if what != SIZES || !declines.contains(&left_out.why) {
                found.push("what the block leaves out is no estimate that it declines".to_string());
            }
        }
        _ => found.push("what it leaves out is nobody's".to_string()),
    }
    found
}

/// What is inconsistent in what checked a matching line, beside its words.
fn by_problems(line: &Line, by: &CheckedBy) -> Vec<String> {
    let mut found = Vec::new();
    let unused = !by.decks.is_empty()
        || !by.kind.is_empty()
        || !by.measured.is_empty()
        || !by.states.is_empty()
        || !by.activities.is_empty()
        || !by.conditions.is_empty()
        || !by.deck_guideline.is_empty()
        || !by.inventory.is_empty()
        || !line.part.is_empty();
    if unused {
        found.push("what checked it has fields that a matching line doesn't use".to_string());
    }
    match line.key.as_str() {
        "matching" => {
            let groups: Vec<String> = by
                .groups
                .iter()
                .map(|group| format!("{} ({})", code(&group.name), group.level))
                .collect();
            if by_of(&groups) != line.by {
                found.push("what checked it isn't its groups'".to_string());
            }
            if !by.sources.is_empty() || !by.purposes.is_empty() {
                found.push("the Matching line names sources or purposes".to_string());
            }
        }
        "matching_guidance" => {
            let sources: Vec<&str> = by.sources.iter().map(|s| s.words.as_str()).collect();
            let said = if sources.is_empty() {
                "The matched groups' intents; for matching variation".to_string()
            } else {
                format!(
                    "The matched groups' intents; {}; for matching variation",
                    and(&sources)
                )
            };
            if said != line.by || !by.sources.iter().all(|s| s.guideline) {
                found.push("what checked it isn't its sources'".to_string());
            }
            let purpose = Purpose {
                words: "matching variation".to_string(),
                ..Purpose::default()
            };
            if by.purposes != [purpose] {
                found.push("its purpose isn't matching variation".to_string());
            }
            if line.sentences.last().map(|s| s.words.as_str()) != Some(SCOPE) {
                found.push("its last sentence isn't its intent scope".to_string());
            }
        }
        key => found.push(format!("a matching line of no key of matching's: {key}")),
    }
    found
}

/// What is inconsistent in the estimates that held a matching line and in
/// what its rating rests on of them.
fn estimate_problems(line: &Line, by: &CheckedBy) -> Vec<String> {
    let mut found = Vec::new();
    for held in &by.estimates {
        let one = matches!(held.ledares.as_slice(), [figure] if figure.name.is_empty());
        if held.holds != label(SIZE_RULE) || held.unit != "times the least" || !one {
            found.push(format!("its estimate {} isn't of the sizes", held.estimate));
        }
        let short = line
            .items
            .iter()
            .any(|item| item.role == RULE && item.estimate == held.estimate && item.over);
        if held.short != short {
            found.push(format!(
                "its estimate {}'s shortfall isn't its items'",
                held.estimate
            ));
        }
    }
    for rest in &line.rests_on {
        let Some(held) = by.estimates.iter().find(|e| e.estimate == rest.estimate) else {
            found.push(format!("it rests on {}, which held nothing", rest.estimate));
            continue;
        };
        let against = match rest.kind.as_known() {
            Some(resting::Kind::AGAINST_ESTIMATE)
                if held.taken.as_known() == Some(held_estimate::Taken::AS_LEDARES) =>
            {
                format!("against {}", held.firmness)
            }
            Some(resting::Kind::AGAINST_OWN_FIGURE)
                if held.taken.as_known() == Some(held_estimate::Taken::OVERRIDDEN) =>
            {
                "against the block's own figure, in place of the PDK package's estimate".to_string()
            }
            _ => String::new(),
        };
        // Stripped as the composer strips it, as Python's `str.strip()` does
        // (`words::strip`), not as Rust's `trim()`, which keeps U+001C to
        // U+001F.
        let said = format!("{} {against}", rest.holds);
        if against.is_empty() || rest.holds != held.holds || strip(&said) != rest.words {
            found.push(format!("what it rests on of {} isn't its", rest.estimate));
        }
    }
    found
}

/// The members of the group that `group` names, as the report names them
/// (`MatchingGroup.members`): "M1+M2" gives "M1", "M2"; "X1/X3/M1+M2"
/// gives "X1/X3/M1", "X1/X3/M2". The gate reads them from the name, which
/// its words say, to hold the places that the composer made of the report's
/// members, so that one that drops or invents a member is refused.
fn members_of(group: &str) -> Vec<String> {
    let reference = circuit_references::Reference::split(group);
    let path = circuit_references::join(&reference.path);
    reference
        .leaf
        .split(circuit_references::MEMBERS)
        .map(|member| {
            if path.is_empty() {
                member.to_string()
            } else {
                circuit_references::join([path.as_str(), member])
            }
        })
        .collect()
}

/// The places of an item of the group that `group` names: one, of its
/// members, all of them, in order, and of `drawing`, with nothing else.
fn group_places(group: &str, drawing: &str) -> Vec<Place> {
    vec![Place {
        devices: members_of(group),
        drawing: drawing.to_string(),
        ..Place::default()
    }]
}

/// What is inconsistent in an item of a matching line.
fn item_problems(item: &Item, group_named: &dyn Fn(&str) -> bool) -> Vec<String> {
    let at = &item.item;
    let unused = !item.state.is_empty() || !item.condition.is_empty() || item.time_s.is_some();
    let mut found = Vec::new();
    if unused {
        found.push(format!(
            "its item `{at}` has fields that the report doesn't give"
        ));
    }
    let group_of = |quantity: &str| {
        at.strip_suffix(quantity)
            .and_then(|group| group.strip_suffix(": "))
    };
    let rule_of = |quantity: &str| group_of(quantity).is_some_and(group_named);
    match item.role.as_str() {
        CROSSING => {
            // A share of one drawing's conductors, placed by its group's
            // members and the drawing, "" the cell's own; accepted only by
            // a waiver.
            let placed = match (item.places.as_slice(), group_of(NO_UNRELATED)) {
                ([place], Some(group)) => item.places == group_places(group, &place.drawing),
                _ => false,
            };
            let rest = item.held
                || item.limit != 0.0
                || item.ratio != 0.0
                || item.least
                || item.over
                || item.at_most.is_some()
                || !item.estimate.is_empty()
                || !item.unchecked.is_empty()
                || !item.detail.is_empty()
                || !(item.accepted_by.is_empty() || item.accepted_by == WAIVER);
            if !placed
                || rest
                || item.unit != "%"
                || item.quantity != NO_UNRELATED
                || !rule_of(NO_UNRELATED)
            {
                found.push(format!(
                    "its crossing of `{at}` isn't a share of one drawing"
                ));
            }
            return found;
        }
        GROUP => {
            let bare = Item {
                item: item.item.clone(),
                role: GROUP.to_string(),
                unchecked: item.unchecked.clone(),
                places: group_places(at, ""),
                ..Item::default()
            };
            if *item != bare || item.unchecked.is_empty() || !group_named(at) {
                found.push(format!("its item `{at}` isn't a group not checked"));
            }
            return found;
        }
        RULE => {}
        role => {
            found.push(format!(
                "its item `{at}` is of a role, {role:?}, that no matching item has"
            ));
            return found;
        }
    }
    if !(item.accepted_by.is_empty() || item.accepted_by == KNOWN_VIOLATION) {
        found.push(format!("its rule `{at}` is accepted by what no entry is"));
    }
    if !rule_of(&item.quantity) {
        found.push(format!(
            "its item `{at}` isn't a rule of a group that checked it"
        ));
    }
    if group_of(&item.quantity).is_none_or(|group| item.places != group_places(group, "")) {
        found.push(format!(
            "its item `{at}` isn't placed by its group's members alone"
        ));
    }
    let held = holds(&item.quantity, item.limit, &item.unchecked);
    let least = item.quantity == SIZE_RULE;
    let ratio = ratio_of(held, least, item.value, item.limit);
    if item.held != held || item.least != least || item.ratio.to_bits() != ratio.to_bits() {
        found.push(format!(
            "its item `{at}`'s figure isn't its value's and limit's"
        ));
    }
    if item.accepted_by.is_empty() && (item.at_most.is_some() || !item.accepted.is_empty()) {
        found.push(format!(
            "its item `{at}` has a reason or a bound but no entry"
        ));
    }
    found
}
