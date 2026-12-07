// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Deriving per-role vector [`Table`]s and capture [`ListedDevice`] tables
//! strictly from a lowered ngspice deck, the PDK descriptor, and
//! `CellDevices` (`proposals/done/pdk_packages.md`, "Ledare's names" and "The
//! request's table, and the renaming").
//!
//! Every vector identity and listed device entry is a pure function of the
//! emitted deck text and PDK configuration, so two simulations whose fixtures
//! lower to identical decks share identical tables.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use buffa::MessageField;
use pdk_rust_proto::ledare::Pdk;
use request_rust_proto::ledare::toolbox::ngspice::{ListedDevice, Named, Table};
use sim_names::{CardNames, Identity, Kind, Role, cell_device_paths, quantities, saved_quantity};
use vector_rust_proto::ledare::sim::Vector;

/// Device element letters listed by `deck::LISTED` (`show m : ... , d : ... ,
/// b : ... , v : ... , i : ... , e : ... , g : ... , l : ...`).
const LISTED_LETTERS: [char; 8] = ['m', 'd', 'b', 'v', 'i', 'e', 'g', 'l'];

/// The eleven BSIM4 MOSFET currents saved by ngspice's `.options
/// savecurrents_bsim4`, in lower-case alphabetical order.
const BSIM4_SAVED_CURRENTS: [&str; 11] = [
    "ibd", "ibs", "id", "igb", "igcd", "igcs", "igd", "igidl", "igisl", "igs", "isub",
];

/// A single SPICE card parsed from a lowered deck's top level or `.subckt`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckCard {
    /// Card name as written in the deck (`XDUT`, `VVDD`, `DD1`, `X0`, ...).
    pub name: String,
    /// Lower-case SPICE element letter (`'x'`, `'m'`, `'d'`, `'r'`, ...).
    pub letter: char,
    /// Terminal node names as written in the deck.
    pub nodes: Vec<String>,
    /// Target subcircuit/cell name for `'x'`, model name for `'m'`/`'d'`.
    pub target: Option<String>,
    /// Whether the card is a resistor written `noisy=0`, as the netlister
    /// writes a switch's control's (spice_writer.rs, `switch_control`), of
    /// which ngspice's noise analysis writes no noise total.
    pub noiseless: bool,
}

/// One scope of a lowered deck: either the top-level testbench or a `.subckt`.
#[derive(Clone, Debug)]
pub struct DeckScope {
    pub name: String,
    pub pins: Vec<String>,
    pub cards: Vec<DeckCard>,
    pub card_names: CardNames,
    /// Lower-case `.subckt` pin names (empty for the top-level scope).
    pins_lower: HashSet<String>,
    /// Lower-case card name -> index in `cards`.
    cards_by_lower: HashMap<String, usize>,
    /// Lower-case node name -> distinct exact deck spellings seen in this scope.
    nodes_by_lower: BTreeMap<String, BTreeSet<String>>,
    /// Exact node spellings seen in this scope (pins + card terminals).
    exact_nodes: HashSet<String>,
}

impl DeckScope {
    fn build(name: String, pins: Vec<String>, cards: Vec<DeckCard>) -> Result<Self, String> {
        let spice_names: Vec<&str> = cards.iter().map(|c| c.name.as_str()).collect();
        let card_names =
            CardNames::from_names(&spice_names).map_err(|err| format!("scope {name:?}: {err}"))?;
        let mut pins_lower = HashSet::with_capacity(pins.len());
        let mut cards_by_lower = HashMap::with_capacity(cards.len());
        let mut nodes_by_lower: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut exact_nodes = HashSet::new();
        for pin in &pins {
            let lower = pin.to_ascii_lowercase();
            pins_lower.insert(lower.clone());
            nodes_by_lower.entry(lower).or_default().insert(pin.clone());
            exact_nodes.insert(pin.clone());
        }
        for (idx, card) in cards.iter().enumerate() {
            cards_by_lower.insert(card.name.to_ascii_lowercase(), idx);
            for node in &card.nodes {
                nodes_by_lower
                    .entry(node.to_ascii_lowercase())
                    .or_default()
                    .insert(node.clone());
                exact_nodes.insert(node.clone());
            }
        }
        Ok(Self {
            name,
            pins,
            cards,
            card_names,
            pins_lower,
            cards_by_lower,
            nodes_by_lower,
            exact_nodes,
        })
    }

    /// Looks up a card in this scope by its written SPICE name (case-insensitive).
    #[must_use]
    pub fn find_card(&self, spice_name: &str) -> Option<&DeckCard> {
        self.cards_by_lower
            .get(&spice_name.to_ascii_lowercase())
            .map(|&idx| &self.cards[idx])
    }

    /// Returns whether `exact` appears verbatim as a pin or card terminal in
    /// this scope.
    #[must_use]
    pub fn has_exact_node(&self, exact: &str) -> bool {
        self.exact_nodes.contains(exact)
    }

    /// Resolves `node` case-insensitively to its unique deck spelling in this
    /// scope, if present.
    pub fn resolve_node(&self, node: &str) -> Result<Option<&str>, String> {
        let Some(spellings) = self.nodes_by_lower.get(&node.to_ascii_lowercase()) else {
            return Ok(None);
        };
        if spellings.len() > 1 {
            let list: Vec<&str> = spellings.iter().map(String::as_str).collect();
            return Err(format!(
                "scope {:?}: node {node:?} matches multiple deck spellings: {}",
                self.name,
                list.join(", ")
            ));
        }
        Ok(spellings.iter().next().map(String::as_str))
    }

    /// Resolves a scope's own node for ngspice voltage vector lookup:
    /// subcircuit ports and global ground `"0"` are aliased to their parent /
    /// global node by ngspice, so they are never subcircuit-local nodes.
    fn resolve_internal_node(&self, node: &str, is_top: bool) -> Result<Option<&str>, String> {
        let lower = node.to_ascii_lowercase();
        if !is_top && (lower == "0" || self.pins_lower.contains(&lower)) {
            return Ok(None);
        }
        self.resolve_node(&lower)
    }
}

