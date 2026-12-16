// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Item-form validators and check constants for block exceptions files.
//!
//! Each check key in Ledare's invariants and toolbox checks has a validator
//! here that checks the textual form of an item as the check's failure names
//! it. No PDK name appears anywhere in this module.
//!
//! A device, a net and a matched group are read as references by the crate
//! `circuit_references` (proposals/done/names_and_terminals.md, "References"):
//! a placed block's by the path of its instances, "/" between them, `X1/M3`,
//! `X1/mid`, `X1/M1+M2`. A text of no reference's form is refused in the
//! crate's words, which show the forms, as an item of a former spelling,
//! `X1:M3` or `M1/M2`, is.

use circuit_references::{Leaf, Reference};
use circuit_rust_proto::ledare::match_group::Electrical;

/// Function validating the item string for one check key; returns `Some(reason)`
/// when the item is malformed, or `None` when well-formed.
pub type ItemValidator = fn(&str) -> Option<String>;

/// The rules of matched groups that the symmetry test checks, which the
/// matching test doesn't: the drops (a check of their own) and the coupling
/// (the symmetry check's), their properties' words in the crate
/// `match_properties`, which name every rule of a matched group.
const DROPS: &str = match_properties::electrical(Electrical::WIRING_DROP_MATCH).word;
const COUPLING: &str = match_properties::electrical(Electrical::EQUAL_COUPLING_PER_UNIT).word;

/// What a parasitic that the symmetry test compares with its mirror image's
/// is, as its report names it (signoff/symmetry/compare.rs): a capacitance
/// between two nets, or of one, which the report names by the net alone; a
/// resistance on a net between two terminals, each the pin or a device's
/// pin, those of a card that may be several devices joined by " or "; and,
/// of paths that number differently, their count.
const PARASITIC: &str = r#"isn't a parasitic as the report names it, "capacitance between M1.d and vss", "capacitance between X1/mid", "capacitance between X1/mid and vss" or "resistance on vss between M1.s or M2.s and the pin (2 paths)""#;

/// The substrate's node in a capacitance's words, which the circuit hasn't
/// and the report names by its own name.
const SUBSTRATE: &str = "0";

/// Why a placed block's group can't be listed under `symmetry` or `drops`.
const PLACED: &str = "is a placed block's group, which the symmetry test compares in its own block, whose own test lists it";

/// The quantities that the voltage check holds a device or a class to.
const VOLTAGE_QUANTITIES: &[&str] = &[
    "V_GS",
    "V_GD",
    "V_GB",
    "V_DS",
    "forward V_SB",
    "forward V_DB",
    "reverse V_SB",
    "reverse V_DB",
    "V_AB",
    "supply",
];

/// What puts a voltage check's item over its figure at a node, by which a
/// node's entry bounds it.
pub const VOLTAGE_CAUSES: &[&str] = &["NMOS forward bias", "PMOS forward bias", "overshoot"];

/// What the guard rings' check finds short of a ring's side.
const RING_SIDES: &[&str] = &["top", "bottom", "left", "right"];
const RING_FINDINGS: &[&str] = &["contacts", "room", "width"];

/// The hot carrier check's findings of a device.
const HOT_CARRIER_FINDINGS: &[&str] = &["V_DS", "bidirectional", "aging-critical"];

/// The checks of a rule whose entries pin as `at_most` the exact count of what
/// their item names, by what that is. Counted checks require an exact decimal
/// integer spelling representable without loss in `double` (e.g. `4`, not `4.0`
/// or >53-bit lossy integers).
pub const COUNTED: &[(&str, &str)] = &[
    ("redundant_cuts", "stated single cuts"),
    ("u_shaped_diffusion", "Us"),
];

/// Looks up the counted-check description for `check`, if any.
pub fn counted_noun(check: &str) -> Option<&'static str> {
    COUNTED
        .iter()
        .find_map(|&(key, noun)| (key == check).then_some(noun))
}

/// Characters that Python's `str.strip()` trims (Unicode whitespace plus ASCII
/// separators `\x1c`..=`\x1f`).
pub(crate) fn is_py_whitespace(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '\x1c'..='\x1f')
}

/// Trims leading and trailing whitespace matching Python's `str.strip()`.
pub(crate) fn py_trim(s: &str) -> &str {
    s.trim_matches(is_py_whitespace)
}

