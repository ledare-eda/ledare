// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The symmetry test's two lines, as table.py writes them
//! (`symmetry_lines`, `_symmetry_line`, `_drops_line`, `_drops`,
//! `_units_rest`): Symmetry, the parasitics of the mirrored pairs' nets
//! against their mirror images' and the matched groups' parasitic rules
//! but the drops, by what the block lists under `symmetry`; and Drops, the
//! groups' drops at the typical DC state, by what it lists under `drops`
//! and its opt-out of them. The verdict is the crate `layout_reading`'s,
//! the symmetry test's own (decisions/signoff.md, "The symmetry test
//! reads `symmetry` and `drops`, ..."), whose marks the lines read only to
//! say which item each entry accepts.
//!
//! Each line keeps every item of its check, in the report's order
//! (`items`): the mirror comparisons, then the mismatches that no
//! comparison holds, a net's paths numbering differently from its image's;
//! then each group that isn't compared or has a rule of the line's kind,
//! as often as the report has it: the group's own item, with why it isn't
//! compared if it isn't, then each of its rules of the kind, the rule
//! first, then its worst comparison of two members and its shortfalls,
//! each with the members as devices and the net that they share, or, of
//! two electrical elements of a passive group's coupling, a place for each
//! element's members (`ELEMENT`, `OTHER_ELEMENT`). A mirror
//! comparison and a mismatch are placed by what the report says that the
//! parasitic and its mirror image are of, a place each (`mirror_places`),
//! and a group's own item and its rules' by its members. Every
//! item that an entry of the block's names keeps the entry's reason and
//! bound. `problems_of_line` holds that structure to the line's words for
//! the gate's consistency check (gate.rs), which each table's consistency
//! test runs.
//!
//! An entry without a reason, which the exceptions files' extraction
//! refuses, leaves its items' `accepted` empty, and `accepted_by` says
//! that the entry accepts them. The Drops line's DC state is its name, as
//! the other reports give theirs, of the report's words of it
//! (`state_name`).

use std::collections::{HashMap, HashSet};

use layout_reading::{
    COUPLING, DROPS, DROPS_CHECK, Mark, SYMMETRY, describe, drops_problems, group_name,
    group_problems, listing_of, names_a_group, names_sides, no_two_elements, parasitic_problems,
    rule_problems,
};
use pool_reading::first_upper;
use python_format::format_general;
use signoff_table_rust_proto::ledare::signoff::table::{
    CheckedBy, Family, Group, Item, LeftOut, Line, Place, Rating, Resting, left_out::Whose,
    resting, sentence::Of as Says,
};
use symmetry_report_rust_proto::ledare::{
    CouplingPlacement, GroupParasitics, MemberComparison, ParasiticRule, SymmetryReport,
};

use crate::accepts::{KNOWN_VIOLATION, listing, opted_out};
use crate::inputs::Listed;
use crate::words::{UNLISTED, and, code, failing, line, note, sentence, single};

#[cfg(test)]
#[path = "symmetry_tests.rs"]
mod tests;

/// What a mirror comparison's or a mismatch's item measured: a parasitic
/// against its mirror image's. Its places' roles (`Place.role`) are the
/// parasitic's and its mirror image's, as the report's comment of a
/// comparison words them, "A parasitic compared with its mirror image's".
pub const MIRROR_IMAGE: &str = "mirror image";
pub const PARASITIC: &str = "parasitic";

/// The places' roles of a comparison of two electrical elements of a
/// passive group's coupling: each element's members, the first's and the
/// other's, as the report lists them (`MemberComparison.member_devices`,
/// `other_devices`), whose labels no place could name.
pub const ELEMENT: &str = "element";
pub const OTHER_ELEMENT: &str = "other element";

/// The kinds of the lines' items (`Item.role`): a parasitic compared with
/// its mirror image's; one that differs from it, which no comparison holds;
/// a matched group's own item; one of its rules; and two of its members
/// compared by that rule. A rule's name, which the report gives, can be
/// any words, so only the role tells a rule's item from the others.
pub const MIRROR_COMPARISON: &str = "mirror comparison";
pub const MISMATCH: &str = "mismatch";
pub const GROUP: &str = "group";
pub const RULE: &str = "rule";
pub const COMPARISON: &str = "comparison";
pub const COUPLING_PLACEMENT: &str = "coupling placement";
pub const COUPLING_PLACEMENT_TITLE: &str = "Coupling placement";

/// What checked the coupling-placement diagnostic line.
const COUPLING_PLACEMENT_BY: &str = "The symmetry check's coupling-placement diagnostic, which \
                                     compares the resistance-weighted effective resistance \
                                     Σ (C_ab / C_tot) · R_eff(a, t) from each coupling \
                                     capacitance's attachment subnodes to mirrored terminals \
                                     (diagnostic only; no pass/fail)";

/// Minimum difference in ohms above which a coupling-placement entry is listed
/// individually in the sign-off table's items (in addition to the worst
/// internal and worst port entries, which are always shown).
const COUPLING_PLACEMENT_ITEM_MIN_OHM: f64 = 1e-4;

/// Why the mirrored pairs leave a net uncompared, as the line says it.
const NO_IMAGE: &str = "the pairs give them none";

/// The words of a DC state, as the report's typical state gives them
/// (`SymmetryReport.typical_state`, "the DC state midway"), before its
/// name.
const DC_STATE: &str = "the DC state ";

/// The name of the DC state that the report gives in words, "midway" of
/// "the DC state midway", as the other reports name their states
/// (`Item.state`, `CheckedBy.states`); the words as they are where they
/// don't read so.
pub fn state_name(words: &str) -> &str {
    words.strip_prefix(DC_STATE).unwrap_or(words)
}

/// The words before a group's drops in what checked the drops' line.
const SAME_DROPS_OF: &str = "The same drops of ";

/// Whether `group`'s intents ask for the drops (`_drops`).
fn asks_for_drops(group: &GroupParasitics) -> bool {
    group.rules.iter().any(|rule| rule.rule == DROPS)
}

/// Normalizes legacy mismatch-estimate resting phrases recorded in
/// `SymmetryReport`'s `rule.resting` (`"Ledare's [roughly ]estimated ..."` /
/// `", in place of Ledare's [rough ]estimate"`) to `"the PDK package's ..."`,
/// leaving documented-matching phrases (`"that Ledare reads from ..."`) alone.
fn normalize_unit_resting(raw: &str) -> String {
    for (old, new) in [
        (
            "with Ledare's estimated ",
            "with the PDK package's estimated ",
        ),
        (
            "with Ledare's roughly estimated ",
            "with the PDK package's roughly estimated ",
        ),
        (
            "without Ledare's estimated ",
            "without the PDK package's estimated ",
        ),
        (
            "without Ledare's roughly estimated ",
            "without the PDK package's roughly estimated ",
        ),
    ] {
        if let Some(rest) = raw.strip_prefix(old) {
            return format!("{new}{rest}");
        }
    }
    for (old, new) in [
        (
            ", in place of Ledare's estimate",
            ", in place of the PDK package's estimate",
        ),
        (
            ", in place of Ledare's rough estimate",
            ", in place of the PDK package's rough estimate",
        ),
    ] {
        if let Some(head) = raw.strip_suffix(old) {
            return format!("{head}{new}");
        }
    }
    raw.to_string()
}

/// What the drops' rules (`drops`), or the other rules, of `report`'s
/// groups of resistors and capacitors rest on of the PDK package's estimates,
/// the spread of two units that their limits are a fraction of, each once, in
/// the order that they first come, as clauses of what follows a line's
/// rating (`_units_rest`).
fn units_rest(report: &SymmetryReport, drops: bool) -> (String, Vec<Resting>) {
    let mut found: Vec<String> = Vec::new();
    for group in &report.groups {
        for rule in &group.rules {
            if !rule.resting.is_empty() && (rule.rule == DROPS) == drops {
                let words = normalize_unit_resting(&rule.resting);
                if !found.contains(&words) {
                    found.push(words);
                }
            }
        }
    }
    let clauses = found
        .iter()
        .map(|words| Resting {
            words: words.clone(),
            kind: resting::Kind::UNITS.into(),
            ..Resting::default()
        })
        .collect();
    (found.join("; "), clauses)
}