/// One flattened primitive device ngspice constructs for a lowered deck.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlattenedDevice {
    /// ngspice's lower-case flattened device name (`m.xdut.xm1.m0`, `vvdd`, ...).
    pub ngspice: String,
    /// Lower-case element letter (`'m'`, `'d'`, `'b'`, `'r'`, `'c'`, `'v'`, ...).
    pub letter: char,
    /// Ledare path of the card that owns this device.
    pub card: Vec<String>,
    /// Piece name inside a multi-device PDK cell, or `""` for a single-device
    /// cell or primitive card.
    pub piece: String,
    /// Full Ledare vector path (`card` alone when `piece` is empty, else
    /// `[card..., piece]`).
    pub path: Vec<String>,
    /// Ledare device class word (`mosfet`, `resistor`, `capacitor`, `diode`,
    /// `source`, or `other`).
    pub device_class: &'static str,
    /// Whether its card is a resistor written `noisy=0` ([`DeckCard`]).
    pub noiseless: bool,
}

/// Parsed representation of one lowered ngspice deck, used to construct
/// per-role `Table`s, `ListedDevice` tables, and simulation `Bindings`.
#[derive(Clone, Debug)]
pub struct DeckModel {
    pub top: DeckScope,
    subckts: HashMap<String, DeckScope>,
    pub has_savecurrents: bool,
    pub flattened: Vec<FlattenedDevice>,
    flattened_by_ngspice: HashMap<String, usize>,
    analysis_saves: Vec<String>,
    capture_saves: Vec<String>,
    /// For each plot role, whether any analysis/capture of that role runs
    /// before (`saw_before_noise`) and/or after (`saw_after_noise`) a
    /// `deck.rs`-form `noise` command in `.control`.
    role_noise_timing: HashMap<Role, (bool, bool)>,
    /// True if `.control` runs any `noise` command outside `deck.rs`'s form
    /// (positive span `dec ... 1` with all four spectrum+total vectors saved),
    /// in which case top-level `onoise*`/`inoise*` nets are refused.
    unsupported_noise: bool,
    /// For each plot role that `.control` writes with `write <file> all`,
    /// whether every such write of it is plain: between `set plainwrite` and
    /// `unset plainwrite` (`deck.rs::plotted`), which writes the plot's
    /// vectors as they are, with no synthetic `v(all)`.
    plain_writes: HashMap<Role, bool>,
}

impl DeckModel {
    /// Parses a lowered ngspice deck against `pdk` and `cell_devices`.
    ///
    /// # Errors
    ///
    /// Returns an error if the deck has malformed `.subckt`/card syntax,
    /// duplicate card names in a scope, unknown subcircuit/PDK cells, or
    /// recursive `.subckt` instantiation.
    pub fn parse(
        deck: &str,
        pdk: &Pdk,
        cell_devices: &HashMap<String, Vec<String>>,
    ) -> Result<Self, String> {
        let logical_lines = join_continuations(deck);
        let mut has_savecurrents = false;
        let mut top_cards: Vec<DeckCard> = Vec::new();
        let mut subckts: HashMap<String, DeckScope> = HashMap::new();
        let mut current_subckt: Option<(String, Vec<String>, Vec<DeckCard>)> = None;
        let mut control_lines: Vec<String> = Vec::new();
        let mut in_control = false;

        for line in &logical_lines {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if in_control {
                if trimmed.eq_ignore_ascii_case(".endc") {
                    in_control = false;
                } else {
                    control_lines.push(trimmed.to_string());
                }
                continue;
            }
            if trimmed.starts_with('*') {
                continue;
            }
            if trimmed.starts_with('.') {
                let mut words = trimmed.split_whitespace();
                let directive = words.next().unwrap_or("").to_ascii_lowercase();
                match directive.as_str() {
                    ".control" => {
                        if current_subckt.is_some() {
                            return Err("unclosed .subckt before .control".to_string());
                        }
                        in_control = true;
                    }
                    ".end" => break,
                    ".subckt" => {
                        if current_subckt.is_some() {
                            return Err("nested .subckt is not supported".to_string());
                        }
                        let sub_name = words
                            .next()
                            .ok_or_else(|| "missing .subckt name".to_string())?
                            .to_string();
                        let pins: Vec<String> = words
                            .take_while(|w| {
                                !w.contains('=')
                                    && !w.eq_ignore_ascii_case("params:")
                                    && !w.starts_with('$')
                                    && !w.starts_with(';')
                            })
                            .map(str::to_string)
                            .collect();
                        current_subckt = Some((sub_name, pins, Vec::new()));
                    }
                    ".ends" => {
                        let (sub_name, pins, cards) = current_subckt
                            .take()
                            .ok_or_else(|| ".ends without matching .subckt".to_string())?;
                        let key = sub_name.to_ascii_lowercase();
                        let scope = DeckScope::build(sub_name, pins, cards)?;
                        if subckts.insert(key.clone(), scope).is_some() {
                            return Err(format!("duplicate .subckt {key:?}"));
                        }
                    }
                    ".options" | ".option"
                        if words.any(|w| w.eq_ignore_ascii_case("savecurrents_bsim4")) =>
                    {
                        has_savecurrents = true;
                    }
                    _ => {}
                }
                continue;
            }
            let card = parse_card(trimmed)?;
            if let Some((_, _, cards)) = &mut current_subckt {
                cards.push(card);
            } else {
                top_cards.push(card);
            }
        }
        if current_subckt.is_some() {
            return Err("unclosed .subckt at end of deck".to_string());
        }
        if in_control {
            return Err("unclosed .control at end of deck".to_string());
        }

        let top = DeckScope::build("<top>".to_string(), Vec::new(), top_cards)?;
        let cell_classes = pdk_cell_classes(pdk);

        let mut flattened = Vec::new();
        let mut x_prefix = Vec::new();
        let mut ledare_prefix = Vec::new();
        let mut active_subckts = HashSet::new();
        flatten_scope(
            &top,
            &subckts,
            &cell_classes,
            cell_devices,
            &mut x_prefix,
            &mut ledare_prefix,
            &mut active_subckts,
            &mut flattened,
        )?;

        let mut flattened_by_ngspice = HashMap::with_capacity(flattened.len());
        for (idx, dev) in flattened.iter().enumerate() {
            if flattened_by_ngspice
                .insert(dev.ngspice.clone(), idx)
                .is_some()
            {
                return Err(format!(
                    "duplicate flattened ngspice device name {:?}",
                    dev.ngspice
                ));
            }
        }

        let Control {
            analysis_saves,
            capture_saves,
            role_noise_timing,
            unsupported_noise,
            plain_writes,
        } = parse_control(&control_lines)?;

        Ok(Self {
            top,
            subckts,
            has_savecurrents,
            flattened,
            flattened_by_ngspice,
            analysis_saves,
            capture_saves,
            role_noise_timing,
            unsupported_noise,
            plain_writes,
        })
    }

