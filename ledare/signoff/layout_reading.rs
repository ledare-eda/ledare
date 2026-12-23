// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the tests' program judges itself of a layout's checks, from their
//! reports alone (proposals/done/layout_in_rust.md, step 16i): the symmetry test's
//! verdict, by what the target lists for `symmetry` and `drops`
//! (`listing_of`, `parasitic_problems`, `rule_problems`, `group_problems`,
//! `drops_opt_out_problem`, `drops_problems`), its report for people
//! (`summary`, `measured_rules`, `describe`), and LVS's words (`lvs_lines`).
//! A judge's crate (decisions/signoff.md, "No action's program
//! contains a test's judging code"), which the tests' program links
//! (signoff/reading_tests); its binding went with reading.py, which gave
//! it (16i-15h).
//!
//! What the verdict marks comes back as marks (`Mark`), in the order that
//! reading.py made them, for the caller to make on its own message. Every
//! str that a caller gives is UTF-8, and so are the words that hold one.

use std::collections::{HashMap, HashSet};

use circuit_rust_proto::ledare::match_group::Electrical;
use lvs_report_rust_proto::ledare::{ExtractionWarning, LvsReport};
use python_format::format_general;
use symmetry_report_rust_proto::ledare::{
    CouplingPlacement, GroupParasitics as Group, MemberComparison as Comparison,
    ParasiticRule as Rule, SymmetryReport as Report,
};

/// The keys of the checks that the symmetry test reads (`SYMMETRY`,
/// `DROPS`).
pub const SYMMETRY: &str = "symmetry";
pub const DROPS_CHECK: &str = "drops";

/// The parasitic rules of matched groups (mirror_rules.py's `DROPS`,
/// `COUPLING`, `RULES`), their properties' names in the crate
/// `match_properties`, their words.
pub const DROPS: &str = match_properties::electrical(Electrical::WIRING_DROP_MATCH).word;
pub const COUPLING: &str = match_properties::electrical(Electrical::EQUAL_COUPLING_PER_UNIT).word;

/// What a drops opt-out's refusal asks of the target's exceptions file.
const REMOVE_DROPS: &str = "remove it from the target's exceptions file, or, where the file's \
                            other targets keep it, narrow its entry's `target` to them";

/// The name of the group that `name` names, its members joined by "+" in
/// any order, after the path of its instance and "/" (`group_name`): one
/// name of every order of the same members, by which the verdict keys a
/// group of the report and of the listing alike.
pub fn group_name(name: &str) -> String {
    signoff_checks::symmetry_items::canonical_group_name(name)
}

/// Whether `group` is a placed block's: a path before its members,
/// "X1/M1+M2".
fn placed(group: &str) -> bool {
    !circuit_references::Reference::split(group).path.is_empty()
}

/// What a target lists for the symmetry test (`SymmetryListing`): a
/// parasitic's why, by its name; a group's rule's, by group and rule; a
/// group's drops', by group; and a group's own, where the check doesn't
/// compare it, by the group alone as the block lists it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listing {
    pub parasitics: Vec<(String, String)>,
    pub rules: Vec<((String, String), String)>,
    pub drops: Vec<(String, String)>,
    pub groups: Vec<(String, String)>,
}

/// Whether `item` of the `symmetry` listing names a group alone, its
/// members joined by "+" (a reference's group, `M1+M2`, or a placed
/// block's, `X1/M1+M2`), as the block accepts that the check doesn't
/// compare it; a parasitic's words and a group's rule are none.
pub fn names_a_group(item: &str) -> bool {
    signoff_checks::symmetry_items::is_group_ref(item)
}

