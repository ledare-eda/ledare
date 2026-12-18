// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Shared formatting, parsing, and canonicalization of `symmetry` and `drops`
//! sign-off item strings.
//!
//! Used by the symmetry report producer (`signoff_symmetry`), exceptions
//! validation (`ledare_exceptions`), the symmetry judge (`layout_reading`),
//! and the sign-off table (`signoff_table`) so item syntax and canonical keys
//! cannot drift across crates.

use circuit_references::{Leaf, Reference};

/// The substrate node name as extraction and symmetry reports name it.
pub const SUBSTRATE: &str = "0";

/// The terminal label when a resistance path ends at the block's pin.
pub const THE_PIN: &str = "the pin";

/// Prefix of a capacitance parasitic item string.
pub const CAPACITANCE_PREFIX: &str = "capacitance between ";

/// Prefix of a resistance parasitic item string.
pub const RESISTANCE_PREFIX: &str = "resistance on ";

/// Formats a capacitance parasitic item string:
/// `"capacitance between <a>"` or `"capacitance between <a> and <b>"`.
pub fn format_capacitance<S: AsRef<str>>(nets: &[S]) -> String {
    let joined: Vec<&str> = nets.iter().map(AsRef::as_ref).collect();
    format!("{CAPACITANCE_PREFIX}{}", joined.join(" and "))
}

/// Formats a resistance terminal: `"the pin"` when empty, else pins joined by
/// `" or "`.
pub fn format_resistance_terminal<S: AsRef<str>>(pins: &[S]) -> String {
    if pins.is_empty() {
        THE_PIN.to_string()
    } else {
        pins.iter()
            .map(AsRef::as_ref)
            .collect::<Vec<_>>()
            .join(" or ")
    }
}

/// Formats a resistance parasitic item string:
/// `"resistance on <net> between <a> and <b>"` with an optional
/// `" (<n> paths)"` suffix when mirrored path counts differ.
pub fn format_resistance(net: &str, a: &str, b: &str, paths: Option<usize>) -> String {
    match paths {
        Some(n) => format!("{RESISTANCE_PREFIX}{net} between {a} and {b} ({n} paths)"),
        None => format!("{RESISTANCE_PREFIX}{net} between {a} and {b}"),
    }
}

/// Appends `" (<paths> paths)"` to an already-formatted resistance quantity.
pub fn with_paths(quantity: &str, paths: usize) -> String {
    format!("{quantity} ({paths} paths)")
}

/// Strips a trailing `" (<digits> paths)"` suffix, if present.
pub fn without_paths(words: &str) -> &str {
    words
        .strip_suffix(" paths)")
        .and_then(|rest| rest.rsplit_once(" ("))
        .filter(|(_, count)| !count.is_empty() && count.bytes().all(|b| b.is_ascii_digit()))
        .map_or(words, |(rest, _)| rest)
}

/// Splits a trailing `" (<digits> paths)"` suffix, returning `(head, Some(digits))`
/// or `(words, None)`.
fn split_paths(words: &str) -> (&str, Option<&str>) {
    words
        .strip_suffix(" paths)")
        .and_then(|rest| rest.rsplit_once(" ("))
        .filter(|(_, count)| !count.is_empty() && count.bytes().all(|b| b.is_ascii_digit()))
        .map_or((words, None), |(rest, count)| (rest, Some(count)))
}

/// A parsed terminal of a resistance parasitic item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResistanceTerminal<'a> {
    /// `"the pin"` (block port pin).
    Pin,
    /// One or more device-pin references (`"M1.d"`, `"M1.d or M2.d"`).
    Devices(Vec<&'a str>),
}

impl<'a> ResistanceTerminal<'a> {
    /// Device names (without pin suffixes, preserving instance paths) in order,
    /// each included once per occurrence in `Devices`; empty for `Pin`.
    pub fn device_names(&self) -> Vec<String> {
        match self {
            ResistanceTerminal::Pin => Vec::new(),
            ResistanceTerminal::Devices(pins) => pins
                .iter()
                .filter_map(|one| match Reference::parse(one) {
                    Ok((path, Leaf::Pin(pin))) => Some(circuit_references::join(
                        path.iter().copied().chain([pin.part]),
                    )),
                    _ => None,
                })
                .collect(),
        }
    }
}

/// A parsed symmetry parasitic item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParasiticItem<'a> {
    Capacitance {
        a: &'a str,
        b: Option<&'a str>,
    },
    Resistance {
        net: &'a str,
        a: ResistanceTerminal<'a>,
        b: ResistanceTerminal<'a>,
        paths: Option<&'a str>,
    },
}

/// Why a string with a parasitic prefix (`"capacitance between "` or
/// `"resistance on "`) is malformed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParasiticError {
    NotNet(String),
    NotPin(String),
    InvalidReference(String),
    MissingNetAndTerminals,
    MissingTwoTerminals,
}

fn is_net_leaf(leaf: &Leaf<'_>) -> bool {
    matches!(leaf, Leaf::Identifier(_) | Leaf::Pin(_))
}

fn validate_parasitic_node(text: &str) -> Result<(), ParasiticError> {
    if text == SUBSTRATE {
        return Ok(());
    }
    match Reference::parse(text) {
        Ok((_, leaf)) if is_net_leaf(&leaf) => Ok(()),
        Ok(_) => Err(ParasiticError::NotNet(text.to_string())),
        Err(refusal) => Err(ParasiticError::InvalidReference(refusal.to_string())),
    }
}

