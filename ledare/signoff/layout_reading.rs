//! What the tests' program judges itself of a layout's checks, from their
//! reports alone (proposals/layout_in_rust.md, step 16i): the symmetry test's
//! verdict, by what the target lists for `symmetry` and `drops`
//! (`listing_of`, `parasitic_problems`, `rule_problems`,
//! `drops_opt_out_problem`, `drops_problems`), its report for people
//! (`summary`, `measured_rules`, `describe`), and LVS's words (`lvs_lines`).
//! A judge's crate (decisions/verification.md, "No action's program
//! contains a test's judging code"), which the tests' program links
//! (signoff/reading_tests); its binding went with reading.py, which gave
//! it (16i-15h).
//!
//! What the verdict marks comes back as marks (`Mark`), in the order that
//! reading.py made them, for the caller to make on its own message; a
//! ValueError's words of a group's name whose key Python's `int` refuses,
//! after the marks before it. Every str that a caller gives is its code
//! points, as listing.rs takes it, and so are the words that hold one, as
//! reading.py's were.

use std::collections::{HashMap, HashSet};

use listing::{Bytes, code_points};
use lvs_report_rust_proto::ledare::LvsReport;
use python_format::format_general;
use symmetry_report_rust_proto::ledare::{
    GroupParasitics as Group, MemberComparison as Comparison, ParasiticRule as Rule,
    SymmetryReport as Report,
};

/// The keys of the checks that the symmetry test reads (`SYMMETRY`,
/// `DROPS`).
pub const SYMMETRY: &str = "symmetry";
pub const DROPS_CHECK: &str = "drops";

/// The parasitic rules of matched groups (mirror_rules.py's `DROPS`,
/// `COUPLING`, `RULES`).
pub const DROPS: &str = "same drops";
pub const COUPLING: &str = "same coupling";

/// What a drops opt-out's refusal asks of the target's exceptions file.
const REMOVE_DROPS: &str = "remove it from the target's exceptions file, or, where the file's \
                            other targets keep it, narrow its entry's `target` to them";

fn cat(parts: &[&[u8]]) -> Bytes {
    parts.concat()
}

fn rfind(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).rposition(|w| w == needle)
}

fn by_code_points<T>(items: &mut [T], key: impl Fn(&T) -> &[u8]) {
    items.sort_by_cached_key(|item| code_points(key(item)));
}

/// The name of the group that `name` names, its members joined by "/" in
/// any order, after the path of its instance and ":" (`group_name`): a
/// ValueError's words of a member whose key Python's `int` refuses, of
/// its limit `max_digits` (`matching_rules::natural`).
pub fn group_name(name: &[u8], max_digits: usize) -> Result<Bytes, Bytes> {
    let (path, members): (&[u8], &[u8]) = match name.iter().rposition(|&b| b == b':') {
        Some(at) => (&name[..=at], &name[at + 1..]),
        None => (b"", name),
    };
    let members: Vec<&[u8]> = members.split(|&b| b == b'/').collect();
    Ok(cat(&[
        path,
        &matching_rules::group_name(b"", &members, max_digits)?,
    ]))
}

/// What a target lists for the symmetry test (`SymmetryListing`), each
/// str its code points: a parasitic's why, by its name; a group's rule's,
/// by group and rule; a group's drops', by group; and why its `unchecked`
/// says that the drops have nothing to read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listing {
    pub parasitics: Vec<(Bytes, Bytes)>,
    pub rules: Vec<((Bytes, Bytes), Bytes)>,
    pub drops: Vec<(Bytes, Bytes)>,
}

/// The group, its members in order, and the rule that `item` names; None
/// of an item that names a parasitic (`_group_and_rule`).
fn group_and_rule(item: &[u8], max_digits: usize) -> Result<Option<(Bytes, Bytes)>, Bytes> {
    let Some(at) = rfind(item, b": ") else {
        return Ok(None);
    };
    let group = &item[..at];
    if group.is_empty() || group.contains(&b' ') {
        return Ok(None);
    }
    Ok(Some((
        group_name(group, max_digits)?,
        item[at + 2..].to_vec(),
    )))
}

