// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Shared item-string vocabularies, formatters, and parsers for Ledare's
//! built-in sign-off checks (outside `symmetry_items`).
//!
//! Producers (`signoff_cells`, `signoff_voltages`, `signoff_hot_carriers`,
//! `tap_contacts`, `redundant_cuts`, `mos_capacitors`), exceptions validation
//! (`ledare_exceptions`), check judges (`voltages_reading`,
//! `hot_carriers_reading`, `electromigration_reading`, `matching_reading`),
//! and the sign-off table (`signoff_table`) all share these definitions so
//! item grammar and finding vocabularies cannot drift.

/// Characters that Python's `str.strip()` trims (Unicode whitespace plus ASCII
/// separators `\x1c`..=`\x1f`).
pub fn is_py_whitespace(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '\x1c'..='\x1f')
}

/// Trims leading and trailing whitespace matching Python's `str.strip()`.
pub fn py_trim(s: &str) -> &str {
    s.trim_matches(is_py_whitespace)
}

// ---------------------------------------------------------------------------
// Paired `<left>: <right>` shapes
// ---------------------------------------------------------------------------

/// Formats a net-and-layer item (`contact_coverage`, `electromigration`,
/// `redundant_cuts`): `"vdd: m3"`.
pub fn format_net_layer(net: &str, layer: &str) -> String {
    format!("{net}: {layer}")
}

/// Splits a net-and-layer item (`"vdd: m3"`), checking that the net is
/// non-empty and trimmed and the layer is non-empty without spaces.
pub fn split_net_layer(item: &str) -> Option<(&str, &str)> {
    let (net, layer) = item.rsplit_once(": ")?;
    if net.is_empty() || net != py_trim(net) || layer.is_empty() || layer.contains(' ') {
        return None;
    }
    Some((net, layer))
}

/// Formats a matched device-and-cut-layer item (`matched_cuts`):
/// `"M1: contact"`.
pub fn format_device_cut(device: &str, cut: &str) -> String {
    format!("{device}: {cut}")
}

/// Splits a matched device-and-cut-layer item (`"M1: contact"`), checking
/// structural framing (callers validate `device` as a device reference).
pub fn split_device_cut(item: &str) -> Option<(&str, &str)> {
    let (device, cut) = item.rsplit_once(": ")?;
    if device.is_empty() || device != py_trim(device) || cut.is_empty() || cut.contains(' ') {
        return None;
    }
    Some((device, cut))
}

/// Formats a matched group-and-rule item (`matching`, `symmetry`):
/// `"M1+M2: end_dummies"`.
pub fn format_group_rule(group: &str, rule: &str) -> String {
    format!("{group}: {rule}")
}

/// Splits a matched group-and-rule item (`"M1+M2: end_dummies"`), checking
/// that the rule is non-empty and trimmed (callers validate `group` and
/// `rule`).
pub fn split_group_rule(item: &str) -> Option<(&str, &str)> {
    let (group, rule) = item.rsplit_once(": ")?;
    if rule.is_empty() || rule != py_trim(rule) {
        return None;
    }
    Some((group, rule))
}

/// Formats a spec expectation item (`postlayout`): `"delay: energy"`.
pub fn format_expectation(test: &str, label: &str) -> String {
    format!("{test}: {label}")
}

/// Splits a spec expectation item (`"delay: energy"`) on its separator without
/// validating `test` or `label` (used by table readers that tolerate arbitrary
/// labels in synthetic fixtures).
pub fn split_expectation_raw(item: &str) -> Option<(&str, &str)> {
    item.split_once(": ")
}

/// Splits a spec expectation item (`"delay: energy"`), checking that `test`
/// is non-empty without spaces or colons and `label` is non-empty and trimmed.
pub fn split_expectation(item: &str) -> Option<(&str, &str)> {
    let (test, label) = split_expectation_raw(item)?;
    if test.is_empty()
        || test.contains(' ')
        || test.contains(':')
        || label.is_empty()
        || label != py_trim(label)
    {
        return None;
    }
    Some((test, label))
}

// ---------------------------------------------------------------------------
// Voltages (`voltages`)
// ---------------------------------------------------------------------------

/// Supply-bound quantity name for a device class (`"core: supply"`).
pub const VOLTAGE_SUPPLY: &str = "supply";