/// A `SymmetryListing` of the `symmetry` and `drops` entries
/// (`symmetry_listing_of`), each `(item, why)`: a ValueError's words of a
/// group's rule or drops listed twice.
pub fn listing_of(
    symmetry: &[(String, String)],
    drops: &[(String, String)],
) -> Result<Listing, String> {
    use signoff_checks::symmetry_items::{SymmetryListingItem, classify_symmetry_item};

    let mut found = Listing::default();
    let mut rule_at: HashSet<(String, String)> = HashSet::new();
    let mut group_at: HashSet<String> = HashSet::new();
    // The entries are a mapping's, each item once.
    for (item, why) in symmetry {
        match classify_symmetry_item(item) {
            SymmetryListingItem::WholeGroup { canonical_group } => {
                if !group_at.insert(canonical_group.clone()) {
                    return Err(format!("{SYMMETRY} lists {canonical_group} twice"));
                }
                found.groups.push((item.clone(), why.clone()));
            }
            SymmetryListingItem::Parasitic(_) => {
                found.parasitics.push((item.clone(), why.clone()));
            }
            SymmetryListingItem::GroupRule {
                canonical_group,
                rule,
            } => {
                let named = (canonical_group, rule.to_string());
                if !rule_at.insert(named.clone()) {
                    return Err(format!("{SYMMETRY} lists {}: {} twice", named.0, named.1));
                }
                found.rules.push((named, why.clone()));
            }
        }
    }
    let mut drops_at: HashSet<String> = HashSet::new();
    for (item, why) in drops {
        let group = group_name(item);
        if !drops_at.insert(group.clone()) {
            return Err(format!("{DROPS_CHECK} lists {group} twice"));
        }
        found.drops.push((group, why.clone()));
    }
    Ok(found)
}

/// A mark of the verdict's on the report, in the order that the Python made
/// it.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    /// A mismatch's `known`, by its index.
    Mismatch { at: usize, why: String },
    /// A group's rule's `known`, by the group's index and the rule's.
    Rule {
        group: usize,
        rule: usize,
        why: String,
    },
    /// The report's `drops_unchecked`.
    DropsUnchecked(String),
    /// A group's `known`, that the check doesn't compare it, by its index.
    Group { at: usize, why: String },
}

/// Makes `marks` on `report`, one at a time in their order, as reading.py's
/// `_marked` makes the crate's marks on its caller's message: a parasitic's
/// entry, a group's rule's or drops' entry, and the drops' opt-out.
pub fn apply(report: &mut Report, marks: &[Mark]) {
    for mark in marks {
        match mark {
            Mark::Mismatch { at, why } => {
                if let Some(mismatch) = report.mismatches.get_mut(*at) {
                    mismatch.known = why.clone();
                }
            }
            Mark::Rule { group, rule, why } => {
                if let Some(rule) = report
                    .groups
                    .get_mut(*group)
                    .and_then(|group| group.rules.get_mut(*rule))
                {
                    rule.known = why.clone();
                }
            }
            Mark::DropsUnchecked(why) => report.drops_unchecked = why.clone(),
            Mark::Group { at, why } => {
                if let Some(group) = report.groups.get_mut(*at) {
                    group.known = why.clone();
                }
            }
        }
    }
}

/// What fails the comparison of `report`'s parasitics with their mirror
/// images', by those that `listed` accepts (`parasitic_problems`), each
/// listed one marked.
pub fn parasitic_problems(
    report: &Report,
    listed: &[(String, String)],
    marks: &mut Vec<Mark>,
) -> Vec<String> {
    let whys: HashMap<&str, &String> = listed.iter().map(|(n, w)| (n.as_str(), w)).collect();
    let mut problems = Vec::new();
    let mut unlisted: HashSet<&str> = HashSet::new();
    for (at, mismatch) in report.mismatches.iter().enumerate() {
        if let Some(why) = whys.get(mismatch.quantity.as_str()) {
            marks.push(Mark::Mismatch {
                at,
                why: (*why).clone(),
            });
        } else if unlisted.insert(mismatch.quantity.as_str()) {
            problems.push(format!(
                "{} differs from its mirror image's, {}, which known_violations doesn't list \
                 for {SYMMETRY} on {}: {} and {} {}",
                mismatch.quantity,
                mismatch.mirror,
                report.pdk,
                format_general(mismatch.value, 4),
                format_general(mismatch.mirror_value, 4),
                mismatch.unit
            ));
        }
    }
    let differing: HashSet<&str> = report
        .mismatches
        .iter()
        .map(|m| m.quantity.as_str())
        .collect();
    let compared: HashSet<&str> = report
        .comparisons
        .iter()
        .map(|c| c.quantity.as_str())
        .collect();
    let mut images: HashMap<&str, &str> = HashMap::new();
    for c in &report.comparisons {
        images.insert(c.mirror.as_str(), c.quantity.as_str());
    }
    for m in &report.mismatches {
        images.insert(m.mirror.as_str(), m.quantity.as_str());
    }
    let mut left: Vec<&str> = whys
        .keys()
        .copied()
        .filter(|q| !differing.contains(q))
        .collect();
    left.sort_unstable();
    for quantity in left {
        let lists = format!("known_violations lists {quantity} for {SYMMETRY}");
        let rest = if compared.contains(quantity) {
            ", which is within its limit of its mirror image's: remove it from the list".to_string()
        } else if let Some(image) = images.get(quantity) {
            format!(", the mirror image of {image}, by which the check names their comparison")
        } else {
            format!(
                ", which names no parasitic that the check compares with its mirror image's in {}",
                report.cell
            )
        };
        problems.push(format!("{lists}{rest}"));
    }
    problems
}