    /// Looks up a `.subckt` scope by name (case-insensitive).
    #[must_use]
    pub fn subckt(&self, name: &str) -> Option<&DeckScope> {
        self.subckts.get(&name.to_ascii_lowercase())
    }

    /// Builds the canonical `ListedDevice` entries for `SessionRequest.devices`,
    /// filtered to the device letters listed by `deck::LISTED` (`m, d, b, v, i,
    /// e, g, l`), sorted by lower-case ngspice device name and verified
    /// bijective.
    pub fn listed_devices(&self) -> Result<Vec<ListedDevice>, String> {
        let mut items: Vec<ListedDevice> = self
            .flattened
            .iter()
            .filter(|dev| LISTED_LETTERS.contains(&dev.letter))
            .map(|dev| ListedDevice {
                ngspice: dev.ngspice.clone(),
                card: dev.card.clone(),
                piece: dev.piece.clone(),
                device_class: dev.device_class.to_string(),
                ..Default::default()
            })
            .collect();
        items.sort_by(|a, b| a.ngspice.cmp(&b.ngspice));
        let mut seen_ids: BTreeSet<(&[String], &str)> = BTreeSet::new();
        for item in &items {
            if !seen_ids.insert((item.card.as_slice(), item.piece.as_str())) {
                return Err(format!(
                    "duplicate listed device identity ({:?}, {:?}) for ngspice device {:?}",
                    item.card, item.piece, item.ngspice
                ));
            }
        }
        Ok(items)
    }

    /// Builds the vector renaming [`Table`] for one plot [`Role`], sorted by
    /// lower-case ngspice vector name and verified strictly bijective between
    /// ngspice names and Ledare vector identities.
    pub fn table_for(&self, role: Role) -> Result<Table, String> {
        self.table_with(role, &self.capture_saves)
    }

    /// The tokens of the capture's own `save` lines, of every capture of
    /// the deck's (`parse_control`), the nets inside instances that a
    /// capture saves beside the analyses' vectors.
    #[must_use]
    pub fn capture_saves(&self) -> &[String] {
        self.capture_saves.as_slice()
    }

    /// The capture's [`Table`] of a capture whose own `save` lines save
    /// `capture_saves`, beside the deck's analyses' vectors: of one member
    /// of a session of several, whose deck shares the session's every line
    /// but its own, the analyses' saves among the shared, so that its
    /// capture's plot holds its own nets inside instances, not every
    /// member's (batch.rs, a session's capture tables).
    pub fn capture_table_of(&self, capture_saves: &[String]) -> Result<Table, String> {
        self.table_with(Role::Capture, capture_saves)
    }

    /// [`DeckModel::table_for`], the capture's of `capture_saves`.
    fn table_with(&self, role: Role, capture_saves: &[String]) -> Result<Table, String> {
        let mut builder = TableBuilder::new(role);

        let (saw_before_noise, saw_after_noise) = self
            .role_noise_timing
            .get(&role)
            .copied()
            .unwrap_or((true, false));

        match role {
            Role::Op => {
                self.add_saved_tokens(
                    &mut builder,
                    &self.analysis_saves,
                    role,
                    saw_before_noise,
                    saw_after_noise,
                )?;
            }
            Role::Dc => {
                // Every supported `Dc` analysis lowers to `dc V{source}`
                // (`deck.rs::Analysis::command_under`), whose sweep vector
                // ngspice always writes as `v(v-sweep)`.
                builder.insert("v(v-sweep)", quantities::SWEEP, Vec::new(), Kind::Voltage)?;
                self.add_saved_tokens(
                    &mut builder,
                    &self.analysis_saves,
                    role,
                    saw_before_noise,
                    saw_after_noise,
                )?;
            }
            Role::Ac => {
                builder.insert(
                    "frequency",
                    quantities::FREQUENCY,
                    Vec::new(),
                    Kind::Frequency,
                )?;
                self.add_saved_tokens(
                    &mut builder,
                    &self.analysis_saves,
                    role,
                    saw_before_noise,
                    saw_after_noise,
                )?;
            }
            Role::Tran => {
                builder.insert("time", quantities::TIME, Vec::new(), Kind::Time)?;
                self.add_saved_tokens(
                    &mut builder,
                    &self.analysis_saves,
                    role,
                    saw_before_noise,
                    saw_after_noise,
                )?;
            }
            Role::Noise => {
                builder.insert(
                    "frequency",
                    quantities::FREQUENCY,
                    Vec::new(),
                    Kind::Frequency,
                )?;
                builder.insert(
                    "onoise_spectrum",
                    quantities::OUTPUT_NOISE_SPECTRUM,
                    Vec::new(),
                    Kind::VoltageDensity,
                )?;
                builder.insert(
                    "inoise_spectrum",
                    quantities::INPUT_NOISE_SPECTRUM,
                    Vec::new(),
                    Kind::VoltageDensity,
                )?;
            }
            Role::Capture => {
                builder.insert(
                    "no_operating_point",
                    quantities::NO_OPERATING_POINT,
                    Vec::new(),
                    Kind::None,
                )?;
                self.add_saved_tokens(
                    &mut builder,
                    &self.analysis_saves,
                    role,
                    saw_before_noise,
                    saw_after_noise,
                )?;
                self.add_saved_tokens(
                    &mut builder,
                    capture_saves,
                    role,
                    saw_before_noise,
                    saw_after_noise,
                )?;
            }
            Role::NoiseTotals => {
                builder.insert(
                    "v(onoise_total)",
                    quantities::OUTPUT_NOISE_TOTAL,
                    Vec::new(),
                    Kind::Voltage,
                )?;
                builder.insert(
                    "v(inoise_total)",
                    quantities::INPUT_NOISE_TOTAL,
                    Vec::new(),
                    Kind::Voltage,
                )?;
                self.add_noise_total_tokens(&mut builder, &self.analysis_saves)?;
            }
        }

        if self.has_savecurrents {
            self.add_savecurrents(&mut builder)?;
        }

        // Pinned ngspice-47's `write ... all` appends an unmapped `v(all)`
        // vector to operating-point plots that have only one saved vector (and
        // emits no vectors at all when zero connected vectors are saved). A
        // plain write (`set plainwrite`, a deck that holds a switch) writes a
        // plot's one vector alone, but of a plot of none it writes the
        // constants' plot, so it is refused for none alone.
        let real_vectors = match role {
            Role::Op => Some(builder.len()),
            // Exclude the `no_operating_point` failure sentinel.
            Role::Capture => Some(builder.len().saturating_sub(1)),
            _ => None,
        };
        if let Some(real_vectors) = real_vectors {
            if self.plain_writes.get(&role).copied().unwrap_or(false) {
                if real_vectors == 0 {
                    return Err(format!(
                        "role {role} saves no operating-point vector; ngspice's plain `write ... all` of a plot of none writes its constants' plot instead"
                    ));
                }
            } else if real_vectors <= 1 {
                return Err(format!(
                    "role {role} saves only {real_vectors} operating-point vector(s); ngspice's `write ... all` appends an unmapped `v(all)` vector to single-vector operating-point plots"
                ));
            }
        }

        Ok(builder.finish())
    }

