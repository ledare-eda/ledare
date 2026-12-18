// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The verdicts and words of the tests whose verdicts read the PDK's
//! sign-off answers, as answers_reading.py judged and wrote them
//! (proposals/done/layout_in_rust.md, step 16i): DRC's, which tells a hazard's
//! rules from DRC's own by the DRC tool's judge configuration (`drc_finding`,
//! `drc_findings`, `drc_problems`, `describe_drc_rule`,
//! `describe_antenna`), and the sign-off checks' (`describe_finding`,
//! `falls_short`, `signoff_problems`, `as_taken`, `estimated`,
//! `signoff_summary`). A judge's crate (decisions/signoff.md, "No
//! action's program contains a test's judging code"), which the answers
//! program links (signoff/answers_tests); its binding went with
//! answers_reading.py, which gave it (16i-15i).
//!
//! A str that a caller gives, a key, an item, a why or a hazard, is UTF-8,
//! and so are the words that hold one. What the Python raised comes back
//! as its class and words.

use std::collections::{HashMap, HashSet};

use cell_rust_proto::ledare::Rect;
use drc_report_rust_proto::ledare::{AntennaViolation, DrcDeck, DrcReport, DrcRule};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use list_rust_proto::ledare::{CheckBasis, CheckEntry};
use listing::{Dict, Taken};
use pdk_rust_proto::ledare::DeckRules;
use python_format::{format_fixed, format_g, format_general, is_space, true_divide};
use report_rust_proto::ledare::{FindingNet, FindingVia, SignoffFinding, SignoffReport};
use signoff_tool_rust_proto::ledare::SignoffToolConfig;

pub mod inheritance;
pub use inheritance::{
    ChildBaseline, InheritanceInputs, InheritanceOutcome, InheritedChildSummary, InheritedEntry,
    WorseThanChild, apply_inheritance,
};

#[cfg(test)]
#[path = "answers_reading_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "inheritance_tests.rs"]
mod inheritance_tests;

/// The key of DRC's own rules in `known_violations`: those of no hazard
/// that a deck answers.
pub const DRC: &str = "drc";

/// The hazard whose stated single cuts a decline pins.
const REDUNDANT_CUTS: &str = "redundant_cuts";

/// What the Python raised: its class and words.
#[derive(Clone, Debug, PartialEq)]
pub struct Raised {
    pub class: &'static str,
    pub words: String,
}

impl Raised {
    fn new(class: &'static str, words: impl Into<String>) -> Raised {
        Raised {
            class,
            words: words.into(),
        }
    }

    /// The class and the words that the Python's exception prints, the
    /// last line of its traceback, "<class>: <words>" (every judge crate's
    /// `Raised` gives them by this accessor).
    pub fn python(&self) -> (&'static str, String) {
        (self.class, self.words.clone())
    }
}

/// What a target lists for a key, by item: why it accepts it and its
/// `at_most`.
pub type Items = Dict<(String, Option<f64>)>;

/// What a target lists, by key, then item.
pub type Known = Dict<Items>;

/// The names of `DrcDeck.Deck`'s values, lower-cased, as `Deck.Name`
/// gives them: a ValueError of a value that it doesn't name.
pub fn deck_name(kind: i32) -> Result<&'static str, Raised> {
    Ok(match kind {
        0 => "deck_unspecified",
        signoff_configs::MAGIC_DRC => "magic_drc",
        signoff_configs::KLAYOUT_DRC => "klayout_drc",
        signoff_configs::MAGIC_ANTENNA => "magic_antenna",
        signoff_configs::OWN => "own",
        _ => {
            return Err(Raised::new(
                "ValueError",
                format!("Enum Deck has no name defined for value {kind}"),
            ));
        }
    })
}

fn corners(rect: Option<&Rect>) -> String {
    let r = rect.cloned().unwrap_or_default();
    let um = |nm: i64| format_g(true_divide(nm, 1000));
    format!(
        "({}, {}) to ({}, {}) um",
        um(r.x0),
        um(r.y0),
        um(r.x1),
        um(r.y1)
    )
}

/// A violation of Magic's antenna check, for people (`describe_antenna`).
pub fn describe_antenna(violation: &AntennaViolation) -> String {
    format!(
        "{}: a gate at {}, {} > {}, {} of its limit, by {} at {}",
        violation.cell,
        corners(violation.gate.as_option()),
        format_g(violation.ratio),
        format_g(violation.limit),
        format_general(violation.figure, 3),
        violation.plane,
        corners(violation.antenna.as_option())
    )
}

/// A rule of DRC's decks as `known_violations` lists it (`drc_item`): its
/// name in its deck's report, or its description.
pub fn drc_item(rule: &DrcRule) -> &str {
    if rule.name.is_empty() {
        &rule.description
    } else {
        &rule.name
    }
}

/// A deck that ran, for people, its kind and its file or style
/// (`_deck`).
pub fn deck_words(kind: i32, deck: &str) -> Result<String, Raised> {
    Ok(format!("{} {deck}", deck_name(kind)?))
}

/// A rule of a deck that found violations, by the key that lists it, `drc`
/// or a hazard's, its item, and its deck's words (`DrcFinding`).
#[derive(Clone, Debug, PartialEq)]
pub struct DrcFinding<'a> {
    pub key: &'a str,
    pub item: &'a str,
    pub rule: &'a DrcRule,
    pub deck: String,
}

/// The hazards that the DRC tool's judge configuration answers by a deck,
/// with the deck (`signoff_configs::decked`).
pub type Decked<'a> = [(&'a str, DeckRules)];

/// The key whose hazard's answer claims the rule `name`, of `item`, of a
/// deck of `kind`, or `drc` (`drc_finding`'s): a ValueError of a rule that
/// two answers claim.
pub fn key_of<'a>(
    decked: &Decked<'a>,
    kind: i32,
    name: &str,
    item: &str,
) -> Result<&'a str, Raised> {
    let keys: Vec<&str> = decked
        .iter()
        .filter(|(_, answer)| signoff_configs::claims(answer, kind, name))
        .map(|(hazard, _)| *hazard)
        .collect();
    if keys.len() > 1 {
        return Err(Raised::new(
            "ValueError",
            format!("the answers to {} each claim {item}", keys.join(" and ")),
        ));
    }
    Ok(keys.first().copied().unwrap_or(DRC))
}

/// `rule` of `deck`, under the key that lists it (`drc_finding`).
pub fn drc_finding<'a>(
    decked: &Decked<'a>,
    deck: &'a DrcDeck,
    rule: &'a DrcRule,
) -> Result<DrcFinding<'a>, Raised> {
    let item = drc_item(rule);
    let key = key_of(decked, deck.kind.to_i32(), &rule.name, item)?;
    Ok(DrcFinding {
        key,
        item,
        rule,
        deck: deck_words(deck.kind.to_i32(), &deck.deck)?,
    })
}

/// Each rule of `report` that found violations, by deck, under the key
/// that lists it (`drc_findings`), with where it is: its deck's index and
/// its own.
pub fn drc_findings<'a>(
    report: &'a DrcReport,
    decked: &Decked<'a>,
) -> Result<Vec<(usize, usize, DrcFinding<'a>)>, Raised> {
    let mut found = Vec::new();
    for (d, deck) in report.decks.iter().enumerate() {
        for (r, rule) in deck.rules.iter().enumerate() {
            if rule.violations != 0 {
                found.push((d, r, drc_finding(decked, deck, rule)?));
            }
        }
    }
    Ok(found)
}