/// The last group of a name, as a dict of them keeps it, by its name
/// (`group_name`).
fn groups_by_name(report: &Report) -> HashMap<String, usize> {
    report
        .groups
        .iter()
        .enumerate()
        .map(|(k, g)| (group_name(&g.group), k))
        .collect()
}

/// What fails the comparison of `report`'s matched groups by their
/// parasitic rules but the drops, by the shortfalls that `listed` accepts
/// (`rule_problems`), each listed rule marked.
pub fn rule_problems(
    report: &Report,
    listed: &[((String, String), String)],
    marks: &mut Vec<Mark>,
) -> Vec<String> {
    let mut normal: Vec<((String, String), String)> = Vec::new();
    let mut normal_at: HashMap<(String, String), usize> = HashMap::new();
    for ((group, rule), why) in listed {
        let key = (group_name(group), rule.clone());
        match normal_at.get(&key) {
            Some(&k) => normal[k].1 = why.clone(),
            None => {
                normal_at.insert(key.clone(), normal.len());
                normal.push((key, why.clone()));
            }
        }
    }
    let groups = groups_by_name(report);
    let mut sorted: Vec<&((String, String), String)> = normal.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut problems = Vec::new();
    for ((group, rule), why) in sorted {
        let lists = format!("known_violations lists {group}: {rule} for {SYMMETRY}");
        let found = groups.get(group).copied();
        let measured =
            found.and_then(|g| report.groups[g].rules.iter().position(|r| r.rule == *rule));
        if rule == DROPS {
            problems.push(format!(
                "{lists}, but the drops are a check of their own: list {group} under {DROPS_CHECK}"
            ));
        } else if found.is_none() && placed(group) {
            problems.push(format!(
                "{lists}, a group of a placed block, whose own block's symmetry test compares it"
            ));
        } else if found.is_none() {
            problems.push(format!(
                "{lists}, but {group} is no matched group of {}",
                report.cell
            ));
        } else if measured.is_none() && matching_rules::is_rule(rule) {
            problems.push(format!(
                "{lists}, but {rule} is a geometric rule, which the matching test measures: list \
                 it under matching"
            ));
        } else if measured.is_none() && rule != DROPS && rule != COUPLING {
            problems.push(format!(
                "{lists}, but {} is no parasitic rule of a group's (see mirror_rules.RULES, and \
                 matching_rules.RULES for the matching test's)",
                ledare_literals::quoted(rule)
            ));
        } else if let (Some(g), None) = (found, measured) {
            let g = &report.groups[g];
            let reason = if g.not_checked.is_empty() {
                format!("{group}'s intents don't ask for it")
            } else {
                g.not_checked.clone()
            };
            problems.push(format!("{lists}, which isn't checked: {reason}"));
        } else if let (Some(g), Some(r)) = (found, measured) {
            marks.push(Mark::Rule {
                group: g,
                rule: r,
                why: why.clone(),
            });
            let it = &report.groups[g].rules[r];
            if it.not_checked.is_empty() && it.shortfalls.is_empty() {
                problems.push(format!(
                    "{lists}, which {group} meets: remove it from the list"
                ));
            }
        }
    }
    let unlisted = format!(
        "which known_violations doesn't list for {SYMMETRY} on {}",
        report.pdk
    );
    for group in &report.groups {
        for rule in &group.rules {
            let key = (group_name(&group.group), rule.rule.clone());
            if rule.rule == DROPS || normal_at.contains_key(&key) {
                continue;
            }
            if !rule.shortfalls.is_empty() {
                problems.push(format!(
                    "{}: {} falls short, {unlisted}",
                    group.group, rule.rule
                ));
            } else if !rule.not_checked.is_empty() {
                problems.push(format!(
                    "{}: {} isn't checked, {unlisted}: {}",
                    group.group, rule.rule, rule.not_checked
                ));
            }
        }
    }
    problems
}