/// A `SymmetryListing` of the `symmetry` and `drops` entries
/// (`symmetry_listing_of`), each `(item, why)`: a ValueError's words of a
/// group's rule or drops listed twice, or of a name that `int` refuses, of
/// its limit `max_digits`.
pub fn listing_of(
    symmetry: &[(Bytes, Bytes)],
    drops: &[(Bytes, Bytes)],
    max_digits: usize,
) -> Result<Listing, Bytes> {
    let mut found = Listing::default();
    let mut rule_at: HashSet<(Bytes, Bytes)> = HashSet::new();
    // The entries are a mapping's, each item once.
    for (item, why) in symmetry {
        match group_and_rule(item, max_digits)? {
            None => found.parasitics.push((item.clone(), why.clone())),
            Some(named) => {
                if !rule_at.insert(named.clone()) {
                    return Err(cat(&[
                        SYMMETRY.as_bytes(),
                        b" lists ",
                        &named.0,
                        b": ",
                        &named.1,
                        b" twice",
                    ]));
                }
                found.rules.push((named, why.clone()));
            }
        }
    }
    let mut drops_at: HashSet<Bytes> = HashSet::new();
    for (item, why) in drops {
        let group = group_name(item, max_digits)?;
        if !drops_at.insert(group.clone()) {
            return Err(cat(&[
                DROPS_CHECK.as_bytes(),
                b" lists ",
                &group,
                b" twice",
            ]));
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
    Mismatch { at: usize, why: Bytes },
    /// A group's rule's `known`, by the group's index and the rule's.
    Rule {
        group: usize,
        rule: usize,
        why: Bytes,
    },
    /// The report's `drops_unchecked`.
    DropsUnchecked(Bytes),
}

/// Makes `marks` on `report`, one at a time in their order, as reading.py's
/// `_marked` makes the crate's marks on its caller's message: a parasitic's
/// entry, a group's rule's or drops' entry, and the drops' opt-out. For a
/// caller in Rust, the tests' program; the binding gives the marks to the
/// Python instead. Each mark's index is one that the verdict found in the
/// report, and its words a listing's, a str's UTF-8, so none is refused as
/// the Python's message might refuse a lone surrogate.
pub fn apply(report: &mut Report, marks: &[Mark]) {
    let text = |why: &Bytes| String::from_utf8_lossy(why).into_owned();
    for mark in marks {
        match mark {
            Mark::Mismatch { at, why } => {
                if let Some(mismatch) = report.mismatches.get_mut(*at) {
                    mismatch.known = text(why);
                }
            }
            Mark::Rule { group, rule, why } => {
                if let Some(rule) = report
                    .groups
                    .get_mut(*group)
                    .and_then(|group| group.rules.get_mut(*rule))
                {
                    rule.known = text(why);
                }
            }
            Mark::DropsUnchecked(why) => report.drops_unchecked = text(why),
        }
    }
}

/// What fails the comparison of `report`'s parasitics with their mirror
/// images', by those that `listed` accepts (`parasitic_problems`), each
/// listed one marked.
pub fn parasitic_problems(
    report: &Report,
    listed: &[(Bytes, Bytes)],
    marks: &mut Vec<Mark>,
) -> Vec<Bytes> {
    let whys: HashMap<&[u8], &Bytes> = listed.iter().map(|(n, w)| (n.as_slice(), w)).collect();
    let mut problems = Vec::new();
    let mut unlisted: HashSet<&str> = HashSet::new();
    for (at, mismatch) in report.mismatches.iter().enumerate() {
        if let Some(why) = whys.get(mismatch.quantity.as_bytes()) {
            marks.push(Mark::Mismatch {
                at,
                why: (*why).clone(),
            });
        } else if unlisted.insert(mismatch.quantity.as_str()) {
            problems.push(
                format!(
                    "{} differs from its mirror image's, {}, which known_violations doesn't list \
                     for {SYMMETRY} on {}: {} and {} {}",
                    mismatch.quantity,
                    mismatch.mirror,
                    report.pdk,
                    format_general(mismatch.value, 4),
                    format_general(mismatch.mirror_value, 4),
                    mismatch.unit
                )
                .into_bytes(),
            );
        }
    }
    let differing: HashSet<&[u8]> = report
        .mismatches
        .iter()
        .map(|m| m.quantity.as_bytes())
        .collect();
    let compared: HashSet<&[u8]> = report
        .comparisons
        .iter()
        .map(|c| c.quantity.as_bytes())
        .collect();
    let mut images: HashMap<&[u8], &str> = HashMap::new();
    for c in &report.comparisons {
        images.insert(c.mirror.as_bytes(), c.quantity.as_str());
    }
    for m in &report.mismatches {
        images.insert(m.mirror.as_bytes(), m.quantity.as_str());
    }
    let mut left: Vec<&[u8]> = whys
        .keys()
        .copied()
        .filter(|q| !differing.contains(q))
        .collect();
    by_code_points(&mut left, |q| q);
    for quantity in left {
        let lists = cat(&[
            b"known_violations lists ",
            quantity,
            format!(" for {SYMMETRY}").as_bytes(),
        ]);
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
        problems.push(cat(&[&lists, rest.as_bytes()]));
    }
    problems
}

/// The last group of a name, as a dict of them keeps it.
fn groups_by_name(report: &Report) -> HashMap<&[u8], usize> {
    report
        .groups
        .iter()
        .enumerate()
        .map(|(k, g)| (g.group.as_bytes(), k))
        .collect()
}

/// What fails the comparison of `report`'s matched groups by their
/// parasitic rules but the drops, by the shortfalls that `listed` accepts
/// (`rule_problems`), each listed rule marked; a ValueError's words of a
/// listed group's name that `int` refuses, of its limit `max_digits`.
pub fn rule_problems(
    report: &Report,
    listed: &[((Bytes, Bytes), Bytes)],
    max_digits: usize,
    marks: &mut Vec<Mark>,
) -> Result<Vec<Bytes>, Bytes> {
    let mut normal: Vec<((Bytes, Bytes), Bytes)> = Vec::new();
    let mut normal_at: HashMap<(Bytes, Bytes), usize> = HashMap::new();
    for ((group, rule), why) in listed {
        let key = (group_name(group, max_digits)?, rule.clone());
        match normal_at.get(&key) {
            Some(&k) => normal[k].1 = why.clone(),
            None => {
                normal_at.insert(key.clone(), normal.len());
                normal.push((key, why.clone()));
            }
        }
    }
    let groups = groups_by_name(report);
    let mut sorted: Vec<&((Bytes, Bytes), Bytes)> = normal.iter().collect();
    sorted.sort_by_cached_key(|((g, r), _)| (code_points(g), code_points(r)));
    let mut problems = Vec::new();
    for ((group, rule), why) in sorted {
        let lists = cat(&[
            b"known_violations lists ",
            group,
            b": ",
            rule,
            format!(" for {SYMMETRY}").as_bytes(),
        ]);
        let found = groups.get(group.as_slice()).copied();
        let measured = found.and_then(|g| {
            report.groups[g]
                .rules
                .iter()
                .position(|r| r.rule.as_bytes() == rule.as_slice())
        });
        let says = |rest: &[&[u8]]| -> Bytes {
            let mut words = lists.clone();
            for part in rest {
                words.extend_from_slice(part);
            }
            words
        };
        if rule.as_slice() == DROPS.as_bytes() {
            problems.push(says(&[
                b", but the drops are a check of their own: list ",
                group,
                format!(" under {DROPS_CHECK}").as_bytes(),
            ]));
        } else if found.is_none() && group.contains(&b':') {
            problems.push(says(&[
                b", a group of a placed block, whose own block's symmetry test compares it",
            ]));
        } else if found.is_none() {
            problems.push(says(&[
                b", but ",
                group,
                format!(" is no matched group of {}", report.cell).as_bytes(),
            ]));
        } else if measured.is_none() && matching_rules::is_rule(rule) {
            problems.push(says(&[
                b", but ",
                rule,
                b" is a geometric rule, which the matching test measures: list it under matching",
            ]));
        } else if measured.is_none()
            && rule.as_slice() != DROPS.as_bytes()
            && rule.as_slice() != COUPLING.as_bytes()
        {
            problems.push(says(&[
                b", but ",
                listing::repr(rule).as_bytes(),
                b" is no parasitic rule of a group's (see mirror_rules.RULES, and \
                  matching_rules.RULES for the matching test's)",
            ]));
        } else if let (Some(g), None) = (found, measured) {
            let g = &report.groups[g];
            let reason: Bytes = if g.not_checked.is_empty() {
                cat(&[group, b"'s intents don't ask for it"])
            } else {
                g.not_checked.clone().into_bytes()
            };
            problems.push(says(&[b", which isn't checked: ", &reason]));
        } else if let (Some(g), Some(r)) = (found, measured) {
            marks.push(Mark::Rule {
                group: g,
                rule: r,
                why: why.clone(),
            });
            let it = &report.groups[g].rules[r];
            if it.not_checked.is_empty() && it.shortfalls.is_empty() {
                problems.push(says(&[
                    b", which ",
                    group,
                    b" meets: remove it from the list",
                ]));
            }
        }
    }
    let unlisted = format!(
        "which known_violations doesn't list for {SYMMETRY} on {}",
        report.pdk
    );
    for group in &report.groups {
        for rule in &group.rules {
            let key = (
                group.group.clone().into_bytes(),
                rule.rule.clone().into_bytes(),
            );
            if rule.rule == DROPS || normal_at.contains_key(&key) {
                continue;
            }
            if !rule.shortfalls.is_empty() {
                problems.push(
                    format!("{}: {} falls short, {unlisted}", group.group, rule.rule).into_bytes(),
                );
            } else if !rule.not_checked.is_empty() {
                problems.push(
                    format!(
                        "{}: {} isn't checked, {unlisted}: {}",
                        group.group, rule.rule, rule.not_checked
                    )
                    .into_bytes(),
                );
            }
        }
    }
    Ok(problems)
}

/// `group`'s drops, by their index, if its intents ask for them (`_drops`).
fn drops_of(group: &Group) -> Option<usize> {
    group.rules.iter().position(|r| r.rule == DROPS)
}

/// What is wrong with why the target's `unchecked` says that the drops have
/// nothing to read, `no_drops` (`drops_opt_out_problem`).
pub fn drops_opt_out_problem(report: &Report, no_drops: &[u8]) -> Option<Bytes> {
    let asking: Vec<&str> = report
        .groups
        .iter()
        .filter(|g| drops_of(g).is_some())
        .map(|g| g.group.as_str())
        .collect();
    let names = cat(&[
        format!("unchecked names {DROPS_CHECK} (").as_bytes(),
        listing::repr(no_drops).as_bytes(),
        b")",
    ]);
    if !no_drops.is_empty() && !report.typical_state.is_empty() {
        return Some(cat(&[
            &names,
            format!(
                ", but the block's spec declares {}, at which the check takes the drops: \
                 {REMOVE_DROPS}",
                report.typical_state
            )
            .as_bytes(),
        ]));
    }
    if !no_drops.is_empty() && asking.is_empty() {
        return Some(cat(&[
            &names,
            format!(
                ", but no matched group of {} asks for the same drops: {REMOVE_DROPS}",
                report.cell
            )
            .as_bytes(),
        ]));
    }
    if no_drops.is_empty() && !asking.is_empty() && report.typical_state.is_empty() {
        let why = if report.no_operating_point.is_empty() {
            "the block has no spec, which would declare its DC states".to_string()
        } else {
            format!(
                "the block's spec declares no DC state (no_operating_point={})",
                python_format::repr(&report.no_operating_point)
            )
        };
        return Some(
            format!(
                "{why}, so the drops of {} have nothing to read: its target says so, with why, in \
                 its exceptions file: unchecked {{ check: \"{DROPS_CHECK}\" target: \"<target>\" \
                 why: \"<why>\" }}",
                asking.join(", ")
            )
            .into_bytes(),
        );
    }
    None
}

/// What fails the drops of `report`'s matched groups (`drops_problems`),
/// each mark of the report an event; a ValueError's words of a listed
/// group's name that `int` refuses, of its limit `max_digits`.
pub fn drops_problems(
    report: &Report,
    listed: &[(Bytes, Bytes)],
    no_drops: &[u8],
    max_digits: usize,
    marks: &mut Vec<Mark>,
) -> Result<Vec<Bytes>, Bytes> {
    let mut normal: Vec<(Bytes, Bytes)> = Vec::new();
    let mut normal_at: HashMap<Bytes, usize> = HashMap::new();
    for (group, why) in listed {
        let name = group_name(group, max_digits)?;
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
            return Ok(vec![problem]);
        }
        let mut found = vec![problem];
        found.extend(listed_drops_problems(report, &normal, &normal_at, marks));
        return Ok(found);
    }
    if !no_drops.is_empty() {
        marks.push(Mark::DropsUnchecked(no_drops.to_vec()));
        let mut groups: Vec<&Bytes> = normal.iter().map(|(g, _)| g).collect();
        by_code_points(&mut groups, |g| g);
        return Ok(groups
            .into_iter()
            .map(|group| {
                cat(&[
                    b"known_violations lists ",
                    group,
                    format!(
                        " for {DROPS_CHECK}, but unchecked says that the drops have nothing to read"
                    )
                    .as_bytes(),
                ])
            })
            .collect());
    }
    Ok(listed_drops_problems(report, &normal, &normal_at, marks))
}

/// What fails the measured drops of `report`'s groups by what `listed`
/// lists (`_listed_drops_problems`).
fn listed_drops_problems(
    report: &Report,
    listed: &[(Bytes, Bytes)],
    listed_at: &HashMap<Bytes, usize>,
    marks: &mut Vec<Mark>,
) -> Vec<Bytes> {
    let groups = groups_by_name(report);
    let mut sorted: Vec<&(Bytes, Bytes)> = listed.iter().collect();
    by_code_points(&mut sorted, |(g, _)| g);
    let mut problems = Vec::new();
    for (group, why) in sorted {
        let lists = cat(&[
            b"known_violations lists ",
            group,
            format!(" for {DROPS_CHECK}").as_bytes(),
        ]);
        let found = groups.get(group.as_slice()).copied();
        let drops = found.and_then(|g| drops_of(&report.groups[g]));
        let rest: Bytes = match (found, drops) {
            (None, _) if group.contains(&b':') => {
                b", a group of a placed block, whose own block's symmetry test compares its drops"
                    .to_vec()
            }
            (None, _) => format!(", but it is no matched group of {}", report.cell).into_bytes(),
            (Some(g), None) => {
                let it = &report.groups[g];
                let reason = if it.not_checked.is_empty() {
                    "its intents don't ask for the same drops"
                } else {
                    it.not_checked.as_str()
                };
                format!(", which isn't checked: {reason}").into_bytes()
            }
            (Some(g), Some(r)) => {
                marks.push(Mark::Rule {
                    group: g,
                    rule: r,
                    why: why.clone(),
                });
                let it = &report.groups[g].rules[r];
                if it.not_checked.is_empty() && it.shortfalls.is_empty() {
                    b", whose drops are within their limit: remove it from the list".to_vec()
                } else {
                    continue;
                }
            }
        };
        problems.push(cat(&[&lists, &rest]));
    }
    let unlisted = format!(
        "which known_violations doesn't list for {DROPS_CHECK} on {}",
        report.pdk
    );
    for group in &report.groups {
        let Some(r) = drops_of(group) else {
            continue;
        };
        if listed_at.contains_key(group.group.as_bytes()) {
            continue;
        }
        let drops = &group.rules[r];
        if !drops.shortfalls.is_empty() {
            problems.push(
                format!("{} falls short of the same drops, {unlisted}", group.group).into_bytes(),
            );
        } else if !drops.not_checked.is_empty() {
            problems.push(
                format!(
                    "{} isn't checked for the same drops, {unlisted}: {}",
                    group.group, drops.not_checked
                )
                .into_bytes(),
            );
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

/// Two members compared, for people (`_describe`): MOSFETs, or resistors
/// or capacitors (`passive`).
pub fn describe(c: &Comparison, passive: bool) -> String {
    let apart = (c.value - c.other_value).abs();
    if c.unit.is_empty() {
        return format!(
            "{}'s wiring moves its voltage by {} % and {}'s by {} %, {} % apart (limit {} %)",
            c.member,
            format_general(c.value * 100.0, 4),
            c.other,
            format_general(c.other_value * 100.0, 4),
            format_general(apart * 100.0, 3),
            format_general(c.limit * 100.0, 3)
        );
    }
    if c.unit == "V" {
        return format!(
            "{} at {} uV and {} at {} uV on {}, {} uV apart (limit {} uV)",
            c.member,
            format_general(c.value * 1e6, 4),
            c.other,
            format_general(c.other_value * 1e6, 4),
            c.net,
            format_general(apart * 1e6, 3),
            format_general(c.limit * 1e6, 3)
        );
    }
    let (end, per) = if passive {
        ("other end", "unit")
    } else {
        ("drain", "finger")
    };
    format!(
        "{}'s {end} {} {} and {}'s {} {} per {per} to {}, {} {} apart (limit {} {})",
        c.member,
        format_general(c.value, 4),
        c.unit,
        c.other,
        format_general(c.other_value, 4),
        c.unit,
        c.net,
        format_general(apart, 3),
        c.unit,
        format_general(c.limit, 3),
        c.unit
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
        return format!(
            "{}: nothing to compare, no net that the members share has two that it compares",
            rule.rule
        );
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
                lines.push(format!("{heading}: not compared, {}", group.not_checked));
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
    let passed = report.netlists_match && report.properties_match;
    if !passed {
        lines.push("See netgen's report, lvs.report in the test's outputs".to_string());
    }
    (lines, passed)
}

#[cfg(test)]
#[path = "layout_reading_tests.rs"]
mod tests;