/// What fails DRC's report of a layout by what its target lists, by key
/// and item (`drc_problems`): the problems by the key whose check each
/// fails, in the order first failed. `checked` is every rule that a deck
/// checked, by name, where its report lists them.
pub fn drc_problems(
    report: &DrcReport,
    decked: &Decked<'_>,
    listed: &Known,
    checked: &[&str],
) -> Result<Vec<(String, Vec<String>)>, Raised> {
    let found = drc_findings(report, decked)?;
    let mut problems: Dict<Vec<String>> = Dict::new();
    let mut fails = |key: &str, problem: String| problems.entry(key, Vec::new).push(problem);
    let counted: i128 = found
        .iter()
        .map(|(_, _, f)| i128::from(f.rule.violations))
        .sum();
    if counted != i128::from(report.violations) {
        fails(
            DRC,
            format!(
                "the report counts {} violation(s), but its decks' rules {counted}",
                report.violations
            ),
        );
    }
    let failing: HashSet<(&str, &str)> = found.iter().map(|(_, _, f)| (f.key, f.item)).collect();
    let mut keys: HashMap<&str, &str> = HashMap::new();
    for (_, _, f) in &found {
        keys.insert(f.item, f.key);
    }
    let whose = |key: &str| -> String {
        if key == DRC {
            format!(
                "{DRC}'s, a rule of no hazard that a deck answers on {}",
                report.pdk
            )
        } else {
            format!("{key}'s, as {}'s answer to {key} claims it", report.pdk)
        }
    };
    let lists = |key: &str, item: &str| listed.get(key).is_some_and(|items| items.contains(item));
    for (_, _, finding) in &found {
        let (key, item) = (finding.key, finding.item);
        if lists(key, item) {
            continue;
        }
        let mut elsewhere: Vec<&str> = listed
            .items
            .iter()
            .filter(|(_, items)| items.contains(item))
            .map(|(k, _)| k.as_str())
            .collect();
        elsewhere.sort_unstable();
        if elsewhere.is_empty() {
            fails(
                key,
                format!(
                    "{item} fails, {} violation(s) of {}, which known_violations doesn't list for \
                     {key} on {}",
                    finding.rule.violations, finding.deck, report.pdk
                ),
            );
        } else {
            fails(
                key,
                format!(
                    "known_violations lists {item} for {}, but it is {}: list it under {key}",
                    elsewhere.join(", "),
                    whose(key)
                ),
            );
        }
    }
    // Of a rule that doesn't fail, the key that names it, where the PDK's
    // answers name their rules, and else DRC's, where a deck checked it.
    let mut named: HashMap<&str, &str> = HashMap::new();
    for (hazard, answer) in decked {
        for rule in &answer.rules {
            named.insert(rule.as_str(), hazard);
        }
    }
    let unnamed = report.decks.iter().any(|deck| {
        let kind = deck.kind.to_i32();
        signoff_configs::UNNAMED.contains(&kind) || signoff_configs::WHOLE.contains(&kind)
    });
    let decked_keys: HashSet<&str> = decked.iter().map(|(hazard, _)| *hazard).collect();
    let mut sorted_keys: Vec<&(String, Items)> = listed.items.iter().collect();
    sorted_keys.sort_by(|a, b| a.0.cmp(&b.0));
    for (key, items) in sorted_keys {
        let key = key.as_str();
        let mut sorted_items: Vec<&str> = items.items.iter().map(|(i, _)| i.as_str()).collect();
        sorted_items.sort_unstable();
        for item in sorted_items {
            let says = format!("known_violations lists {item} for {key}");
            if failing.contains(&(key, item)) {
                continue;
            }
            if let Some(owner) = keys.get(item)
                && !lists(owner, item)
            {
                // It fails under another key, which doesn't list it: the
                // failing rule says where it belongs.
                continue;
            }
            let owner: Option<&str> = keys.get(item).copied().or_else(|| {
                named
                    .get(item)
                    .copied()
                    .or_else(|| checked.contains(&item).then_some(DRC))
            });
            if key != DRC && !decked_keys.contains(key) {
                fails(
                    key,
                    format!(
                        "{says}, but {} answers {key} by no deck that DRC's action runs, so the \
                         DRC test doesn't check it",
                        report.pdk
                    ),
                );
            } else if let Some(listing_key) = keys.get(item) {
                fails(
                    key,
                    format!(
                        "{says}, but it is {}, which lists it too: remove it from {key}",
                        whose(listing_key)
                    ),
                );
            } else if let Some(owner) = owner.filter(|owner| *owner != key) {
                fails(
                    key,
                    format!(
                        "{says}, but it is {}, and it no longer fails: remove it from the list",
                        whose(owner)
                    ),
                );
            } else if owner.is_some() {
                fails(
                    key,
                    format!("{says}, which no longer fails: remove it from the list"),
                );
            } else if unnamed {
                fails(
                    key,
                    format!(
                        "{says}, which no deck reports on {}: it no longer fails, or names no \
                         rule of the decks, each by its name in its deck's report (\"M1.1\") or \
                         Magic's description of it, as this test prints it: remove it from the list",
                        report.pdk
                    ),
                );
            } else {
                let decks = report
                    .decks
                    .iter()
                    .map(|deck| deck_words(deck.kind.to_i32(), &deck.deck))
                    .collect::<Result<Vec<_>, _>>()?;
                fails(
                    key,
                    format!(
                        "{says}, which names no rule of the decks that ran on {}: {}",
                        report.pdk,
                        decks.join("; ")
                    ),
                );
            }
        }
    }
    Ok(problems.items)
}

/// A rule that found violations, for people: how many, and its item,
/// which starts its description, or before it, its key where it is a
/// hazard's, and why the target accepts it, if it does
/// (`describe_drc_rule`).
pub fn describe_drc_rule(key: &str, item: &str, rule: &DrcRule, known: &Known) -> String {
    let mut text = format!("{:>6}  ", rule.violations);
    if rule.description.starts_with(item) {
        text.push_str(&rule.description);
    } else {
        text.push_str(&format!("{item}: {}", rule.description));
    }
    if key != DRC {
        text.push_str(&format!(" ({key})"));
    }
    if let Some((why, _)) = known.get(key).and_then(|items| items.get(item)) {
        text.push_str(&format!("; known: {why}"));
    }
    text
}

/// A sign-off finding as the sign-off test prints it
/// (`describe_finding`).
pub fn describe_finding(f: &SignoffFinding) -> String {
    let mut text = if f.limit == 0.0 {
        format!("{}: breaks the rule", f.item)
    } else if f.at_least {
        format!(
            "{}: {} {}, {} of at least {} {}, the figure {} of it",
            f.item,
            format_fixed(f.value, 3),
            f.unit,
            format_fixed(f.value / f.limit, 2),
            format_g(f.limit),
            f.unit,
            format_fixed(f.ratio, 2)
        )
    } else {
        format!(
            "{}: {} {}, {} of {} {}",
            f.item,
            format_fixed(f.value, 3),
            f.unit,
            format_fixed(f.ratio, 2),
            format_g(f.limit),
            f.unit
        )
    };
    if let (Some(x), Some(y)) = (f.x_um, f.y_um) {
        text.push_str(&format!(
            ", at ({}, {}) um",
            format_fixed(x, 2),
            format_fixed(y, 2)
        ));
    }
    let at: Vec<&str> = [f.state.as_str(), f.condition.as_str()]
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect();
    if !at.is_empty() {
        text.push_str(&format!(", {}", at.join(" at ")));
    }
    if !f.context.is_empty() {
        text.push_str(&format!("; {}", f.context));
    }
    text
}