/// All quantities that the `voltages` check holds a device or device class to.
pub const VOLTAGE_QUANTITIES: &[&str] = &[
    "V_GS",
    "V_GD",
    "V_GB",
    "V_DS",
    "forward V_SB",
    "forward V_DB",
    "reverse V_SB",
    "reverse V_DB",
    "V_AB",
    "V_AC",
    VOLTAGE_SUPPLY,
];

/// Node-cause vocabulary for `voltages` (`"<node>: <cause>"`).
pub const VOLTAGE_CAUSE_NMOS_FORWARD_BIAS: &str = "NMOS forward bias";
pub const VOLTAGE_CAUSE_PMOS_FORWARD_BIAS: &str = "PMOS forward bias";
pub const VOLTAGE_CAUSE_OVERSHOOT: &str = "overshoot";

/// All causes by which a node's entry bounds a voltage shortfall.
pub const VOLTAGE_CAUSES: [&str; 3] = [
    VOLTAGE_CAUSE_NMOS_FORWARD_BIAS,
    VOLTAGE_CAUSE_PMOS_FORWARD_BIAS,
    VOLTAGE_CAUSE_OVERSHOOT,
];

/// Formats a device-and-quantity or class-and-supply voltage item:
/// `"M3: V_GS"`, `"D1: V_AC"`, `"core: supply"`.
pub fn format_voltage_item(name: &str, quantity: &str) -> String {
    format!("{name}: {quantity}")
}

/// Formats a node-and-cause voltage item: `"fn: overshoot"`.
pub fn format_voltage_node_cause(node: &str, cause: &str) -> String {
    format!("{node}: {cause}")
}

/// Splits a node-and-cause voltage item (`"fn: overshoot"`) when its suffix
/// is in [`VOLTAGE_CAUSES`].
pub fn split_voltage_node_cause(item: &str) -> Option<(&str, &str)> {
    let (node, cause) = item.rsplit_once(": ")?;
    VOLTAGE_CAUSES.contains(&cause).then_some((node, cause))
}

/// Splits a device-and-quantity or class-and-supply voltage item when its
/// suffix is in [`VOLTAGE_QUANTITIES`] and the subject has no spaces and is
/// trimmed (callers validate `device` as a device/class reference).
pub fn split_voltage_quantity(item: &str) -> Option<(&str, &str)> {
    let (device, quantity) = item.rsplit_once(": ")?;
    if device.is_empty()
        || device != py_trim(device)
        || device.contains(' ')
        || !VOLTAGE_QUANTITIES.contains(&quantity)
    {
        return None;
    }
    Some((device, quantity))
}

// ---------------------------------------------------------------------------
// Hot carriers (`hot_carriers`)
// ---------------------------------------------------------------------------

/// Hot-carrier finding names appended after a device (`"M3: V_DS"`).
pub const HOT_CARRIER_DRAIN: &str = "V_DS";
pub const HOT_CARRIER_BIDIRECTIONAL: &str = "bidirectional";
pub const HOT_CARRIER_AGING_CRITICAL: &str = "aging-critical";

/// All finding names for `hot_carriers`.
pub const HOT_CARRIER_FINDINGS: [&str; 3] = [
    HOT_CARRIER_DRAIN,
    HOT_CARRIER_BIDIRECTIONAL,
    HOT_CARRIER_AGING_CRITICAL,
];

/// Formats a hot-carrier item: `"M3: V_DS"`, `"M3: bidirectional"`,
/// `"M3: aging-critical"`.
pub fn format_hot_carrier_item(device: &str, finding: &str) -> String {
    format!("{device}: {finding}")
}

/// Splits a hot-carrier item when its suffix is in [`HOT_CARRIER_FINDINGS`]
/// (callers validate `device` as a device reference).
pub fn split_hot_carrier_item(item: &str) -> Option<(&str, &str)> {
    let (device, finding) = item.rsplit_once(": ")?;
    HOT_CARRIER_FINDINGS
        .contains(&finding)
        .then_some((device, finding))
}

// ---------------------------------------------------------------------------
// Guard rings (`guard_rings`)
// ---------------------------------------------------------------------------

/// Guard-ring metal closure finding (`"<ring>: metal"`).
pub const RING_METAL: &str = "metal";

/// Guard-ring side-specific findings (`"<ring>: <side> <finding>"`).
pub const RING_CONTACTS: &str = "contacts";
pub const RING_ROOM: &str = "room";
pub const RING_WIDTH: &str = "width";