    /// Resolves `v(...)` and `i(...)` save tokens into `builder`, skipping
    /// noise-only save tokens and unconnected net saves.
    fn add_saved_tokens(
        &self,
        builder: &mut TableBuilder,
        tokens: &[String],
        role: Role,
        saw_before_noise: bool,
        saw_after_noise: bool,
    ) -> Result<(), String> {
        for token in tokens {
            let lower = token.to_ascii_lowercase();
            if is_noise_save_token(&lower) {
                continue;
            }
            if let Some(inner) = strip_func(&lower, 'v') {
                let matches = self.resolve_voltage_node(inner)?;
                match matches.as_slice() {
                    [] => {
                        // Unconnected net in netlist.nets: ngspice silently
                        // omits it from raw files.
                    }
                    [(path, is_top_level)] => {
                        let ngspice = ngspice_voltage_vector_name(
                            inner,
                            *is_top_level,
                            role,
                            saw_before_noise,
                            saw_after_noise,
                            self.unsupported_noise,
                        )?;
                        builder.insert(
                            &ngspice,
                            quantities::VOLTAGE,
                            path.clone(),
                            Kind::Voltage,
                        )?;
                    }
                    many => {
                        return Err(format!(
                            "saved voltage token {token:?} resolves ambiguously to {} deck paths",
                            many.len()
                        ));
                    }
                }
            } else if let Some(inner) = strip_func(&lower, 'i') {
                let card = self.top.find_card(inner).ok_or_else(|| {
                    format!("saved current token {token:?}: top level has no source {inner:?}")
                })?;
                let comp = self
                    .top
                    .card_names
                    .get(&card.name)
                    .ok_or_else(|| format!("missing card component for {:?}", card.name))?;
                builder.insert(
                    &format!("i({inner})"),
                    quantities::CURRENT,
                    vec![comp.to_string()],
                    Kind::Current,
                )?;
            } else {
                return Err(format!("unrecognized save token {token:?}"));
            }
        }
        Ok(())
    }

    fn add_noise_total_tokens(
        &self,
        builder: &mut TableBuilder,
        tokens: &[String],
    ) -> Result<(), String> {
        for token in tokens {
            let lower = token.to_ascii_lowercase();
            if let Some(rest) = lower.strip_prefix("onoise_total.") {
                if let Some(base) = rest.strip_suffix(".id")
                    && let Some(&idx) = self.flattened_by_ngspice.get(base)
                    && self.flattened[idx].letter == 'm'
                {
                    let dev = &self.flattened[idx];
                    builder.insert(
                        &format!("v(onoise_total.{base}.id)"),
                        quantities::THERMAL_NOISE_TOTAL,
                        dev.path.clone(),
                        Kind::Voltage,
                    )?;
                } else if let Some(base) = rest.strip_suffix(".1overf")
                    && let Some(&idx) = self.flattened_by_ngspice.get(base)
                    && self.flattened[idx].letter == 'm'
                {
                    let dev = &self.flattened[idx];
                    builder.insert(
                        &format!("v(onoise_total.{base}.1overf)"),
                        quantities::FLICKER_NOISE_TOTAL,
                        dev.path.clone(),
                        Kind::Voltage,
                    )?;
                } else if let Some(&idx) = self.flattened_by_ngspice.get(rest) {
                    let dev = &self.flattened[idx];
                    builder.insert(
                        &format!("v(onoise_total.{rest})"),
                        quantities::NOISE_TOTAL,
                        dev.path.clone(),
                        Kind::Voltage,
                    )?;
                } else {
                    return Err(format!(
                        "noise total token {token:?} names unknown device {rest:?}"
                    ));
                }
            } else if let Some(dev_name) = lower.strip_prefix("onoise_total_") {
                let &idx = self.flattened_by_ngspice.get(dev_name).ok_or_else(|| {
                    format!("noise total token {token:?} names unknown device {dev_name:?}")
                })?;
                let dev = &self.flattened[idx];
                // ngspice writes no noise total of a resistor written
                // `noisy=0`, whatever the deck saves, so that the plot of
                // the totals is the table's exactly.
                if dev.noiseless {
                    continue;
                }
                builder.insert(
                    &format!("v(onoise_total_{dev_name})"),
                    quantities::NOISE_TOTAL,
                    dev.path.clone(),
                    Kind::Voltage,
                )?;
            }
        }
        Ok(())
    }