/// What a block does of a redundant cut's finding `f` of `report`, single
/// cuts that no statement covers, which a listing accepts none of: the
/// finding's edits of the layouts' statements in words
/// (`SignoffFinding.edits`), which the check decided of each source layout,
/// net and mirror image across every finding of the report, every cut
/// layer's and every placement's (redundant_cuts/advice.rs, `advise`;
/// decisions/signoff.md, "The redundant cuts hold every connection to two
/// cuts ..."):
///
/// - its vias stated alone: a stick diagram's with `cuts = "one"` on the
///   join that makes each, as the block's choices name it, a subcell's
///   under its def's name; a procedural layout's by its entry in the
///   parameters' `at`, its drawing's path, `/` and its name;
/// - each statement of nets whole that covers its cuts, a net with its
///   mirror image, with what it changes of the statements that name their
///   vias, as `single_cuts` refuses a net stated both whole and at its
///   vias, and the rule of the statements of two cuts on those nets, which
///   the cell doesn't record; or room for a second cut;
/// - each conflict that the check couldn't decide, in its words.
///
/// A finding of no edit, as a report written before them, asks for its
/// net's statement.
pub fn unstated_advice(f: &SignoffFinding, report: &SignoffReport) -> String {
    use report_rust_proto::ledare::cut_edit::Edit as Kind;
    const ROOM: &str = "or make room for a second cut";
    if f.edits.is_empty() {
        return format!("state that its net keeps single cuts (`single_cuts`), {ROOM}");
    }
    let mut parts: Vec<String> = Vec::new();
    // The finding's own vias of an edit that states vias alone, which
    // holds every finding's of its layout.
    let own = |a: &report_rust_proto::ledare::AloneVias| -> Vec<&FindingVia> {
        f.vias
            .iter()
            .filter(|v| {
                a.vias
                    .iter()
                    .any(|w| w.cell == v.cell && w.subcell == v.subcell && w.name == v.name)
            })
            .collect()
    };
    let words_of = |named: &[(String, &FindingVia)]| -> String {
        and_joined(
            &named
                .iter()
                .map(|(words, _)| words.clone())
                .collect::<Vec<_>>(),
        )
    };
    let mut stick: Vec<&FindingVia> = Vec::new();
    for e in &f.edits {
        if let Some(Kind::Alone(a)) = &e.edit
            && !e.procedural
        {
            stick.extend(own(a));
        }
    }
    if !stick.is_empty() {
        let named = by_source(&stick);
        let (drew, state) = (
            if stick.len() == 1 { "it" } else { "them" },
            if named.len() == 1 { "it" } else { "each" },
        );
        let def = if stick.iter().any(|v| !v.subcell.is_empty()) {
            ", a subcell's under its def's name, the last of its path"
        } else {
            ""
        };
        parts.push(format!(
            "the routing's {} {} drew {drew}: state {state} with `cuts = \"one\"` on the join that \
             makes it in that layout's stick diagram (`.stk`), whose block's \
             `:<block>_{}_choices` gives the join by the via's name, with its place and written \
             so{def}, and the same on the join of each via's mirror image under the diagram's \
             symmetry statements, as Stick requires a via and its image to say the same",
            if named.len() == 1 { "via" } else { "vias" },
            words_of(&named),
            report.pdk
        ));
    }
    // A procedural layout's vias alone, one entry of its parameters for all
    // of them, every finding's, so that none is named twice.
    for e in &f.edits {
        let Some(Kind::Alone(a)) = &e.edit else {
            continue;
        };
        let mine = own(a);
        if !e.procedural || mine.is_empty() {
            continue;
        }
        let named = by_source(&mine);
        let all: Vec<&FindingVia> = a.vias.iter().collect();
        let entries: Vec<String> = by_source(&all)
            .iter()
            .map(|(_, v)| format!("`{}` (`{}`)", at_entry(&v.subcell, &v.name), v.net))
            .collect();
        let (drew, state) = (
            if mine.len() == 1 { "it" } else { "them" },
            if named.len() == 1 { "it" } else { "each" },
        );
        parts.push(format!(
            "the routing's {} {} drew {drew}: name {state} in the `at` of one `single_cuts` entry \
             of its procedural layout's parameters (`.stk.star`) with every via of that layout \
             that the report states alone, each its net among the entry's `nets`, {}, and each \
             via's mirror images with it, as the lowering refuses a via named without the mirror \
             images that it takes alike",
            if named.len() == 1 { "via" } else { "vias" },
            words_of(&named),
            and_joined(&entries)
        ));
    }
    for e in &f.edits {
        match &e.edit {
            Some(Kind::Whole(w)) => parts.push(whole_words(f, e, w)),
            Some(Kind::Conflict(c)) => parts.push(c.words.clone()),
            _ => {}
        }
    }
    parts.join("; ")
}