/// What fails the groups of `report` that the check doesn't compare, by
/// those that `listed` accepts, each the group alone (`Listing.groups`),
/// each accepted group marked: a group not compared, for whatever reason,
/// that the block doesn't list, in the report's order; then each listed
/// group, in the order of its name, that the report compares, has with no
/// electrical intents, or hasn't, whose listing is stale. A group's listing
/// accepts no rule's failure, nor a rule's its omission.
pub fn group_problems(
    report: &Report,
    listed: &[(String, String)],
    marks: &mut Vec<Mark>,
) -> Vec<String> {
    let whys: HashMap<String, &str> = listed
        .iter()
        .map(|(group, why)| (group_name(group), why.as_str()))
        .collect();
    let mut problems = Vec::new();
    let mut used: HashSet<String> = HashSet::new();
    for (at, group) in report.groups.iter().enumerate() {
        if group.not_checked.is_empty() {
            continue;
        }
        let name = group_name(&group.group);
        if let Some(why) = whys.get(&name) {
            marks.push(Mark::Group {
                at,
                why: (*why).to_string(),
            });
        } else if !used.contains(&name) {
            problems.push(format!(
                "{} isn't compared, which known_violations doesn't list for {SYMMETRY} on {}: {}; \
                 if the block accepts it unchecked, list the group alone, {}, under {SYMMETRY}, \
                 with why",
                group.group, report.pdk, group.not_checked, group.group
            ));
        }
        used.insert(name);
    }
    let groups = groups_by_name(report);
    let mut left: Vec<&str> = whys
        .keys()
        .map(String::as_str)
        .filter(|group| !used.contains(*group))
        .collect();
    left.sort_unstable();
    for group in left {
        let lists = format!("known_violations lists {group} for {SYMMETRY}");
        let found = groups.get(group).map(|&g| &report.groups[g]);
        let rest = match found {
            None if placed(group) => {
                ", a group of a placed block, whose own block's symmetry test compares it"
                    .to_string()
            }
            None => format!(", but it is no matched group of {}", report.cell),
            Some(it) if it.rules.is_empty() => {
                ", whose intents ask for no electrical comparison: remove it from the list"
                    .to_string()
            }
            Some(_) => ", which the check compares: remove it from the list".to_string(),
        };
        problems.push(format!("{lists}{rest}"));
    }
    problems
}

/// `group`'s drops, by their index, if its intents ask for them (`_drops`).
fn drops_of(group: &Group) -> Option<usize> {
    group.rules.iter().position(|r| r.rule == DROPS)
}

/// What is wrong with why the target's `unchecked` says that the drops have
/// nothing to read, `no_drops` (`drops_opt_out_problem`).
pub fn drops_opt_out_problem(report: &Report, no_drops: &str) -> Option<String> {
    let asking: Vec<&str> = report
        .groups
        .iter()
        .filter(|g| drops_of(g).is_some())
        .map(|g| g.group.as_str())
        .collect();
    let names = format!(
        "unchecked names {DROPS_CHECK} ({})",
        ledare_literals::quoted(no_drops)
    );
    if !no_drops.is_empty() && !report.typical_state.is_empty() {
        return Some(format!(
            "{names}, but the block's spec declares {}, at which the check takes the drops: \
             {REMOVE_DROPS}",
            report.typical_state
        ));
    }
    if !no_drops.is_empty() && asking.is_empty() {
        return Some(format!(
            "{names}, but no matched group of {} asks for the same drops: {REMOVE_DROPS}",
            report.cell
        ));
    }
    if no_drops.is_empty() && !asking.is_empty() && report.typical_state.is_empty() {
        let why = if report.no_operating_point.is_empty() {
            "the block has no spec, which would declare its DC states".to_string()
        } else {
            format!(
                "the block's spec declares no DC state (no_operating_point={})",
                ledare_literals::quoted(&report.no_operating_point)
            )
        };
        return Some(format!(
            "{why}, so the drops of {} have nothing to read: its target says so, with why, in \
             its exceptions file: unchecked {{ check: \"{DROPS_CHECK}\" target: \"<target>\" \
             why: \"<why>\" }}",
            asking.join(", ")
        ));
    }
    None
}