/// A group of `name` and rule `rule` that `item` of the `symmetry` listing
/// names, its members in order, as the symmetry test's listing reads it
/// (`_group_and_rule`); None of a parasitic's item.
fn group_and_rule(item: &str) -> Option<(String, &str)> {
    let (group, rule) = item.rsplit_once(": ")?;
    if group.is_empty() || group.contains(' ') {
        return None;
    }
    Some((group_name(group), rule))
}

/// Each entry that accepts an item of the report, its name as the block
/// lists it and its bound, by the item's name (`report_name`): of
/// `symmetry`, a parasitic's, a group's rule's, "M1+M2: same coupling", or
/// a group's alone, that the check doesn't compare, "M1+M2"; of `drops`, a
/// group's drops', "M1+M2".
struct Bounds {
    drops: bool,
    named: HashMap<String, (String, Option<f64>)>,
}

impl Bounds {
    /// The entries of the `drops` listing, or of the `symmetry` one.
    fn of(listed: &Listed, drops: bool) -> Bounds {
        let check = if drops { DROPS_CHECK } else { SYMMETRY };
        let named = (listed.entries(check).items.iter())
            .map(|(item, entry)| (report_name(item, drops), (item.clone(), entry.at_most)))
            .collect();
        Bounds { drops, named }
    }

    /// What accepts the item that the test marks: the entry, by its name as
    /// the block lists it where that isn't the item's (`Item.accepted_as`),
    /// and its bound.
    fn accept(&self, item: &mut Item, why: &str) {
        item.accepted = why.to_string();
        item.accepted_by = KNOWN_VIOLATION.to_string();
        if let Some((listed, at_most)) = self.named.get(&report_name(&item.item, self.drops)) {
            item.at_most = *at_most;
            if *listed != item.item {
                item.accepted_as = listed.clone();
            }
        }
    }
}

/// The ratio of a difference of two values to its limit, as the symmetry
/// check holds it (`MemberComparison.excess`): over 1 falls short; a limit
/// of 0 infinitely over where they differ at all, else 0.
pub fn excess(difference: f64, limit: f64) -> f64 {
    if limit > 0.0 {
        difference / limit
    } else if difference != 0.0 {
        f64::INFINITY
    } else {
        0.0
    }
}

/// Whether a difference exceeds its limit, as the check finds a mismatch or
/// a shortfall (a NaN of either exceeds none); of the composer and of the
/// gate.
pub fn exceeds(difference: f64, limit: f64) -> bool {
    difference > limit
}

/// A comparison of two values within `limit`, its difference held against
/// it: `held`, its value the difference, its ratio its excess, and over
/// where the values differ by more, as the check finds a mismatch or a
/// shortfall.
fn compared(item: &str, quantity: &str, (a, b): (f64, f64), limit: f64, unit: &str) -> Item {
    let difference = (a - b).abs();
    Item {
        item: item.to_string(),
        quantity: quantity.to_string(),
        held: true,
        value: difference,
        limit,
        ratio: excess(difference, limit),
        unit: unit.to_string(),
        over: exceeds(difference, limit),
        ..Item::default()
    }
}

/// The places of a parasitic of `of`, its nets and devices, compared with
/// its mirror image, of `mirror_of`: one each, the parasitic's first, by
/// their roles, so that a view lights both, which the layout view's mirror
/// mates wouldn't, as the check's mirror images are its own map's, and
/// says which is which.
fn mirror_places(of: (&[String], &[String]), mirror_of: (&[String], &[String])) -> Vec<Place> {
    let place = |role: &str, (nets, devices): (&[String], &[String])| Place {
        role: role.to_string(),
        nets: nets.to_vec(),
        devices: devices.to_vec(),
        ..Place::default()
    };
    vec![place(PARASITIC, of), place(MIRROR_IMAGE, mirror_of)]
}

/// The place of a group's own item and of its rules': its members, as the
/// report names them (`GroupParasitics.members`).
fn group_places(group: &GroupParasitics) -> Vec<Place> {
    vec![Place {
        devices: group.members.clone(),
        ..Place::default()
    }]
}

/// The items of the mirror comparisons and of the mismatches that no
/// comparison holds, each accepted where the block lists its parasitic,
/// each placed by what it and its mirror image are of.
fn mirror_items(report: &SymmetryReport, marks: &[Mark], bounds: &Bounds) -> Vec<Item> {
    let mut accepted: HashMap<&str, String> = HashMap::new();
    for mark in marks {
        if let Mark::Mismatch { at, why } = mark {
            accepted.insert(report.mismatches[*at].quantity.as_str(), why.clone());
        }
    }
    let accept = |mut item: Item| {
        if let Some(why) = accepted.get(item.item.as_str()) {
            bounds.accept(&mut item, why);
        }
        item
    };
    let mut found = Vec::new();
    for c in &report.comparisons {
        let mut item = compared(
            &c.quantity,
            MIRROR_IMAGE,
            (c.value, c.mirror_value),
            c.limit,
            &c.unit,
        );
        item.role = MIRROR_COMPARISON.to_string();
        item.places = mirror_places((&c.nets, &c.devices), (&c.mirror_nets, &c.mirror_devices));
        item.detail = format!(
            "{} {} against its mirror image's, {}, {} {}",
            format_general(c.value, 4),
            c.unit,
            c.mirror,
            format_general(c.mirror_value, 4),
            c.unit
        );
        found.push(accept(item));
    }
    for m in &report.mismatches {
        if report
            .comparisons
            .iter()
            .any(|c| c.quantity == m.quantity && c.mirror == m.mirror)
        {
            continue;
        }
        found.push(accept(Item {
            item: m.quantity.clone(),
            role: MISMATCH.to_string(),
            quantity: MIRROR_IMAGE.to_string(),
            unit: m.unit.clone(),
            over: true,
            places: mirror_places((&m.nets, &m.devices), (&m.mirror_nets, &m.mirror_devices)),
            detail: format!(
                "{} {} against its mirror image's, {}, {} {}",
                format_general(m.value, 4),
                m.unit,
                m.mirror,
                format_general(m.mirror_value, 4),
                m.unit
            ),
            ..Item::default()
        }));
    }
    found
}

/// The item of two members compared on a net, or of a passive's drops,
/// accepted as its rule is, `rule_item`.
fn member_item(
    name: &str,
    rule: &ParasiticRule,
    c: &MemberComparison,
    state: &str,
    rule_item: &Item,
) -> Item {
    let mut item = compared(name, &rule.rule, (c.value, c.other_value), c.limit, &c.unit);
    item.role = COMPARISON.to_string();
    item.state = state.to_string();
    item.accepted = rule_item.accepted.clone();
    item.accepted_by = rule_item.accepted_by.clone();
    item.accepted_as = rule_item.accepted_as.clone();
    item.at_most = rule_item.at_most;
    item.detail = describe(c, rule.passive);
    let nets = if c.net.is_empty() {
        Vec::new()
    } else {
        vec![c.net.clone()]
    };
    let place = |role: &str, devices: Vec<String>| Place {
        role: role.to_string(),
        devices,
        nets: nets.clone(),
        ..Place::default()
    };
    item.places = if c.member_devices.is_empty() {
        vec![place("", vec![c.member.clone(), c.other.clone()])]
    } else {
        vec![
            place(ELEMENT, c.member_devices.clone()),
            place(OTHER_ELEMENT, c.other_devices.clone()),
        ]
    };
    item
}

/// The name of a group's rule's items: of the symmetry line, the group and
/// the rule, "M1+M2: same coupling", as `symmetry` lists it; of the drops',
/// the group, as `drops` lists it.
fn rule_name(group: &GroupParasitics, rule: &ParasiticRule, drops: bool) -> String {
    if drops {
        group.group.clone()
    } else {
        format!("{}: {}", group.group, rule.rule)
    }
}

