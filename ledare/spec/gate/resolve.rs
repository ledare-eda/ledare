// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The pool gate's resolver: its own second implementation of Ledare's names
//! (proposals/done/pdk_packages.md, "Ledare's names"), which gives each name
//! that ngspice writes of a session's vectors and devices its identity, from
//! the session's deck, the plot's role and the PDK's cells alone. It shares no
//! code with the compile program's tables, nor with the deck compiler, the
//! probe walk or Ledare's names crate (`//ledare/sim/names`), so that a rule
//! that a table gets wrong shows as a label that differs from this one's (Step
//! 6's gate, "Identities named independently"). It is a crate of its own,
//! `pool_gate_resolve`, of the standard library alone, so that Bazel holds
//! that.
//!
//! - **The deck.** [`Deck::parse`] reads the cards of each subcircuit that the
//!   deck defines and of its top level, each card's nodes, an instance's
//!   subcircuit, each subcircuit's ports, each scope's nodes, and the control
//!   section's plot ordering relative to `noise` analyses whose totals are
//!   saved (which decide whether ngspice writes a top-level `onoise*`/`inoise*`
//!   net bare or wrapped as `v(...)`), skipping the title, comments, and every
//!   other dot line.
//! - **The card rule** ([`card_ids`]): a card is its name without its element
//!   letter where that is a name of Ledare's and no other card of its scope
//!   gives the same by its whole name or its name without its letter, ASCII
//!   case folded; otherwise its whole name.
//! - **A vector** ([`Deck::vector`]): its role decides what a name that two
//!   roles share is (`v(onoise_total)`, the total output noise in a noise
//!   analysis's totals and a net's voltage elsewhere); a node's path is found
//!   by walking the deck's instances from its top level, a node of a scope
//!   whole, as an extracted block's `XX1.mid` is one name. A subcircuit's
//!   ports and ground are no nodes of its own: ngspice names a port's node as
//!   the subcircuit's parent does, and ground is one node everywhere.
//! - **A path** ([`Deck::node_at`], [`Deck::card_at`]): an identity's path of
//!   a node or a card, its instances from the top level by their cards' rule,
//!   names one of the deck's, as the gate holds a simulation's bindings.
//! - **A device** ([`Deck::device`]): ngspice's flat name, its letter, its
//!   instances and its own name, gives the card that holds it, and where that
//!   is an instance of a PDK's cell, the cell's device, its piece, where the
//!   cell builds several (the PDK's cell devices).
//!
//! The currents that `.options savecurrents_bsim4` makes ngspice save,
//! `i(@<device>[<word>])`, are read by their form alone: a MOSFET's `id`, of a
//! device whose own letter is `m`, is its channel current, and any other word
//! of any device `saved_<word>`, so that the rule holds whatever devices and
//! words the pinned ngspice saves; its tests run that ngspice and resolve every
//! vector it writes (resolve_tests.rs).
//!
//! ngspice folds names in ASCII alone, and so does the resolver.

use std::collections::{BTreeSet, HashMap};

/// What the resolver knows of the PDKs' cells: the devices that ngspice builds
/// of each subcircuit cell, as the PDK's cell devices spell them
/// (ledare/pdk/cell_devices.proto), and each cell's class, of its descriptor,
/// each cell by its name folded.
#[derive(Clone, Debug, Default)]
pub struct Cells {
    devices: HashMap<String, Vec<String>>,
    classes: HashMap<String, &'static str>,
}

impl Cells {
    /// Adds the devices that ngspice builds of `cell`; refused where an
    /// earlier PDK gave the same cell other devices.
    pub fn add_devices(&mut self, cell: &str, devices: &[String]) -> Result<(), String> {
        match self.devices.get(&cell.to_ascii_lowercase()) {
            Some(known) if known.as_slice() != devices => Err(format!(
                "two PDKs give the cell {cell} different devices: {} and {}",
                known.join(" "),
                devices.join(" ")
            )),
            _ => {
                self.devices
                    .insert(cell.to_ascii_lowercase(), devices.to_vec());
                Ok(())
            }
        }
    }

    /// Adds `cell`'s class; refused where an earlier PDK gave it another.
    pub fn add_class(&mut self, cell: &str, class: &'static str) -> Result<(), String> {
        if cell.is_empty() {
            return Ok(());
        }
        match self.classes.get(&cell.to_ascii_lowercase()) {
            Some(known) if *known != class => Err(format!(
                "two PDKs give the cell {cell} the classes {known} and {class}"
            )),
            _ => {
                self.classes.insert(cell.to_ascii_lowercase(), class);
                Ok(())
            }
        }
    }

    fn class(&self, cell: &str) -> &'static str {
        self.classes.get(cell).copied().unwrap_or(OTHER)
    }
}

/// The class of a card that is no device of Ledare's classes.
const OTHER: &str = "other";

/// A vector's identity: its quantity and its path, the instance cards from the
/// deck's top level that hold it, outermost first, each by the card rule, and
/// then its own name inside the innermost.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Identity {
    pub quantity: String,
    pub path: Vec<String>,
}

/// A vector's identity and its kind, of its quantity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub identity: Identity,
    pub kind: &'static str,
}

/// A kind's unit, of the registry's (ledare/quantity).
pub fn unit(kind: &str) -> &'static str {
    match kind {
        "time" => "s",
        "frequency" => "Hz",
        "voltage" => "V",
        "current" => "A",
        "voltage_density" => "V/Hz^(1/2)",
        _ => "1",
    }
}