/// A statement of nets whole, `w` of edit `e`, in words for finding `f`:
/// the finding's cuts that it covers, the statement, its nets' mirror
/// images, the statements of their vias that it changes, and the two
/// cuts' rule.
fn whole_words(
    f: &SignoffFinding,
    e: &report_rust_proto::ledare::CutEdit,
    w: &report_rust_proto::ledare::WholeNets,
) -> String {
    const ROOM: &str = "or make room for a second cut";
    const REFUSES: &str = "as `single_cuts` refuses a net stated both whole and at its vias";
    // A statement of two cuts, a stick diagram's on a join or on what the
    // join inherits its cuts from, a procedural layout's on the words of its
    // script that make vias.
    let two_cuts = if e.procedural {
        "drop any `cuts = \"two_x\"` or `\"two_y\"` on the words of its script that make those \
         nets' vias: a net stated whole leaves the lowering no cut to choose"
    } else {
        "drop any `cuts = \"two_x\"` or `\"two_y\"` on those nets' joins, or on the wires, rails \
         or straps that they inherit them from: a net stated whole leaves the lowering no cut to \
         choose"
    };
    let here = |cell: &str, subcell: &str, net: &str| {
        cell == e.cell && (e.procedural || subcell == e.subcell) && w.nets.iter().any(|n| n == net)
    };
    let unnamed: Vec<&FindingNet> = f
        .unnamed
        .iter()
        .filter(|u| here(&u.cell, &u.subcell, &u.net))
        .collect();
    let vias: Vec<&FindingVia> = f
        .vias
        .iter()
        .filter(|v| here(&v.cell, &v.subcell, &v.net))
        .collect();
    let named = by_source(&vias);
    // A stick diagram's vias by their names, of the one drawing; a
    // procedural layout's each with its drawing.
    let shown: Vec<String> = named
        .iter()
        .map(|(words, v)| {
            if e.procedural {
                words.clone()
            } else {
                format!("`{}`", v.name)
            }
        })
        .collect();
    let quoted = |items: &[String]| -> String {
        and_joined(&items.iter().map(|i| format!("`{i}`")).collect::<Vec<_>>())
    };
    let mut blocks: Vec<&str> = Vec::new();
    for b in unnamed
        .iter()
        .map(|u| u.block.as_str())
        .chain(vias.iter().map(|v| v.block.as_str()))
    {
        if !blocks.contains(&b) {
            blocks.push(b);
        }
    }
    let cuts: i32 = unnamed.iter().map(|u| u.cuts).sum();
    let subject = if cuts > 0 {
        let mut drawings: Vec<(&str, Vec<&str>)> = Vec::new();
        let mut nets: Vec<String> = Vec::new();
        for u in &unnamed {
            match drawings.iter_mut().find(|(s, _)| *s == u.subcell) {
                Some((_, blocks)) if !blocks.contains(&u.block.as_str()) => blocks.push(&u.block),
                Some(_) => {}
                None => drawings.push((&u.subcell, vec![&u.block])),
            }
            if !nets.contains(&u.net) {
                nets.push(u.net.clone());
            }
        }
        let drawings: Vec<String> = drawings
            .iter()
            .map(|(subcell, blocks)| drawing_of(blocks, subcell))
            .collect();
        let some = if cuts == 1 {
            "1 single cut".to_string()
        } else {
            format!("{cuts} single cuts")
        };
        let beside = match shown.len() {
            0 => String::new(),
            1 => format!(", where the routing's via {} drew another", shown[0]),
            _ => format!(
                ", where the routing's vias {} drew others",
                and_joined(&shown)
            ),
        };
        format!(
            "its {some} on {} of {}, which no via of the routing drew{beside}",
            quoted(&nets),
            and_joined(&drawings)
        )
    } else {
        let mut nets: Vec<String> = Vec::new();
        for v in &vias {
            if !nets.contains(&v.net) {
                nets.push(v.net.clone());
            }
        }
        let others: Vec<String> = w
            .items
            .iter()
            .filter(|item| **item != f.item)
            .map(|item| format!("`{item}`"))
            .collect();
        let because = if others.is_empty() {
            String::new()
        } else {
            format!(
                ", whose single cuts that no via drew, {}'s, ask for {} statement whole",
                and_joined(&others),
                if nets.len() == 1 { "its" } else { "their" }
            )
        };
        format!(
            "the routing's {} {} drew {}, on {}{because}",
            if named.len() == 1 { "via" } else { "vias" },
            and_joined(
                &named
                    .iter()
                    .map(|(words, _)| words.clone())
                    .collect::<Vec<_>>()
            ),
            if vias.len() == 1 { "it" } else { "them" },
            quoted(&nets)
        )
    };
    let keep = if w.nets.len() == 1 { "keeps" } else { "keep" };
    let statement = if e.procedural {
        format!(
            "state that {} {keep} single cuts in every drawing of {}, by a `single_cuts` entry of \
             its procedural layout's parameters (`.stk.star`) whose `nets` hold {}, with no `at`",
            quoted(&w.nets),
            layout_of(&blocks),
            quoted(&w.nets)
        )
    } else {
        let listed: Vec<String> = w.nets.iter().map(|n| format!("\"{n}\"")).collect();
        format!(
            "state that {} {keep} single cuts in that drawing, by `single_cuts([{}])` in its stick \
             diagram",
            quoted(&w.nets),
            listed.join(", ")
        )
    };
    let mut words = format!("{subject}: {statement}");
    if !w.mirrored.is_empty() {
        let images: Vec<String> = w
            .mirrored
            .iter()
            .zip(&w.images)
            .map(|(net, image)| {
                if w.nets.contains(image) {
                    format!("`{net}` as `{image}`'s mirror image under the schematic's symmetry")
                } else {
                    format!(
                        "`{net}` as its mirror image under the schematic's symmetry, `{image}`, \
                         is stated whole already"
                    )
                }
            })
            .collect();
        words.push_str(&format!(
            ", {}, as mirror images take their cuts alike",
            and_joined(&images)
        ));
    }
    if !e.procedural {
        words.push_str(
            ", naming too any partner that a symmetry statement of the diagram (`mirror_x`, \
             `mirror_y` or `half_turn`) gives those nets, as Stick refuses a net of \
             `single_cuts` whose partner under one keeps two cuts",
        );
    }
    if !vias.is_empty() {
        words.push_str(&format!(
            ", which covers {} too",
            if named.len() == 1 {
                "that via"
            } else {
                "those vias"
            }
        ));
    }
    let mut changes: Vec<String> = Vec::new();
    if !w.dropped.is_empty() {
        let one = w.dropped.len() == 1;
        changes.push(format!(
            "drop the `cuts = \"one\"` of its stated {} {}, on {} or on the wire, rail or strap \
             that {} inherits it from",
            if one { "via" } else { "vias" },
            quoted(&w.dropped),
            if one { "its join" } else { "each one's join" },
            if one { "the join" } else { "a join" }
        ));
    }
    if !w.dropped_heads.is_empty() {
        let one = w.dropped_heads.len() == 1;
        changes.push(format!(
            "drop the `head_cuts = \"one\"` of its stated {} {}, on each gate join that lands on \
             {}, as Stick refuses a `head_cuts` on a net of `single_cuts`",
            if one { "head" } else { "heads" },
            quoted(&w.dropped_heads),
            if one { "it" } else { "one" }
        ));
    }
    for entry in &w.entries {
        let rest_nets: Vec<String> = entry
            .nets
            .iter()
            .filter(|n| !entry.remove_nets.contains(n))
            .cloned()
            .collect();
        let rest_at: Vec<String> = entry
            .at
            .iter()
            .filter(|a| !entry.remove_at.contains(a))
            .cloned()
            .collect();
        let mut out = vec![format!("{} out of `nets`", quoted(&entry.remove_nets))];
        if !entry.remove_at.is_empty() {
            out.push(format!("{} out of `at`", quoted(&entry.remove_at)));
        }
        // What stays of them all, as the drawings give the entries back
        // together, whether one entry or several share the nets and reason.
        let left = if rest_at.is_empty() {
            ", as every such entry's is".to_string()
        } else {
            format!(
                "; {} {} in `at`, with `nets` {}",
                quoted(&rest_at),
                if rest_at.len() == 1 { "stays" } else { "stay" },
                quoted(&rest_nets)
            )
        };
        changes.push(format!(
            "in each of its parameters' `single_cuts` entries with `nets` {} and the reason \
             \"{}\", whose `at` its drawings give together as {}, take {}, and drop each entry \
             whose `at` is then empty{left}",
            quoted(&entry.nets),
            entry.why,
            quoted(&entry.at),
            out.join(" and ")
        ));
    }
    if !changes.is_empty() {
        words.push_str(&format!(", and {}, {REFUSES}", changes.join(", and ")));
    } else if !vias.is_empty() {
        words.push_str(&format!(
            ", so that {} no statement of {} own, {REFUSES}",
            if named.len() == 1 {
                "it takes"
            } else {
                "they take"
            },
            if named.len() == 1 { "its" } else { "their" }
        ));
    }
    format!("{words}; {two_cuts}; {ROOM}")
}

/// `vias` by their source, each via of a layout's drawing once, in their
/// order, with every placement of it: its words, "`t` of the layout of
/// placed blocks X1 and X2", and the via.
fn by_source<'f>(vias: &[&'f FindingVia]) -> Vec<(String, &'f FindingVia)> {
    let mut found: Vec<(&'f FindingVia, Vec<&'f str>)> = Vec::new();
    for v in vias {
        match found
            .iter_mut()
            .find(|(w, _)| w.cell == v.cell && w.subcell == v.subcell && w.name == v.name)
        {
            Some((_, blocks)) => {
                if !blocks.contains(&v.block.as_str()) {
                    blocks.push(&v.block);
                }
            }
            None => found.push((v, vec![&v.block])),
        }
    }
    found
        .into_iter()
        .map(|(v, blocks)| {
            (
                format!("`{}` of {}", v.name, drawing_of(&blocks, &v.subcell)),
                v,
            )
        })
        .collect()
}

/// A via's entry in a procedural layout's parameters' `single_cuts` `at`:
/// its drawing's path, `/` and its name, or its name alone of the layout's
/// own drawing (procedural/plan.rs, `owner_of`).
fn at_entry(subcell: &str, name: &str) -> String {
    if subcell.is_empty() {
        name.to_string()
    } else {
        format!("{subcell}/{name}")
    }
}

/// A layout in words by the placements of it, `blocks`, each by its
/// instances' path: the top cell's own of "", a placed block's, or the
/// layout of several placed blocks.
fn layout_of(blocks: &[&str]) -> String {
    match blocks {
        [] | [""] => "the top cell's layout".to_string(),
        [block] => format!("placed block {block}'s layout"),
        _ => format!(
            "the layout of placed blocks {}",
            and_joined(&blocks.iter().map(|b| b.to_string()).collect::<Vec<_>>())
        ),
    }
}

/// A drawing in words: the layout of `blocks`, its placements (`layout_of`),
/// and a subcell of it by its path.
fn drawing_of(blocks: &[&str], subcell: &str) -> String {
    let layout = layout_of(blocks);
    if subcell.is_empty() {
        layout
    } else {
        format!("subcell `{subcell}` of {layout}")
    }
}

