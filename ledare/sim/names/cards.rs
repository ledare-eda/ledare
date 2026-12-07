// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The card-component rule with neighbours' letters, cell-device path
//! expansion, and the crate's view of a module's typed body of cards,
//! circuit.proto's `Cards` (proposals/done/pdk_packages.md, "Ledare's names").

use std::collections::{HashMap, HashSet};

use circuit_rust_proto::ledare::Cards;
use circuit_rust_proto::ledare::cards::{self, card};

use crate::identity::NameError;

/// A module's typed body of cards, as the crate reads circuit.proto's
/// `Cards` (`of`): each card keeps its own name (`DD1`, `Ckeep`, `X0`), its
/// element, its cell or value, its nets and its parameters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardBody {
    pub cards: Vec<Card>,
}

impl CardBody {
    /// The body of `cards`, a module's typed body of cards, each card of
    /// its element.
    ///
    /// # Errors
    ///
    /// The words of a card of no element, or of an ideal resistor or
    /// capacitor of other than two nets, which no deck writes (the deck
    /// compiler's body.rs refuses each), rather than a body without it.
    pub fn of(cards: &Cards) -> Result<Self, String> {
        let mut found = Vec::with_capacity(cards.cards.len());
        for card in &cards.cards {
            let refused =
                |why: &str| format!("card {}: {why}", ledare_literals::quoted(&card.name));
            let element = match card.element.as_ref() {
                None => return Err(refused("has no element")),
                Some(card::Element::Device(device)) => CardElement::Device {
                    cell: device.cell.clone(),
                    nets: device.nets.clone(),
                    parameters: (device.parameters.iter())
                        .map(|parameter| CardParameter {
                            name: parameter.name.clone(),
                            value: parameter.value.clone(),
                        })
                        .collect(),
                },
                Some(card::Element::Resistor(ideal) | card::Element::Capacitor(ideal)) => {
                    let Ok([a, b]) = <[String; 2]>::try_from(ideal.nets.clone()) else {
                        return Err(refused(
                            "is an ideal resistor or capacitor of other than two nets",
                        ));
                    };
                    let value = ideal.value.clone();
                    if matches!(card.element, Some(card::Element::Resistor(_))) {
                        CardElement::Resistor {
                            nets: [a, b],
                            value,
                        }
                    } else {
                        CardElement::Capacitor {
                            nets: [a, b],
                            value,
                        }
                    }
                }
            };
            found.push(Card {
                name: card.name.clone(),
                element,
            });
        }
        Ok(CardBody { cards: found })
    }

    /// The circuit's message of the body, circuit.proto's `Cards`, which
    /// `of` reads back as it is.
    #[must_use]
    pub fn typed(&self) -> Cards {
        let ideal = |nets: &[String; 2], value: &str| {
            Box::new(cards::Ideal {
                nets: nets.to_vec(),
                value: value.to_string(),
                ..Default::default()
            })
        };
        Cards {
            cards: (self.cards.iter())
                .map(|found| cards::Card {
                    name: found.name.clone(),
                    element: Some(match &found.element {
                        CardElement::Device {
                            cell,
                            nets,
                            parameters,
                        } => card::Element::Device(Box::new(cards::Device {
                            cell: cell.clone(),
                            nets: nets.clone(),
                            parameters: (parameters.iter())
                                .map(|parameter| cards::Parameter {
                                    name: parameter.name.clone(),
                                    value: parameter.value.clone(),
                                    ..Default::default()
                                })
                                .collect(),
                            ..Default::default()
                        })),
                        CardElement::Resistor { nets, value } => {
                            card::Element::Resistor(ideal(nets, value))
                        }
                        CardElement::Capacitor { nets, value } => {
                            card::Element::Capacitor(ideal(nets, value))
                        }
                    }),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    /// The subcircuit's ports and every card's nets, reading no PDK
    /// vocabulary.
    #[must_use]
    pub fn nodes<'a>(&self, ports: impl IntoIterator<Item = &'a str>) -> HashSet<String> {
        let mut found: HashSet<String> = ports.into_iter().map(str::to_string).collect();
        for card in &self.cards {
            for net in card.nets() {
                found.insert(net.clone());
            }
        }
        found
    }
}

/// One card of a [`CardBody`], keeping its own SPICE card name (`DD1`,
/// `Ckeep`, `X0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub name: String,
    pub element: CardElement,
}

impl Card {
    /// Builds a device card (subcircuit `X` or model `D` card).
    #[must_use]
    pub fn device(
        name: impl Into<String>,
        cell: impl Into<String>,
        nets: impl IntoIterator<Item = impl Into<String>>,
        parameters: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>,
    ) -> Self {
        Self {
            name: name.into(),
            element: CardElement::Device {
                cell: cell.into(),
                nets: nets.into_iter().map(Into::into).collect(),
                parameters: parameters
                    .into_iter()
                    .map(|(k, v)| CardParameter {
                        name: k.into(),
                        value: v.into(),
                    })
                    .collect(),
            },
        }
    }

    /// Builds a parasitic or ideal resistor card (`R`).
    #[must_use]
    pub fn resistor(
        name: impl Into<String>,
        nets: [impl Into<String>; 2],
        value: impl Into<String>,
    ) -> Self {
        let [a, b] = nets;
        Self {
            name: name.into(),
            element: CardElement::Resistor {
                nets: [a.into(), b.into()],
                value: value.into(),
            },
        }
    }

    /// Builds a parasitic or ideal capacitor card (`C`).
    #[must_use]
    pub fn capacitor(
        name: impl Into<String>,
        nets: [impl Into<String>; 2],
        value: impl Into<String>,
    ) -> Self {
        let [a, b] = nets;
        Self {
            name: name.into(),
            element: CardElement::Capacitor {
                nets: [a.into(), b.into()],
                value: value.into(),
            },
        }
    }

    /// The nets connected to this card's terminals, in terminal order.
    #[must_use]
    pub fn nets(&self) -> &[String] {
        match &self.element {
            CardElement::Device { nets, .. } => nets,
            CardElement::Resistor { nets, .. } | CardElement::Capacitor { nets, .. } => nets,
        }
    }
}

/// The typed element of a [`Card`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardElement {
    /// An instance of a cell or model (`X` or `D` card).
    Device {
        cell: String,
        nets: Vec<String>,
        parameters: Vec<CardParameter>,
    },
    /// A two-terminal resistor (`R` card).
    Resistor { nets: [String; 2], value: String },
    /// A two-terminal capacitor (`C` card).
    Capacitor { nets: [String; 2], value: String },
}

/// A name-value parameter on a [`CardElement::Device`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardParameter {
    pub name: String,
    pub value: String,
}