/// What fails the drops of `report`'s matched groups (`drops_problems`),
/// each mark of the report an event.
pub fn drops_problems(
    report: &Report,
    listed: &[(String, String)],
    no_drops: &str,
    marks: &mut Vec<Mark>,
) -> Vec<String> {
    let mut normal: Vec<(String, String)> = Vec::new();
    let mut normal_at: HashMap<String, usize> = HashMap::new();
    for (group, why) in listed {
        let name = group_name(group);
        match normal_at.get(&name) {
            Some(&k) => normal[k].1 = why.clone(),
            None => {
                normal_at.insert(name.clone(), normal.len());
                normal.push((name, why.clone()));
            }
        }
    }
    let problem = drops_opt_out_problem(report, no_drops);
    if let Some(problem) = problem {
        if report.typical_state.is_empty() {
            return vec![problem];
        }
        let mut found = vec![problem];
        found.extend(listed_drops_problems(report, &normal, &normal_at, marks));
        return found;
    }
    if !no_drops.is_empty() {
        marks.push(Mark::DropsUnchecked(no_drops.to_string()));
        let mut groups: Vec<&str> = normal.iter().map(|(g, _)| g.as_str()).collect();
        groups.sort_unstable();
        return groups
            .into_iter()
            .map(|group| {
                format!(
                    "known_violations lists {group} for {DROPS_CHECK}, but unchecked says that \
                     the drops have nothing to read"
                )
            })
            .collect();
    }
    listed_drops_problems(report, &normal, &normal_at, marks)
}

/// What fails the measured drops of `report`'s groups by what `listed`
/// lists (`_listed_drops_problems`).
fn listed_drops_problems(
    report: &Report,
    listed: &[(String, String)],
    listed_at: &HashMap<String, usize>,
    marks: &mut Vec<Mark>,
) -> Vec<String> {
    let groups = groups_by_name(report);
    let mut sorted: Vec<&(String, String)> = listed.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut problems = Vec::new();
    for (group, why) in sorted {
        let lists = format!("known_violations lists {group} for {DROPS_CHECK}");
        let found = groups.get(group.as_str()).copied();
        let drops = found.and_then(|g| drops_of(&report.groups[g]));
        let rest = match (found, drops) {
            (None, _) if placed(group) => {
                ", a group of a placed block, whose own block's symmetry test compares its drops"
                    .to_string()
            }
            (None, _) => format!(", but it is no matched group of {}", report.cell),
            (Some(g), None) => {
                let it = &report.groups[g];
                let reason = if it.not_checked.is_empty() {
                    "its intents don't ask for the same drops"
                } else {
                    it.not_checked.as_str()
                };
                format!(", which isn't checked: {reason}")
            }
            (Some(g), Some(r)) => {
                marks.push(Mark::Rule {
                    group: g,
                    rule: r,
                    why: why.clone(),
                });
                let it = &report.groups[g].rules[r];
                if it.not_checked.is_empty() && it.shortfalls.is_empty() {
                    ", whose drops are within their limit: remove it from the list".to_string()
                } else {
                    continue;
                }
            }
        };
        problems.push(format!("{lists}{rest}"));
    }
    let unlisted = format!(
        "which known_violations doesn't list for {DROPS_CHECK} on {}",
        report.pdk
    );
    for group in &report.groups {
        let Some(r) = drops_of(group) else {
            continue;
        };
        if listed_at.contains_key(&group_name(&group.group)) {
            continue;
        }
        let drops = &group.rules[r];
        if !drops.shortfalls.is_empty() {
            problems.push(format!(
                "{} falls short of the same drops, {unlisted}",
                group.group
            ));
        } else if !drops.not_checked.is_empty() {
            problems.push(format!(
                "{} isn't checked for the same drops, {unlisted}: {}",
                group.group, drops.not_checked
            ));
        }
    }
    problems
}

/// The parasitic rules of `group` that were measured, by index
/// (`measured_rules`).
pub fn measured_rules(group: &Group) -> Vec<usize> {
    if !group.not_checked.is_empty() {
        return Vec::new();
    }
    group
        .rules
        .iter()
        .enumerate()
        .filter(|(_, r)| r.not_checked.is_empty())
        .map(|(k, _)| k)
        .collect()
}