/// What is wrong with `item` as a net's layer, `"vdd: m3"`, or `None`.
fn net_and_layer(item: &str) -> Option<String> {
    let Some((net, layer)) = item.rsplit_once(": ") else {
        return Some(r#"isn't a net and a layer, as the check names them: "vdd: m3""#.to_string());
    };
    if net.is_empty() || net != py_trim(net) || layer.is_empty() || layer.contains(' ') {
        return Some(r#"isn't a net and a layer, as the check names them: "vdd: m3""#.to_string());
    }
    None
}

/// What is wrong with `text` as a reference whose leaf `takes`, or `None`:
/// `form`, the words of what the check takes, where the leaf is of another
/// form; and those and the crate's refusal, which shows the forms, where
/// `text` is of none, as an item of a former spelling, `X1:M3`, is.
fn reference_problem(text: &str, form: &str, takes: fn(&Leaf<'_>) -> bool) -> Option<String> {
    match Reference::parse(text) {
        Ok((_, leaf)) if takes(&leaf) => None,
        Ok(_) => Some(form.to_string()),
        Err(refusal) => Some(format!("{form}; {refusal}")),
    }
}

/// Whether `text`, a reference, is of a placed block: a path before its
/// leaf.
fn placed(text: &str) -> bool {
    !Reference::split(text).path.is_empty()
}

/// What a matched group is, as the checks name it.
const GROUP: &str = r#"isn't a matched group as the check names it, its members joined by "+", "M1+M2", after a placed block's path, "X1/M1+M2""#;

/// What is wrong with `group` as a matched group's name, or `None`: its
/// members joined by "+", after a placed block's path, "M1+M2",
/// "X1/M1+M2".
fn group_problem(group: &str) -> Option<String> {
    reference_problem(group, GROUP, |leaf| matches!(leaf, Leaf::Group(_)))
}

/// `item` split into a matched group and a rule, as the matching and the
/// symmetry checks name them; or why it isn't one, the group's problem
/// where the group is of no form, and none where `item` has no rule.
fn split_group_and_rule(item: &str) -> Result<(&str, &str), Option<String>> {
    let Some((group, rule)) = item.rsplit_once(": ") else {
        return Err(None);
    };
    if rule.is_empty() || rule != py_trim(rule) {
        return Err(None);
    }
    if let Some(problem) = group_problem(group) {
        return Err(Some(format!("{group} {problem}")));
    }
    Ok((group, rule))
}

/// `what`, the form that an item isn't, and why where the group says.
fn not_of(what: &str, why: Option<String>) -> String {
    match why {
        None => what.to_string(),
        Some(why) => format!("{what}: {why}"),
    }
}

/// What is wrong with `item` as a group and a rule of `check`, or `None`.
fn group_and_rule(item: &str, check: &str, example: &str) -> Option<String> {
    let (group, rule) = match split_group_and_rule(item) {
        Ok(found) => found,
        Err(why) => {
            return Some(not_of(
                &format!(
                    r#"isn't a matched group and a rule, as the check names them, "{example}""#
                ),
                why,
            ));
        }
    };
    if !match_properties::is_word(rule) {
        return Some(unknown_rule(group, rule, check));
    }
    routed(group, rule, check).map(|route| format!("lists `{rule}`, {route}"))
}

/// Where `rule` of `group`'s, a property's word, is listed where `check`
/// doesn't hold it: the drops are a check of their own, the coupling the
/// symmetry check's, and a geometric rule the matching check's; a placed
/// block's group's drops and coupling are listed by its own block, as neither
/// `drops` nor `symmetry` takes a placed group; or `None` where `check` holds
/// it.
fn routed(group: &str, rule: &str, check: &str) -> Option<String> {
    let (what, listed) = if rule == DROPS {
        (
            "the drops, a check of their own",
            format!("list the group, {group}, under drops"),
        )
    } else if rule == COUPLING && check == "matching" {
        (
            "which the symmetry check compares",
            "list it under symmetry".to_string(),
        )
    } else if check == "symmetry" && match_properties::is_geometric(rule) {
        return Some(
            "a geometric rule, which the matching test measures: list it under matching"
                .to_string(),
        );
    } else {
        return None;
    };
    if placed(group) {
        return Some(format!("{what}, and {group} {PLACED}"));
    }
    Some(format!("{what}: {listed}"))
}

/// Why `rule` of `group`'s, which is no property's word, is refused: a
/// report's former name for one, or another spelling of one, each of which
/// names the word and then where it is listed, as a word's item would be
/// (`routed`, and a placed block's group under symmetry); else what the
/// check's rules are.
fn unknown_rule(group: &str, rule: &str, check: &str) -> String {
    let meant = if let Some(word) = match_properties::former(rule) {
        let report = if match_properties::is_geometric(word) {
            "matching"
        } else {
            "symmetry"
        };
        Some((
            word,
            format!("names `{rule}`, which is the {report} report's former name for `{word}`"),
        ))
    } else {
        match_properties::spelt(rule).map(|word| {
            (
                word,
                format!(
                    "names `{rule}`, which is no rule's name: a rule is named by its intent's \
                     word, `{word}`"
                ),
            )
        })
    };
    if let Some((word, named)) = meant {
        if let Some(route) = routed(group, word, check) {
            return format!("{named}, {route}");
        }
        if check == "symmetry" && placed(group) {
            return format!("{named}, and {group} {PLACED}");
        }
        return format!(r#"{named}: list "{group}: {word}""#);
    }
    let words: Vec<&str> = if check == "matching" {
        match_properties::GEOMETRY.iter().map(|n| n.word).collect()
    } else {
        vec![COUPLING]
    };
    format!(
        "names `{rule}`, which is no rule of the {check} check's: a rule is named by its \
         intent's word, {}",
        words.join(", ")
    )
}

/// What is wrong with `item` as a matching test's shortfall, or `None`.
fn matching_item(item: &str) -> Option<String> {
    group_and_rule(item, "matching", "M1+M2: end_dummies")
}

/// What is wrong with `text` as a node of a parasitic's words, or `None`:
/// a net by its reference, `vss`, `M1.d`, `X1/X3/n`, or the substrate's
/// node.
fn parasitic_node(text: &str) -> Option<String> {
    if text == SUBSTRATE {
        return None;
    }
    match Reference::parse(text) {
        Ok((_, leaf)) if is_net(&leaf) => None,
        Ok(_) => Some(format!("{text} is no net")),
        Err(refusal) => Some(refusal.to_string()),
    }
}

/// What is wrong with `text` as a terminal of a resistance's words, or
/// `None`: "the pin", or each device's pin that its card may be, " or "
/// between them, `M1.d or M2.d`.
fn parasitic_terminal(text: &str) -> Option<String> {
    if text == "the pin" {
        return None;
    }
    text.split(" or ")
        .find_map(|one| match Reference::parse(one) {
            Ok((_, Leaf::Pin(_))) => None,
            Ok(_) => Some(format!("{one} is no device's pin")),
            Err(refusal) => Some(refusal.to_string()),
        })
}

/// `words` less the count of paths that number differently, " (2 paths)".
fn without_paths(words: &str) -> &str {
    words
        .strip_suffix(" paths)")
        .and_then(|rest| rest.rsplit_once(" ("))
        .filter(|(_, count)| !count.is_empty() && count.bytes().all(|b| b.is_ascii_digit()))
        .map_or(words, |(rest, _)| rest)
}

/// What is wrong with `item` as a parasitic's words, `Some(None)` where
/// they are of its form; `None` where `item` isn't a capacitance's or a
/// resistance's.
fn parasitic_item(item: &str) -> Option<Option<String>> {
    let problem = if let Some(nets) = item.strip_prefix("capacitance between ") {
        match nets.split_once(" and ") {
            Some((a, b)) => parasitic_node(a).or_else(|| parasitic_node(b)),
            None => parasitic_node(nets),
        }
    } else {
        let rest = item.strip_prefix("resistance on ")?;
        match without_paths(rest).split_once(" between ") {
            Some((net, terminals)) => {
                parasitic_node(net).or_else(|| match terminals.split_once(" and ") {
                    Some((a, b)) => parasitic_terminal(a).or_else(|| parasitic_terminal(b)),
                    None => Some("it names no two terminals".to_string()),
                })
            }
            None => Some("it names no net and terminals".to_string()),
        }
    };
    Some(problem.map(|why| format!("{PARASITIC}: {why}")))
}

/// What is wrong with `item` as a matched group alone, its members joined
/// by "+", "M1+M2", which the symmetry test doesn't compare: `Some(None)`
/// where it is one, of two members or more, each once, of the block's own
/// module; `Some(Some(why))` where it is a group's reference of a placed
/// block or with a member twice; and `None` where it is no group's
/// reference.
fn whole_group(item: &str) -> Option<Option<String>> {
    let Ok((path, Leaf::Group(members))) = Reference::parse(item) else {
        return None;
    };
    if !path.is_empty() {
        return Some(Some(PLACED.to_string()));
    }
    let mut seen: Vec<&str> = Vec::new();
    for member in &members {
        if seen.contains(member) {
            return Some(Some(format!(
                "names {member} twice, which a matched group's members, each a device, \
                 never are"
            )));
        }
        seen.push(member);
    }
    Some(None)
}

/// What is wrong with `item` as a symmetry test's shortfall, or `None`: a
/// parasitic's words, each net and terminal a reference; a group and a
/// rule; or a group alone, which the check doesn't compare. A coupling
/// placement, which the report keeps as a diagnostic and no test judges, is
/// no shortfall.
fn symmetry_item(item: &str) -> Option<String> {
    if let Some(problem) = parasitic_item(item) {
        return problem;
    }
    if let Some(problem) = whole_group(item) {
        return problem;
    }
    let group = match split_group_and_rule(item) {
        Ok((group, _)) => group,
        Err(why) => {
            return Some(not_of(
                r#"isn't a parasitic as the report names it, "capacitance between M1.d and vss", a matched group and a rule, "M1+M2: equal_coupling_per_unit", nor a matched group that the check doesn't compare, "M1+M2""#,
                why,
            ));
        }
    };
    let problem = group_and_rule(item, "symmetry", "M1+M2: equal_coupling_per_unit");
    if problem.is_none() && placed(group) {
        return Some(PLACED.to_string());
    }
    problem
}

/// What is wrong with `item` as a rule of DRC's decks, or `None`.
fn rule_item(item: &str) -> Option<String> {
    if item.is_empty() || item != py_trim(item) {
        return Some(
            r#"isn't a rule as the DRC test prints it, its name ("M1.1") or Magic's description, without spaces at its ends"#
                .to_string(),
        );
    }
    None
}

/// What is wrong with `item` as an expectation of the spec, or `None`.
fn expectation_item(item: &str) -> Option<String> {
    let Some((test, label)) = item.split_once(": ") else {
        return Some(
            r#"isn't a test of the spec and an expectation, as the qualification table names its rows: "delay: energy""#
                .to_string(),
        );
    };
    if test.is_empty()
        || test.contains(' ')
        || test.contains(':')
        || label.is_empty()
        || label != py_trim(label)
    {
        return Some(
            r#"isn't a test of the spec and an expectation, as the qualification table names its rows: "delay: energy""#
                .to_string(),
        );
    }
    None
}

/// What is wrong with `item` as a group whose drops fall short, or `None`.
fn drops_item(item: &str) -> Option<String> {
    if let Some(problem) = group_problem(item) {
        return Some(problem);
    }
    if placed(item) {
        return Some(PLACED.to_string());
    }
    None
}

/// What is wrong with `device` as a check names a device, or `None`: a
/// device of the block's own module by its name, "M3", and one of a placed
/// block by the path of its instances and the device, "X1/M3", as a
/// reference names it.
fn device_problem(device: &str) -> Option<String> {
    const DEVICE: &str = r#"isn't a device as the check names it: a device of the block's own module by its name, "M3", and one of a placed block by the path of its instances and the device, "X1/M3" or "X1/X3/M3", not by the flat netlist's name ("XX1.M3")"#;
    reference_problem(
        device,
        DEVICE,
        |leaf| matches!(leaf, Leaf::Identifier(name) if circuit_names::is_name(name)),
    )
}

/// Whether `leaf` names a net: by its identifier, or by the pin that names
/// it.
fn is_net(leaf: &Leaf<'_>) -> bool {
    matches!(leaf, Leaf::Identifier(_) | Leaf::Pin(_))
}

/// What is wrong with `item` as a voltage check's shortfall, or `None`.
fn device_and_quantity(item: &str) -> Option<String> {
    let Some((device, quantity)) = item.rsplit_once(": ") else {
        return Some(format!(
            r#"isn't a device and a quantity, as the check names them, "M3: V_GS", nor a class and its supply, "core: supply", nor a node and a cause, "fn: overshoot"; the quantities are {}, and the causes {}"#,
            VOLTAGE_QUANTITIES.join(", "),
            VOLTAGE_CAUSES.join(", ")
        ));
    };
    if device.is_empty()
        || device != py_trim(device)
        || device.contains(' ')
        || !VOLTAGE_QUANTITIES.contains(&quantity)
    {
        return Some(format!(
            r#"isn't a device and a quantity, as the check names them, "M3: V_GS", nor a class and its supply, "core: supply", nor a node and a cause, "fn: overshoot"; the quantities are {}, and the causes {}"#,
            VOLTAGE_QUANTITIES.join(", "),
            VOLTAGE_CAUSES.join(", ")
        ));
    }
    if let Some(problem) = device_problem(device) {
        return Some(format!("names {device}, which {problem}"));
    }
    None
}

/// What is wrong with `node` as a check names a net, or `None`: a net of
/// the block's own module by its name, "fn", or by the pin that names it,
/// "M1.d", and one inside a placed block by the path of its instances and
/// the net, "X1/mid", as a reference names it.
fn node_problem(node: &str) -> Option<String> {
    const NODE: &str = r#"isn't a node as the check names it: a net of the block's own module by its name, "fn", and one inside a placed block by the path of its instances and the net, "X1/mid" or "X1/X3/mid""#;
    reference_problem(node, NODE, is_net)
}

/// What is wrong with `item` as the voltage check lists a shortfall, or `None`.
fn voltage_item(item: &str) -> Option<String> {
    let Some((node, cause)) = item.rsplit_once(": ") else {
        return Some(format!(
            r#"isn't a node and a cause, "fn: overshoot", as the check lists what a node puts over its figure; the causes are {}"#,
            VOLTAGE_CAUSES.join(", ")
        ));
    };
    if VOLTAGE_CAUSES.contains(&cause) {
        return node_problem(node).map(|problem| format!("names {node}, which {problem}"));
    }
    device_and_quantity(item)
}

/// What is wrong with `item` as a device, or `None`.
fn device_item(item: &str) -> Option<String> {
    device_problem(item)
}

/// Why no block lists an item, a diode that the diode bias check finds.
fn undeclinable(_item: &str) -> Option<String> {
    Some(
        "is a diode that its rule, the PDK's antenna diode's reverse bias, has forward-biased, which no block accepts: keep it reverse-biased, or give the PDK package's estimate of the junction's forward bias a figure of the block's own in an estimate_override entry, with why"
            .to_string(),
    )
}

/// What is wrong with `item` as the guard rings' check's shortfall, or `None`.
fn ring_item(item: &str) -> Option<String> {
    const WRONG: &str = r#"isn't a ring and what falls short, as the check names them, "pair_ring: metal", "pair_ring: left contacts", "pair_ring: top width" or "pair_ring: top room""#;
    let Some((ring, what)) = item.split_once(": ") else {
        return Some(WRONG.to_string());
    };
    if ring.is_empty() || ring.contains(' ') || ring.contains(':') {
        return Some(WRONG.to_string());
    }
    if what == "metal" {
        return None;
    }
    let Some((side, finding)) = what.split_once(' ') else {
        return Some(WRONG.to_string());
    };
    if !RING_SIDES.contains(&side) || !RING_FINDINGS.contains(&finding) {
        return Some(WRONG.to_string());
    }
    None
}

/// What is wrong with `item` as a U of the U-shaped diffusion's, or `None`:
/// the devices on its floor, or its diffusion's nets, of the block's own
/// cell, joined by "+" in order of their names, as a reference names a
/// group's members.
fn u_item(item: &str) -> Option<String> {
    const U: &str = r#"isn't a U as the check names it: the devices on its floor, of the block's own cell, joined by "+" in order of their names, "M7+MD7", or its diffusion's nets, "vss""#;
    if let Some(problem) = reference_problem(item, U, |leaf| {
        is_net(leaf) || matches!(leaf, Leaf::Group(_))
    }) {
        return Some(problem);
    }
    if placed(item) {
        return Some(format!("{U}, of no placed block's path"));
    }
    if let Ok((_, Leaf::Group(names))) = Reference::parse(item)
        && !names.windows(2).all(|pair| pair[0] < pair[1])
    {
        return Some(U.to_string());
    }
    None
}

/// What is wrong with `item` as the hot carrier check's shortfall, or `None`.
fn hot_carrier_item(item: &str) -> Option<String> {
    let Some((device, finding)) = item.rsplit_once(": ") else {
        return Some(format!(
            r#"isn't a device and a finding, as the check names them, "M3: V_DS"; the findings are {}"#,
            HOT_CARRIER_FINDINGS.join(", ")
        ));
    };
    if !HOT_CARRIER_FINDINGS.contains(&finding) {
        return Some(format!(
            r#"isn't a device and a finding, as the check names them, "M3: V_DS"; the findings are {}"#,
            HOT_CARRIER_FINDINGS.join(", ")
        ));
    }
    if let Some(problem) = device_problem(device) {
        return Some(format!("names {device}, which {problem}"));
    }
    None
}

/// What is wrong with `item` as a matched device's cut layer, or `None`.
fn device_and_cut(item: &str) -> Option<String> {
    let Some((device, cut)) = item.rsplit_once(": ") else {
        return Some(
            r#"isn't a device and a cut's layer, as the check names them, "M1: contact""#
                .to_string(),
        );
    };
    if device.is_empty() || device != py_trim(device) || cut.is_empty() || cut.contains(' ') {
        return Some(
            r#"isn't a device and a cut's layer, as the check names them, "M1: contact""#
                .to_string(),
        );
    }
    if let Some(problem) = device_problem(device) {
        return Some(format!("names {device}, which {problem}"));
    }
    None
}

/// What is wrong with `item` as a tap contacts' region, or `None`.
fn region_item(item: &str) -> Option<String> {
    if item == "substrate" {
        return None;
    }
    const FORM: &str = r#"isn't a region as the check names it, "substrate" or an n-well by the first of its devices, "n-well of M7", a placed block's device by the path of its instances and the device, "n-well of X1/M3""#;
    let Some(rest) = item.strip_prefix("n-well of ") else {
        return Some(FORM.to_string());
    };
    if let Some(problem) = device_problem(rest) {
        return Some(format!("{FORM}: {rest} {problem}"));
    }
    None
}

/// What is wrong with `item` as the MOS capacitors' item, or `None`.
fn mos_capacitors_item(item: &str) -> Option<String> {
    if item != "MOS capacitors" {
        return Some(
            r#"isn't the item as the check names it, "MOS capacitors", a block's MOSFETs wired as capacitors together"#
                .to_string(),
        );
    }
    None
}

/// What is wrong with `item` as a net, or `None`: a net of the block's own
/// module by its name, "vdd", or by the pin that names it, "M1.d", and one
/// inside a placed block by the path of its instances and the net,
/// "X1/mid", as a reference names it.
fn net(item: &str) -> Option<String> {
    const NET: &str = r#"isn't a net as the check names it, "vdd", a placed block's other nets by its path, "X1/mid""#;
    reference_problem(item, NET, is_net)
}

/// Item-form validators for every check key in `CHECKS` (`ledare/listing.bzl`).
pub const ITEM_CHECKS: &[(&str, ItemValidator)] = &[
    ("antenna", rule_item),
    ("butted_taps", device_item),
    ("contact_coverage", net_and_layer),
    ("device_sizes", device_item),
    ("diode_bias", undeclinable),
    ("drc", rule_item),
    ("drops", drops_item),
    ("electromigration", net_and_layer),
    ("guard_rings", ring_item),
    ("high_voltage_wells", net),
    ("hot_carriers", hot_carrier_item),
    ("matched_cuts", device_and_cut),
    ("matching", matching_item),
    ("mos_capacitor_area", mos_capacitors_item),
    ("narrow_poly", net),
    ("poly_currents", net),
    ("postlayout", expectation_item),
    ("preferred_resistor_currents", device_item),
    ("redundant_cuts", net_and_layer),
    ("resistor_currents", device_item),
    ("routing_over_resistors", device_item),
    ("source_tap_distance", device_item),
    ("speed_critical_fanout", net),
    ("symmetry", symmetry_item),
    ("tap_contacts", region_item),
    ("tap_distance", device_item),
    ("u_shaped_diffusion", u_item),
    ("voltages", voltage_item),
    ("well_bias", device_item),
];

/// Returns the built-in item-form validator for `check`, if any.
pub fn builtin_item_validator(check: &str) -> Option<ItemValidator> {
    ITEM_CHECKS
        .iter()
        .find_map(|&(key, validator)| (key == check).then_some(validator))
}