/// Parses one terminal side of a resistance parasitic item: `"the pin"`, or
/// one or more device-pin references separated by `" or "`.
pub fn parse_resistance_terminal(text: &str) -> Result<ResistanceTerminal<'_>, ParasiticError> {
    if text == THE_PIN {
        return Ok(ResistanceTerminal::Pin);
    }
    let mut pins = Vec::new();
    for one in text.split(" or ") {
        match Reference::parse(one) {
            Ok((_, Leaf::Pin(_))) => pins.push(one),
            Ok(_) => return Err(ParasiticError::NotPin(one.to_string())),
            Err(refusal) => return Err(ParasiticError::InvalidReference(refusal.to_string())),
        }
    }
    Ok(ResistanceTerminal::Devices(pins))
}

/// Parses a symmetry parasitic string.
///
/// - Returns `None` if `item` starts with neither [`CAPACITANCE_PREFIX`] nor
///   [`RESISTANCE_PREFIX`].
/// - Returns `Some(Ok(parsed))` if valid.
/// - Returns `Some(Err(err))` if prefixed as a parasitic but malformed.
pub fn parse_parasitic(item: &str) -> Option<Result<ParasiticItem<'_>, ParasiticError>> {
    if let Some(nets) = item.strip_prefix(CAPACITANCE_PREFIX) {
        return Some(match nets.split_once(" and ") {
            Some((a, b)) => {
                if let Err(err) = validate_parasitic_node(a) {
                    Err(err)
                } else if let Err(err) = validate_parasitic_node(b) {
                    Err(err)
                } else {
                    Ok(ParasiticItem::Capacitance { a, b: Some(b) })
                }
            }
            None => validate_parasitic_node(nets)
                .map(|()| ParasiticItem::Capacitance { a: nets, b: None }),
        });
    }
    let rest = item.strip_prefix(RESISTANCE_PREFIX)?;
    let (body, paths) = split_paths(rest);
    let Some((net, terminals)) = body.split_once(" between ") else {
        return Some(Err(ParasiticError::MissingNetAndTerminals));
    };
    if let Err(err) = validate_parasitic_node(net) {
        return Some(Err(err));
    }
    let Some((a_raw, b_raw)) = terminals.split_once(" and ") else {
        return Some(Err(ParasiticError::MissingTwoTerminals));
    };
    let a = match parse_resistance_terminal(a_raw) {
        Ok(t) => t,
        Err(err) => return Some(Err(err)),
    };
    let b = match parse_resistance_terminal(b_raw) {
        Ok(t) => t,
        Err(err) => return Some(Err(err)),
    };
    Some(Ok(ParasiticItem::Resistance { net, a, b, paths }))
}

/// Canonicalizes a matched group's reference (`"M2+M1"` -> `"M1+M2"`,
/// `"X1/M2+M1"` -> `"X1/M1+M2"`), ordering members with
/// `circuit_names::in_order`.
pub fn canonical_group_name(name: &str) -> String {
    let reference = Reference::split(name);
    let members: Vec<&str> = reference.leaf.split(circuit_references::MEMBERS).collect();
    let joined = circuit_references::group(circuit_names::in_order(&members));
    let path = circuit_references::join(&reference.path);
    if path.is_empty() {
        joined
    } else {
        circuit_references::join([path.as_str(), joined.as_str()])
    }
}

/// Whether `item` is a bare matched-group reference (`"M1+M2"` or `"X1/M1+M2"`).
pub fn is_group_ref(item: &str) -> bool {
    matches!(Reference::parse(item), Ok((_, Leaf::Group(_))))
}

/// Splits a `"<group>: <rule>"` item into `(canonical_group, rule)`, or `None`
/// when `item` has no `": "` or its left-hand side is empty or contains spaces.
pub fn split_group_rule(item: &str) -> Option<(String, &str)> {
    let (group, rule) = item.rsplit_once(": ")?;
    if group.is_empty() || group.contains(' ') {
        return None;
    }
    Some((canonical_group_name(group), rule))
}

/// Classification of a `symmetry` listing item for judging and table matching.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SymmetryListingItem<'a> {
    Parasitic(&'a str),
    WholeGroup {
        canonical_group: String,
    },
    GroupRule {
        canonical_group: String,
        rule: &'a str,
    },
}

/// Classifies a `symmetry` listing item into a group+rule, a bare group, or a
/// parasitic item.
pub fn classify_symmetry_item(item: &str) -> SymmetryListingItem<'_> {
    if let Some((canonical_group, rule)) = split_group_rule(item) {
        return SymmetryListingItem::GroupRule {
            canonical_group,
            rule,
        };
    }
    if is_group_ref(item) {
        return SymmetryListingItem::WholeGroup {
            canonical_group: canonical_group_name(item),
        };
    }
    SymmetryListingItem::Parasitic(item)
}

/// Canonical report key for a `symmetry` or `drops` listing item so any order
/// of group members maps to one key (`"M2+M1"` -> `"M1+M2"`,
/// `"M2+M1: equal_coupling_per_unit"` -> `"M1+M2: equal_coupling_per_unit"`).
pub fn canonical_symmetry_key(item: &str, drops: bool) -> String {
    if drops {
        return canonical_group_name(item);
    }
    match classify_symmetry_item(item) {
        SymmetryListingItem::GroupRule {
            canonical_group,
            rule,
        } => format!("{canonical_group}: {rule}"),
        SymmetryListingItem::WholeGroup { canonical_group } => canonical_group,
        SymmetryListingItem::Parasitic(raw) => raw.to_string(),
    }
}
