//! The verdicts and words of the tests whose verdicts read the PDK's
//! sign-off answers, as answers_reading.py judged and wrote them
//! (proposals/layout_in_rust.md, step 16i): DRC's, which tells a hazard's
//! rules from DRC's own by the PDK's answers (`drc_finding`,
//! `drc_findings`, `drc_problems`, `describe_drc_rule`,
//! `describe_antenna`), and the sign-off checks' (`describe_finding`,
//! `falls_short`, `signoff_problems`, `as_taken`, `estimated`,
//! `signoff_summary`). A judge's crate (decisions/verification.md, "No
//! action's program contains a test's judging code"), which the answers
//! program links (signoff/answers_tests); its binding went with
//! answers_reading.py, which gave it (16i-15i).
//!
//! A str that a caller gives, a key, an item, a why or a hazard, is its
//! code points (`listing::code_points`), and so are the words that hold
//! one; a report's strs and the catalogue's are UTF-8, and their bytes are
//! their code points too. Of either, bytes sort as their code points do.
//! What the Python raised comes back as its class and words.

use std::collections::{HashMap, HashSet};

use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::Rect;
use drc_report_rust_proto::ledare::{AntennaViolation, DrcDeck, DrcReport, DrcRule};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use listing::{Bytes, Dict, Taken};
use pdk_rust_proto::ledare::DeckRules;
use python_format::{float_repr, format_fixed, format_g, format_general, is_space, true_divide};
use report_rust_proto::ledare::{SignoffFinding, SignoffReport};

#[cfg(test)]
#[path = "answers_reading_tests.rs"]
mod tests;

/// The key of DRC's own rules in `known_violations`: those of no hazard
/// that a deck answers.
pub const DRC: &str = "drc";

/// The sign-off checks of a rule whose finding's value is how many of what
/// it counts its item names, by what that is, which a decline pins as their
/// exact count: the U-shaped diffusion's Us.
pub const COUNTED: [(&str, &str); 1] = [("u_shaped_diffusion", "U")];

/// The hazard whose stated single cuts a decline pins.
const REDUNDANT_CUTS: &str = "redundant_cuts";

/// What the Python raised: its class and words.
#[derive(Clone, Debug, PartialEq)]
pub struct Raised {
    pub class: &'static str,
    pub words: Bytes,
}

impl Raised {
    fn new(class: &'static str, words: impl Into<Bytes>) -> Raised {
        Raised {
            class,
            words: words.into(),
        }
    }

    /// The class and the words that the Python's exception prints, the
    /// last line of its traceback, "<class>: <words>": the words a str's
    /// code points, which may hold a lone surrogate (every judge crate's
    /// `Raised` gives them by this accessor).
    pub fn python(&self) -> (&'static str, Bytes) {
        (self.class, self.words.clone())
    }
}

fn cat(parts: &[&[u8]]) -> Bytes {
    parts.concat()
}

/// What a target lists for a key, by item: why it accepts it, the code
/// points of a str, and its `at_most`.
pub type Items = Dict<(Bytes, Option<f64>)>;

/// What a target lists, by key, then item.
pub type Known = Dict<Items>;