/// Whether `name` is strictly `[A-Za-z_][A-Za-z0-9_]*` (ASCII only, with no
/// trailing newline).
///
/// Unlike `ledare/circuit/names.rs::is_name`, which follows Python's
/// `re.match` `$` semantics and strips a trailing `\n`, card names never carry
/// newlines and this predicate rejects them.
#[must_use]
pub fn is_ledare_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    let Some((&first, rest)) = bytes.split_first() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == b'_')
        && rest.iter().all(|&b| b.is_ascii_alphanumeric() || b == b'_')
}

/// `card` without its leading SPICE element letter if its first byte is an
/// ASCII letter and what remains satisfies [`is_ledare_name`]; otherwise
/// `None`.
#[must_use]
pub fn stripped_card_name(card: &str) -> Option<&str> {
    let first = *card.as_bytes().first()?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    let rest = &card[1..];
    is_ledare_name(rest).then_some(rest)
}

/// Applies Ledare's card rule to every card of one subcircuit (or the top
/// level), returning each card's path component in input order.
///
/// A card is its name without SPICE's leading element letter if what remains
/// is a Ledare name (`[A-Za-z_][A-Za-z0-9_]*`) and no other card in `cards`
/// claims the same name (ASCII case-folded) by its whole name or its name
/// without its leading letter; otherwise the card keeps its name whole.
///
/// Because input whole names are distinct (ASCII case-folded) and a card only
/// drops its letter when no other card claims that stripped name by whole or
/// stripped form, the returned component names are guaranteed pairwise
/// distinct (ASCII case-folded) in one pass.
///
/// # Errors
///
/// Returns [`NameError`] if any card name is empty or two cards share the same
/// whole name (ASCII case-folded).
pub fn card_components<S: AsRef<str>>(cards: &[S]) -> Result<Vec<String>, NameError> {
    let mut seen_whole: HashMap<String, &str> = HashMap::with_capacity(cards.len());
    let mut claims: HashMap<String, usize> = HashMap::with_capacity(cards.len() * 2);

    for card in cards {
        let name = card.as_ref();
        if name.is_empty() {
            return Err(NameError("card name must not be empty".to_string()));
        }
        let folded = name.to_ascii_lowercase();
        if let Some(previous) = seen_whole.insert(folded.clone(), name) {
            return Err(NameError(format!(
                "duplicate card name {name:?} (collides case-insensitively with {previous:?})"
            )));
        }
        *claims.entry(folded).or_insert(0) += 1;
        if let Some(stripped) = stripped_card_name(name) {
            *claims.entry(stripped.to_ascii_lowercase()).or_insert(0) += 1;
        }
    }

    let mut out = Vec::with_capacity(cards.len());
    for card in cards {
        let name = card.as_ref();
        let component = match stripped_card_name(name) {
            Some(stripped) if claims[&stripped.to_ascii_lowercase()] == 1 => stripped,
            _ => name,
        };
        out.push(component.to_string());
    }
    Ok(out)
}