/// A device of a listing, or of a vector of a device: the card that holds it,
/// by its path, the cell's device where the card is an instance of a PDK's
/// cell that builds several, as the cell devices spell it, and its card's
/// class: `mosfet`, `resistor`, `capacitor` or `diode` of a card of that
/// element letter (`M`, `R`, `C`, `D`), `source` of a `V` or an `I` card,
/// `other` of any other letter (`E`, `G`, `B`, `L`, ...), and of an instance
/// of a PDK's cell, every piece alike, the class that the cell's descriptor
/// gives it (`other` where it gives none).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub card: Vec<String>,
    pub piece: String,
    pub device_class: &'static str,
}

impl Card {
    /// Its identity's path: its card's, then its piece where it has one.
    pub fn path(&self) -> Vec<String> {
        let mut path = self.card.clone();
        if !self.piece.is_empty() {
            path.push(self.piece.clone());
        }
        path
    }
}

/// The role of a plot: an analysis's, the operating point captured after the
/// analyses, or a noise analysis's totals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Role {
    Op,
    Dc,
    Ac,
    Tran,
    Noise,
    Capture,
    NoiseTotals,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Op => "op",
            Role::Dc => "dc",
            Role::Ac => "ac",
            Role::Tran => "tran",
            Role::Noise => "noise",
            Role::Capture => "capture",
            Role::NoiseTotals => "noise_totals",
        }
    }

    /// The role of an analysis's plot that ngspice names `plot`.
    pub fn of_analysis(plot: &str) -> Option<Role> {
        match plot.to_ascii_lowercase().as_str() {
            "operating point" => Some(Role::Op),
            "dc transfer characteristic" => Some(Role::Dc),
            "ac analysis" => Some(Role::Ac),
            "transient analysis" => Some(Role::Tran),
            "noise spectral density curves" => Some(Role::Noise),
            _ => None,
        }
    }
}