/// `items` joined as a list says them: "a", "a and b", "a, b and c".
fn and_joined(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Whether a sign-off finding falls short (`falls_short`): over its
/// figure, or, of a figure that the value must exceed, at it too, unless
/// the value may be at it; or, of a check of a rule that states none, any.
pub fn falls_short(f: &SignoffFinding) -> bool {
    if f.limit == 0.0 {
        return true;
    }
    if f.at_least && !f.may_equal {
        return f.ratio >= 1.0;
    }
    f.ratio > 1.0
}

/// Python's `round` of a float, its int's digits: a ValueError of a NaN,
/// an OverflowError of an infinity.
fn rounded(value: f64) -> Result<String, Raised> {
    if value.is_nan() {
        return Err(Raised::new(
            "ValueError",
            "cannot convert float NaN to integer",
        ));
    }
    if value.is_infinite() {
        return Err(Raised::new(
            "OverflowError",
            "cannot convert float infinity to integer",
        ));
    }
    let whole = value.round_ties_even();
    Ok(if whole == 0.0 {
        "0".to_string()
    } else {
        format!("{whole:.0}")
    })
}

/// The exact integer value of `pin`, where it is a finite whole number within
/// `i128` comparison bounds (`|pin| < 1e19`), shared by [`pins`] and
/// [`pinned`].
fn exact_count(pin: f64) -> Option<i128> {
    (pin.is_finite() && pin.trunc() == pin && pin.abs() < 1e19).then_some(pin as i128)
}

/// Formats a `redundant_cuts` `at_most` pin: `"none"` when omitted, an
/// integer without `.0` when exact (matching counted hazards like
/// `u_shaped_diffusion`), or its float literal otherwise so a malformed
/// fractional pin like `1.5` never prints rounded.
fn pinned(at_most: Option<f64>) -> String {
    match at_most {
        None => "none".to_string(),
        Some(pin) => exact_count(pin)
            .map(|whole| whole.to_string())
            .unwrap_or_else(|| ledare_literals::float(pin)),
    }
}

/// A key of a hazard and an item, as a tuple of the two keys a dict: the
/// hazard's length before them, so that no two pairs share one.
fn pair(hazard: &str, item: &str) -> String {
    format!("{}:{hazard}{item}", hazard.len())
}

/// Whether a pin, `at_most`, is `count`, as Python's `==` of a float and an
/// int compares them: exactly, a pin of no integer's value or of none is no
/// count's.
pub fn pins(at_most: Option<f64>, count: i64) -> bool {
    at_most.and_then(exact_count) == Some(i128::from(count))
}

/// The part of a target's exceptions file that lists an item of a hazard on
/// a process: `guideline_declines` where the PDK's list gives the item a
/// guideline's basis there, else `known_violations`, as the exceptions'
/// validation holds the entries (decisions/signoff.md, "A sign-off check's
/// failure names the part of the exceptions file that the PDK's list gives
/// its item").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    KnownViolations,
    GuidelineDeclines,
}

impl Section {
    /// The part that lists a check whose basis is a guideline's where
    /// `guideline`, else a rule's.
    pub fn of(guideline: bool) -> Section {
        if guideline {
            Section::GuidelineDeclines
        } else {
            Section::KnownViolations
        }
    }

    /// The part that lists `item` of the PDK's list's `entry`: the item's
    /// own basis where the list gives one (`item_basis`), else the check's,
    /// as the exceptions' validation reads them (`is_guideline_item`).
    pub fn listed(entry: &CheckEntry, item: &str) -> Section {
        let basis = entry.item_basis.get(item).copied().unwrap_or(entry.basis);
        Section::of(basis.as_known() == Some(CheckBasis::CHECK_BASIS_GUIDELINE))
    }

    /// Its name, as the file's readers call it.
    pub fn name(self) -> &'static str {
        match self {
            Section::KnownViolations => "known_violations",
            Section::GuidelineDeclines => "guideline_declines",
        }
    }

    /// The name of one of its entries, as the file writes it.
    pub fn statement(self) -> &'static str {
        match self {
            Section::KnownViolations => "known_violation",
            Section::GuidelineDeclines => "guideline_decline",
        }
    }
}

/// The part of the exceptions file that lists an item, of its hazard and
/// its name.
pub type ItemSection<'a> = dyn Fn(&str, &str) -> Section + 'a;

/// The findings of `report` that fall short, one an item of a hazard, the
/// last of its item's where several are, at its first's place, as the
/// sign-off test judges them.
fn short_findings(report: &SignoffReport) -> Dict<&SignoffFinding> {
    let mut short: Dict<&SignoffFinding> = Dict::new();
    for f in report.findings.iter().filter(|f| falls_short(f)) {
        short.set(&pair(&f.hazard, &f.item), f);
    }
    short
}

/// What an entry to paste writes for a bound that the sign-off test can't
/// give, for the block's author to fill in, as `<target>` and `<why>`.
pub const AT_MOST_PLACEHOLDER: &str = "<at_most>";

/// The `at_most` of an entry that accepts a finding of a check that holds a
/// figure, of its `ratio`, as the exceptions file writes it: the ratio
/// rounded up to two decimals, so that the entry that a block pastes accepts
/// the finding. That is the hundredth at or below the ratio's exact value
/// where it parses to the ratio, as 1.10 of 1.1's double, a hair above
/// 1.1, does, else the hundredth above it, which parses to the ratio or
/// above, as rounding to the nearest double keeps the order. None of a
/// ratio that isn't a finite number above 1, which the exceptions'
/// validation refuses as a bound (ledare/exceptions/validate.rs,
/// `check_at_most`).
pub fn ratio_bound(ratio: f64) -> Option<String> {
    if !ratio.is_finite() || ratio <= 1.0 {
        return None;
    }
    // A double above 1 has at most 52 binary places, which as many decimal
    // places write exactly; its digits cut after two are the hundredth at
    // or below it, a whole number's ".00".
    let exact = format!("{ratio:.52}");
    let (whole, places) = exact.split_once('.').expect("a fixed point's places");
    let mut digits: Vec<u8> = format!("{whole}{}", &places[..2]).into_bytes();
    let written = |digits: &[u8]| {
        let (whole, places) = digits.split_at(digits.len() - 2);
        format!(
            "{}.{}",
            String::from_utf8_lossy(whole),
            String::from_utf8_lossy(places)
        )
    };
    let below = written(&digits);
    if below.parse::<f64>().is_ok_and(|bound| bound >= ratio) {
        return Some(below);
    }
    // A hundredth more, carried through the digits.
    match digits.iter().rposition(|digit| *digit != b'9') {
        Some(at) => {
            digits[at] += 1;
            digits[at + 1..].fill(b'0');
        }
        None => {
            digits.fill(b'0');
            digits.insert(0, b'1');
        }
    }
    Some(written(&digits))
}

/// The `at_most` of an entry that pins a counted check's exact count, of
/// its finding's `value`, as the exceptions' validation takes one: its
/// decimal digits, of a whole number from 1 up to 2^53. None of any other
/// value, which the validation refuses.
pub fn count_bound(value: f64) -> Option<String> {
    let whole = value.is_finite() && value.fract() == 0.0;
    (whole && (1.0..=9_007_199_254_740_992.0).contains(&value)).then(|| format!("{value:.0}"))
}