/// A part of a comparison's words (`describe`): words of their own, its
/// sides' labels, its net, its unit, or one of its figures.
#[derive(Clone, Copy)]
enum Part {
    Words(&'static str),
    Member,
    Other,
    Net,
    Unit,
    Figure(Figure),
}

/// A figure of a comparison's words, each a word of `format_general`'s,
/// which holds no space.
#[derive(Clone, Copy)]
enum Figure {
    Value,
    OtherValue,
    Apart,
    Limit,
}

/// The words of a comparison of `unit`, of resistors or capacitors
/// (`passive`), and the scale of its figures: a passive's shares in %, the
/// drops in uV, the coupling in its unit.
fn words(unit: &str, passive: bool) -> (f64, Vec<Part>) {
    use Figure::{Apart, Limit, OtherValue, Value};
    use Part::{Figure as F, Member, Net, Other, Unit, Words};
    if unit.is_empty() {
        return (
            100.0,
            vec![
                Member,
                Words("'s wiring moves its voltage by "),
                F(Value),
                Words(" % and "),
                Other,
                Words("'s by "),
                F(OtherValue),
                Words(" %, "),
                F(Apart),
                Words(" % apart (limit "),
                F(Limit),
                Words(" %)"),
            ],
        );
    }
    if unit == "V" {
        return (
            1e6,
            vec![
                Member,
                Words(" at "),
                F(Value),
                Words(" uV and "),
                Other,
                Words(" at "),
                F(OtherValue),
                Words(" uV on "),
                Net,
                Words(", "),
                F(Apart),
                Words(" uV apart (limit "),
                F(Limit),
                Words(" uV)"),
            ],
        );
    }
    let (end, per) = if passive {
        ("'s other end ", " per unit to ")
    } else {
        ("'s drain ", " per finger to ")
    };
    (
        1.0,
        vec![
            Member,
            Words(end),
            F(Value),
            Words(" "),
            Unit,
            Words(" and "),
            Other,
            Words("'s "),
            F(OtherValue),
            Words(" "),
            Unit,
            Words(per),
            Net,
            Words(", "),
            F(Apart),
            Words(" "),
            Unit,
            Words(" apart (limit "),
            F(Limit),
            Words(" "),
            Unit,
            Words(")"),
        ],
    )
}

/// Two members compared, or two electrical elements, for people
/// (`_describe`): MOSFETs, or resistors or capacitors (`passive`).
pub fn describe(c: &Comparison, passive: bool) -> String {
    let (scale, parts) = words(&c.unit, passive);
    let apart = (c.value - c.other_value).abs();
    parts
        .iter()
        .map(|part| match part {
            Part::Words(words) => (*words).to_string(),
            Part::Member => c.member.clone(),
            Part::Other => c.other.clone(),
            Part::Net => c.net.clone(),
            Part::Unit => c.unit.clone(),
            Part::Figure(figure) => {
                let (value, digits) = match figure {
                    Figure::Value => (c.value, 4),
                    Figure::OtherValue => (c.other_value, 4),
                    Figure::Apart => (apart, 3),
                    Figure::Limit => (c.limit, 3),
                };
                format_general(value * scale, digits)
            }
        })
        .collect()
}

/// Whether `detail`, a comparison's words of `unit` (`describe`), names
/// the sides `member` and `other` by those labels and `net` as its net,
/// each whole, where its words put them, of resistors or capacitors or
/// not; of a passive's shares, which name no net, where `net` is empty.
pub fn names_sides(detail: &str, unit: &str, member: &str, other: &str, net: &str) -> bool {
    [false, true].into_iter().any(|passive| {
        let (_, parts) = words(unit, passive);
        let has_net = parts.iter().any(|part| matches!(part, Part::Net));
        if has_net == net.is_empty() {
            return false;
        }
        let mut rest = detail;
        for part in &parts {
            let text = match part {
                Part::Words(words) => *words,
                Part::Member => member,
                Part::Other => other,
                Part::Net => net,
                Part::Unit => unit,
                Part::Figure(_) => {
                    let figure = rest.find(' ').unwrap_or(rest.len());
                    if figure == 0 {
                        return false;
                    }
                    rest = &rest[figure..];
                    continue;
                }
            };
            match rest.strip_prefix(text) {
                Some(after) => rest = after,
                None => return false,
            }
        }
        rest.is_empty()
    })
}

/// Why a passive group's coupling, measured, compared nothing and left
/// nothing to the pairs: no net that the members share has two electrical
/// elements, as of a group that is one element, or of members that share no
/// net (groups.rs's `Element`); None of every other rule, whose words are
/// as they were.
pub fn no_two_elements(rule: &Rule) -> Option<&'static str> {
    (rule.passive
        && rule.rule == COUPLING
        && rule.not_checked.is_empty()
        && rule.compared == 0
        && rule.covered == 0)
        .then_some(
            "no net that the members share has two elements, the members on the same two nets \
             being one",
        )
}