/// The items of `report`'s groups of the line's kind (`drops`), in the
/// report's order, and the groups that they name, with their levels, each
/// group that isn't compared or has a rule of the kind, as often as the
/// report has it: the group first, by its name, with why it isn't compared,
/// if it isn't; then each of its rules of the kind, by its name in the
/// listing (`rule_name`): the rule, with why it isn't measured and how many
/// comparisons it made, then its worst comparison and each of its
/// shortfalls that isn't the worst. Every item of a rule that an entry of
/// the block's names, as the symmetry test reads its entries, says why it
/// accepts it, with its bound, whichever of its group's rules of that name
/// the test marked; and of the symmetry line, a group's own item, of a group
/// not compared that the test marked, says why the block accepts it alone.
fn group_items(
    report: &SymmetryReport,
    drops: bool,
    marks: &[Mark],
    bounds: &Bounds,
) -> (Vec<Item>, Vec<Group>) {
    let mut accepted: HashMap<String, String> = HashMap::new();
    let mut alone: HashMap<usize, String> = HashMap::new();
    for mark in marks {
        match mark {
            Mark::Rule { group, rule, why } => {
                let group = &report.groups[*group];
                let rule = &group.rules[*rule];
                if (rule.rule == DROPS) == drops {
                    accepted.insert(rule_name(group, rule, drops), why.clone());
                }
            }
            Mark::Group { at, why } if !drops => {
                alone.insert(*at, why.clone());
            }
            _ => {}
        }
    }
    let state = if drops {
        state_name(&report.typical_state)
    } else {
        ""
    };
    let mut items = Vec::new();
    let mut groups = Vec::new();
    for (at, group) in report.groups.iter().enumerate() {
        let of_kind: Vec<&ParasiticRule> = group
            .rules
            .iter()
            .filter(|rule| (rule.rule == DROPS) == drops)
            .collect();
        if group.not_checked.is_empty() && of_kind.is_empty() {
            continue;
        }
        groups.push(Group {
            name: group.group.clone(),
            level: group.level.clone(),
            ..Group::default()
        });
        let mut group_item = Item {
            item: group.group.clone(),
            role: GROUP.to_string(),
            unchecked: group.not_checked.clone(),
            places: group_places(group),
            ..Item::default()
        };
        if let Some(why) = alone.get(&at) {
            bounds.accept(&mut group_item, why);
        }
        items.push(group_item);
        for rule in of_kind {
            let name = rule_name(group, rule, drops);
            // A passive group's coupling that has no two elements to
            // compare says so; every other rule's count is as it was.
            let detail = match no_two_elements(rule) {
                Some(why) => format!("nothing to compare, {why}"),
                None => format!(
                    "{} compared, {} left to the mirrored pairs",
                    rule.compared, rule.covered
                ),
            };
            let mut rule_item = Item {
                item: name.clone(),
                role: RULE.to_string(),
                quantity: rule.rule.clone(),
                state: state.to_string(),
                unchecked: rule.not_checked.clone(),
                detail,
                places: group_places(group),
                ..Item::default()
            };
            if let Some(why) = accepted.get(&name) {
                bounds.accept(&mut rule_item, why);
            }
            let worst = rule.worst.as_option();
            let mut compared = Vec::new();
            if let Some(worst) = worst {
                compared.push(member_item(&name, rule, worst, state, &rule_item));
            }
            for shortfall in &rule.shortfalls {
                if worst != Some(shortfall) {
                    compared.push(member_item(&name, rule, shortfall, state, &rule_item));
                }
            }
            items.push(rule_item);
            items.extend(compared);
        }
    }
    (items, groups)
}

/// The two sides of comparison `c`, as the report lists them: two members
/// by their names, or each electrical element's members
/// (`MemberComparison.member_devices`, `other_devices`).
fn sides(c: &MemberComparison) -> [&[String]; 2] {
    if c.member_devices.is_empty() && c.other_devices.is_empty() {
        [
            std::slice::from_ref(&c.member),
            std::slice::from_ref(&c.other),
        ]
    } else {
        [&c.member_devices, &c.other_devices]
    }
}

/// Whether `sides` are what a comparison of a group of `members` compares,
/// `members` in the group's order, which its name joins: each side some of
/// them, in that order, none empty, each member once.
fn of_members<M: AsRef<str>>(sides: [&[String]; 2], members: &[M]) -> bool {
    let at = |device: &String| {
        (!device.is_empty())
            .then(|| members.iter().position(|m| m.as_ref() == device))
            .flatten()
    };
    let mut once: HashSet<&str> = HashSet::new();
    sides.iter().all(|side| {
        let found: Option<Vec<usize>> = side.iter().map(at).collect();
        !side.is_empty()
            && side.iter().all(|device| once.insert(device))
            && found.is_some_and(|found| found.windows(2).all(|pair| pair[0] < pair[1]))
    })
}

/// The first comparison of `report`'s groups whose sides aren't what the
/// check compares, refused in words that name it (`symmetry_lines`): two of
/// the group's members, or, of a passive group's coupling, two of its
/// electrical elements, at least one of several members, each its members
/// in the group's order (`GroupParasitics.members`) and named by them
/// (`signoff_items::element`), each member once.
fn unpaired(report: &SymmetryReport) -> Result<(), String> {
    for group in &report.groups {
        for rule in &group.rules {
            for c in rule.worst.as_option().into_iter().chain(&rule.shortfalls) {
                let sides = sides(c);
                let elements = !c.member_devices.is_empty() || !c.other_devices.is_empty();
                let paired = of_members(sides, &group.members)
                    && (!elements
                        || (rule.rule == COUPLING
                            && rule.passive
                            && sides.iter().any(|side| side.len() > 1)
                            && c.member == signoff_items::element(sides[0])
                            && c.other == signoff_items::element(sides[1])));
                if !paired {
                    return Err(format!(
                        "the symmetry report's `{}: {}` compares {} with {}, which are no two of \
                         its members or of its electrical elements",
                        group.group, rule.rule, c.member, c.other
                    ));
                }
            }
        }
    }
    Ok(())
}

/// The first of `report`'s records that doesn't say what it is of, refused
/// in words that name it (`symmetry_lines`).
fn unplaced(report: &SymmetryReport) -> Result<(), String> {
    // Some names, none of them empty, as the check names a net or a device.
    let named = |names: &[String]| !names.is_empty() && !names.iter().any(String::is_empty);
    let comparisons = (report.comparisons.iter()).map(|c| (&c.quantity, &c.nets, &c.mirror_nets));
    let mismatches = (report.mismatches.iter()).map(|m| (&m.quantity, &m.nets, &m.mirror_nets));
    if let Some((quantity, _, _)) = comparisons
        .chain(mismatches)
        .find(|(_, nets, mirror_nets)| !named(nets) || !named(mirror_nets))
    {
        return Err(format!(
            "the symmetry report's `{quantity}` names no nets of it or of its mirror image"
        ));
    }
    if let Some(bare) = report.groups.iter().find(|g| !named(&g.members)) {
        return Err(format!(
            "the symmetry report's group `{}` names no members",
            bare.group
        ));
    }
    Ok(())
}

/// A group that the symmetry check doesn't compare, with why, as both
/// lines name it: Ledare's gap.
fn uncompared(
    report: &SymmetryReport,
) -> Vec<signoff_table_rust_proto::ledare::signoff::table::Sentence> {
    report
        .groups
        .iter()
        .filter(|group| !group.not_checked.is_empty())
        .map(|group| {
            sentence(
                format!("{} not compared: {}", code(&group.group), group.not_checked),
                LeftOut {
                    what: vec![group.group.clone()],
                    why: group.not_checked.clone(),
                    whose: Whose::LEDARE.into(),
                    ..LeftOut::default()
                },
            )
        })
        .collect()
}