/// `text` as a textproto string, quoted: its `"` and `\` escaped, and each
/// control character by its escape, as the exceptions file reads it.
pub fn textproto_string(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for c in text.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            c if c.is_ascii_control() => quoted.push_str(&format!("\\{:03o}", u32::from(c))),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

/// The entry that declines each finding of the PDK's list's `entry`'s check
/// that falls short and that the target doesn't list, `known`, of those
/// that the list gives a guideline's basis (`Section::listed`), as one
/// problem of its check's failure, whole, for the block's author to paste
/// into the target's exceptions file with its target and its reason:
/// `guideline_decline { check: … pdk: … target: "<target>" why: "<why>"
/// item { name: … at_most: … } … }`. Each item's `at_most` is as the
/// exceptions' validation takes it: of a check that holds a figure
/// (`shortfall_uses_figure`), its ratio rounded up (`ratio_bound`); of a
/// counted check (`signoff_checks::finding_counted`), its exact count (`count_bound`); `<at_most>`
/// where either is none; and of any other check, none. None where it
/// declines nothing: a rule's items are listed as they are named, apart.
/// Of the redundant cuts, the entry declines the single cuts that the block
/// states or that the rows drew by their size (`SignoffReport.stated`),
/// each item with its exact count, summed over its reasons, as the stated
/// cuts' problem asks (`signoff_problems`); a finding, a single cut that no
/// statement covers, gets none, as it has no count for a pin and a listing
/// accepts none of it.
pub fn guideline_decline_entry(
    report: &SignoffReport,
    known: &Known,
    entry: &CheckEntry,
) -> Option<String> {
    let check = entry.key.as_str();
    let listed = known.get(check);
    if check == REDUNDANT_CUTS {
        let items: Vec<String> = stated_counts(report)
            .items
            .into_iter()
            .map(|(_, counted)| counted)
            .filter(|(item, _)| listed.is_none_or(|items| !items.contains(item)))
            .filter(|(item, _)| Section::listed(entry, item) == Section::GuidelineDeclines)
            .map(|(item, count)| {
                format!(
                    "item {{ name: {} at_most: {count} }}",
                    textproto_string(&item)
                )
            })
            .collect();
        return pasted(check, &report.pdk, &items);
    }
    let counted = signoff_checks::finding_counted(check).is_some();
    let items: Vec<String> = short_findings(report)
        .items
        .iter()
        .map(|(_, f)| *f)
        .filter(|f| f.hazard == check)
        .filter(|f| listed.is_none_or(|items| !items.contains(&f.item)))
        .filter(|f| Section::listed(entry, &f.item) == Section::GuidelineDeclines)
        .map(|f| {
            let at_most = if entry.shortfall_uses_figure {
                Some(ratio_bound(f.ratio))
            } else if counted {
                Some(count_bound(f.value))
            } else {
                None
            };
            let bound = at_most.map_or(String::new(), |at_most| {
                format!(
                    " at_most: {}",
                    at_most.as_deref().unwrap_or(AT_MOST_PLACEHOLDER)
                )
            });
            format!("item {{ name: {}{bound} }}", textproto_string(&f.item))
        })
        .collect();
    pasted(check, &report.pdk, &items)
}

/// The entry to paste of `check` on `pdk` that declines `items`, each as
/// the file writes one; None of none.
fn pasted(check: &str, pdk: &str, items: &[String]) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    Some(format!(
        "{check}: decline what guideline_declines doesn't list in the target's exceptions file: \
         guideline_decline {{ check: {} pdk: {} target: \"<target>\" why: \"<why>\" {} }}",
        textproto_string(check),
        textproto_string(pdk),
        items.join(" ")
    ))
}

/// The redundant cuts' stated single cuts of `report`, by item in the order
/// of their first: each item and its count, summed over its reasons.
fn stated_counts(report: &SignoffReport) -> Dict<(String, i64)> {
    let mut stated: Dict<(String, i64)> = Dict::new();
    for found in &report.stated {
        let entry = stated.entry(&pair(REDUNDANT_CUTS, &found.item), || {
            (found.item.clone(), 0)
        });
        entry.1 += i64::from(found.cuts);
    }
    stated
}

/// The kind of a problem that fails a sign-off check, given where the
/// problem is built, so that a reader tells problems apart by their kind and
/// not by their words, which hold a report's and a target's names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProblemKind {
    /// An error of measuring the check's hazard in the cell
    /// (`signoff_problems`).
    Error,
    /// A finding that falls short and that the target doesn't list.
    Unlisted,
    /// A listed finding beyond the `at_most` that its entry accepts.
    Beyond,
    /// A counted finding whose count its entry doesn't pin.
    CountPin,
    /// An entry of the target's that lists what doesn't fall short.
    StaleListing,
    /// A single cut that the block states and that the target doesn't list,
    /// its item and count `Problem::stated`.
    StatedCuts,
    /// A stated single cut whose count its entry doesn't pin, its item and
    /// count `Problem::stated`.
    StatedPin,
    /// A redundant cut's finding, a single cut that no statement covers,
    /// which the target lists: a listing accepts no single cut.
    UnstatedCuts,
    /// A matched-cuts statement that waives no cut.
    StaleStatement,
    /// A decline or an override of an estimate that the check didn't hold
    /// (`as_taken`).
    StaleEstimate,
    /// An override that gives the estimate's own figure (`as_taken`).
    OwnFigure,
    /// The entry to paste that declines the guideline items left unlisted
    /// (`guideline_decline_entry`, as the sign-off judge's entry adds it).
    Paste,
    /// The sign-off judge's own: the PDK lists the check with a tool, but its
    /// report doesn't hold it.
    NotReported,
    /// The sign-off judge's own: the report marks the check unchecked.
    Unchecked,
    /// The sign-off judge's own: no report was given for the check.
    NoReport,
    /// The sign-off judge's own: the target opted out, but the report ran
    /// the check.
    OptedOutRan,
    /// The sign-off judge's own: the target lists an item of a check that it
    /// opted out of.
    Unmeasured,
}

/// A problem that fails a sign-off check: its kind, its words as the check's
/// failure prints them, and of a block's stated single cuts their item and
/// their count, summed over its statements.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub kind: ProblemKind,
    pub text: String,
    pub stated: Option<(String, i64)>,
}

impl Problem {
    /// A problem of `kind` and of `text`, of no stated cuts.
    pub fn new(kind: ProblemKind, text: String) -> Problem {
        Problem {
            kind,
            text,
            stated: None,
        }
    }
}

/// The words of `problems`, as a check's failure prints them.
pub fn texts(problems: Vec<Problem>) -> Vec<String> {
    problems.into_iter().map(|problem| problem.text).collect()
}

/// Why the sign-off report fails, by what the target lists for each
/// hazard, `known` (`signoff_problems`), naming the part of the exceptions
/// file that lists each item as `section` gives it of its hazard and its
/// name; what the Python raised of a counted finding's value, or its pin,
/// that `round` refuses. Its words alone (`typed_signoff_problems`).
pub fn signoff_problems(
    report: &SignoffReport,
    known: &Known,
    section: &ItemSection<'_>,
) -> Result<Vec<String>, Raised> {
    typed_signoff_problems(report, known, section).map(texts)
}

/// Like [`signoff_problems`], quoting child targets on stale listings of
/// inherited items and the child's own figure on worsened matched cuts.
pub fn signoff_problems_with_inheritance(
    report: &SignoffReport,
    known: &Known,
    section: &ItemSection<'_>,
    inheritance: &InheritanceOutcome,
) -> Result<Vec<String>, Raised> {
    typed_signoff_problems_with_inheritance(report, known, section, inheritance).map(texts)
}

/// `signoff_problems`, each problem with its kind, given where it is built,
/// and a stated cut's with its item and count.
pub fn typed_signoff_problems(
    report: &SignoffReport,
    known: &Known,
    section: &ItemSection<'_>,
) -> Result<Vec<Problem>, Raised> {
    typed_signoff_problems_with_inheritance(report, known, section, &InheritanceOutcome::default())
}