/// Valid sides of a guard ring.
pub const RING_SIDES: [&str; 4] = ["top", "bottom", "left", "right"];

/// Valid side-specific findings of a guard ring.
pub const RING_FINDINGS: [&str; 3] = [RING_CONTACTS, RING_ROOM, RING_WIDTH];

/// Formats a guard-ring metal finding: `"pair_ring: metal"`.
pub fn format_ring_metal(ring: &str) -> String {
    format!("{ring}: {RING_METAL}")
}

/// Formats a guard-ring side finding: `"pair_ring: left contacts"`.
pub fn format_ring_side_finding(ring: &str, side: &str, finding: &str) -> String {
    format!("{ring}: {side} {finding}")
}

/// A parsed `guard_rings` item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingItem<'a> {
    Metal {
        ring: &'a str,
    },
    SideFinding {
        ring: &'a str,
        side: &'a str,
        finding: &'a str,
    },
}

/// Parses a `guard_rings` item (`"<ring>: metal"` or
/// `"<ring>: <side> <finding>"`).
pub fn parse_ring_item(item: &str) -> Option<RingItem<'_>> {
    let (ring, what) = item.split_once(": ")?;
    if ring.is_empty() || ring.contains(' ') || ring.contains(':') {
        return None;
    }
    if what == RING_METAL {
        return Some(RingItem::Metal { ring });
    }
    let (side, finding) = what.split_once(' ')?;
    if !RING_SIDES.contains(&side) || !RING_FINDINGS.contains(&finding) {
        return None;
    }
    Some(RingItem::SideFinding {
        ring,
        side,
        finding,
    })
}

// ---------------------------------------------------------------------------
// Tap contacts (`tap_contacts`)
// ---------------------------------------------------------------------------

/// Tap-contacts substrate region item.
pub const TAP_SUBSTRATE: &str = "substrate";

/// Tap-contacts n-well region prefix (`"n-well of M7"`, `"n-well of M7 (1 of 2)"`).
pub const TAP_N_WELL_PREFIX: &str = "n-well of ";

/// Formats an n-well region item for `tap_contacts`.
///
/// Pass `ordinal = Some((index, count))` (1-based, `count > 1`) when multiple
/// disjoint n-wells share the same first device.
pub fn format_tap_n_well(first_device: &str, ordinal: Option<(usize, usize)>) -> String {
    match ordinal {
        Some((index, count)) => format!("{TAP_N_WELL_PREFIX}{first_device} ({index} of {count})"),
        None => format!("{TAP_N_WELL_PREFIX}{first_device}"),
    }
}

/// A parsed `tap_contacts` region item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TapRegionItem<'a> {
    Substrate,
    NWell {
        device: &'a str,
        ordinal: Option<(usize, usize)>,
    },
}

fn parse_positive_canonical(text: &str) -> Option<usize> {
    if text.is_empty() || text.starts_with('0') || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<usize>().ok()
}

/// Parses a `tap_contacts` region item (`"substrate"`, `"n-well of M7"`, or
/// `"n-well of M7 (1 of 2)"`).
///
/// For `NWell`, callers still validate `device` as a device reference. Any
/// malformed disambiguation suffix (such as `"(1 of 1)"`, `"(0 of 2)"`, or
/// `"(3 of 2)"`) is left attached to `device` so reference validation rejects it.
pub fn parse_tap_region_item(item: &str) -> Option<TapRegionItem<'_>> {
    if item == TAP_SUBSTRATE {
        return Some(TapRegionItem::Substrate);
    }
    let rest = item.strip_prefix(TAP_N_WELL_PREFIX)?;
    if let Some(without_close) = rest.strip_suffix(')')
        && let Some((head, inside)) = without_close.rsplit_once(" (")
        && let Some((index_str, count_str)) = inside.split_once(" of ")
        && let (Some(index), Some(count)) = (
            parse_positive_canonical(index_str),
            parse_positive_canonical(count_str),
        )
        && count >= 2
        && index <= count
    {
        return Some(TapRegionItem::NWell {
            device: head,
            ordinal: Some((index, count)),
        });
    }
    Some(TapRegionItem::NWell {
        device: rest,
        ordinal: None,
    })
}

// ---------------------------------------------------------------------------
// MOS capacitors (`mos_capacitor_area`)
// ---------------------------------------------------------------------------

/// The single item name emitted by `mos_capacitor_area`.
pub const MOS_CAPACITORS_ITEM: &str = "MOS capacitors";