/// The symmetry test's two lines (`symmetry_lines`): the parasitics of its
/// mirrored pairs' nets against their mirror images', with the matched
/// groups' parasitic rules but the drops (`symmetry`); and the matched
/// groups' drops at the typical DC state (`drops`); each followed by what
/// its passive groups' units' spread rests on (`_units_rest`). Refused, in
/// the words of Python's ValueError, where the symmetry test's listing
/// refuses what the block lists: a group's rule or drops listed twice, in
/// two orders of its members, or a name whose number Python's `int`
/// refuses. Refused too, where the report doesn't say what an item is of,
/// which the check says of each: a mirror comparison or a mismatch that
/// names no nets of itself or of its mirror image, or one by no name
/// (`SymmetryMismatch.nets`), and a group that names no members, or one by
/// no name (`GroupParasitics.members`), rather than items with no place,
/// which the gate would refuse less plainly.
pub fn symmetry_lines(report: &SymmetryReport, listed: &Listed) -> Result<(Line, Line), String> {
    unplaced(report)?;
    unpaired(report)?;
    let pairs = |check: &str| -> Vec<(String, String)> {
        listed
            .entries(check)
            .items
            .iter()
            .map(|(item, entry)| (item.clone(), entry.why.clone()))
            .collect()
    };
    let known = listing_of(&pairs(SYMMETRY), &pairs(DROPS_CHECK))?;
    let no_drops = listed.why_unchecked(DROPS_CHECK);
    let mut marks = Vec::new();
    let mut problems = parasitic_problems(report, &known.parasitics, &mut marks);
    problems.extend(rule_problems(report, &known.rules, &mut marks));
    problems.extend(group_problems(report, &known.groups, &mut marks));
    let drops_problems = drops_problems(report, &known.drops, no_drops, &mut marks);

    let bounds = Bounds::of(listed, false);
    let mirrors = mirror_items(report, &marks, &bounds);
    let (rules, groups) = group_items(report, false, &marks, &bounds);
    let items: Vec<Item> = mirrors.into_iter().chain(rules).collect();
    let mut symmetry = symmetry_line(report, listed, &problems, passed_rating(&items))?;
    symmetry.items = items;
    symmetry.checked_by.get_or_insert_default().groups = groups;
    (symmetry.resting, symmetry.rests_on) = units_rest(report, false);

    let (items, groups) = group_items(report, true, &marks, &Bounds::of(listed, true));
    let mut drops = drops_line(
        report,
        listed,
        &drops_problems,
        no_drops,
        passed_rating(&items),
    )?;
    drops.items = items;
    let by = drops.checked_by.get_or_insert_default();
    by.groups = groups;
    if !drops.by.is_empty() {
        by.states = vec![state_name(&report.typical_state).to_string()];
    }
    (drops.resting, drops.rests_on) = units_rest(report, true);
    Ok((symmetry, drops))
}

/// The coupling-placement diagnostic line of `report`
/// (`SymmetryReport.coupling_placements`): rated `Note` (an ungraded
/// observation left out of the heading's pass/fail tally — no pass/fail yet),
/// summarizing the worst internal (port-less) and worst port placement
/// differences and listing every asymmetric placement (`>= 0.1 mΩ`) plus the
/// worst internal and worst port entries with their layout places. Unlisted
/// where the symmetry report carries no coupling-placement entries.
pub fn coupling_placement_line(report: &SymmetryReport) -> Result<Line, String> {
    let keyed = |made: Line| Line {
        family: Family::COUPLING_PLACEMENT.into(),
        key: "coupling_placement".to_string(),
        ..made
    };
    if report.coupling_placements.is_empty() {
        return Ok(keyed(single(
            COUPLING_PLACEMENT_TITLE,
            "",
            note(""),
            UNLISTED,
        )));
    }
    let named = |names: &[String]| !names.is_empty() && !names.iter().any(String::is_empty);
    if let Some(bad) = report
        .coupling_placements
        .iter()
        .find(|p| !named(&p.nets) || !named(&p.mirror_nets))
    {
        return Err(format!(
            "the symmetry report's `{}` names no nets of it or of its mirror image",
            bad.quantity
        ));
    }
    let mut ranked: Vec<(usize, &CouplingPlacement, f64)> = report
        .coupling_placements
        .iter()
        .enumerate()
        .map(|(k, p)| (k, p, (p.value - p.mirror_value).abs()))
        .collect();
    ranked.sort_by(|a, b| {
        b.2.total_cmp(&a.2)
            .then_with(|| a.1.quantity.cmp(&b.1.quantity))
    });

    let worst_internal = ranked.iter().find(|(_, p, _)| !p.ported).copied();
    let worst_port = ranked.iter().find(|(_, p, _)| p.ported).copied();
    let describe_worst = |kind: &str, p: &CouplingPlacement, diff: f64| -> String {
        format!(
            "worst {kind} {} {} ({}, {} fF)",
            format_general(diff, 3),
            p.unit,
            p.quantity,
            format_general(p.capacitance.max(p.mirror_capacitance), 3),
        )
    };
    let mut summary_parts = Vec::new();
    if let Some((_, p, diff)) = worst_internal {
        summary_parts.push(describe_worst("internal", p, diff));
    }
    if let Some((_, p, diff)) = worst_port {
        summary_parts.push(describe_worst("port", p, diff));
    }
    let pairs = if report.coupling_placements.len() == 1 {
        "1 mirrored terminal pair".to_string()
    } else {
        format!(
            "{} mirrored terminal pairs",
            report.coupling_placements.len()
        )
    };
    let words = format!(
        "Resistance-weighted coupling placement across {pairs} (diagnostic only; no pass/fail): {}",
        summary_parts.join("; ")
    );

    let keep_idx = |idx: usize, diff: f64| -> bool {
        diff >= COUPLING_PLACEMENT_ITEM_MIN_OHM
            || worst_internal.is_some_and(|(k, _, _)| k == idx)
            || worst_port.is_some_and(|(k, _, _)| k == idx)
    };
    let items: Vec<Item> = ranked
        .into_iter()
        .filter(|&(idx, _, diff)| keep_idx(idx, diff))
        .map(|(_, p, diff)| Item {
            item: p.quantity.clone(),
            role: COUPLING_PLACEMENT.to_string(),
            quantity: COUPLING_PLACEMENT.to_string(),
            value: diff,
            unit: p.unit.clone(),
            places: mirror_places((&p.nets, &p.devices), (&p.mirror_nets, &p.mirror_devices)),
            detail: format!(
                "{} {} against its mirror image's, {}, {} {} ({} {} apart; {} fF; {})",
                format_general(p.value, 4),
                p.unit,
                p.mirror,
                format_general(p.mirror_value, 4),
                p.unit,
                format_general(diff, 3),
                p.unit,
                format_general(p.capacitance.max(p.mirror_capacitance), 3),
                if p.ported { "port" } else { "internal" },
            ),
            ..Item::default()
        })
        .collect();
    Ok(keyed(Line {
        items,
        ..line(
            COUPLING_PLACEMENT_TITLE,
            COUPLING_PLACEMENT_BY,
            vec![note(words)],
            Rating::NOTE,
        )
    }))
}

/// The symmetry line (`_symmetry_line`): what it compared, the mirrored
/// pairs' parasitics and each rule but the drops of the groups that ask for
/// it; Not OK where its test fails, `problems`; else `rating`, of what the
/// block accepts of its items (`passed_rating`), with what it accepts, the
/// nets that the pairs give no image and the groups not compared, or, where
/// it compared nothing and left nothing out, that nothing is at risk
/// (decisions/signoff.md, "A matched group that the symmetry test doesn't
/// compare fails it unless the block lists the group, ...").
fn symmetry_line(
    report: &SymmetryReport,
    listed: &Listed,
    problems: &[String],
    rating: Rating,
) -> Result<Line, String> {
    let made = symmetry_made(report, listed, problems, rating)?;
    Ok(Line {
        family: Family::SYMMETRY.into(),
        key: SYMMETRY.to_string(),
        ..made
    })
}

/// The groups of each rule but the drops, by rule in the order that they
/// first come, each rule by its label, "the equal coupling per unit of
/// `M1+M2`", each group as code, once for each time it asks.
fn rules_of<'a>(groups: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    let mut rules: Vec<(&str, Vec<String>)> = Vec::new();
    for (group, rule) in groups {
        match rules.iter_mut().find(|(r, _)| *r == rule) {
            Some((_, of)) => of.push(code(group)),
            None => rules.push((rule, vec![code(group)])),
        }
    }
    let clauses: Vec<String> = rules
        .iter()
        .map(|(rule, groups)| {
            let rule = match_properties::label_of(rule).unwrap_or(rule);
            format!("the {rule} of {}", and(groups))
        })
        .collect();
    and(&clauses)
}

/// The mirrored pairs' part of what checked the symmetry line.
const PAIRS: &str = "the parasitics of its mirrored pairs' nets, each against its mirror image's";