/// Like [`typed_signoff_problems`], given the shared [`InheritanceOutcome`]
/// whose `residual` is `report`: a stale listing of a wholly-inherited item
/// names the child target(s) whose own sign-off finds it, and an unlisted or
/// beyond-bound finding that worsened a child's part quotes the child's own
/// figure beside the parent's.
pub fn typed_signoff_problems_with_inheritance(
    report: &SignoffReport,
    known: &Known,
    section: &ItemSection<'_>,
    inheritance: &InheritanceOutcome,
) -> Result<Vec<Problem>, Raised> {
    let mut problems: Vec<Problem> = Vec::new();
    for error in &report.errors {
        problems.push(Problem::new(
            ProblemKind::Error,
            format!(
                "{} couldn't measure the cell: {}",
                error.hazard, error.reason
            ),
        ));
    }
    let short = short_findings(report);
    let stated = stated_counts(report);
    // Each stated item's reasons, in the order of their first.
    let mut reasons: Dict<Vec<&str>> = Dict::new();
    for found in &report.stated {
        let whys = reasons.entry(&pair(REDUNDANT_CUTS, &found.item), Vec::new);
        if !whys.contains(&found.why.as_str()) {
            whys.push(&found.why);
        }
    }
    for found in &report.stated_matched_cuts {
        if found.cuts != 0 {
            continue;
        }
        let at = if found.path.is_empty() {
            String::new()
        } else {
            format!(" of {}", found.path)
        };
        // `", ".join(devices) or "no matched device"`: of the names joined,
        // so that one empty name is none too.
        let joined = found.devices.join(", ");
        let devices = if joined.is_empty() {
            "no matched device".to_string()
        } else {
            joined
        };
        problems.push(Problem::new(
            ProblemKind::StaleStatement,
            format!(
                "matched_cuts: no_matched_enclosures{at} ({devices}) waives no cut, as its \
                 devices' cuts meet the figure without it, or are also a device's that keeps \
                 the guideline, or it names none: remove it ({})",
                found.why
            ),
        ));
    }
    let entry_of = |hazard: &str, item: &str| known.get(hazard).and_then(|items| items.get(item));
    let stated_noun =
        signoff_checks::counted(REDUNDANT_CUTS).expect("redundant_cuts is a counted check");
    for (key, (item, count)) in &stated.items {
        let listing = section(REDUNDANT_CUTS, item);
        let stated = Some((item.clone(), *count));
        let why = reasons
            .get(key)
            .map_or(String::new(), |whys| whys.join("; "));
        // The reasons, after a colon, where any is given.
        let because = if why.is_empty() {
            String::new()
        } else {
            format!(": {why}")
        };
        let (what, pronoun) = if *count == 1 {
            (stated_noun.singular, "it")
        } else {
            (stated_noun.plural, "them")
        };
        match entry_of(REDUNDANT_CUTS, item) {
            // A guideline's: the judge's entry to paste declines it with
            // its count (`guideline_decline_entry`), one entry of the check.
            None if listing == Section::GuidelineDeclines => problems.push(Problem {
                kind: ProblemKind::StatedCuts,
                text: format!(
                    "redundant_cuts: {item} has {count} {what}, which \
                     guideline_declines doesn't decline on {}{because}; decline {pronoun} with \
                     that count in the target's exceptions file, as the sign-off judge's \
                     guideline_decline entry to paste does",
                    report.pdk
                ),
                stated,
            }),
            None => problems.push(Problem {
                kind: ProblemKind::StatedCuts,
                text: format!(
                    "redundant_cuts: {item} has {count} {what}{because}; list {pronoun} \
                     with that count in the target's exceptions file: {} {{ check: \
                     \"redundant_cuts\" pdk: \"{}\" target: \"<target>\" why: \"<why>\" item {{ \
                     name: \"{item}\" at_most: {count} }} }}",
                    listing.statement(),
                    report.pdk
                ),
                stated,
            }),
            Some((_, at_most)) if !pins(*at_most, *count) => problems.push(Problem {
                kind: ProblemKind::StatedPin,
                text: format!(
                    "redundant_cuts: {item} has {count} {what}, not the {} that its \
                     {} pins{because}",
                    pinned(*at_most),
                    listing.statement()
                ),
                stated,
            }),
            Some(_) => {}
        }
    }
    for (_, f) in &short.items {
        let (hazard, item) = (f.hazard.as_str(), f.item.as_str());
        let counted = signoff_checks::finding_counted(hazard);
        let listing = section(hazard, item);
        // A redundant cut's finding is a single cut that no statement
        // covers, which has no count (its value and its ratio are 0), apart
        // from the stated cuts that an entry pins (`stated`, above): the
        // decision accepts a single cut only by its statement, or by the
        // size that sets it, which the report states (decisions/signoff.md,
        // "The redundant cuts hold every connection to two cuts ..."), so
        // that an entry that lists one accepts nothing.
        let unstated = hazard == REDUNDANT_CUTS;
        match entry_of(hazard, item) {
            None if unstated => problems.push(Problem::new(
                ProblemKind::Unlisted,
                format!(
                    "{hazard}: {}, which no statement covers; {}",
                    describe_finding(f),
                    unstated_advice(f, report)
                ),
            )),
            None => {
                let worse = inheritance
                    .worse_than_child
                    .get(&(hazard.to_owned(), item.to_owned()))
                    .map(WorseThanChild::words)
                    .unwrap_or_default();
                problems.push(Problem::new(
                    ProblemKind::Unlisted,
                    format!(
                        "{hazard}: {}, which {} doesn't list on {}{worse}",
                        describe_finding(f),
                        listing.name(),
                        report.pdk
                    ),
                ));
            }
            Some(_) if unstated => problems.push(Problem::new(
                ProblemKind::UnstatedCuts,
                format!(
                    "{hazard}: {}, which {} lists on {}, but no statement covers it, and a \
                     listing accepts no single cut: {}, then pin the item to the count of its \
                     single cuts that remain, or remove the item where none remains",
                    describe_finding(f),
                    listing.name(),
                    report.pdk,
                    unstated_advice(f, report)
                ),
            )),
            Some((_, at_most)) if counted.is_some() => {
                if *at_most != Some(f.value) {
                    let count = rounded(f.value)?;
                    let pin = match at_most {
                        None => "none".to_string(),
                        Some(at_most) => rounded(*at_most)?,
                    };
                    let noun = counted.expect("a counted hazard");
                    let what = if count == "1" {
                        noun.singular
                    } else {
                        noun.plural
                    };
                    problems.push(Problem::new(
                        ProblemKind::CountPin,
                        format!(
                            "{}: {} has {count} {what}, not the {pin} that its {} pins",
                            f.hazard,
                            f.item,
                            listing.statement()
                        ),
                    ));
                }
            }
            Some((_, Some(at_most))) if f.ratio > *at_most => {
                let worse = inheritance
                    .worse_than_child
                    .get(&(hazard.to_owned(), item.to_owned()))
                    .map(WorseThanChild::words)
                    .unwrap_or_default();
                problems.push(Problem::new(
                    ProblemKind::Beyond,
                    format!(
                        "{hazard}: {}, beyond the {} that {} accepts on {}{worse}",
                        describe_finding(f),
                        format_g(*at_most),
                        listing.name(),
                        report.pdk
                    ),
                ));
            }
            Some(_) => {}
        }
    }
    for (hazard, items) in &known.items {
        for (item, _) in &items.items {
            let k = pair(hazard, item);
            if !short.contains(&k) && !stated.contains(&k) {
                let text = match inheritance
                    .inherited_items
                    .get(&(hazard.to_owned(), item.to_owned()))
                    .map(Vec::as_slice)
                {
                    Some([child]) => format!(
                        "{} lists {hazard}'s {item} on {}, which is `{child}`'s, as its own \
                         sign-off finds it; remove it",
                        section(hazard, item).name(),
                        report.pdk
                    ),
                    Some(children) if !children.is_empty() => {
                        let quoted: Vec<String> =
                            children.iter().map(|c| format!("`{c}`")).collect();
                        format!(
                            "{} lists {hazard}'s {item} on {}, which is {}'s, as their own \
                             sign-offs find it; remove it",
                            section(hazard, item).name(),
                            report.pdk,
                            and_joined(&quoted)
                        )
                    }
                    _ => format!(
                        "{} lists {hazard}'s {item} on {}, which doesn't fall short, or is \
                         nothing that the check measures: remove it",
                        section(hazard, item).name(),
                        report.pdk
                    ),
                };
                problems.push(Problem::new(ProblemKind::StaleListing, text));
            }
        }
    }
    Ok(problems)
}

/// Python's `math.isclose(a, b, rel_tol=1e-9)`.
fn isclose(a: f64, b: f64) -> bool {
    const REL_TOL: f64 = 1e-9;
    if a == b {
        return true;
    }
    if a.is_infinite() || b.is_infinite() {
        return false;
    }
    let diff = (b - a).abs();
    diff <= (REL_TOL * b).abs() || diff <= (REL_TOL * a).abs() || diff <= 0.0
}

