// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Parsing ngspice's captured operating-point device listing (`show` after
//! `set show_exact`) and converting it to `ledare.sim.Devices` via the
//! request's `ListedDevice` table (`proposals/done/pdk_packages.md`, "The
//! session's result").
//!
//! Parsing matches `ledare/sim/op_point.rs`'s `devices`, keeping its exact
//! block grammar, `"no operating point"` handling, `?????????` unset-value
//! rule, and error messages, with one intentional tightening: each block must
//! begin with a single non-empty `device` row before any `model` or quantity
//! row (and at most one `model` row). Empirically verified against pinned
//! `//third_party/ngspice` (ngspice-47): wide listings wrap at 3 devices per
//! block with a blank line and a fresh block header before every chunk, never
//! emitting two `device` rows inside one block, so refusing a second `device`
//! row catches malformed listings instead of silently overwriting earlier
//! device names.

use std::collections::{BTreeMap, BTreeSet};

use request_rust_proto::ledare::toolbox::ngspice::ListedDevice;
use result_rust_proto::ledare::sim::{Device, DeviceValue, Devices};

use crate::ConvertError;

/// What a capture's listing holds when the operating-point solve failed.
pub const NO_LISTING: &str = "no operating point";

/// A device parsed from ngspice's `show` text before table lookup.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedDevice {
    pub name: String,
    pub kind: String,
    pub model: Option<String>,
    pub values: Vec<(String, Option<f64>)>,
}

/// Whether `word` is one of Ledare's `Device.device_class` words
/// (`result.proto`).
#[must_use]
pub fn is_device_class(word: &str) -> bool {
    matches!(
        word,
        "mosfet" | "resistor" | "capacitor" | "diode" | "source" | "other"
    )
}