/// What checked the symmetry line, of what it compared, `compared`, and
/// whether the block has mirrored pairs: "" where it compared nothing.
fn symmetry_by(compared: &str, symmetric: bool) -> String {
    let compared = if symmetric {
        if compared.is_empty() {
            PAIRS.to_string()
        } else {
            format!("{PAIRS}, and {compared}")
        }
    } else {
        compared.to_string()
    };
    first_upper(&compared)
}

/// The rating of a Symmetry line that its test passes, or of a Drops line
/// that it passes with groups that ask for the drops, by what its items say
/// that the block accepts (`Item.accepted_by`): Not OK where it accepts a
/// shortfall that the check measured, a parasitic or a group's rule that it
/// compared; else Unsupported where it accepts what the check didn't
/// measure, a group alone or a rule that it left unchecked, as drops whose
/// members' cards no point tells apart; else OK, as nothing falls short and
/// nothing is left out. The composer rates the line by it, and the gate
/// holds the line to it (`problems_of_line`).
fn passed_rating(items: &[Item]) -> Rating {
    let mut unmeasured = false;
    for item in items.iter().filter(|item| !item.accepted_by.is_empty()) {
        let measured = match item.role.as_str() {
            GROUP => false,
            RULE => item.unchecked.is_empty(),
            _ => true,
        };
        if measured {
            return Rating::NOT_OK;
        }
        unmeasured = true;
    }
    if unmeasured {
        Rating::UNSUPPORTED
    } else {
        Rating::OK
    }
}

fn symmetry_made(
    report: &SymmetryReport,
    listed: &Listed,
    problems: &[String],
    rating: Rating,
) -> Result<Line, String> {
    let compared = rules_of(report.groups.iter().flat_map(|group| {
        group
            .rules
            .iter()
            .filter(|rule| rule.rule != DROPS)
            .map(|rule| (group.group.as_str(), rule.rule.as_str()))
    }));
    let by = symmetry_by(&compared, report.symmetric);
    if !problems.is_empty() {
        return Ok(failing("Symmetry", &by, problems));
    }
    let uncompared = uncompared(report);
    if by.is_empty() {
        // Nothing at risk is OK; a group that Ledare can't compare, which
        // asks for a rule, is said, with the block's reason.
        if !uncompared.is_empty() {
            let mut sentences = vec![note(
                "No mirrored pairs, and no group compared by a parasitic rule but the drops",
            )];
            sentences.extend(listing(SYMMETRY, listed, &HashMap::new(), false)?);
            sentences.extend(uncompared);
            return Ok(line("Symmetry", "", sentences, rating));
        }
        return Ok(single(
            "Symmetry",
            "",
            note(
                "No mirrored pairs, nor a matched group whose intents ask for a parasitic rule \
                 but the drops: nothing to compare",
            ),
            rating,
        ));
    }
    // Whether the block accepts a parasitic or a group's rule, of which the
    // others are met.
    let others = (listed.entries(SYMMETRY).items.iter()).any(|(item, _)| !names_a_group(item));
    let lead = if others {
        "Every other rule met"
    } else {
        "Every rule met"
    };
    let mut sentences = vec![note(lead)];
    sentences.extend(listing(SYMMETRY, listed, &HashMap::new(), false)?);
    if !report.unmirrored.is_empty() {
        let nets: Vec<String> = report.unmirrored.iter().map(|net| code(net)).collect();
        sentences.push(sentence(
            format!(
                "Not compared as mirror images, as {NO_IMAGE}: {}",
                and(&nets)
            ),
            LeftOut {
                what: report.unmirrored.clone(),
                why: NO_IMAGE.to_string(),
                whose: Whose::REPORT.into(),
                ..LeftOut::default()
            },
        ));
    }
    sentences.extend(uncompared);
    Ok(line("Symmetry", &by, sentences, rating))
}

/// What checked the drops' line, of the groups that ask for them, each as
/// code, and the typical DC state; "" where none asks or the spec declares
/// none.
fn drops_by(asking: &[String], state: &str) -> String {
    if asking.is_empty() || state.is_empty() {
        return String::new();
    }
    format!(
        "{SAME_DROPS_OF}{} across their wiring, at {state}",
        and(asking)
    )
}

/// The drops' line (`_drops_line`): Not OK where its test fails,
/// `problems`; the block's opt-out, `no_drops`, where it names one;
/// Unsupported where no compared group asks for them and one that Ledare
/// can't compare might, OK where none asks; else within their limits, or
/// every other group, where the block lists what it accepts, `rating`, of
/// what it accepts of its items (`passed_rating`).
fn drops_line(
    report: &SymmetryReport,
    listed: &Listed,
    problems: &[String],
    no_drops: &str,
    rating: Rating,
) -> Result<Line, String> {
    let asking: Vec<String> = report
        .groups
        .iter()
        .filter(|group| asks_for_drops(group))
        .map(|group| code(&group.group))
        .collect();
    let by = drops_by(&asking, &report.typical_state);
    let made = if !problems.is_empty() {
        failing("Drops", &by, problems)
    } else if !no_drops.is_empty() {
        opted_out("Drops", DROPS_CHECK, listed, no_drops)
    } else {
        // A group that the symmetry check doesn't compare, which asks for
        // a parasitic rule, may ask for the drops too.
        let uncompared = uncompared(report);
        if asking.is_empty() && !uncompared.is_empty() {
            let mut sentences = vec![note("No compared group asks for the same drops")];
            sentences.extend(uncompared);
            line("Drops", "", sentences, Rating::UNSUPPORTED)
        } else if asking.is_empty() {
            single(
                "Drops",
                "",
                note("No matched group asks for the same drops"),
                Rating::OK,
            )
        } else {
            let entries = listed.entries(DROPS_CHECK);
            let lead = if entries.is_empty() {
                "Within their limits"
            } else {
                "Every other group within its limit"
            };
            let mut sentences = vec![note(lead)];
            sentences.extend(listing(DROPS_CHECK, listed, &HashMap::new(), false)?);
            sentences.extend(uncompared);
            line("Drops", &by, sentences, rating)
        }
    };
    Ok(Line {
        family: Family::DROPS.into(),
        key: DROPS_CHECK.to_string(),
        ..made
    })
}

/// Whether two bounds are alike: both none, or equal, or both NaN.
fn same_bound(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a == b || (a.is_nan() && b.is_nan()),
        _ => false,
    }
}

/// Whether two doubles are alike, NaN alike with NaN.
fn same(a: f64, b: f64) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

/// The group that an item of a group's names, by its role: a group's own
/// item and a rule's or a comparison's of the drops, the item itself; a
/// rule's or a comparison's of the symmetry line, "M1+M2: same coupling",
/// less ": " and its rule, `quantity`, whatever words the rule is; None of
/// a mirror image's or of a role that isn't the lines'.
fn group_of(item: &Item, drops: bool) -> Option<&str> {
    match item.role.as_str() {
        GROUP => Some(&item.item),
        RULE | COMPARISON if drops => Some(&item.item),
        RULE | COMPARISON => item
            .item
            .strip_suffix(item.quantity.as_str())
            .and_then(|rest| rest.strip_suffix(": ")),
        _ => None,
    }
}