fn describe_rule(rule: &Rule, no_drops: &str) -> String {
    let known = if rule.known.is_empty() {
        String::new()
    } else {
        format!("; known: {}", rule.known)
    };
    if rule.rule == DROPS && !no_drops.is_empty() {
        return format!("{}: unchecked: {no_drops}", rule.rule);
    }
    if !rule.not_checked.is_empty() {
        return format!("{}: not checked, {}{known}", rule.rule, rule.not_checked);
    }
    if rule.compared == 0 && rule.covered != 0 {
        return format!(
            "{}: left to the pairs, which compare the members as each other's mirror images ({} \
             comparisons)",
            rule.rule, rule.covered
        );
    }
    if rule.compared == 0 {
        let why = no_two_elements(rule)
            .unwrap_or("no net that the members share has two that it compares");
        return format!("{}: nothing to compare, {why}", rule.rule);
    }
    let mut text = format!("{}: ", rule.rule);
    if rule.shortfalls.is_empty() {
        text += &format!(
            "met in {} comparisons; the nearest its limit, ",
            rule.compared
        );
    } else {
        text += &format!(
            "falls short in {} of {} comparisons; the worst, ",
            rule.shortfalls.len(),
            rule.compared
        );
    }
    text += &describe(&rule.worst, rule.passive);
    if rule.covered != 0 {
        text += &format!("; {} more left to the pairs", rule.covered);
    }
    if rule.unit_sigma != 0.0 {
        text += &format!(
            "; at {} uA per finger, two units at least {} mV apart at one sigma (95 %)",
            format_general(rule.finger_current * 1e6, 4),
            format_general(rule.unit_sigma * 1e3, 3)
        );
    }
    if rule.unit_spread != 0.0 {
        text += &format!(
            "; two units at least {} % apart at one sigma (95 %)",
            format_general(rule.unit_spread * 100.0, 3)
        );
        if !rule.resting.is_empty() {
            text += &format!(", {}", rule.resting);
        }
    }
    text + &known
}

/// A float division by zero, which the Python raised.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DivisionByZero;