/// What `as_taken` does to a report: the problems; each finding's new
/// limit and, but where a division raised, ratio, by its index; the
/// findings kept, by index, where nothing raised; and what raised.
#[derive(Debug, Default, PartialEq)]
pub struct AsTaken {
    pub problems: Vec<Problem>,
    pub changes: Vec<(usize, f64, Option<f64>)>,
    pub kept: Option<Vec<usize>>,
    pub raised: Option<Raised>,
}

/// `report` as the target takes Ledare's estimates that its checks held,
/// `taken` (`as_taken`): a hazard whose estimate it declines has its
/// findings dropped; one whose estimate it gives its own figure for has
/// each finding held to that figure; and a decline or an override is
/// refused where the check held nothing to the estimate, where it gives
/// the estimate's own figure, or where no check held it at all.
pub fn as_taken(report: &SignoffReport, taken: &Taken) -> AsTaken {
    let mut held: Dict<bool> = Dict::new();
    for e in &report.estimated {
        held.set(&e.estimate, e.held != 0);
    }
    let mut found = AsTaken {
        problems: listing::stale(taken, &held, "sign-off", &report.pdk)
            .into_iter()
            .map(|stale| Problem::new(ProblemKind::StaleEstimate, stale))
            .collect(),
        ..AsTaken::default()
    };
    let mut kept = Vec::new();
    for (k, finding) in report.findings.iter().enumerate() {
        let estimate = finding.estimate.as_str();
        if taken.declined.contains(estimate) {
            continue;
        }
        if let Some(&figure) = taken.figures.get(estimate).and_then(|given| given.get("")) {
            if isclose(figure, finding.limit) {
                found.problems.push(Problem::new(
                    ProblemKind::OwnFigure,
                    format!(
                        "the target gives {}'s own figure, {} {}, on {}: a block overrides an \
                         estimate with a figure of its own, or takes it",
                        finding.estimate,
                        format_g(figure),
                        finding.unit,
                        report.pdk
                    ),
                ));
            }
            let ratio = if finding.at_least {
                Some(if finding.value != 0.0 {
                    figure / finding.value
                } else {
                    f64::INFINITY
                })
            } else if figure != 0.0 {
                Some(finding.value / figure)
            } else {
                None
            };
            found.changes.push((k, figure, ratio));
            if ratio.is_none() {
                found.raised = Some(Raised::new("ZeroDivisionError", "float division by zero"));
                return found;
            }
        }
        kept.push(k);
    }
    let mut seen: HashSet<String> = HashSet::new();
    found.problems.retain(|p| seen.insert(p.text.clone()));
    found.kept = Some(kept);
    found
}

/// `report` as the target takes Ledare's estimates, `taken`, with
/// `as_taken`'s marks applied to it, as answers_reading.py's `as_taken`
/// replays them on its message, for a caller in Rust (the sign-off table,
/// proposals/done/signoff_table_in_rust.md, MR 5): each change's limit on its
/// finding, and its ratio where its division gave one; then, where nothing
/// raised, the findings kept alone, in their order. Gives the problems, or
/// what raised, with the changes before it on the report and every finding
/// kept, as the Python leaves its message when it raises.
pub fn apply_taken(report: &mut SignoffReport, taken: &Taken) -> Result<Vec<String>, Raised> {
    typed_apply_taken(report, taken).map(texts)
}

/// `apply_taken`, each problem with its kind, given where it is built.
pub fn typed_apply_taken(
    report: &mut SignoffReport,
    taken: &Taken,
) -> Result<Vec<Problem>, Raised> {
    let found = as_taken(report, taken);
    for &(at, limit, ratio) in &found.changes {
        let finding = &mut report.findings[at];
        finding.limit = limit;
        if let Some(ratio) = ratio {
            finding.ratio = ratio;
        }
    }
    if let Some(raised) = found.raised {
        return Err(raised);
    }
    let kept = found.kept.unwrap_or_default();
    let findings = std::mem::take(&mut report.findings);
    report.findings = kept.into_iter().map(|at| findings[at].clone()).collect();
    Ok(found.problems)
}

/// Normalizes a legacy firmness string stored in a report (`"Ledare's [rough]
/// estimate"`) to the PDK package's wording.
fn estimate_firmness(raw: &str) -> &str {
    match raw {
        "Ledare's estimate" => "the PDK package's estimate",
        "Ledare's rough estimate" => "the PDK package's rough estimate",
        other => other,
    }
}

/// A figure that the check held by the PDK package's estimate, for people, with
/// what the target takes of it, its own figure in `unit` (`_estimated`).
pub fn estimated(found: &EstimatedFigure, taken: &Taken, unit: &str) -> String {
    let mut text = format!(
        "  {}: against {} ({}: {}), as {}; {} held",
        found.hazard,
        estimate_firmness(&found.firmness),
        found.basis,
        found.source,
        found.missing,
        found.held
    );
    let estimate = found.estimate.as_str();
    if let Some(why) = taken.declined.get(estimate) {
        text.push_str(&format!("; declined: {why}"));
    } else if let Some(why) = taken.overridden.get(estimate) {
        let own = match taken.figures.get(estimate).and_then(|given| given.get("")) {
            Some(&figure) => format!("{} {unit}", format_g(figure))
                .trim_matches(is_space)
                .to_string(),
            None => "none".to_string(),
        };
        text.push_str(&format!("; its own figure, {own}: {why}"));
    }
    text
}

/// The line under a hazard's finding that names its figure's source
/// (`_source`).
pub fn source_line(source: &str, guideline: bool) -> String {
    format!(
        "    ({source}{})",
        if guideline { ", a guideline" } else { "" }
    )
}

/// What the sign-off report says (`signoff_summary`): by hazard, in the
/// sign-off tool's configuration's order, each finding, with what the
/// target lists of it, or, of a check that ran and found nothing, that none
/// falls short, with the source of its answer in `config`, the report's
/// PDK's sign-off tool's configuration, or, of a hazard of `declined`, whose
/// estimate the target declines, that it is; then each hazard that the PDK
/// answers as unchecked, with its reason.
pub fn signoff_summary(
    report: &SignoffReport,
    known: &Known,
    config: &SignoffToolConfig,
    declined: &[&str],
) -> String {
    let mut lines: Vec<String> = vec![format!("Sign-off of {} on {}:", report.cell, report.pdk)];
    for error in &report.errors {
        lines.push(format!(
            "  {}: couldn't measure the cell: {}",
            error.hazard, error.reason
        ));
    }
    for (hazard, answer) in signoff_configs::signoff_hazards(config) {
        let found: Vec<&SignoffFinding> = report
            .findings
            .iter()
            .filter(|f| f.hazard == hazard)
            .collect();
        for f in &found {
            let mut line = format!("  {}: {}", f.hazard, describe_finding(f));
            if let Some((why, at_most)) = known.get(&f.hazard).and_then(|items| items.get(&f.item))
            {
                let at_most =
                    at_most.map_or(String::new(), |a| format!(", at most {}", format_g(a)));
                line.push_str(&format!("; known{at_most}: {why}"));
            }
            lines.push(line);
            if !f.source.is_empty() {
                lines.push(source_line(&f.source, f.guideline));
            }
        }
        if found.is_empty() && report.checked.iter().any(|c| c == hazard) {
            lines.push(if declined.contains(&hazard) {
                format!("  {hazard}: declined")
            } else {
                format!("  {hazard}: none falls short")
            });
            if let Some(answer) = &answer
                && !answer.source.is_empty()
            {
                lines.push(source_line(answer.source, answer.guideline));
            }
        }
    }
    for u in &report.unchecked {
        lines.push(format!("  {}: unchecked: {}", u.hazard, u.reason));
    }
    lines.join("\n")
}