/// What is inconsistent in a Symmetry or a Drops line's structure with its
/// words, for the gate's consistency check (gate.rs), of the
/// mistakes that markdown can't show. Each item is told by its role
/// (`Item.role`), never by its words, which a rule's name could forge:
///
/// - an item's comparison misstated: a held item, a mirror comparison or a
///   member comparison, with its value a difference, its ratio its excess
///   over its limit (`excess`), over where it exceeds it, never a least; an
///   item of another role with none of those, over only where it is a
///   mismatch that no comparison holds; a mirror image's item with no
///   state, placed by two places, its parasitic's and its mirror image's,
///   of nothing but the nets and devices that its words and its detail's
///   name (`mirror_place_problems`); a group's and a rule's item placed by
///   the group's members alone, which the group's name joins; a member
///   comparison placed by the two sides that its detail names, of its
///   group's members, two members as one place or, of the coupling, two
///   electrical elements as two (`placed_by_compared`); no item with a
///   condition, a time or an estimate, which no symmetry figure has;
/// - an acceptance's reason or bound not copied to the items that it
///   names, by their names (`report_name`); or, in a line that lists what
///   the block accepts, an item accepted, or bound, that no acceptance
///   names with that reason and bound, or a mismatch that no comparison
///   holds, a rule not measured, or, of a Symmetry line, also one that
///   compared nothing, a group that the check doesn't compare, that no
///   acceptance names, as the test fails each; a measured item that says
///   why it wasn't; a group's own item accepted but on the Symmetry line,
///   of a group not compared, with no bound;
/// - of a Symmetry line that its test passes, a rating but the one that the
///   block's acceptances of its items make it (`passed_rating`);
/// - items out of the report's order: the mirror images' first, the
///   mismatches that no comparison holds after the comparisons, then the
///   groups', each with its own item first, in `checked_by.groups`' order;
///   each rule's comparisons after it, with its rule, its name and its
///   state, and of the drops every state the line's DC state, of symmetry
///   none;
/// - a clause of the wrong kind: what it left out, of the groups not
///   compared (Ledare's), each with its group's item, in the order of the
///   groups' items that say why, of the nets without an image (the
///   report's), or of the drops opted out (the block's), in its words; what
///   follows its rating the units' spread; and what checked it the groups'
///   and the state's of its structure.
pub fn problems_of_line(line: &Line) -> Vec<String> {
    let family = line.family.as_known();
    if family == Some(Family::COUPLING_PLACEMENT) {
        return coupling_placement_problems(line);
    }
    if family != Some(Family::SYMMETRY) && family != Some(Family::DROPS) {
        return Vec::new();
    }
    let drops = family == Some(Family::DROPS);
    let mut found = Vec::new();
    let by = line.checked_by.as_option().cloned().unwrap_or_default();
    item_problems(line, drops, &mut found);
    acceptance_problems(line, drops, &mut found);
    rating_problems(line, drops, &mut found);
    order_problems(line, drops, &by, &mut found);
    clause_problems(line, drops, &mut found);
    by_problems(line, drops, &by, &mut found);
    found
}

fn coupling_placement_problems(line: &Line) -> Vec<String> {
    let mut found = Vec::new();
    if line.rating.as_known() != Some(Rating::NOTE) {
        found.push("coupling placement is diagnostic only and must be rated Note".to_string());
    }
    let bare = |place: &Place, role: &str| {
        *place
            == Place {
                role: role.to_string(),
                nets: place.nets.clone(),
                devices: place.devices.clone(),
                ..Place::default()
            }
            && !place.nets.is_empty()
            && !place.nets.iter().any(String::is_empty)
    };
    for item in &line.items {
        if item.role != COUPLING_PLACEMENT || item.quantity != COUPLING_PLACEMENT {
            found.push(format!(
                "its item `{}` isn't a coupling placement diagnostic",
                item.item
            ));
        }
        if item.held || item.over {
            found.push(format!(
                "its item `{}` is held or marked over, but coupling placement is diagnostic only",
                item.item
            ));
        }
        match item.places.as_slice() {
            [parasitic, image] if bare(parasitic, PARASITIC) && bare(image, MIRROR_IMAGE) => {}
            _ => found.push(format!(
                "its coupling placement `{}` hasn't valid parasitic and mirror image places",
                item.item
            )),
        }
    }
    found
}

fn item_problems(line: &Line, drops: bool, found: &mut Vec<String>) {
    for item in &line.items {
        let at = &item.item;
        let role = item.role.as_str();
        let mirror = matches!(role, MIRROR_COMPARISON | MISMATCH);
        if !matches!(
            role,
            MIRROR_COMPARISON | MISMATCH | GROUP | RULE | COMPARISON
        ) || (drops && mirror)
        {
            found.push(format!("its item `{at}` is of a role that its line hasn't"));
            continue;
        }
        if item.least {
            found.push(format!(
                "its item `{at}` is a least, which no symmetry figure is"
            ));
        }
        if !item.condition.is_empty() || item.time_s.is_some() || !item.estimate.is_empty() {
            found.push(format!(
                "its item `{at}` has a condition, a time or an estimate, which no symmetry \
                 figure has"
            ));
        }
        if mirror && item.quantity != MIRROR_IMAGE {
            found.push(format!(
                "its mirror image's item `{at}` says another quantity"
            ));
        }
        // A group's own item is accepted only on the symmetry line, where
        // the check doesn't compare it, with no bound; which acceptance
        // names it is `acceptance_problems`'.
        let accepted = !item.accepted_by.is_empty()
            || !item.accepted.is_empty()
            || item.at_most.is_some()
            || !item.accepted_as.is_empty();
        let unacceptable = drops || item.unchecked.is_empty() || item.at_most.is_some();
        if role == GROUP && (!item.quantity.is_empty() || (accepted && unacceptable)) {
            found.push(format!(
                "its group's item `{at}` has a rule or an acceptance of its own"
            ));
        }
        if matches!(role, MIRROR_COMPARISON | MISMATCH | COMPARISON) && !item.unchecked.is_empty() {
            found.push(format!(
                "its item `{at}` was measured, but says why it wasn't"
            ));
        }
        if mirror && !item.state.is_empty() {
            found.push(format!("its item `{at}` has a state of no member's"));
        }
        if mirror && let Some(problem) = mirror_place_problems(item) {
            found.push(problem);
        }
        if matches!(role, GROUP | RULE) && !placed_by_members(item, drops) {
            found.push(format!(
                "its item `{at}` isn't placed by its group's members alone"
            ));
        }
        if role == COMPARISON && !placed_by_compared(item, drops) {
            found.push(format!(
                "its comparison `{at}` isn't placed by the members that it compares"
            ));
        }
        let held = matches!(role, MIRROR_COMPARISON | COMPARISON);
        if item.held != held {
            found.push(format!("its item `{at}` is held, or not, against its role"));
        }
        if item.held {
            if item.value < 0.0 {
                found.push(format!("its item `{at}`'s value isn't a difference"));
            }
            if !same(item.ratio, excess(item.value, item.limit)) {
                found.push(format!(
                    "its item `{at}`'s ratio isn't its excess over its limit"
                ));
            }
            if item.over != exceeds(item.value, item.limit) {
                found.push(format!(
                    "its item `{at}` is over where it doesn't exceed its limit, or not where it \
                     does"
                ));
            }
        } else {
            if item.value != 0.0 || item.limit != 0.0 || item.ratio != 0.0 {
                found.push(format!("its item `{at}` has figures that no figure holds"));
            }
            if item.over != (role == MISMATCH) {
                found.push(format!(
                    "its item `{at}` without a figure is over, or a mismatch without one isn't"
                ));
            }
        }
    }
}

/// Whether a group's or a rule's item is placed by its group's members
/// alone: one place, of devices that the group's name joins by "+", as the
/// report names a group of its members (`GroupParasitics.members`), none of
/// them empty. The name doesn't tell a member's own "+" from the joins, so
/// a member named so passes as two.
fn placed_by_members(item: &Item, drops: bool) -> bool {
    let Some(group) = group_of(item, drops) else {
        return false;
    };
    match item.places.as_slice() {
        [place] => {
            !place.devices.iter().any(String::is_empty)
                && circuit_references::group(&place.devices) == group
                && *place
                    == Place {
                        devices: place.devices.clone(),
                        ..Place::default()
                    }
        }
        _ => false,
    }
}

/// Whether a member comparison's item is placed by what it compares
/// (`member_item`): two members of its group as its one place, or, of the
/// coupling on the Symmetry line, in fF, two electrical elements, at least
/// one of several members, as places of their roles (`ELEMENT`,
/// `OTHER_ELEMENT`) on the same one net; each side in the group's order, each
/// member once;
/// and the sides and the one net, if any, exactly those that its detail
/// names, where its words put them (`names_sides`), each side by its label
/// (`signoff_items::element`).
fn placed_by_compared(item: &Item, drops: bool) -> bool {
    let Some(group) = group_of(item, drops) else {
        return false;
    };
    let members: Vec<&str> = group.split(circuit_references::MEMBERS).collect();
    let bare = |place: &Place, role: &str| {
        *place
            == Place {
                role: role.to_string(),
                devices: place.devices.clone(),
                nets: place.nets.clone(),
                ..Place::default()
            }
    };
    let sides: [&[String]; 2] = match item.places.as_slice() {
        [place] if bare(place, "") => match place.devices.as_slice() {
            [a, b] => [std::slice::from_ref(a), std::slice::from_ref(b)],
            _ => return false,
        },
        [element, other]
            if !drops
                && item.quantity == COUPLING
                && item.unit == "fF"
                && bare(element, ELEMENT)
                && bare(other, OTHER_ELEMENT)
                && matches!(element.nets.as_slice(), [net] if !net.is_empty())
                && element.nets == other.nets
                && (element.devices.len() > 1 || other.devices.len() > 1) =>
        {
            [&element.devices, &other.devices]
        }
        _ => return false,
    };
    let net = match item.places[0].nets.as_slice() {
        [] => "",
        [net] => net.as_str(),
        _ => return false,
    };
    let [first, second] = sides.map(signoff_items::element);
    of_members(sides, &members) && names_sides(&item.detail, &item.unit, &first, &second, net)
}