/// Parses ngspice's `show` listing text after `set show_exact`.
///
/// Returns `Ok(None)` when the listing holds [`NO_LISTING`] (`"no operating
/// point"`), and `Ok(Some(devices))` otherwise (an empty listing yields an
/// empty `Vec`).
///
/// # Errors
///
/// Returns [`ConvertError`] with the 1-based line number on malformed block
/// headers, column count mismatches, non-numeric quantity values (other than
/// all-`?`), or blocks without a `device` row.
pub fn parse_listing(text: &str) -> Result<Option<Vec<ParsedDevice>>, ConvertError> {
    if text.trim() == NO_LISTING {
        return Ok(None);
    }
    let lines: Vec<&str> = text.lines().collect();
    let refused = |at: usize, why: &str| {
        ConvertError(format!(
            "line {}: {why}: {:?}",
            at + 1,
            lines.get(at).copied().unwrap_or("")
        ))
    };
    let mut found = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        if lines[at].trim().is_empty() {
            at += 1;
            continue;
        }
        let header = lines[at];
        let kind = header
            .strip_prefix(' ')
            .and_then(|rest| rest.split_once(':'))
            .map(|(kind, _)| kind.trim())
            .filter(|kind| !kind.is_empty() && !kind.contains(' '))
            .ok_or_else(|| refused(at, "not a block's header"))?;
        at += 1;
        let mut names: Vec<String> = Vec::new();
        let mut models: Option<Vec<String>> = None;
        let mut rows: Vec<(String, Vec<Option<f64>>)> = Vec::new();
        while at < lines.len() && !lines[at].trim().is_empty() {
            let words: Vec<&str> = lines[at].split_whitespace().collect();
            let (name, given) = words
                .split_first()
                .ok_or_else(|| refused(at, "an empty row"))?;
            match *name {
                "device" => {
                    if !names.is_empty() {
                        return Err(refused(at, "a second device row in a block"));
                    }
                    if given.is_empty() {
                        return Err(refused(at, "a device row of no device"));
                    }
                    if models.is_some() || !rows.is_empty() {
                        return Err(refused(at, "device row after model or quantity rows"));
                    }
                    names = given.iter().map(|w| (*w).to_string()).collect();
                }
                "model" => {
                    if names.is_empty() {
                        return Err(refused(at, "model row before device row"));
                    }
                    if models.is_some() {
                        return Err(refused(at, "a second model row in a block"));
                    }
                    if given.len() != names.len() {
                        return Err(refused(at, "not a value of each of the block's devices"));
                    }
                    models = Some(given.iter().map(|w| (*w).to_string()).collect());
                }
                quantity => {
                    if names.is_empty() {
                        return Err(refused(at, "quantity row before device row"));
                    }
                    if given.len() != names.len() {
                        return Err(refused(at, "not a value of each of the block's devices"));
                    }
                    let values = given
                        .iter()
                        .map(|w| {
                            if w.chars().all(|c| c == '?') {
                                Ok(None)
                            } else {
                                w.parse::<f64>()
                                    .map(Some)
                                    .map_err(|_| refused(at, &format!("{w} is no number")))
                            }
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    rows.push((quantity.to_string(), values));
                }
            }
            at += 1;
        }
        if names.is_empty() {
            return Err(refused(at.saturating_sub(1), "a block of no device"));
        }
        for (column, name) in names.iter().enumerate() {
            found.push(ParsedDevice {
                name: name.clone(),
                kind: kind.to_string(),
                model: models.as_ref().map(|m| m[column].clone()),
                values: rows
                    .iter()
                    .map(|(quantity, values)| (quantity.clone(), values[column]))
                    .collect(),
            });
        }
    }
    Ok(Some(found))
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ListedEntry {
    card: Vec<String>,
    piece: String,
    device_class: String,
}

/// A validated lookup table of `ListedDevice` entries from a `SessionRequest`,
/// enforcing a strict bijection between lower-case ngspice device names and
/// `(card, piece)` identities.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceTable {
    by_ngspice: BTreeMap<String, ListedEntry>,
}

impl DeviceTable {
    /// Validates `listed` and builds a lookup map from lower-case ngspice
    /// device name to `(card, piece, device_class)`.
    ///
    /// # Errors
    ///
    /// Returns [`ConvertError`] if any entry has an empty or non-lower-case
    /// ngspice name, an empty card path or empty component, an unknown
    /// `device_class`, or repeats an ngspice name or `(card, piece)` identity.
    pub fn from_proto(listed: &[ListedDevice]) -> Result<Self, ConvertError> {
        let mut by_ngspice = BTreeMap::new();
        let mut seen_identities: BTreeSet<(Vec<String>, String)> = BTreeSet::new();
        for (index, item) in listed.iter().enumerate() {
            if item.ngspice.is_empty() {
                return Err(ConvertError(format!(
                    "listed device {index} has an empty ngspice name"
                )));
            }
            if item.ngspice.to_ascii_lowercase() != item.ngspice {
                return Err(ConvertError(format!(
                    "listed device {:?}: ngspice name must be lower case",
                    item.ngspice
                )));
            }
            if item.card.is_empty() || item.card.iter().any(String::is_empty) {
                return Err(ConvertError(format!(
                    "listed device {:?}: card path must be non-empty without empty components",
                    item.ngspice
                )));
            }
            if !is_device_class(&item.device_class) {
                return Err(ConvertError(format!(
                    "listed device {:?}: unknown device_class {:?}",
                    item.ngspice, item.device_class
                )));
            }
            if !seen_identities.insert((item.card.clone(), item.piece.clone())) {
                return Err(ConvertError(format!(
                    "listed device {:?}: duplicate (card, piece) identity ({:?}, {:?})",
                    item.ngspice, item.card, item.piece
                )));
            }
            let entry = ListedEntry {
                card: item.card.clone(),
                piece: item.piece.clone(),
                device_class: item.device_class.clone(),
            };
            if by_ngspice.insert(item.ngspice.clone(), entry).is_some() {
                return Err(ConvertError(format!(
                    "duplicate listed device ngspice name {:?}",
                    item.ngspice
                )));
            }
        }
        Ok(Self { by_ngspice })
    }

    /// Converts one captured operating point's `show` listing `text` into
    /// `ledare.sim.Devices` named `name`.
    ///
    /// # Errors
    ///
    /// Returns [`ConvertError`] if `text` is malformed or contains a device
    /// absent from the request's `ListedDevice` table.
    pub fn convert(&self, name: &str, text: &str) -> Result<Devices, ConvertError> {
        let Some(parsed) = parse_listing(text)? else {
            return Ok(Devices {
                name: name.to_string(),
                solved: false,
                devices: Vec::new(),
                ..Default::default()
            });
        };
        let mut devices = Vec::with_capacity(parsed.len());
        for item in parsed {
            let lower = item.name.to_ascii_lowercase();
            let entry = self.by_ngspice.get(&lower).ok_or_else(|| {
                ConvertError(format!(
                    "listing {name:?}: device {:?} is not in the request's listed devices",
                    item.name
                ))
            })?;
            let values = item
                .values
                .into_iter()
                .map(|(quantity, value)| DeviceValue {
                    quantity,
                    value,
                    ..Default::default()
                })
                .collect();
            devices.push(Device {
                card: entry.card.clone(),
                piece: entry.piece.clone(),
                device_class: entry.device_class.clone(),
                kind: item.kind,
                model: item.model.unwrap_or_default(),
                values,
                ..Default::default()
            });
        }
        Ok(Devices {
            name: name.to_string(),
            solved: true,
            devices,
            ..Default::default()
        })
    }
}

/// Validates `listed` and converts `text` into `ledare.sim.Devices` named
/// `name`.
///
/// # Errors
///
/// Returns [`ConvertError`] if `listed` is invalid, `text` is malformed, or a
/// listed device is absent from `listed`.
pub fn convert_listing(
    name: &str,
    text: &str,
    listed: &[ListedDevice],
) -> Result<Devices, ConvertError> {
    DeviceTable::from_proto(listed)?.convert(name, text)
}