/// The names of `DeckRules.Deck`'s values, lower-cased, as `Deck.Name`
/// gives them: a ValueError of a value that it doesn't name.
pub fn deck_name(kind: i32) -> Result<&'static str, Raised> {
    Ok(match kind {
        0 => "deck_unspecified",
        catalogue::MAGIC_DRC => "magic_drc",
        catalogue::KLAYOUT_DRC => "klayout_drc",
        catalogue::MAGIC_ANTENNA => "magic_antenna",
        catalogue::OWN => "own",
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

/// A deck's words of its file's or style's code points, a str's that the
/// Python gives (`_deck`).
pub fn deck_words_of(kind: i32, deck: &[u8]) -> Result<Bytes, Raised> {
    Ok(cat(&[deck_name(kind)?.as_bytes(), b" ", deck]))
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

/// The hazards that a catalogue answers by a deck, with the deck.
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
        .filter(|(_, answer)| catalogue::claims(answer, kind, name.as_bytes()))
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
    checked: &[&[u8]],
) -> Result<Vec<(Bytes, Vec<Bytes>)>, Raised> {
    let found = drc_findings(report, decked)?;
    let mut problems: Dict<Vec<Bytes>> = Dict::new();
    let mut fails = |key: &[u8], problem: Bytes| problems.entry(key, Vec::new).push(problem);
    let counted: i128 = found
        .iter()
        .map(|(_, _, f)| i128::from(f.rule.violations))
        .sum();
    if counted != i128::from(report.violations) {
        fails(
            DRC.as_bytes(),
            format!(
                "the report counts {} violation(s), but its decks' rules {counted}",
                report.violations
            )
            .into_bytes(),
        );
    }
    let failing: HashSet<(&[u8], &[u8])> = found
        .iter()
        .map(|(_, _, f)| (f.key.as_bytes(), f.item.as_bytes()))
        .collect();
    let mut keys: HashMap<&[u8], &[u8]> = HashMap::new();
    for (_, _, f) in &found {
        keys.insert(f.item.as_bytes(), f.key.as_bytes());
    }
    let whose = |key: &[u8]| -> Bytes {
        if key == DRC.as_bytes() {
            format!(
                "{DRC}'s, a rule of no hazard that a deck answers on {}",
                report.pdk
            )
            .into_bytes()
        } else {
            cat(&[
                key,
                b"'s, as ",
                report.pdk.as_bytes(),
                b"'s answer to ",
                key,
                b" claims it",
            ])
        }
    };
    let lists = |key: &[u8], item: &[u8]| listed.get(key).is_some_and(|items| items.contains(item));
    for (_, _, finding) in &found {
        let (key, item) = (finding.key.as_bytes(), finding.item.as_bytes());
        if lists(key, item) {
            continue;
        }
        let mut elsewhere: Vec<&[u8]> = listed
            .items
            .iter()
            .filter(|(_, items)| items.contains(item))
            .map(|(k, _)| k.as_slice())
            .collect();
        elsewhere.sort_unstable();
        if elsewhere.is_empty() {
            fails(
                key,
                cat(&[
                    item,
                    format!(
                        " fails, {} violation(s) of {}, which known_violations doesn't list for ",
                        finding.rule.violations, finding.deck
                    )
                    .as_bytes(),
                    key,
                    b" on ",
                    report.pdk.as_bytes(),
                ]),
            );
        } else {
            fails(
                key,
                cat(&[
                    b"known_violations lists ",
                    item,
                    b" for ",
                    &elsewhere.join(&b", "[..]),
                    b", but it is ",
                    &whose(key),
                    b": list it under ",
                    key,
                ]),
            );
        }
    }
    // Of a rule that doesn't fail, the key that names it, where the PDK's
    // answers name their rules, and else DRC's, where a deck checked it.
    let mut named: HashMap<&[u8], &[u8]> = HashMap::new();
    for (hazard, answer) in decked {
        for rule in &answer.rules {
            named.insert(rule.as_bytes(), hazard.as_bytes());
        }
    }
    let unnamed = report.decks.iter().any(|deck| {
        let kind = deck.kind.to_i32();
        catalogue::UNNAMED.contains(&kind) || catalogue::WHOLE.contains(&kind)
    });
    let decked_keys: HashSet<&[u8]> = decked.iter().map(|(hazard, _)| hazard.as_bytes()).collect();
    let mut sorted_keys: Vec<&(Bytes, Items)> = listed.items.iter().collect();
    sorted_keys.sort_by(|a, b| a.0.cmp(&b.0));
    for (key, items) in sorted_keys {
        let key = key.as_slice();
        let mut sorted_items: Vec<&[u8]> = items.items.iter().map(|(i, _)| i.as_slice()).collect();
        sorted_items.sort_unstable();
        for item in sorted_items {
            let says = cat(&[b"known_violations lists ", item, b" for ", key]);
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
            let owner: Option<&[u8]> = keys.get(item).copied().or_else(|| {
                named
                    .get(item)
                    .copied()
                    .or_else(|| checked.contains(&item).then_some(DRC.as_bytes()))
            });
            if key != DRC.as_bytes() && !decked_keys.contains(key) {
                fails(
                    key,
                    cat(&[
                        &says,
                        b", but ",
                        report.pdk.as_bytes(),
                        b" answers ",
                        key,
                        b" by no deck that DRC's action runs, so the DRC test doesn't check it",
                    ]),
                );
            } else if let Some(listing_key) = keys.get(item) {
                fails(
                    key,
                    cat(&[
                        &says,
                        b", but it is ",
                        &whose(listing_key),
                        b", which lists it too: remove it from ",
                        key,
                    ]),
                );
            } else if let Some(owner) = owner.filter(|owner| *owner != key) {
                fails(
                    key,
                    cat(&[
                        &says,
                        b", but it is ",
                        &whose(owner),
                        b", and it no longer fails: remove it from the list",
                    ]),
                );
            } else if owner.is_some() {
                fails(
                    key,
                    cat(&[&says, b", which no longer fails: remove it from the list"]),
                );
            } else if unnamed {
                fails(
                    key,
                    cat(&[
                        &says,
                        b", which no deck reports on ",
                        report.pdk.as_bytes(),
                        b": it no longer fails, or names no rule of the decks, each by its name \
                          in its deck's report (\"M1.1\") or Magic's description of it, as this \
                          test prints it: remove it from the list",
                    ]),
                );
            } else {
                let decks = report
                    .decks
                    .iter()
                    .map(|deck| deck_words(deck.kind.to_i32(), &deck.deck))
                    .collect::<Result<Vec<_>, _>>()?;
                fails(
                    key,
                    cat(&[
                        &says,
                        b", which names no rule of the decks that ran on ",
                        report.pdk.as_bytes(),
                        b": ",
                        decks.join("; ").as_bytes(),
                    ]),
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
pub fn describe_drc_rule(key: &[u8], item: &[u8], rule: &DrcRule, known: &Known) -> Bytes {
    let mut text = format!("{:>6}  ", rule.violations).into_bytes();
    if rule.description.as_bytes().starts_with(item) {
        text.extend_from_slice(rule.description.as_bytes());
    } else {
        text.extend(cat(&[item, b": ", rule.description.as_bytes()]));
    }
    if key != DRC.as_bytes() {
        text.extend(cat(&[b" (", key, b")"]));
    }
    if let Some((why, _)) = known.get(key).and_then(|items| items.get(item)) {
        text.extend(cat(&[b"; known: ", why]));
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

/// `{x}` of an `at_most`: its float's repr, or None.
fn pinned(at_most: Option<f64>) -> String {
    at_most.map_or("None".to_string(), float_repr)
}

/// A key of a hazard and an item, as a tuple of the two keys a dict: the
/// hazard's length before them, so that no two pairs share one.
fn pair(hazard: &[u8], item: &[u8]) -> Bytes {
    cat(&[&(hazard.len() as u64).to_le_bytes(), hazard, item])
}

/// Whether a pin, `at_most`, is `count`, as Python's `==` of a float and an
/// int compares them: exactly, a pin of no integer's value or of none is no
/// count's.
pub fn pins(at_most: Option<f64>, count: i64) -> bool {
    at_most.is_some_and(|pin| {
        pin.is_finite()
            && pin.trunc() == pin
            && pin.abs() < 1e19
            && pin as i128 == i128::from(count)
    })
}

/// The attribute that lists a hazard's items.
fn attribute(hazard: &[u8]) -> &'static [u8] {
    if hazard == REDUNDANT_CUTS.as_bytes() {
        b"guideline_declines"
    } else {
        b"known_violations"
    }
}

/// Why the sign-off report fails, by what the target lists for each
/// hazard, `known` (`signoff_problems`); what the Python raised of a
/// counted finding's value, or its pin, that `round` refuses.
pub fn signoff_problems(report: &SignoffReport, known: &Known) -> Result<Vec<Bytes>, Raised> {
    let mut problems: Vec<Bytes> = Vec::new();
    for error in &report.errors {
        problems.push(
            format!(
                "{} couldn't measure the cell: {}",
                error.hazard, error.reason
            )
            .into_bytes(),
        );
    }
    let mut short: Dict<&SignoffFinding> = Dict::new();
    let key = |hazard: &str, item: &str| pair(hazard.as_bytes(), item.as_bytes());
    for f in report.findings.iter().filter(|f| falls_short(f)) {
        short.set(&key(&f.hazard, &f.item), f);
    }
    let mut stated: Dict<(Bytes, i64)> = Dict::new();
    for found in &report.stated {
        let entry = stated.entry(&key(REDUNDANT_CUTS, &found.item), || {
            (found.item.clone().into_bytes(), 0)
        });
        entry.1 += i64::from(found.cuts);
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
        problems.push(
            format!(
                "matched_cuts: no_matched_enclosures{at} ({devices}) waives no cut, as its \
                 devices' cuts meet the figure without it, or are also a device's that keeps \
                 the guideline, or it names none: remove it ({})",
                found.why
            )
            .into_bytes(),
        );
    }
    let entry_of = |hazard: &[u8], item: &[u8]| known.get(hazard).and_then(|items| items.get(item));
    for (_, (item, count)) in &stated.items {
        match entry_of(REDUNDANT_CUTS.as_bytes(), item) {
            None => problems.push(cat(&[
                b"redundant_cuts: ",
                item,
                format!(" has {count} stated single cuts; decline them with that count in the target's exceptions file: guideline_decline {{ check: \"redundant_cuts\" pdk: \"{}\" target: \"<target>\" why: \"<why>\" item {{ name: \"", report.pdk).as_bytes(),
                item,
                format!("\" at_most: {count} }} }}").as_bytes(),
            ])),
            Some((_, at_most)) if !pins(*at_most, *count) => problems.push(cat(&[
                b"redundant_cuts: ",
                item,
                format!(
                    " has {count} stated single cuts, not the {} that its guideline_decline pins",
                    pinned(*at_most)
                )
                .as_bytes(),
            ])),
            Some(_) => {}
        }
    }
    for (_, f) in &short.items {
        let (hazard, item) = (f.hazard.as_bytes(), f.item.as_bytes());
        let counted = COUNTED.iter().find(|(h, _)| h.as_bytes() == hazard);
        match entry_of(hazard, item) {
            None => problems.push(cat(&[
                hazard,
                b": ",
                describe_finding(f).as_bytes(),
                b", which ",
                attribute(hazard),
                b" doesn't list on ",
                report.pdk.as_bytes(),
            ])),
            Some((_, at_most)) if counted.is_some() => {
                if *at_most != Some(f.value) {
                    let count = rounded(f.value)?;
                    let pin = match at_most {
                        None => "none".to_string(),
                        Some(at_most) => rounded(*at_most)?,
                    };
                    let (_, what) = counted.expect("a counted hazard");
                    problems.push(
                        format!(
                            "{}: {} has {count} {what}{}, not the {pin} that its \
                             guideline_decline pins",
                            f.hazard,
                            f.item,
                            if count == "1" { "" } else { "s" }
                        )
                        .into_bytes(),
                    );
                }
            }
            Some((_, Some(at_most))) if f.ratio > *at_most => problems.push(cat(&[
                hazard,
                b": ",
                describe_finding(f).as_bytes(),
                format!(", beyond the {} that ", format_g(*at_most)).as_bytes(),
                attribute(hazard),
                b" accepts on ",
                report.pdk.as_bytes(),
            ])),
            Some(_) => {}
        }
    }
    for (hazard, items) in &known.items {
        for (item, _) in &items.items {
            let k = pair(hazard, item);
            if !short.contains(&k) && !stated.contains(&k) {
                problems.push(cat(&[
                    attribute(hazard),
                    b" lists ",
                    hazard,
                    b"'s ",
                    item,
                    b" on ",
                    report.pdk.as_bytes(),
                    b", which doesn't fall short, or is nothing that the check measures: remove it",
                ]));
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
    pub problems: Vec<Bytes>,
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
        held.set(e.estimate.as_bytes(), e.held != 0);
    }
    let mut found = AsTaken {
        problems: listing::stale(taken, &held, b"sign-off", report.pdk.as_bytes()),
        ..AsTaken::default()
    };
    let mut kept = Vec::new();
    for (k, finding) in report.findings.iter().enumerate() {
        let estimate = finding.estimate.as_bytes();
        if taken.declined.contains(estimate) {
            continue;
        }
        if let Some(&figure) = taken.figures.get(estimate).and_then(|given| given.get(b"")) {
            if isclose(figure, finding.limit) {
                found.problems.push(
                    format!(
                        "the target gives {}'s own figure, {} {}, on {}: a block overrides an \
                         estimate with a figure of its own, or takes it",
                        finding.estimate,
                        format_g(figure),
                        finding.unit,
                        report.pdk
                    )
                    .into_bytes(),
                );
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
    let mut seen: HashSet<Bytes> = HashSet::new();
    found.problems.retain(|p| seen.insert(p.clone()));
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
pub fn apply_taken(report: &mut SignoffReport, taken: &Taken) -> Result<Vec<Bytes>, Raised> {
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

/// Python's `str.strip()` of code points: the spaces at each end trimmed
/// by the byte offsets of the code points, each a lead byte's sequence, so
/// that bytes that no str encodes are kept as they are, as no spaces.
fn stripped(text: &[u8]) -> Bytes {
    // Each code point's bytes: its lead byte's length, within the text.
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let length = match text[at] {
            0..0x80 => 1,
            0xC0..0xE0 => 2,
            0xE0..0xF0 => 3,
            0xF0..0xF8 => 4,
            _ => 1,
        }
        .min(text.len() - at);
        spans.push((at, at + length));
        at += length;
    }
    let space = |&(from, to): &(usize, usize)| {
        std::str::from_utf8(&text[from..to])
            .ok()
            .and_then(|c| c.chars().next())
            .is_some_and(is_space)
    };
    let start = spans.iter().position(|s| !space(s));
    let end = spans.iter().rposition(|s| !space(s));
    match (start, end) {
        (Some(start), Some(end)) => text[spans[start].0..spans[end].1].to_vec(),
        _ => Vec::new(),
    }
}

/// A figure that the check held by Ledare's estimate, for people, with
/// what the target takes of it, its own figure in `unit` (`_estimated`).
pub fn estimated(found: &EstimatedFigure, taken: &Taken, unit: &[u8]) -> Bytes {
    let mut text = format!(
        "  {}: against {} ({}: {}), as {}; {} held",
        found.hazard, found.firmness, found.basis, found.source, found.missing, found.held
    )
    .into_bytes();
    let estimate = found.estimate.as_bytes();
    if let Some(why) = taken.declined.get(estimate) {
        text.extend(cat(&[b"; declined: ", why]));
    } else if let Some(why) = taken.overridden.get(estimate) {
        let own = match taken.figures.get(estimate).and_then(|given| given.get(b"")) {
            Some(&figure) => stripped(&cat(&[format_g(figure).as_bytes(), b" ", unit])),
            None => b"none".to_vec(),
        };
        text.extend(cat(&[b"; its own figure, ", &own, b": ", why]));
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
/// catalogue's order, each finding, with what the target lists of it, or,
/// of a check that ran and found nothing, that none falls short, with the
/// source of its answer in `answers`, the report's PDK's whole catalogue,
/// or, of a hazard of `declined`, whose estimate the target declines, that
/// it is; then each hazard that the PDK answers as unchecked, with its
/// reason.
pub fn signoff_summary(
    report: &SignoffReport,
    known: &Known,
    answers: &DynamicMessage,
    declined: &[&[u8]],
) -> Bytes {
    let mut lines: Vec<Bytes> =
        vec![format!("Sign-off of {} on {}:", report.cell, report.pdk).into_bytes()];
    for error in &report.errors {
        lines.push(
            format!(
                "  {}: couldn't measure the cell: {}",
                error.hazard, error.reason
            )
            .into_bytes(),
        );
    }
    for (hazard, answer) in catalogue::hazards(answers) {
        let found: Vec<&SignoffFinding> = report
            .findings
            .iter()
            .filter(|f| f.hazard == hazard)
            .collect();
        for f in &found {
            let mut line = format!("  {}: {}", f.hazard, describe_finding(f)).into_bytes();
            if let Some((why, at_most)) = known
                .get(f.hazard.as_bytes())
                .and_then(|items| items.get(f.item.as_bytes()))
            {
                let at_most =
                    at_most.map_or(String::new(), |a| format!(", at most {}", format_g(a)));
                line.extend(cat(&[b"; known", at_most.as_bytes(), b": ", why]));
            }
            lines.push(line);
            if !f.source.is_empty() {
                lines.push(source_line(&f.source, f.guideline).into_bytes());
            }
        }
        if found.is_empty() && report.checked.iter().any(|c| c == hazard) {
            lines.push(
                if declined.contains(&hazard.as_bytes()) {
                    format!("  {hazard}: declined")
                } else {
                    format!("  {hazard}: none falls short")
                }
                .into_bytes(),
            );
            if let Some(answer) = &answer {
                let (source, guideline) = catalogue::source_of(answer);
                if !source.is_empty() {
                    lines.push(source_line(source, guideline).into_bytes());
                }
            }
        }
    }
    for u in &report.unchecked {
        lines.push(format!("  {}: unchecked: {}", u.hazard, u.reason).into_bytes());
    }
    lines.join(&b"\n"[..])
}