/// The devices that a terminal's words name, as the check words it: none
/// of "the pin", and each of "M1.d or M2.d", read as references,
/// "X1/X3/M1a.d" as the device "X1/X3/M1a"; None of words that aren't a
/// device's pin.
fn terminal_devices(words: &str) -> Option<Vec<String>> {
    if words == "the pin" {
        return Some(Vec::new());
    }
    words
        .split(" or ")
        .map(|one| match circuit_references::Reference::parse(one) {
            Ok((path, circuit_references::Leaf::Pin(pin))) => Some(circuit_references::join(
                path.iter().copied().chain([pin.part]),
            )),
            _ => None,
        })
        .collect()
}

/// Whether the words of a parasitic, as the check words it, are of
/// `place`'s nets and devices, each by its name in the circuit
/// (`FlatMirror.net_names`, `device_names`): a capacitance's words of its
/// nets, one or two, in order, and no device; a resistance's of its one
/// net, and of the devices of its two terminals, in order, each once, each
/// that a terminal's card may be ("M1.d or M2.d"), the pin's none.
fn words_of(words: &str, place: &Place) -> bool {
    if let Some(rest) = words.strip_prefix("capacitance between ") {
        return place.devices.is_empty()
            && match place.nets.as_slice() {
                [net] => net == rest,
                [a, b] => format!("{a} and {b}") == rest,
                _ => false,
            };
    }
    let Some(rest) = words.strip_prefix("resistance on ") else {
        return false;
    };
    let [net] = place.nets.as_slice() else {
        return false;
    };
    let Some(terminals) = rest
        .strip_prefix(net.as_str())
        .and_then(|r| r.strip_prefix(" between "))
    else {
        return false;
    };
    let [a, b] = terminals.split(" and ").collect::<Vec<_>>()[..] else {
        return false;
    };
    let mut named: Vec<String> = Vec::new();
    for terminal in [a, b] {
        let Some(devices) = terminal_devices(terminal) else {
            return false;
        };
        for device in devices {
            if !named.contains(&device) {
                named.push(device);
            }
        }
    }
    named == place.devices
}

/// The words of a mismatch of paths that number differently, less their
/// count, " (2 paths)"; others as they are.
fn without_paths(words: &str) -> &str {
    words
        .strip_suffix(" paths)")
        .and_then(|w| w.rsplit_once(" ("))
        .filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .map_or(words, |(w, _)| w)
}

/// The words of a mirror image's item's mirror image, as its detail gives
/// them: "1 fF against its mirror image's, <words>, 1.2 fF".
fn mirror_words(detail: &str) -> Option<&str> {
    let (_, rest) = detail.split_once("against its mirror image's, ")?;
    rest.rsplit_once(", ").map(|(words, _)| words)
}

/// What is wrong with a mirror comparison's or a mismatch's places: not
/// two, its parasitic's and its mirror image's (`mirror_places`), with
/// anything but their roles, nets and devices; or of nets and devices that
/// the item's words, or its detail's of its mirror image, don't name
/// (`words_of`). The table doesn't say which nets are each other's mirror
/// images, so whether the second place is the first's image is the
/// check's.
fn mirror_place_problems(item: &Item) -> Option<String> {
    let at = &item.item;
    let [parasitic, image] = item.places.as_slice() else {
        return Some(format!(
            "its mirror image's item `{at}` hasn't a place for its parasitic and one for its \
             mirror image"
        ));
    };
    let bare = |place: &Place, role: &str| {
        *place
            == Place {
                role: role.to_string(),
                nets: place.nets.clone(),
                devices: place.devices.clone(),
                ..Place::default()
            }
    };
    if !bare(parasitic, PARASITIC) || !bare(image, MIRROR_IMAGE) {
        return Some(format!(
            "its mirror image's item `{at}` has places of other roles, or with more than nets \
             and devices"
        ));
    }
    let trimmed = |words| {
        if item.role == MISMATCH {
            without_paths(words)
        } else {
            words
        }
    };
    let held = words_of(trimmed(at), parasitic)
        && mirror_words(&item.detail).is_some_and(|words| words_of(trimmed(words), image));
    (!held)
        .then(|| format!("its mirror image's item `{at}` is placed by what its words don't name"))
}

/// The name of an item that the block lists, or of the report's, the
/// same of every order of a group's members (`group_name`): of `symmetry`,
/// a group's rule, a group alone, or a parasitic's as it is; of `drops`,
/// the group. A Symmetry group's own item and a Drops rule of the same
/// group have one name, which their lines and their roles tell apart.
pub(crate) fn report_name(item: &str, drops: bool) -> String {
    if drops || names_a_group(item) {
        return group_name(item);
    }
    match group_and_rule(item) {
        Some((group, rule)) => format!("{group}: {rule}"),
        None => item.to_string(),
    }
}

fn acceptance_problems(line: &Line, drops: bool, found: &mut Vec<String>) {
    let failing = line
        .sentences
        .iter()
        .any(|s| matches!(s.of, Some(Says::Failure(_))));
    let mut named: Vec<(String, String, Option<f64>)> = Vec::new();
    for sentence in &line.sentences {
        let Some(Says::Acceptance(acceptance)) = &sentence.of else {
            continue;
        };
        if acceptance.statement != KNOWN_VIOLATION {
            found.push(format!(
                "its acceptance is of {}, not of its exceptions file",
                acceptance.statement
            ));
            continue;
        }
        for accepted in &acceptance.items {
            let name = report_name(&accepted.item, drops);
            // Of the drops, a group's own item is no rule's, of its name.
            let items: Vec<&Item> = line
                .items
                .iter()
                .filter(|i| report_name(&i.item, drops) == name && !(drops && i.role == GROUP))
                .collect();
            if items.is_empty() {
                found.push(format!(
                    "its acceptance of `{}` names no item",
                    accepted.item
                ));
            }
            for item in items {
                let as_listed = if item.accepted_as.is_empty() {
                    &item.item
                } else {
                    &item.accepted_as
                };
                if item.accepted_by != KNOWN_VIOLATION
                    || *as_listed != accepted.item
                    || item.accepted != acceptance.why
                    || !same_bound(item.at_most, accepted.at_most)
                {
                    found.push(format!(
                        "its item `{name}` hasn't the reason and bound of the acceptance that names it"
                    ));
                }
            }
            named.push((name, acceptance.why.clone(), accepted.at_most));
        }
    }
    // A line that names nothing that the block lists, as one that fails,
    // or a Drops line that compared nothing (table.py's words then list
    // nothing), keeps its items' acceptances unsaid.
    if failing || (drops && line.by.is_empty()) {
        return;
    }
    // The test fails a line where a mismatch that no comparison holds, a
    // rule that isn't measured, or, of symmetry, a group that the check
    // doesn't compare, isn't listed: so a line that lists names each, also
    // a Symmetry line that compared nothing. Whether a comparison is one of its rule's shortfalls is the
    // report's list, which the items don't keep apart from their figures'
    // `over`, so a comparison's listing is left to the test's words. Of
    // the drops, the test reads a group's first rule of them alone.
    let mut first = true;
    for item in &line.items {
        let unlisted = match item.role.as_str() {
            MISMATCH => true,
            RULE => {
                let read = !drops || first;
                first = false;
                read && !item.unchecked.is_empty()
            }
            GROUP => {
                first = true;
                !drops && !item.unchecked.is_empty()
            }
            _ => false,
        };
        let name = report_name(&item.item, drops);
        if unlisted && !named.iter().any(|(listed, _, _)| *listed == name) {
            found.push(format!(
                "its item `{}` isn't measured, or differs, but no acceptance names it",
                item.item
            ));
        }
    }
    for item in &line.items {
        let name = report_name(&item.item, drops);
        if (!item.accepted_by.is_empty() || !item.accepted.is_empty() || item.at_most.is_some())
            && !named.iter().any(|(listed, why, at_most)| {
                *listed == name && *why == item.accepted && same_bound(*at_most, item.at_most)
            })
        {
            found.push(format!(
                "its item `{}` is accepted, but no acceptance names it so",
                item.item
            ));
        }
    }
}