    fn add_savecurrents(&self, builder: &mut TableBuilder) -> Result<(), String> {
        for dev in &self.flattened {
            match dev.letter {
                'm' => {
                    for &word in &BSIM4_SAVED_CURRENTS {
                        let quantity = if dev.device_class == "mosfet" && word == "id" {
                            quantities::CHANNEL_CURRENT.to_string()
                        } else {
                            saved_quantity(word).map_err(|e| e.0)?
                        };
                        let ngspice = format!("i(@{}[{word}])", dev.ngspice);
                        builder.insert(&ngspice, &quantity, dev.path.clone(), Kind::Current)?;
                    }
                }
                'd' => {
                    let ngspice = format!("i(@{}[id])", dev.ngspice);
                    let quantity = saved_quantity("id").map_err(|e| e.0)?;
                    builder.insert(&ngspice, &quantity, dev.path.clone(), Kind::Current)?;
                }
                'r' | 'c' | 'l' | 'b' | 'g' => {
                    let ngspice = format!("i(@{}[i])", dev.ngspice);
                    let quantity = saved_quantity("i").map_err(|e| e.0)?;
                    builder.insert(&ngspice, &quantity, dev.path.clone(), Kind::Current)?;
                }
                'i' => {
                    let ngspice = format!("i(@{}[current])", dev.ngspice);
                    let quantity = saved_quantity("current").map_err(|e| e.0)?;
                    builder.insert(&ngspice, &quantity, dev.path.clone(), Kind::Current)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Resolves a lower-case node specification from `save v(<inner>)` against
    /// the deck's `.subckt` hierarchy, returning all matching `(ledare_path,
    /// is_top_level)` pairs.
    fn resolve_voltage_node(&self, inner_lower: &str) -> Result<Vec<(Vec<String>, bool)>, String> {
        let mut results = Vec::new();
        let mut prefix = Vec::new();
        self.walk_voltage_node(&self.top, inner_lower, &mut prefix, &mut results)?;
        Ok(results)
    }

    fn walk_voltage_node(
        &self,
        scope: &DeckScope,
        rem_lower: &str,
        prefix: &mut Vec<String>,
        results: &mut Vec<(Vec<String>, bool)>,
    ) -> Result<(), String> {
        let is_top = prefix.is_empty();
        if let Some(exact) = scope.resolve_internal_node(rem_lower, is_top)? {
            let mut path = prefix.clone();
            path.push(exact.to_string());
            results.push((path, is_top));
        }
        if let Some((first, rest)) = rem_lower.split_once('.')
            && let Some(card) = scope.find_card(first)
            && card.letter == 'x'
            && let Some(target) = card.target.as_deref()
            && let Some(child_scope) = self.subckt(target)
        {
            let comp = scope
                .card_names
                .get(&card.name)
                .ok_or_else(|| format!("missing card component for {:?}", card.name))?;
            prefix.push(comp.to_string());
            self.walk_voltage_node(child_scope, rest, prefix, results)?;
            prefix.pop();
        }
        Ok(())
    }
}

/// Returns ngspice-47's raw-file vector name for a saved voltage node.
///
/// Empirically verified against pinned `//third_party/ngspice` (ngspice-47):
/// - Top-level `time` and `frequency` are always written bare. (Ledare net
///   names match `[A-Za-z_][A-Za-z0-9_]*(\.[A-Za-z0-9_]+)*` and cannot contain
///   `-`, so ngspice's `i-sweep` and `temp-sweep` cannot collide with a net.)
/// - Top-level nets whose lower-case name begins with `onoise` or `inoise` are
///   written bare (`onoise_total`, `notype`) in plots executed BEFORE
///   `deck.rs`'s `noise` analysis runs its integrated-noise phase (`noise
///   v(<out>) V<src> dec <ppd> <start> <stop> 1` with `0 < start < stop` and
///   all four spectrum+total vectors saved), and wrapped as `v(onoise_total)`
///   (`voltage`) in plots executed AFTER that `noise` command (such as the
///   post-analysis `capture` operating point, even after `destroy all`). If
///   `.control` executes any other `noise` form (for example `lin 1 1k 1k 1`,
///   which opens `noise1` yet leaves `onoise_total` bare) or plots of the same
///   `role` span both before and after `noise`, compilation refuses the top-level
///   net cleanly.
/// - Every subcircuit node (`xdut.onoise_total`, etc.) and every other
///   top-level node is always written `v(<inner_lower>)`.
fn ngspice_voltage_vector_name(
    inner_lower: &str,
    is_top_level: bool,
    role: Role,
    saw_before_noise: bool,
    saw_after_noise: bool,
    unsupported_noise: bool,
) -> Result<String, String> {
    if is_top_level {
        if inner_lower == "time" || inner_lower == "frequency" {
            return Ok(inner_lower.to_string());
        }
        if inner_lower.starts_with("onoise") || inner_lower.starts_with("inoise") {
            if unsupported_noise {
                return Err(format!(
                    "role {role}: top-level net {inner_lower:?} cannot be mapped because the deck runs a noise analysis outside deck.rs's form"
                ));
            }
            if saw_before_noise && saw_after_noise {
                return Err(format!(
                    "role {role}: top-level net {inner_lower:?} is written both bare (before noise) and as v({inner_lower}) (after noise) by ngspice; one role table cannot map both names to one identity"
                ));
            }
            if saw_after_noise {
                return Ok(format!("v({inner_lower})"));
            }
            return Ok(inner_lower.to_string());
        }
    }
    Ok(format!("v({inner_lower})"))
}

fn is_noise_save_token(lower: &str) -> bool {
    matches!(
        lower,
        "onoise_spectrum" | "inoise_spectrum" | "onoise_total" | "inoise_total"
    ) || lower.starts_with("onoise_total.")
        || lower.starts_with("onoise_total_")
}

fn strip_func(lower: &str, letter: char) -> Option<&str> {
    let mut chars = lower.chars();
    if chars.next() != Some(letter) || chars.next() != Some('(') {
        return None;
    }
    lower[2..].strip_suffix(')')
}

fn join_continuations(deck: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (idx, raw_line) in deck.lines().enumerate() {
        // SPICE line 0 is always the title line, never a card or directive.
        if idx == 0 {
            continue;
        }
        let trimmed = raw_line.trim_end();
        if let Some(rest) = trimmed.strip_prefix('+')
            && let Some(prev) = out.last_mut()
            && !prev.trim_start().starts_with('*')
        {
            prev.push(' ');
            prev.push_str(rest.trim());
        } else {
            out.push(trimmed.to_string());
        }
    }
    out
}

fn parse_card(line: &str) -> Result<DeckCard, String> {
    let words: Vec<&str> = line
        .split_whitespace()
        .take_while(|w| !w.starts_with('$') && !w.starts_with(';'))
        .collect();
    let Some(&name) = words.first() else {
        return Err("empty card line".to_string());
    };
    let letter = name
        .as_bytes()
        .first()
        .copied()
        .ok_or_else(|| "empty card name".to_string())?
        .to_ascii_lowercase() as char;

    let (nodes, target) = match letter {
        'x' => {
            let positional: Vec<&str> = words[1..]
                .iter()
                .copied()
                .take_while(|w| !w.eq_ignore_ascii_case("params:"))
                .filter(|w| !w.contains('='))
                .collect();
            let Some((&target, node_words)) = positional.split_last() else {
                return Err(format!("X card {line:?} has no subcircuit/cell target"));
            };
            let nodes = node_words.iter().map(|s| (*s).to_string()).collect();
            (nodes, Some(target.to_string()))
        }
        'm' => {
            if words.len() < 6 {
                return Err(format!("M card {line:?} has fewer than 6 words"));
            }
            let nodes = words[1..5].iter().map(|s| (*s).to_string()).collect();
            (nodes, Some(words[5].to_string()))
        }
        'e' | 'g' => {
            if words.len() < 3 {
                return Err(format!(
                    "controlled source card {line:?} has fewer than 3 words"
                ));
            }
            let mut nodes: Vec<String> = words[1..3].iter().map(|s| (*s).to_string()).collect();
            let four_node = words.get(3..5).is_some_and(|ctrl| {
                ctrl.iter().all(|w| {
                    !w.contains('=')
                        && !w.contains('(')
                        && !matches!(
                            w.to_ascii_lowercase().as_str(),
                            "value" | "poly" | "table" | "vol" | "cur" | "laplace"
                        )
                })
            });
            if four_node {
                nodes.extend(words[3..5].iter().map(|s| (*s).to_string()));
            }
            (nodes, None)
        }
        'd' => {
            if words.len() < 4 {
                return Err(format!("D card {line:?} has fewer than 4 words"));
            }
            let nodes = words[1..3].iter().map(|s| (*s).to_string()).collect();
            (nodes, Some(words[3].to_string()))
        }
        'r' | 'c' | 'l' | 'v' | 'i' | 'b' | 'f' | 'h' | 'w' => {
            if words.len() < 3 {
                return Err(format!("two-terminal card {line:?} has fewer than 3 words"));
            }
            let nodes = words[1..3].iter().map(|s| (*s).to_string()).collect();
            (nodes, None)
        }
        's' => {
            if words.len() < 5 {
                return Err(format!("switch card {line:?} has fewer than 5 words"));
            }
            let nodes = words[1..5].iter().map(|s| (*s).to_string()).collect();
            (nodes, None)
        }
        'q' | 'j' | 'z' => {
            if words.len() < 4 {
                return Err(format!(
                    "three-terminal card {line:?} has fewer than 4 words"
                ));
            }
            let nodes = words[1..4].iter().map(|s| (*s).to_string()).collect();
            (nodes, None)
        }
        'k' => (Vec::new(), None),
        other => {
            return Err(format!(
                "unsupported SPICE card letter {other:?} on line {line:?}"
            ));
        }
    };

    let noiseless = letter == 'r'
        && words[1..]
            .iter()
            .any(|word| word.eq_ignore_ascii_case("noisy=0"));
    Ok(DeckCard {
        name: name.to_string(),
        letter,
        nodes,
        target,
        noiseless,
    })
}

fn primitive_device_class(letter: char) -> &'static str {
    match letter {
        'm' => "mosfet",
        'r' => "resistor",
        'c' => "capacitor",
        'd' => "diode",
        'v' | 'i' => "source",
        _ => "other",
    }
}

/// Maps lower-case PDK cell names to their Ledare `device_class` words.
#[must_use]
pub fn pdk_cell_classes(pdk: &Pdk) -> HashMap<String, &'static str> {
    let mut map = HashMap::new();
    for dc in &pdk.device_classes {
        if !dc.nmos.cell.is_empty() {
            map.insert(dc.nmos.cell.to_ascii_lowercase(), "mosfet");
        }
        if !dc.pmos.cell.is_empty() {
            map.insert(dc.pmos.cell.to_ascii_lowercase(), "mosfet");
        }
    }
    for rc in &pdk.resistor_classes {
        if !rc.cell.is_empty() {
            map.insert(rc.cell.to_ascii_lowercase(), "resistor");
        }
    }
    for cc in &pdk.capacitor_classes {
        if !cc.cell.is_empty() {
            map.insert(cc.cell.to_ascii_lowercase(), "capacitor");
        }
        if !cc.extracted_cell.is_empty() {
            map.insert(cc.extracted_cell.to_ascii_lowercase(), "capacitor");
        }
    }
    for dc in &pdk.diode_classes {
        if !dc.cell.is_empty() {
            map.insert(dc.cell.to_ascii_lowercase(), "diode");
        }
    }
    map
}

#[allow(clippy::too_many_arguments)]
fn flatten_scope(
    scope: &DeckScope,
    subckts: &HashMap<String, DeckScope>,
    cell_classes: &HashMap<String, &'static str>,
    cell_devices: &HashMap<String, Vec<String>>,
    x_prefix: &mut Vec<String>,
    ledare_prefix: &mut Vec<String>,
    active_subckts: &mut HashSet<String>,
    out: &mut Vec<FlattenedDevice>,
) -> Result<(), String> {
    for card in &scope.cards {
        let comp = scope
            .card_names
            .get(&card.name)
            .ok_or_else(|| format!("missing card component for {:?}", card.name))?
            .to_string();
        let mut card_path = ledare_prefix.clone();
        card_path.push(comp.clone());

        if card.letter == 'x' {
            let target = card
                .target
                .as_deref()
                .ok_or_else(|| format!("X card {:?} has no target", card.name))?;
            let target_lower = target.to_ascii_lowercase();
            if let Some(child_scope) = subckts.get(&target_lower) {
                if !active_subckts.insert(target_lower.clone()) {
                    return Err(format!("recursive .subckt instantiation of {target:?}"));
                }
                x_prefix.push(card.name.to_ascii_lowercase());
                ledare_prefix.push(comp);
                flatten_scope(
                    child_scope,
                    subckts,
                    cell_classes,
                    cell_devices,
                    x_prefix,
                    ledare_prefix,
                    active_subckts,
                    out,
                )?;
                ledare_prefix.pop();
                x_prefix.pop();
                active_subckts.remove(&target_lower);
            } else {
                let devs = cell_devices.get(&target_lower).ok_or_else(|| {
                    format!(
                        "card {:?} calls unknown subcircuit or PDK cell {target:?} (not in deck or cell_devices)",
                        card.name
                    )
                })?;
                let within = if x_prefix.is_empty() {
                    card.name.to_ascii_lowercase()
                } else {
                    format!("{}.{}", x_prefix.join("."), card.name.to_ascii_lowercase())
                };
                let dev_class = cell_classes.get(&target_lower).copied().unwrap_or("other");
                let expanded = cell_device_paths(&card_path, devs)
                    .map_err(|err| format!("cell {target:?} on card {:?}: {err}", card.name))?;
                for item in expanded {
                    let first = item
                        .device
                        .as_bytes()
                        .first()
                        .copied()
                        .ok_or_else(|| format!("empty cell device name in cell {target:?}"))?
                        .to_ascii_lowercase() as char;
                    let ngspice = format!("{first}.{within}.{}", item.device.to_ascii_lowercase());
                    out.push(FlattenedDevice {
                        ngspice,
                        letter: first,
                        card: card_path.clone(),
                        piece: item.piece.unwrap_or_default(),
                        path: item.path,
                        device_class: dev_class,
                        noiseless: false,
                    });
                }
            }
        } else {
            let ngspice = if x_prefix.is_empty() {
                card.name.to_ascii_lowercase()
            } else {
                format!(
                    "{}.{}.{}",
                    card.letter,
                    x_prefix.join("."),
                    card.name.to_ascii_lowercase()
                )
            };
            out.push(FlattenedDevice {
                ngspice,
                letter: card.letter,
                card: card_path.clone(),
                piece: String::new(),
                path: card_path,
                device_class: primitive_device_class(card.letter),
                noiseless: card.noiseless,
            });
        }
    }
    Ok(())
}

/// Parses a finite SPICE numeric literal (plain float or standard SPICE scale
/// suffix) for checking a `noise` command's positive frequency span.
fn parse_spice_number(raw: &str) -> Option<f64> {
    if let Ok(value) = raw.parse::<f64>() {
        return value.is_finite().then_some(value);
    }
    let lower = raw.to_ascii_lowercase();
    for (suffix, scale) in [
        ("meg", 1e6),
        ("t", 1e12),
        ("g", 1e9),
        ("k", 1e3),
        ("m", 1e-3),
        ("u", 1e-6),
        ("n", 1e-9),
        ("p", 1e-12),
        ("f", 1e-15),
    ] {
        if let Some(num) = lower.strip_suffix(suffix)
            && let Ok(value) = num.parse::<f64>()
            && value.is_finite()
        {
            let scaled = value * scale;
            return scaled.is_finite().then_some(scaled);
        }
    }
    None
}

/// Records the four noise vectors that `deck.rs` always saves before `Noise`.
fn record_noise_save_token(saved: &mut [bool; 4], token: &str) {
    match token.to_ascii_lowercase().as_str() {
        "onoise_spectrum" => saved[0] = true,
        "inoise_spectrum" => saved[1] = true,
        "onoise_total" => saved[2] = true,
        "inoise_total" => saved[3] = true,
        _ => {}
    }
}

/// Whether `tokens` matches the exact `noise` command form that `deck.rs`
/// emits: `noise v(<out>) V<src> dec <ppd>=1.. <start> <stop> 1` with positive
/// finite span `0 < start < stop`.
fn is_deck_noise_command(tokens: &[&str]) -> bool {
    if tokens.len() != 8 || !tokens[0].eq_ignore_ascii_case("noise") {
        return false;
    }
    let out = tokens[1];
    let out_ok = out.len() >= 4
        && (out.starts_with("v(") || out.starts_with("V("))
        && out.ends_with(')')
        && !out[2..out.len() - 1].contains(',');
    let src_ok = tokens[2].len() > 1 && tokens[2].as_bytes()[0].eq_ignore_ascii_case(&b'v');
    let dec_ok = tokens[3].eq_ignore_ascii_case("dec");
    let ppd_ok = tokens[4].parse::<u32>().is_ok_and(|pts| pts >= 1);
    let span_ok = match (parse_spice_number(tokens[5]), parse_spice_number(tokens[6])) {
        (Some(start), Some(stop)) => start > 0.0 && stop > start,
        _ => false,
    };
    let summary_ok = tokens[7] == "1";
    out_ok && src_ok && dec_ok && ppd_ok && span_ok && summary_ok
}

/// Parses `.control` lines into `(analysis_saves, capture_saves,
/// role_noise_timing, unsupported_noise)`.
///
/// In `deck.rs::captured`, inner-net `save` lines are the contiguous `save ...`
/// lines immediately preceding `set ledare_status = $sim_status`; all other
/// `save ...` lines belong to the analyses. Bare `save` lines (no vectors) and
/// decks that run analyses without any `save` filter are refused rather than
/// modeling ngspice's default save.
///
/// Each `write <file> all` is the plot of the role of the analysis before it
/// (`op` under the capture's status, the capture's), and the second of a
/// `noise` analysis, after `setplot next`, its totals'; it is plain where it
/// stands between `set plainwrite` and `unset plainwrite`.
fn parse_control(lines: &[String]) -> Result<Control, String> {
    let mut is_capture_save = vec![false; lines.len()];
    for (idx, line) in lines.iter().enumerate() {
        if line == "set ledare_status = $sim_status" {
            let mut back = idx;
            while back > 0 {
                back -= 1;
                if is_save_line(&lines[back]) {
                    is_capture_save[back] = true;
                } else {
                    break;
                }
            }
        }
    }

    let mut analysis_saves = Vec::new();
    let mut capture_saves = Vec::new();
    let mut role_noise_timing: HashMap<Role, (bool, bool)> = HashMap::new();
    let mut saved_noise_vectors = [false; 4];
    let mut seen_noise = false;
    let mut unsupported_noise = false;
    let mut in_capture = false;
    let mut has_active_save = false;
    let mut plain = false;
    let mut written: Option<Role> = None;
    let mut plain_writes: HashMap<Role, bool> = HashMap::new();

    const UNFILTERED_ANALYSIS_ERR: &str = "deck runs analyses without an active `save` filter: ngspice's default save includes internal nodes inside included PDK cells that Ledare cannot name";

    let mut record_role = |role: Role, after_noise: bool| {
        let entry = role_noise_timing.entry(role).or_insert((false, false));
        if after_noise {
            entry.1 = true;
        } else {
            entry.0 = true;
        }
    };

    for (idx, line) in lines.iter().enumerate() {
        if line == "set ledare_status = $sim_status" {
            in_capture = true;
            continue;
        }
        if line == "set sim_status = $ledare_status" {
            in_capture = false;
            continue;
        }
        if line == deck_words::PLAIN_WRITE {
            plain = true;
            continue;
        }
        if line == deck_words::UNSET_PLAIN_WRITE {
            plain = false;
            continue;
        }
        if line == deck_words::NEXT_PLOT && written == Some(Role::Noise) {
            written = Some(Role::NoiseTotals);
            continue;
        }
        let tokens: Vec<&str> = line
            .split_whitespace()
            .take_while(|w| !w.starts_with('$') && !w.starts_with(';'))
            .collect();
        let Some(&cmd) = tokens.first() else {
            continue;
        };
        if cmd.eq_ignore_ascii_case("save") {
            if tokens.len() == 1 {
                return Err(
                    "bare `save` line with no saved vectors is not supported: ngspice's default save includes internal nodes inside included PDK cells that Ledare cannot name; add at least one non-ground net, voltage source, or probe to the testbench"
                        .to_string(),
                );
            }
            has_active_save = true;
            let target = if is_capture_save[idx] {
                &mut capture_saves
            } else {
                for &tok in &tokens[1..] {
                    record_noise_save_token(&mut saved_noise_vectors, tok);
                }
                &mut analysis_saves
            };
            target.extend(tokens[1..].iter().map(|s| (*s).to_string()));
        } else if cmd.eq_ignore_ascii_case("delete")
            && tokens.get(1).is_some_and(|t| t.eq_ignore_ascii_case("all"))
        {
            has_active_save = false;
        } else if cmd.eq_ignore_ascii_case("op") {
            if !has_active_save {
                return Err(UNFILTERED_ANALYSIS_ERR.to_string());
            }
            let role = if in_capture { Role::Capture } else { Role::Op };
            record_role(role, seen_noise);
            written = Some(role);
        } else if cmd.eq_ignore_ascii_case("write")
            // The capture's file is a variable, `$ledare_point`, which the
            // tokens above end before.
            && matches!(
                line.split_whitespace().collect::<Vec<_>>().as_slice(),
                [_, _, all] if all.eq_ignore_ascii_case("all")
            )
        {
            if let Some(role) = written {
                *plain_writes.entry(role).or_insert(true) &= plain;
            }
        } else if cmd.eq_ignore_ascii_case("dc") {
            if !has_active_save {
                return Err(UNFILTERED_ANALYSIS_ERR.to_string());
            }
            record_role(Role::Dc, seen_noise);
            written = Some(Role::Dc);
            let src = tokens
                .get(1)
                .copied()
                .ok_or_else(|| format!("dc command without source: {line:?}"))?;
            if !src
                .as_bytes()
                .first()
                .is_some_and(|b| b.eq_ignore_ascii_case(&b'v'))
            {
                return Err(format!(
                    "unsupported DC sweep source {src:?} in command {line:?}; only voltage sources are supported"
                ));
            }
        } else if cmd.eq_ignore_ascii_case("ac") {
            if !has_active_save {
                return Err(UNFILTERED_ANALYSIS_ERR.to_string());
            }
            record_role(Role::Ac, seen_noise);
            written = Some(Role::Ac);
        } else if cmd.eq_ignore_ascii_case("tran") {
            if !has_active_save {
                return Err(UNFILTERED_ANALYSIS_ERR.to_string());
            }
            record_role(Role::Tran, seen_noise);
            written = Some(Role::Tran);
        } else if cmd.eq_ignore_ascii_case("noise") {
            if !has_active_save {
                return Err(UNFILTERED_ANALYSIS_ERR.to_string());
            }
            record_role(Role::Noise, seen_noise);
            record_role(Role::NoiseTotals, seen_noise);
            written = Some(Role::Noise);
            if saved_noise_vectors == [true; 4] && is_deck_noise_command(&tokens) {
                seen_noise = true;
            } else {
                unsupported_noise = true;
            }
        }
    }

    Ok(Control {
        analysis_saves,
        capture_saves,
        role_noise_timing,
        unsupported_noise,
        plain_writes,
    })
}

/// What [`parse_control`] reads of a deck's `.control` section, each field
/// [`DeckModel`]'s of its name.
struct Control {
    analysis_saves: Vec<String>,
    capture_saves: Vec<String>,
    role_noise_timing: HashMap<Role, (bool, bool)>,
    unsupported_noise: bool,
    plain_writes: HashMap<Role, bool>,
}

fn is_save_line(line: &str) -> bool {
    line.split_whitespace()
        .next()
        .is_some_and(|w| w.eq_ignore_ascii_case("save"))
}

struct TableBuilder {
    role: Role,
    by_ngspice: BTreeMap<String, Vector>,
    by_identity: BTreeMap<String, String>,
}

impl TableBuilder {
    fn new(role: Role) -> Self {
        Self {
            role,
            by_ngspice: BTreeMap::new(),
            by_identity: BTreeMap::new(),
        }
    }

    fn len(&self) -> usize {
        self.by_ngspice.len()
    }

    fn insert(
        &mut self,
        ngspice: &str,
        quantity: &str,
        path: Vec<String>,
        kind: Kind,
    ) -> Result<(), String> {
        let ngspice_lower = ngspice.to_ascii_lowercase();
        let identity = Identity::new(self.role, quantity, path.clone())
            .map_err(|err| format!("role {}: vector {ngspice:?}: {err}", self.role))?;
        let label = identity
            .label()
            .map_err(|err| format!("role {}: vector {ngspice:?}: {err}", self.role))?;
        let vector = Vector {
            quantity: quantity.to_string(),
            path,
            kind: kind.as_str().to_string(),
            unit: kind.unit().to_string(),
            ..Default::default()
        };

        if let Some(existing) = self.by_ngspice.get(&ngspice_lower) {
            if *existing == vector {
                return Ok(());
            }
            return Err(format!(
                "role {}: ngspice vector {:?} collides between {:?} and {:?}",
                self.role, ngspice_lower, existing.quantity, vector.quantity
            ));
        }
        if let Some(other_ngspice) = self.by_identity.get(&label) {
            return Err(format!(
                "role {}: vector identity {:?} maps to both {:?} and {:?}",
                self.role, label, other_ngspice, ngspice_lower
            ));
        }
        self.by_ngspice.insert(ngspice_lower.clone(), vector);
        self.by_identity.insert(label, ngspice_lower);
        Ok(())
    }

    fn finish(self) -> Table {
        Table {
            vectors: self
                .by_ngspice
                .into_iter()
                .map(|(ngspice, vector)| Named {
                    ngspice,
                    vector: MessageField::some(vector),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }
}