/// What `report` says, for people (`symmetry_summary`): Python's
/// ZeroDivisionError of a comparison of a limit of nought, which it divides
/// by to find the one nearest its limit.
pub fn summary(report: &Report) -> Result<String, DivisionByZero> {
    let mut lines: Vec<String> = Vec::new();
    if report.symmetric {
        lines.push(format!(
            "Symmetry of {} on {}: {} of {} parasitics differ from their mirror images'",
            report.cell,
            report.pdk,
            report.mismatches.len(),
            report.compared
        ));
        if !report.unmirrored.is_empty() {
            lines.push(format!(
                "Not compared as mirror images by the mirrored pairs, which give them none: {}",
                report.unmirrored.join(", ")
            ));
        }
        for m in &report.mismatches {
            let known = if m.known.is_empty() {
                String::new()
            } else {
                format!("; known: {}", m.known)
            };
            lines.push(format!(
                "  {}: {} {}, but {}: {} {}{known}",
                m.quantity,
                format_general(m.value, 4),
                m.unit,
                m.mirror,
                format_general(m.mirror_value, 4),
                m.unit
            ));
        }
        if !report.comparisons.is_empty() && report.mismatches.is_empty() {
            // `max` by the share of its limit: the first of the greatest,
            // each key divided as it comes.
            let mut best: Option<(usize, f64)> = None;
            for (k, c) in report.comparisons.iter().enumerate() {
                if c.limit == 0.0 {
                    return Err(DivisionByZero);
                }
                let key = (c.value - c.mirror_value).abs() / c.limit;
                best = match best {
                    Some((_, bk)) if key > bk => Some((k, key)),
                    None => Some((k, key)),
                    kept => kept,
                };
            }
            let c = &report.comparisons[best.expect("a comparison").0];
            lines.push(format!(
                "  The nearest its limit, {}: {} {}, and {}: {} {}, {} {} apart (limit {} {})",
                c.quantity,
                format_general(c.value, 4),
                c.unit,
                c.mirror,
                format_general(c.mirror_value, 4),
                c.unit,
                format_general((c.value - c.mirror_value).abs(), 3),
                c.unit,
                format_general(c.limit, 3),
                c.unit
            ));
        }
        if !report.coupling_placements.is_empty() {
            let worst_of = |ported: bool| -> Option<&CouplingPlacement> {
                report
                    .coupling_placements
                    .iter()
                    .filter(|p| p.ported == ported)
                    .max_by(|a, b| {
                        (a.value - a.mirror_value)
                            .abs()
                            .total_cmp(&(b.value - b.mirror_value).abs())
                            .then_with(|| b.quantity.cmp(&a.quantity))
                    })
            };
            let describe_placement = |kind: &str, p: &CouplingPlacement| -> String {
                format!(
                    "worst {kind} {} {} ({}: {} {} vs {}: {} {}, {} fF)",
                    format_general((p.value - p.mirror_value).abs(), 3),
                    p.unit,
                    p.quantity,
                    format_general(p.value, 4),
                    p.unit,
                    p.mirror,
                    format_general(p.mirror_value, 4),
                    p.unit,
                    format_general(p.capacitance.max(p.mirror_capacitance), 3),
                )
            };
            let mut parts: Vec<String> = Vec::new();
            if let Some(p) = worst_of(false) {
                parts.push(describe_placement("internal", p));
            }
            if let Some(p) = worst_of(true) {
                parts.push(describe_placement("port", p));
            }
            lines.push(format!(
                "  Coupling placement (diagnostic, {} compared): {}",
                report.coupling_placements.len(),
                parts.join("; ")
            ));
        }
    } else if report.groups.is_empty() {
        return Ok(format!(
            "{} has no symmetric or mirrored pairs, nor matched groups, so nothing to compare",
            report.cell
        ));
    } else {
        lines.push(format!(
            "{} has no symmetric or mirrored pairs, so no mirror images to compare",
            report.cell
        ));
    }
    if !report.groups.is_empty() {
        let compared: Vec<&Group> = report
            .groups
            .iter()
            .filter(|g| !measured_rules(g).is_empty())
            .collect();
        let short = compared
            .iter()
            .filter(|g| g.rules.iter().any(|r| !r.shortfalls.is_empty()))
            .count();
        let others = report.groups.len() - compared.len();
        let mut heading = format!("Matched groups of {} on {}: ", report.cell, report.pdk);
        if compared.is_empty() {
            heading += &format!("none of {} compared", report.groups.len());
        } else {
            heading += &format!(
                "{short} of the {} compared fall short of their declared electrical intents",
                compared.len()
            );
            if others != 0 {
                heading += &format!("; {others} not compared");
            }
        }
        lines.push(heading);
        for group in &report.groups {
            let heading = format!("  {} ({})", group.group, group.level);
            if !group.not_checked.is_empty() {
                let known = if group.known.is_empty() {
                    String::new()
                } else {
                    format!("; known: {}", group.known)
                };
                lines.push(format!(
                    "{heading}: not compared, {}{known}",
                    group.not_checked
                ));
            } else if group.rules.is_empty() {
                lines.push(format!(
                    "{heading}: its intents ask for no electrical comparison"
                ));
            } else {
                lines.push(format!("{heading}:"));
                lines.extend(
                    group.rules.iter().map(|rule| {
                        format!("    {}", describe_rule(rule, &report.drops_unchecked))
                    }),
                );
            }
        }
    }
    Ok(lines.join("\n"))
}

/// An extraction's warning and where it is, in um.
pub fn extraction_warning(warning: &ExtractionWarning) -> String {
    let um = |nm: i64| python_format::format_g(nm as f64 / 1000.0);
    format!(
        "{}, at ({}, {}) to ({}, {}) um",
        warning.text,
        um(warning.x0_nm),
        um(warning.y0_nm),
        um(warning.x1_nm),
        um(warning.y1_nm)
    )
}

/// What LVS's test prints of its report, a line each, and whether the
/// layout passes (`check_lvs`).
pub fn lvs_lines(report: &LvsReport) -> (Vec<String>, bool) {
    let mut lines = vec![format!(
        "LVS of {} on {}: {}",
        report.cell, report.pdk, report.result
    )];
    if !report.properties_match {
        lines.push("Device sizes differ".to_string());
    }
    lines.extend(
        report
            .unlike_sizes
            .iter()
            .map(|unlike| format!("  {unlike}")),
    );
    if !report.warnings.is_empty() {
        lines.push(
            "The extraction warns, so what LVS compared may not be the layout as drawn:"
                .to_string(),
        );
    }
    lines.extend(
        (report.warnings.iter()).map(|warning| format!("  {}", extraction_warning(warning))),
    );
    let passed = report.netlists_match && report.properties_match;
    if !passed {
        if !report.warnings.is_empty() {
            lines.push(
                "The extraction's warnings fail LVS, whatever netgen's report says of the \
                 netlists"
                    .to_string(),
            );
        }
        lines.push("See netgen's report, lvs.report in the test's outputs".to_string());
    }
    (lines, passed)
}

#[cfg(test)]
#[path = "layout_reading_tests.rs"]
mod tests;