/// Resolved card component names for one subcircuit (or the top level),
/// indexed case-insensitively by each card's written SPICE name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardNames {
    by_lower: HashMap<String, String>,
    entries: Vec<(String, String)>,
}

impl CardNames {
    /// Resolves card component names from a slice of written SPICE card names.
    ///
    /// # Errors
    ///
    /// Returns [`NameError`] if any card name is empty or duplicated (ASCII
    /// case-folded).
    pub fn from_names<S: AsRef<str>>(cards: &[S]) -> Result<Self, NameError> {
        let components = card_components(cards)?;
        let mut by_lower = HashMap::with_capacity(cards.len());
        let mut entries = Vec::with_capacity(cards.len());
        for (card, component) in cards.iter().zip(components) {
            let name = card.as_ref().to_string();
            by_lower.insert(name.to_ascii_lowercase(), component.clone());
            entries.push((name, component));
        }
        Ok(Self { by_lower, entries })
    }

    /// Resolves card component names from the cards of a [`CardBody`].
    ///
    /// # Errors
    ///
    /// Returns [`NameError`] if any card name is empty or duplicated (ASCII
    /// case-folded).
    pub fn from_cards<'a>(cards: impl IntoIterator<Item = &'a Card>) -> Result<Self, NameError> {
        let names: Vec<&str> = cards.into_iter().map(|c| c.name.as_str()).collect();
        Self::from_names(&names)
    }

    /// Resolves card component names from a [`CardBody`]'s cards together with
    /// extra cards added during lowering (such as gradient voltage sources
    /// like `VX0_gradient`).
    ///
    /// # Errors
    ///
    /// Returns [`NameError`] if any card name is empty or duplicated (ASCII
    /// case-folded).
    pub fn from_cards_with_added<'a, S: AsRef<str>>(
        cards: impl IntoIterator<Item = &'a Card>,
        added: &[S],
    ) -> Result<Self, NameError> {
        let mut names: Vec<&str> = cards.into_iter().map(|c| c.name.as_str()).collect();
        names.extend(added.iter().map(AsRef::as_ref));
        Self::from_names(&names)
    }

    /// Looks up the Ledare component name for a written SPICE card name
    /// (ASCII case-insensitive).
    #[must_use]
    pub fn get(&self, spice_name: &str) -> Option<&str> {
        self.by_lower
            .get(&spice_name.to_ascii_lowercase())
            .map(String::as_str)
    }

    /// All `(spice_name, component)` pairs in input order.
    #[must_use]
    pub fn entries(&self) -> &[(String, String)] {
        &self.entries
    }

    /// Number of cards in this subcircuit.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether this subcircuit has no cards.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// One device that a PDK's subcircuit cell builds inside a card: its cell
/// device name, its Ledare vector path, and its optional `piece` (`None` when
/// the cell builds one device, `Some(device)` when it builds several).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CellDevicePath {
    pub device: String,
    pub path: Vec<String>,
    pub piece: Option<String>,
}

/// Resolves the Ledare paths and `piece` names for every device built by a
/// subcircuit cell inside `card_path`.
///
/// When `cell_devices` has one entry, the device's path is `card_path` and its
/// `piece` is `None`. When it has several entries, each device `d` has path
/// `[card_path..., d]` and `piece = Some(d)`.
///
/// # Errors
///
/// Returns [`NameError`] if `card_path` is empty or has an empty component, or
/// if `cell_devices` has an empty or duplicate (ASCII case-folded) device name.
pub fn cell_device_paths<C: AsRef<str>, D: AsRef<str>>(
    card_path: &[C],
    cell_devices: &[D],
) -> Result<Vec<CellDevicePath>, NameError> {
    if card_path.is_empty() {
        return Err(NameError(
            "card path must have at least one component".to_string(),
        ));
    }
    if let Some(index) = card_path.iter().position(|c| c.as_ref().is_empty()) {
        return Err(NameError(format!("card path component {index} is empty")));
    }
    let mut seen: HashSet<String> = HashSet::with_capacity(cell_devices.len());
    for device in cell_devices {
        let name = device.as_ref();
        if name.is_empty() {
            return Err(NameError("cell device name must not be empty".to_string()));
        }
        if !seen.insert(name.to_ascii_lowercase()) {
            return Err(NameError(format!("duplicate cell device name {name:?}")));
        }
    }
    let base: Vec<String> = card_path.iter().map(|c| c.as_ref().to_string()).collect();
    if cell_devices.len() == 1 {
        return Ok(vec![CellDevicePath {
            device: cell_devices[0].as_ref().to_string(),
            path: base,
            piece: None,
        }]);
    }
    Ok(cell_devices
        .iter()
        .map(|device| {
            let name = device.as_ref().to_string();
            let mut path = base.clone();
            path.push(name.clone());
            CellDevicePath {
                device: name.clone(),
                path,
                piece: Some(name),
            }
        })
        .collect())
}