/// What is wrong with a Symmetry line's rating, or a Drops line's that
/// accepts an item, where its test passes: any rating but the one that its
/// items' acceptances make it (`passed_rating`), as the composer rated it.
fn rating_problems(line: &Line, drops: bool, found: &mut Vec<String>) {
    let failing = (line.sentences.iter()).any(|s| matches!(s.of, Some(Says::Failure(_))));
    let accepts = (line.items.iter()).any(|item| !item.accepted_by.is_empty());
    if failing || (drops && !accepts) {
        return;
    }
    if line.rating.as_known() != Some(passed_rating(&line.items)) {
        found
            .push("its rating isn't what the block's acceptances of its items make it".to_string());
    }
}

fn order_problems(line: &Line, drops: bool, by: &CheckedBy, found: &mut Vec<String>) {
    let mut groups_begun = false;
    let mut lone_begun = false;
    let mut next = 0;
    let mut current: Option<&str> = None;
    let mut rule: Option<&Item> = None;
    // Of the drops, the line's DC state, where what checked it names one.
    let state = if drops {
        by.states.first().map_or("", String::as_str)
    } else {
        ""
    };
    for item in &line.items {
        match item.role.as_str() {
            MIRROR_COMPARISON | MISMATCH => {
                if groups_begun {
                    found.push(format!(
                        "its mirror image's item `{}` comes after a group's",
                        item.item
                    ));
                }
                if item.role == MIRROR_COMPARISON && lone_begun {
                    found.push(format!(
                        "its comparison `{}` comes after a mismatch that none holds",
                        item.item
                    ));
                }
                lone_begun |= item.role == MISMATCH;
            }
            GROUP => {
                groups_begun = true;
                match by.groups.get(next) {
                    Some(named) if named.name == item.item => {
                        current = Some(&item.item);
                        next += 1;
                    }
                    _ => {
                        current = None;
                        found.push(format!(
                            "its group `{}` is out of the report's order, or not named",
                            item.item
                        ));
                    }
                }
                rule = None;
            }
            RULE | COMPARISON => {
                groups_begun = true;
                let group = group_of(item, drops);
                if group.is_none() || current != group {
                    found.push(format!(
                        "its item `{}` doesn't follow its group's",
                        item.item
                    ));
                }
                if item.state != state {
                    found.push(format!(
                        "its item `{}` is of a state that isn't its line's",
                        item.item
                    ));
                }
                if item.role == RULE {
                    rule = Some(item);
                } else if !rule.is_some_and(|r| {
                    r.item == item.item
                        && r.quantity == item.quantity
                        && r.accepted_by == item.accepted_by
                        && r.accepted_as == item.accepted_as
                        && r.accepted == item.accepted
                        && same_bound(r.at_most, item.at_most)
                }) {
                    found.push(format!(
                        "its comparison `{}` doesn't follow its rule, or isn't of it",
                        item.item
                    ));
                }
            }
            _ => {}
        }
    }
    if next != by.groups.len() {
        found.push("what checked it names a group that has no item".to_string());
    }
}

fn clause_problems(line: &Line, drops: bool, found: &mut Vec<String>) {
    let mut uncompared: Vec<(&str, &str)> = Vec::new();
    for sentence in &line.sentences {
        let Some(Says::LeftOut(left_out)) = &sentence.of else {
            continue;
        };
        let whose = left_out.whose.as_known();
        let said = match (whose, left_out.what.as_slice()) {
            (Some(Whose::LEDARE), [group]) => {
                uncompared.push((group, &left_out.why));
                format!("{} not compared: {}", code(group), left_out.why)
            }
            (Some(Whose::REPORT), nets)
                if !drops && !nets.is_empty() && left_out.why == NO_IMAGE =>
            {
                let nets: Vec<String> = nets.iter().map(|n| code(n)).collect();
                format!(
                    "Not compared as mirror images, as {NO_IMAGE}: {}",
                    and(&nets)
                )
            }
            (Some(Whose::BLOCK), [what]) if drops && what == DROPS_CHECK => {
                format!("Unchecked, as its exceptions file lists: {}", left_out.why)
            }
            (Some(Whose::PDK), [what]) if drops && what == DROPS_CHECK => left_out.why.clone(),
            _ => {
                found.push("what it leaves out is of a kind that its line doesn't say".to_string());
                continue;
            }
        };
        if said != sentence.words {
            found.push("what it leaves out isn't its structure's words".to_string());
        }
    }
    // Where the line names the groups not compared, it names each of them,
    // in the report's order, as their groups' items say why.
    if !uncompared.is_empty() {
        let items: Vec<(&str, &str)> = line
            .items
            .iter()
            .filter(|i| i.role == GROUP && !i.unchecked.is_empty())
            .map(|i| (i.item.as_str(), i.unchecked.as_str()))
            .collect();
        if items != uncompared {
            found
                .push("the groups that it leaves out aren't those whose items say why".to_string());
        }
    }
    let mut seen: Vec<&str> = Vec::new();
    for clause in &line.rests_on {
        if clause.kind.as_known() != Some(resting::Kind::UNITS)
            || !clause.holds.is_empty()
            || !clause.estimate.is_empty()
            || clause.words.is_empty()
            || seen.contains(&clause.words.as_str())
        {
            found.push("what follows its rating isn't its units' spread, each once".to_string());
        }
        seen.push(&clause.words);
    }
}

fn by_problems(line: &Line, drops: bool, by: &CheckedBy, found: &mut Vec<String>) {
    let rules: Vec<(&str, &str)> = line
        .items
        .iter()
        .filter(|item| item.role == RULE)
        .filter_map(|item| group_of(item, drops).map(|g| (g, item.quantity.as_str())))
        .collect();
    if rules.iter().any(|(_, rule)| (*rule == DROPS) != drops) {
        found.push("its rule's item is of the other line's rules".to_string());
    }
    if drops {
        // The groups that ask, each as often as the report has it, each
        // once however many of its rules ask, as table.py names them: each
        // group's own item, then its rules'.
        let mut occurrences: Vec<(&str, bool)> = Vec::new();
        for item in &line.items {
            if item.role == GROUP {
                occurrences.push((&item.item, false));
            } else if item.role == RULE
                && let Some(last) = occurrences.last_mut()
            {
                last.1 = true;
            }
        }
        let asking: Vec<String> = occurrences
            .iter()
            .filter(|(_, asks)| *asks)
            .map(|(group, _)| code(group))
            .collect();
        let state = match by.states.as_slice() {
            [] => "",
            [state] => state.as_str(),
            _ => {
                found.push("what checked it names more than one DC state".to_string());
                return;
            }
        };
        if line.by.is_empty() {
            if !state.is_empty() {
                found.push("what checked it names a DC state that its words don't".to_string());
            }
        } else if ![format!("{DC_STATE}{state}"), state.to_string()]
            .iter()
            .any(|words| state_name(words) == state && drops_by(&asking, words) == line.by)
        {
            // The state by its name, as `state_name` gives it of the
            // report's words, which the line's words say: one of the words
            // that give that name, "the DC state <name>", or the name
            // itself where it is its own words.
            found.push("what checked it isn't its groups' and its state's words".to_string());
        }
    } else {
        let compared = rules_of(rules.iter().copied());
        if line.by != symmetry_by(&compared, false) && line.by != symmetry_by(&compared, true) {
            found.push("what checked it isn't its groups' rules' words".to_string());
        }
        if !by.states.is_empty() {
            found
                .push("what checked it names a DC state, which no symmetry rule reads".to_string());
        }
    }
}