/// Whether `text` is a name of Ledare's, `[A-Za-z_][A-Za-z0-9_]*`.
pub fn is_name(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A card's name without its element letter, an ASCII letter; none of a name
/// that begins with no ASCII letter.
fn without_letter(name: &str) -> Option<&str> {
    name.chars()
        .next()
        .filter(char::is_ascii_alphabetic)
        .map(|_| &name[1..])
}

/// Each of a scope's cards, `names`, by the card rule: its name without its
/// element letter, an ASCII letter, where that is a name of Ledare's and no
/// other card of the scope gives the same by its whole name or its name
/// without its letter, ASCII case folded; otherwise its whole name.
pub fn card_ids(names: &[&str]) -> Vec<String> {
    let folded: Vec<(String, Option<String>)> = names
        .iter()
        .map(|name| {
            (
                name.to_ascii_lowercase(),
                without_letter(name).map(str::to_ascii_lowercase),
            )
        })
        .collect();
    // How many cards give each folded name by their whole names, and by
    // their names without their letters: a card's own whole name is never
    // its name without its letter, which is shorter.
    let mut wholes: HashMap<&str, usize> = HashMap::new();
    let mut bares: HashMap<&str, usize> = HashMap::new();
    for (whole, bare) in &folded {
        *wholes.entry(whole).or_default() += 1;
        if let Some(bare) = bare {
            *bares.entry(bare).or_default() += 1;
        }
    }
    names
        .iter()
        .enumerate()
        .map(|(at, name)| {
            let (Some(stripped), Some(own)) = (without_letter(name), folded[at].1.as_deref())
            else {
                return (*name).to_string();
            };
            let clash =
                wholes.get(own).is_some_and(|&n| n > 0) || bares.get(own).is_some_and(|&n| n > 1);
            if is_name(stripped) && !clash {
                stripped.to_string()
            } else {
                (*name).to_string()
            }
        })
        .collect()
}

/// A card of a deck: its name as the deck writes it, its element letter in
/// lower case, of an instance its subcircuit, and the nodes that it joins, in
/// its card's order, folded, an instance's in its subcircuit's ports' order.
#[derive(Clone, Debug)]
struct DeckCard {
    name: String,
    letter: char,
    subcircuit: Option<String>,
    nodes: Vec<String>,
}

/// The card of a device whose terminal a reading reads: an extracted
/// block's card by its name as the block writes it, `X3`, or a schematic
/// element by its name, `M1`, the one card of its scope whose name is a
/// letter and then the element's, or each of its fingers' cards where a
/// gradient splits it (`Deck::card_paths_of`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalCard<'a> {
    Named(&'a str),
    Element(&'a str),
}

/// The deck's top level or one of its subcircuits: its cards and each one's
/// identity by the card rule, its cards by their names folded, its ports,
/// folded, and its nodes, by their names folded, as the deck spells each.
#[derive(Clone, Debug, Default)]
struct Scope {
    cards: Vec<DeckCard>,
    ids: Vec<String>,
    by_name: HashMap<String, Vec<usize>>,
    ports: BTreeSet<String>,
    /// Its ports in the order that its `.subckt` line names them, folded.
    ordered: Vec<String>,
    nodes: HashMap<String, BTreeSet<String>>,
}

/// The node that every scope's ground is, which ngspice names alone.
const GROUND: &str = "0";

impl Scope {
    fn add_node(&mut self, node: &str) {
        self.nodes
            .entry(node.to_ascii_lowercase())
            .or_default()
            .insert(node.to_string());
    }

    /// The node of its own that ngspice names `lower` in this scope, as the
    /// deck spells it: none of a subcircuit's port or ground, which ngspice
    /// names as the subcircuit's parent does; refused where the deck spells
    /// it two ways, which ngspice takes for one.
    fn node(&self, lower: &str, top: bool) -> Result<Option<&str>, String> {
        if !top && (lower == GROUND || self.ports.contains(lower)) {
            return Ok(None);
        }
        match self.nodes.get(lower) {
            None => Ok(None),
            Some(spelled) if spelled.len() == 1 => Ok(spelled.iter().next().map(String::as_str)),
            Some(spelled) => Err(format!(
                "the deck spells the node {lower} {} ways: {}",
                spelled.len(),
                spelled.iter().cloned().collect::<Vec<_>>().join(", ")
            )),
        }
    }

    /// The card that ngspice names `lower` in this scope, refused where the
    /// scope has two.
    fn card(&self, lower: &str) -> Result<Option<usize>, String> {
        match self.by_name.get(lower).map(Vec::as_slice) {
            None | Some([]) => Ok(None),
            Some([one]) => Ok(Some(*one)),
            Some(_) => Err(format!("the deck has two cards named {lower} in one scope")),
        }
    }
}

/// A session's deck, as the resolver reads it.
#[derive(Clone, Debug)]
pub struct Deck {
    /// The top level, then each subcircuit that the deck defines.
    scopes: Vec<Scope>,
    /// Each subcircuit's scope, by its name folded.
    subcircuits: HashMap<String, usize>,
    /// For each plot role executed in `.control`, `(before_noise, after_noise)`:
    /// whether any plot of that role runs before and/or after a `deck.rs`-form
    /// `noise` command (`noise v(<out>) V<src> dec <ppd> <start> <stop> 1` with
    /// `0 < start < stop` and all four spectrum+total vectors saved).
    role_noise_plot: HashMap<Role, (bool, bool)>,
    /// True if `.control` executes any `noise` command outside `deck.rs`'s
    /// form, in which case top-level `onoise*`/`inoise*` nets are refused
    /// rather than guessing whether ngspice's integrated-noise phase ran.
    unsupported_noise: bool,
}

/// Whether `lower` (already ASCII-folded) is a noise-prefixed net name that
/// ngspice-47 writes bare at top level before `deck.rs`'s `noise` analysis runs
/// its integrated-noise phase and wrapped as `v(...)` afterward.
fn is_noise_prefixed(lower: &str) -> bool {
    lower.starts_with("onoise") || lower.starts_with("inoise")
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

/// Returns whether an `op` line at `index` in `.control` is a post-analysis
/// capture (`Role::Capture`) rather than an analysis operating point
/// (`Role::Op`): either inside Ledare's `ledare_status` capture guard or
/// followed before the next analysis by a `write` to `*_op.raw`.
fn is_capture_op(lines: &[&str], index: usize, in_capture_guard: bool) -> bool {
    if in_capture_guard {
        return true;
    }
    for line in &lines[index + 1..] {
        let mut parts = line.split_whitespace();
        let Some(cmd) = parts.next() else {
            continue;
        };
        if cmd.eq_ignore_ascii_case("write") {
            if let Some(target) = parts.next() {
                let lower = target.to_ascii_lowercase();
                if lower.ends_with("_op.raw") {
                    return true;
                }
            }
            continue;
        }
        if cmd.eq_ignore_ascii_case("op")
            || cmd.eq_ignore_ascii_case("dc")
            || cmd.eq_ignore_ascii_case("ac")
            || cmd.eq_ignore_ascii_case("tran")
            || cmd.eq_ignore_ascii_case("noise")
        {
            break;
        }
    }
    false
}

/// Independently derives `(role_noise_plot, unsupported_noise)` from the
/// deck's `.control` lines.
fn parse_control_timing(lines: &[&str]) -> (HashMap<Role, (bool, bool)>, bool) {
    let mut timing: HashMap<Role, (bool, bool)> = HashMap::new();
    let mut saved_noise_vectors = [false; 4];
    let mut noise_ran = false;
    let mut unsupported_noise = false;
    let mut in_capture_guard = false;

    let mut record = |role: Role, after_noise: bool| {
        let entry = timing.entry(role).or_insert((false, false));
        if after_noise {
            entry.1 = true;
        } else {
            entry.0 = true;
        }
    };

    for (index, line) in lines.iter().enumerate() {
        let lower = line.to_ascii_lowercase();
        if lower == "set ledare_status = $sim_status" {
            in_capture_guard = true;
            continue;
        }
        if lower == "set sim_status = $ledare_status" {
            in_capture_guard = false;
            continue;
        }
        let tokens = words(line);
        let Some(&cmd) = tokens.first() else {
            continue;
        };
        if cmd.eq_ignore_ascii_case("save") {
            for &tok in &tokens[1..] {
                record_noise_save_token(&mut saved_noise_vectors, tok);
            }
        } else if cmd.eq_ignore_ascii_case("op") {
            let role = if is_capture_op(lines, index, in_capture_guard) {
                Role::Capture
            } else {
                Role::Op
            };
            record(role, noise_ran);
        } else if cmd.eq_ignore_ascii_case("dc") {
            record(Role::Dc, noise_ran);
        } else if cmd.eq_ignore_ascii_case("ac") {
            record(Role::Ac, noise_ran);
        } else if cmd.eq_ignore_ascii_case("tran") {
            record(Role::Tran, noise_ran);
        } else if cmd.eq_ignore_ascii_case("noise") {
            record(Role::Noise, noise_ran);
            record(Role::NoiseTotals, noise_ran);
            if saved_noise_vectors == [true; 4] && is_deck_noise_command(&tokens) {
                noise_ran = true;
            } else {
                unsupported_noise = true;
            }
        }
    }

    (timing, unsupported_noise)
}

/// The words of a card's line before an inline comment.
fn words(line: &str) -> Vec<&str> {
    line.split_whitespace()
        .take_while(|word| !word.starts_with('$') && !word.starts_with(';'))
        .collect()
}

/// Whether `word` is a positional word of a card, not a parameter.
fn positional(word: &&str) -> bool {
    !word.contains('=')
}

impl Deck {
    /// Reads `text`, a deck: its first line, its title, comments, the
    /// control section and every dot line but a subcircuit's bounds skipped,
    /// continuation lines joined to the card before them.
    pub fn parse(text: &str) -> Result<Deck, String> {
        let mut lines: Vec<String> = Vec::new();
        for (at, raw) in text.split('\n').enumerate() {
            if at == 0 {
                continue;
            }
            let line = raw.trim_end_matches('\r');
            if let Some(rest) = line.strip_prefix('+') {
                match lines.last_mut() {
                    Some(last) => {
                        last.push(' ');
                        last.push_str(rest);
                    }
                    None => return Err(format!("line {}: a continuation of nothing", at + 1)),
                }
            } else {
                lines.push(line.to_string());
            }
        }
        let mut deck = Deck {
            scopes: vec![Scope::default()],
            subcircuits: HashMap::new(),
            role_noise_plot: HashMap::new(),
            unsupported_noise: false,
        };
        deck.scopes[0].add_node(GROUND);
        let mut current = 0usize;
        let mut control = false;
        let mut control_lines: Vec<&str> = Vec::new();
        for line in &lines {
            let trimmed = line.trim();
            let lower = trimmed.to_ascii_lowercase();
            if control {
                if lower.starts_with(".endc") {
                    control = false;
                } else if !trimmed.is_empty() && !trimmed.starts_with('*') {
                    control_lines.push(trimmed);
                }
                continue;
            }
            if trimmed.is_empty() || trimmed.starts_with('*') {
                continue;
            }
            if lower.starts_with(".control") {
                control = true;
                continue;
            }
            let found = words(trimmed);
            if lower.starts_with(".subckt") {
                let named: Vec<&str> = found[1..]
                    .iter()
                    .copied()
                    .take_while(|word| positional(word) && !word.eq_ignore_ascii_case("params:"))
                    .collect();
                let Some((name, ports)) = named.split_first() else {
                    return Err(format!("a .subckt line names no subcircuit: {trimmed}"));
                };
                if current != 0 {
                    return Err(format!("the subcircuit {name} is defined inside another"));
                }
                if deck
                    .subcircuits
                    .insert(name.to_ascii_lowercase(), deck.scopes.len())
                    .is_some()
                {
                    return Err(format!("the deck defines the subcircuit {name} twice"));
                }
                deck.scopes.push(Scope {
                    ports: ports.iter().map(|p| p.to_ascii_lowercase()).collect(),
                    ordered: ports.iter().map(|p| p.to_ascii_lowercase()).collect(),
                    ..Scope::default()
                });
                current = deck.scopes.len() - 1;
                continue;
            }
            if lower.starts_with(".ends") {
                if current == 0 {
                    return Err(".ends outside a subcircuit".to_string());
                }
                current = 0;
                continue;
            }
            if trimmed.starts_with('.') {
                continue;
            }
            let (card, nodes) = card_of(&found)?;
            let scope = &mut deck.scopes[current];
            for node in nodes {
                scope.add_node(node);
            }
            scope
                .by_name
                .entry(card.name.to_ascii_lowercase())
                .or_default()
                .push(scope.cards.len());
            scope.cards.push(card);
        }
        if current != 0 {
            return Err("a subcircuit has no .ends".to_string());
        }
        if control {
            return Err("the control section has no .endc".to_string());
        }
        for scope in &mut deck.scopes {
            let names: Vec<&str> = scope.cards.iter().map(|card| card.name.as_str()).collect();
            scope.ids = card_ids(&names);
        }
        let (role_noise_plot, unsupported_noise) = parse_control_timing(&control_lines);
        deck.role_noise_plot = role_noise_plot;
        deck.unsupported_noise = unsupported_noise;
        Ok(deck)
    }

    fn role_noise_plot_timing(&self, role: Role) -> (bool, bool) {
        self.role_noise_plot
            .get(&role)
            .copied()
            .unwrap_or((true, false))
    }

    /// The identity of the vector that ngspice names `name` in a plot of
    /// `role`, and its kind.
    pub fn vector(&self, cells: &Cells, role: Role, name: &str) -> Result<Resolved, String> {
        let lower = name.to_ascii_lowercase();
        let whole = |quantity: &str, kind: &'static str| {
            Ok(Resolved {
                identity: Identity {
                    quantity: quantity.to_string(),
                    path: Vec::new(),
                },
                kind,
            })
        };
        match (role, lower.as_str()) {
            (_, "time") => return whole("time", "time"),
            (_, "frequency") => return whole("frequency", "frequency"),
            (Role::Dc, "v(v-sweep)" | "v-sweep") => return whole("sweep", "voltage"),
            (Role::Dc, "i(i-sweep)" | "i-sweep") => return whole("sweep", "current"),
            (Role::Noise, "onoise_spectrum") => {
                return whole("output_noise_spectrum", "voltage_density");
            }
            (Role::Noise, "inoise_spectrum") => {
                return whole("input_noise_spectrum", "voltage_density");
            }
            (Role::Capture, "no_operating_point") => return whole("no_operating_point", "none"),
            _ => {}
        }
        let inner = |prefix: &str| {
            lower
                .strip_prefix(prefix)
                .and_then(|rest| rest.strip_suffix(')'))
        };
        if role == Role::NoiseTotals
            && let Some(inside) = inner("v(")
        {
            match inside {
                "onoise_total" => return whole("output_noise_total", "voltage"),
                "inoise_total" => return whole("input_noise_total", "voltage"),
                _ => {}
            }
            if let Some(found) = self.noise_share(cells, inside)? {
                return Ok(found);
            }
        }
        if let Some(inside) = inner("v(") {
            let path = self.node(inside)?;
            // Pinned ngspice-47 writes a top-level `onoise*`/`inoise*` net bare
            // before `deck.rs`'s `noise` analysis runs its integrated-noise
            // phase, and wrapped as `v(...)` afterward (subcircuit nets are
            // always wrapped). Refuse any other `noise` form rather than
            // guessing, and refuse `v(...)` unless every plot of `role` runs
            // after `deck.rs`'s `noise` analysis.
            if path.len() == 1 && is_noise_prefixed(inside) {
                if self.unsupported_noise {
                    return Err(format!(
                        "{name}: deck runs a noise analysis outside deck.rs's form, so top-level net {inside} is refused"
                    ));
                }
                let (before, after) = self.role_noise_plot_timing(role);
                if before && after {
                    return Err(format!(
                        "{name}: role {} runs both before and after a noise analysis, so top-level net {inside} has no single spelling",
                        role.as_str()
                    ));
                }
                if !after {
                    return Err(format!(
                        "{name}: ngspice writes top-level net {inside} bare before a noise analysis in role {}",
                        role.as_str()
                    ));
                }
            }
            return Ok(Resolved {
                identity: Identity {
                    quantity: "voltage".to_string(),
                    path,
                },
                kind: "voltage",
            });
        }
        // Outside `noise` / `noise_totals`, accept the bare form of a top-level
        // `onoise*`/`inoise*` net only when the deck uses `deck.rs`'s `noise`
        // form (or no `noise`) and every plot of `role` runs before `noise`;
        // refuse it afterward or when another `noise` form is present.
        if !matches!(role, Role::Noise | Role::NoiseTotals)
            && is_noise_prefixed(&lower)
            && let Some(node) = self.scopes[0].node(&lower, true)?
        {
            if self.unsupported_noise {
                return Err(format!(
                    "{name}: deck runs a noise analysis outside deck.rs's form, so top-level net {lower} is refused"
                ));
            }
            let (before, after) = self.role_noise_plot_timing(role);
            if before && after {
                return Err(format!(
                    "{name}: role {} runs both before and after a noise analysis, so top-level net {lower} has no single spelling",
                    role.as_str()
                ));
            }
            if after {
                return Err(format!(
                    "{name}: ngspice writes top-level net {lower} as v({lower}) after a noise analysis in role {}",
                    role.as_str()
                ));
            }
            return Ok(Resolved {
                identity: Identity {
                    quantity: "voltage".to_string(),
                    path: vec![node.to_string()],
                },
                kind: "voltage",
            });
        }
        if let Some(inside) = inner("i(") {
            if let Some(saved) = inside.strip_prefix('@') {
                let Some((device, word)) = saved
                    .strip_suffix(']')
                    .and_then(|rest| rest.rsplit_once('['))
                else {
                    return Err(format!("{name}: no device's [quantity]"));
                };
                if word.is_empty()
                    || !word
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
                {
                    return Err(format!("{name}: {word:?} is no quantity's word"));
                }
                let card = self.device(cells, device)?;
                // The device's own letter, the first of its flat name.
                let mosfet = card.device_class == "mosfet" && device.starts_with('m');
                let quantity = if mosfet && word == "id" {
                    "channel_current".to_string()
                } else {
                    format!("saved_{word}")
                };
                return Ok(Resolved {
                    identity: Identity {
                        quantity,
                        path: card.path(),
                    },
                    kind: "current",
                });
            }
            let card = self.device(cells, inside)?;
            return Ok(Resolved {
                identity: Identity {
                    quantity: "current".to_string(),
                    path: card.path(),
                },
                kind: "current",
            });
        }
        Err(format!(
            "{name}: no identity of a vector in a plot of role {}",
            role.as_str()
        ))
    }

    /// A device's share of a noise analysis's total output noise, which
    /// ngspice names `onoise_total.<device>`, with `.id` its thermal noise
    /// and `.1overf` its flicker noise of a MOSFET's channel, or
    /// `onoise_total_<device>`; none where `inside` names none, refused where
    /// it names more than one.
    fn noise_share(&self, cells: &Cells, inside: &str) -> Result<Option<Resolved>, String> {
        let mut found: Vec<Resolved> = Vec::new();
        let mut take = |device: &str, quantity: &str| {
            if let Ok(card) = self.device(cells, device) {
                found.push(Resolved {
                    identity: Identity {
                        quantity: quantity.to_string(),
                        path: card.path(),
                    },
                    kind: "voltage",
                });
            }
        };
        if let Some(rest) = inside.strip_prefix("onoise_total.") {
            take(rest, "noise_total");
            if let Some(device) = rest.strip_suffix(".id") {
                take(device, "thermal_noise_total");
            }
            if let Some(device) = rest.strip_suffix(".1overf") {
                take(device, "flicker_noise_total");
            }
        }
        if let Some(device) = inside.strip_prefix("onoise_total_") {
            take(device, "noise_total");
        }
        match found.len() {
            0 => Ok(None),
            1 => Ok(found.pop()),
            _ => Err(format!(
                "v({inside}) is the noise of {} devices",
                found.len()
            )),
        }
    }

    /// The path of the node that ngspice names `lower`, walking the deck's
    /// instances from its top level: refused where it names none, or several.
    fn node(&self, lower: &str) -> Result<Vec<String>, String> {
        let mut found = self.nodes_in(0, lower)?;
        match found.len() {
            1 => Ok(found.pop().expect("one")),
            0 => Err(format!("v({lower}): no node of the deck")),
            _ => Err(format!(
                "v({lower}): {} nodes of the deck: {}",
                found.len(),
                found
                    .iter()
                    .map(|path| format!("[{}]", path.join(", ")))
                    .collect::<Vec<_>>()
                    .join(" and ")
            )),
        }
    }

    /// Every path in `scope` of a node that ngspice names `lower`: the
    /// scope's own node of the whole name, and of each instance of a
    /// subcircuit of the deck whose name, and a dot, begin it, the paths of
    /// the rest inside it.
    fn nodes_in(&self, scope: usize, lower: &str) -> Result<Vec<Vec<String>>, String> {
        let here = &self.scopes[scope];
        let mut found = Vec::new();
        if let Some(node) = here.node(lower, scope == 0)? {
            found.push(vec![node.to_string()]);
        }
        for (at, card) in here.cards.iter().enumerate() {
            if card.letter != 'x' {
                continue;
            }
            let Some(rest) = lower
                .strip_prefix(card.name.to_ascii_lowercase().as_str())
                .and_then(|rest| rest.strip_prefix('.'))
            else {
                continue;
            };
            let Some(&inner) = card
                .subcircuit
                .as_ref()
                .and_then(|target| self.subcircuits.get(&target.to_ascii_lowercase()))
            else {
                continue;
            };
            for mut path in self.nodes_in(inner, rest)? {
                path.insert(0, here.ids[at].clone());
                found.push(path);
            }
        }
        Ok(found)
    }

    /// The scope that the instances `instances` lead to from the top level,
    /// each named by its card's identity by the card rule, as an identity's
    /// path names it; refused where one isn't an instance of a subcircuit that
    /// the deck defines.
    fn scope_at(&self, instances: &[String]) -> Result<usize, String> {
        let mut scope = 0usize;
        for instance in instances {
            let here = &self.scopes[scope];
            let Some(index) = here.ids.iter().position(|id| id == instance) else {
                return Err(format!("the deck has no card {instance} there"));
            };
            let card = &here.cards[index];
            let target = card
                .subcircuit
                .as_deref()
                .filter(|_| card.letter == 'x')
                .map(str::to_ascii_lowercase);
            let Some(inner) = target.and_then(|target| self.subcircuits.get(&target).copied())
            else {
                return Err(format!(
                    "{} is no instance of a subcircuit that the deck defines",
                    card.name
                ));
            };
            scope = inner;
        }
        Ok(scope)
    }

    /// The identities' paths of the cards that a fixture's names `names` name,
    /// its instances from the testbench and then its own element, as the deck
    /// writes each: an instance as its card `X<name>`, of a subcircuit that the
    /// deck defines, and the element as the one card of its scope whose name
    /// is a letter and then the element's (`MM1`, `XM1` or `VVIN` of `M1` or
    /// `VIN`), or where it has none, a MOSFET that a gradient splits, as each
    /// of its fingers' cards, `XM1_f0`, `XM1_f1`, … (`XM1_f0_1` where another
    /// card is `XM1_f0`), ASCII case folded, each by its card's identity by the
    /// card rule; refused, in words, where the deck has no such card, or two
    /// of the element's own name.
    pub fn card_paths_of(&self, names: &[String]) -> Result<Vec<Vec<String>>, String> {
        let Some((own, instances)) = names.split_last() else {
            return Err("no names name no card".to_string());
        };
        let (path, scope) = self.instances_of(instances)?;
        let here = &self.scopes[scope];
        Ok(self
            .element_cards(scope, own)?
            .into_iter()
            .map(|at| {
                let mut found = path.clone();
                found.push(here.ids[at].clone());
                found
            })
            .collect())
    }

    /// The cards of the scope `scope` that the element `own` is, as
    /// [`Deck::card_paths_of`] finds them: the one whose name is a letter and
    /// then the element's, or else each of its fingers' cards.
    fn element_cards(&self, scope: usize, own: &str) -> Result<Vec<usize>, String> {
        let here = &self.scopes[scope];
        let lower = own.to_ascii_lowercase();
        let whole: Vec<usize> = (0..here.cards.len())
            .filter(|&at| {
                let name = here.cards[at].name.to_ascii_lowercase();
                name.len() == lower.len() + 1 && name.ends_with(&lower)
            })
            .collect();
        match whole.as_slice() {
            [one] => return Ok(vec![*one]),
            [] => {}
            _ => return Err(format!("the deck has two cards of the element {own} there")),
        }
        let fingers: Vec<usize> = (0..here.cards.len())
            .filter(|&at| {
                let name = here.cards[at].name.to_ascii_lowercase();
                name.get(1..)
                    .and_then(|rest| rest.strip_prefix(&lower))
                    .and_then(|rest| rest.strip_prefix("_f"))
                    .is_some_and(|index| {
                        let (finger, clash) = index.split_once('_').unwrap_or((index, "0"));
                        [finger, clash].iter().all(|digits| {
                            !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
                        })
                    })
            })
            .collect();
        if fingers.is_empty() {
            return Err(format!("the deck has no card of the element {own} there"));
        }
        Ok(fingers)
    }

    /// The vector that ngspice names the voltage at the terminal at
    /// `position` of `card`, in its card's order, of the subcircuit that a
    /// fixture's instances `instances` reach: the node that the card joins
    /// there, named as [`Deck::node_vector`] names it, so that a terminal that
    /// a look's meter moves onto a node of its own, which the deck carries up
    /// to the testbench, is named by the meter's side of it, the deck's own
    /// card says, whatever a binding says; none where the card joins it to
    /// the ground, which no vector holds. Refused where the deck has no such
    /// card or terminal, or where an element's fingers' cards join it to two
    /// nodes.
    pub fn terminal_vector(
        &self,
        instances: &[String],
        card: TerminalCard<'_>,
        position: usize,
    ) -> Result<Option<String>, String> {
        let (_, scope) = self.instances_of(instances)?;
        let here = &self.scopes[scope];
        let cards = match card {
            TerminalCard::Named(name) => match here.card(&name.to_ascii_lowercase())? {
                Some(at) => vec![at],
                None => return Err(format!("the deck has no card {name} there")),
            },
            TerminalCard::Element(name) => self.element_cards(scope, name)?,
        };
        let mut nodes = BTreeSet::new();
        for at in &cards {
            let found = &here.cards[*at];
            let node = found.nodes.get(position).ok_or_else(|| {
                format!(
                    "the card {} joins no node at its terminal {}",
                    found.name,
                    position + 1
                )
            })?;
            nodes.insert(node.clone());
        }
        let node = match nodes.len() {
            1 => nodes.pop_first().expect("one node"),
            _ => {
                return Err(format!(
                    "the cards {} join their terminal {} to {} nodes",
                    cards
                        .iter()
                        .map(|at| here.cards[*at].name.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                    position + 1,
                    nodes.len()
                ));
            }
        };
        if node == GROUND {
            return Ok(None);
        }
        let read = self.node_vector(instances, &node)?;
        Ok((read != format!("v({GROUND})")).then_some(read))
    }

    /// The identities' path of the instances that a fixture's names
    /// `instances` name, each as its card `X<name>` of a subcircuit that the
    /// deck defines; refused, in words, where one names none.
    pub fn instance_path_of(&self, instances: &[String]) -> Result<Vec<String>, String> {
        self.instances_of(instances).map(|(path, _)| path)
    }

    /// The vector that ngspice names the voltage of `node`, a node of the
    /// subcircuit that a fixture's instances `instances` reach, each as its
    /// card `X<name>`, as the deck writes it: `v(x<I>.….<node>)` of a node
    /// of the subcircuit's own; and of a port of it, as ngspice names a port's
    /// node as its parent's, the node that the instance's card joins the port
    /// to, and so up to a scope of which it is no port, `v(<net>)` at the
    /// top. So a node that a look's meter carries up to the testbench, a port
    /// of each subcircuit on its way, is named by the deck's own connections,
    /// whatever a binding says of it; or why the deck has no such instances.
    pub fn node_vector(&self, instances: &[String], node: &str) -> Result<String, String> {
        let mut scopes = Vec::with_capacity(instances.len() + 1);
        let mut cards = Vec::with_capacity(instances.len());
        let mut scope = 0usize;
        scopes.push(scope);
        for instance in instances {
            let here = &self.scopes[scope];
            let Some(index) = here.card(&format!("x{}", instance.to_ascii_lowercase()))? else {
                return Err(format!("the deck has no instance of {instance} there"));
            };
            let card = &here.cards[index];
            let Some(inner) = card
                .subcircuit
                .as_deref()
                .and_then(|target| self.subcircuits.get(&target.to_ascii_lowercase()).copied())
            else {
                return Err(format!(
                    "{} is no instance of a subcircuit that the deck defines",
                    card.name
                ));
            };
            cards.push(card);
            scope = inner;
            scopes.push(scope);
        }
        let mut depth = instances.len();
        let mut named = node.to_ascii_lowercase();
        while depth > 0 {
            let Some(at) =
                (self.scopes[scopes[depth]].ordered.iter()).position(|port| *port == named)
            else {
                break;
            };
            let card = cards[depth - 1];
            named = card.nodes.get(at).cloned().ok_or_else(|| {
                format!(
                    "the instance {} joins no node to its subcircuit's port {named}",
                    card.name
                )
            })?;
            depth -= 1;
        }
        let mut parts: Vec<String> = instances[..depth]
            .iter()
            .map(|instance| format!("x{}", instance.to_ascii_lowercase()))
            .collect();
        parts.push(named);
        Ok(format!("v({})", parts.join(".")))
    }

    /// The identities' path of the instances that a fixture's names
    /// `instances` name, each as its card `X<name>` of a subcircuit that the
    /// deck defines, and the scope that they lead to.
    fn instances_of(&self, instances: &[String]) -> Result<(Vec<String>, usize), String> {
        let mut scope = 0usize;
        let mut path = Vec::with_capacity(instances.len());
        for instance in instances {
            let here = &self.scopes[scope];
            let Some(index) = here.card(&format!("x{}", instance.to_ascii_lowercase()))? else {
                return Err(format!("the deck has no instance of {instance} there"));
            };
            let card = &here.cards[index];
            let Some(inner) = card
                .subcircuit
                .as_deref()
                .and_then(|target| self.subcircuits.get(&target.to_ascii_lowercase()).copied())
            else {
                return Err(format!(
                    "{} is no instance of a subcircuit that the deck defines",
                    card.name
                ));
            };
            path.push(here.ids[index].clone());
            scope = inner;
        }
        Ok((path, scope))
    }

    /// The card that `path`, an identity's path of a card, names: its name as
    /// the deck writes it, and the subcircuit whose scope holds it, folded, ""
    /// of the top level; refused, in words, where it names none.
    pub fn card_named_at(&self, path: &[String]) -> Result<(String, String), String> {
        let Some((card, instances)) = path.split_last() else {
            return Err("an empty path names no card".to_string());
        };
        let scope = self.scope_at(instances)?;
        let here = &self.scopes[scope];
        let Some(index) = here.ids.iter().position(|id| id == card) else {
            return Err(format!("the deck has no card {card} there"));
        };
        let subcircuit = self
            .subcircuits
            .iter()
            .find(|(_, at)| **at == scope)
            .map(|(name, _)| name.clone())
            .unwrap_or_default();
        Ok((here.cards[index].name.clone(), subcircuit))
    }

    /// Whether `path`, an identity's path of a node, names one of the deck:
    /// its instances from the top level, each by its card's identity, and then
    /// a node that the innermost scope's cards or ports name, ASCII case
    /// folded, as ngspice folds a name; refused, in words, where it names none.
    pub fn node_at(&self, path: &[String]) -> Result<(), String> {
        let Some((node, instances)) = path.split_last() else {
            return Err("an empty path names no node".to_string());
        };
        let scope = &self.scopes[self.scope_at(instances)?];
        let lower = node.to_ascii_lowercase();
        if scope.nodes.contains_key(&lower) || scope.ports.contains(&lower) {
            Ok(())
        } else {
            Err(format!("the deck has no node {node} there"))
        }
    }

    /// Whether `path`, an identity's path of a card, names one of the deck:
    /// its instances from the top level and then its own, each by its card's
    /// identity by the card rule; refused, in words, where it names none.
    pub fn card_at(&self, path: &[String]) -> Result<(), String> {
        let Some((card, instances)) = path.split_last() else {
            return Err("an empty path names no card".to_string());
        };
        let scope = &self.scopes[self.scope_at(instances)?];
        if scope.ids.iter().any(|id| id == card) {
            Ok(())
        } else {
            Err(format!("the deck has no card {card} there"))
        }
    }

    /// The card that holds the device that ngspice names `name`: a device of
    /// the top level by its own name, and one inside instances as its letter,
    /// each instance and its own name, joined by dots, `m.xdut.xm1.m0`. Where
    /// the innermost instance is of a PDK's cell, which the deck doesn't
    /// define, the device is one of those that the cell builds.
    pub fn device(&self, cells: &Cells, name: &str) -> Result<Card, String> {
        let lower = name.to_ascii_lowercase();
        let parts: Vec<&str> = lower.split('.').collect();
        let (instances, own): (&[&str], &str) = match parts.as_slice() {
            [own] => (&[], *own),
            [letter, instances @ .., own] if !instances.is_empty() => {
                if letter.chars().count() != 1 || !own.starts_with(*letter) {
                    return Err(format!(
                        "{name}: no device's name: its letter isn't its own's"
                    ));
                }
                (instances, *own)
            }
            _ => return Err(format!("{name}: no device's name")),
        };
        let mut scope = 0usize;
        let mut path: Vec<String> = Vec::new();
        for (at, instance) in instances.iter().enumerate() {
            let here = &self.scopes[scope];
            let Some(index) = here.card(instance)? else {
                return Err(format!("{name}: the deck has no instance {instance} there"));
            };
            let card = &here.cards[index];
            if card.letter != 'x' {
                return Err(format!("{name}: {} is no instance", card.name));
            }
            let target = card
                .subcircuit
                .clone()
                .unwrap_or_default()
                .to_ascii_lowercase();
            path.push(here.ids[index].clone());
            if let Some(&inner) = self.subcircuits.get(&target) {
                scope = inner;
                continue;
            }
            if at + 1 != instances.len() {
                return Err(format!(
                    "{name}: {} is an instance of the cell {target}, which holds no instance",
                    card.name
                ));
            }
            let Some(devices) = cells.devices.get(&target) else {
                return Err(format!(
                    "{name}: {} is an instance of {target}, which neither the deck defines nor a PDK's cell devices name",
                    card.name
                ));
            };
            let Some(piece) = devices
                .iter()
                .find(|device| device.eq_ignore_ascii_case(own))
            else {
                return Err(format!(
                    "{name}: the cell {target} builds no device {own}, but {}",
                    devices.join(", ")
                ));
            };
            return Ok(Card {
                card: path,
                piece: if devices.len() == 1 {
                    String::new()
                } else {
                    piece.clone()
                },
                device_class: cells.class(&target),
            });
        }
        let here = &self.scopes[scope];
        let Some(index) = here.card(own)? else {
            return Err(format!("{name}: the deck has no card {own} there"));
        };
        let card = &here.cards[index];
        let device_class = match card.letter {
            'm' => "mosfet",
            'r' => "resistor",
            'c' => "capacitor",
            'd' => "diode",
            'v' | 'i' => "source",
            'x' => {
                return Err(format!(
                    "{name}: {} is an instance, not a device",
                    card.name
                ));
            }
            _ => OTHER,
        };
        path.push(here.ids[index].clone());
        Ok(Card {
            card: path,
            piece: String::new(),
            device_class,
        })
    }
}

/// A card of the deck of `found`, its line's words, and its nodes, by its
/// element letter's form.
fn card_of<'a>(found: &[&'a str]) -> Result<(DeckCard, Vec<&'a str>), String> {
    let Some((&name, rest)) = found.split_first() else {
        return Err("an empty card".to_string());
    };
    let letter = name
        .chars()
        .next()
        .map(|c| c.to_ascii_lowercase())
        .unwrap_or(' ');
    let take = |count: usize| -> Result<Vec<&'a str>, String> {
        rest.get(..count)
            .map(<[&str]>::to_vec)
            .ok_or_else(|| format!("the card {name} has fewer than {count} nodes"))
    };
    let mut subcircuit = None;
    let nodes = match letter {
        'x' => {
            let words: Vec<&str> = rest
                .iter()
                .copied()
                .take_while(|word| !word.eq_ignore_ascii_case("params:"))
                .filter(positional)
                .collect();
            let Some((target, nodes)) = words.split_last() else {
                return Err(format!("the instance {name} names no subcircuit"));
            };
            subcircuit = Some((*target).to_string());
            nodes.to_vec()
        }
        'm' => take(4)?,
        'd' | 'r' | 'c' | 'l' | 'v' | 'i' | 'b' | 'f' | 'h' | 'w' => take(2)?,
        'e' | 'g' => {
            let mut nodes = take(2)?;
            let controlled = rest.get(2..4).is_some_and(|control| {
                control.iter().all(|word| {
                    positional(word)
                        && !word.contains('(')
                        && !matches!(
                            word.to_ascii_lowercase().as_str(),
                            "value" | "poly" | "table" | "vol" | "cur" | "laplace"
                        )
                })
            });
            if controlled {
                nodes.extend(take(4)?.into_iter().skip(2));
            }
            nodes
        }
        's' => take(4)?,
        'q' | 'j' | 'z' => take(3)?,
        'k' => Vec::new(),
        _ => {
            return Err(format!(
                "the card {name}: its element {letter:?} isn't one that the resolver reads"
            ));
        }
    };
    let folded = nodes.iter().map(|node| node.to_ascii_lowercase()).collect();
    Ok((
        DeckCard {
            name: name.to_string(),
            letter,
            subcircuit,
            nodes: folded,
        },
        nodes,
    ))
}
