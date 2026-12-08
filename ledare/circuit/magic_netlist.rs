// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Magic's netlist as the extraction reads it: the strict grammar of what
//! Magic's extraction and the tools that derive from it write (`parse`),
//! with the PDK's cells and their parameters (`vocabulary`), and the text
//! that it writes again (`Spice::text`, `Spice::lines`), which the
//! extraction's typed result records line for line
//! (ledare/circuit/extraction_cards.rs) and the symmetry check's readings
//! record of it. No circuit holds SPICE text: a module of an extracted
//! netlist is a body of typed cards (circuit.proto's `Cards`,
//! ledare/circuit/cards.rs), whose values this grammar's numbers are
//! (`cards::number`). It was the grammar of a module of external SPICE until
//! step 6 of proposals/done/pdk_packages.md
//! (decisions/netlists_and_simulation.md, "Ledare writes the SPICE that ngspice
//! reads of an extracted block from the block's typed cards, ...").
//!
//! What it refuses, it refuses in the words that external_spice.py did: the
//! SpiceError of a text outside the grammar, naming the module and the line,
//! the line as Python's repr writes it; and the ValueError of a PDK that lets
//! a cell take a parameter of the netlister's own. A text of the grammar is
//! printable ASCII and newlines, so that its names fold their case as
//! ASCII's.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use circuit_cards::{DIGITS, parts};
use pdk_rust_proto::ledare::Pdk;

#[cfg(test)]
#[path = "magic_netlist_tests.rs"]
mod tests;

/// external_spice.py's `SpiceError`, as a traceback named it, which the
/// symmetry check's words of a netlist outside the grammar keep.
pub const SPICE_ERROR: &str = "ledare.circuit.external_spice.SpiceError";

/// What the names of the parameters that only the netlister writes begin
/// with (external_spice.py's `NETLISTER`).
pub const NETLISTER: &str = "ledare_stress";

/// The least resistance of an R card, in ohms (`_LEAST_OHMS`), and as
/// Python's `:g` writes it: Ledare's own, to which Magic folds what its
/// method can (`extresist minres 1`, in milliohms) and the extraction the
/// rest (ledare/toolbox/extraction/small_resistors.rs; decisions/signoff.md,
/// "Extraction joins the two nodes of a resistor that Magic leaves under 1
/// mΩ").
pub const LEAST_OHMS: f64 = 1e-3;
pub const LEAST_OHMS_WRITTEN: &str = "0.001";

/// A module's text outside the grammar: its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpiceError(pub String);

impl std::fmt::Display for SpiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SpiceError {}

/// The cells that an X or a D card may instantiate, the PDK's, each with
/// the parameters that the card may give it, by the cell's name: the
/// subcircuits, of X cards, and the models, of D cards.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Vocabulary {
    pub subcircuits: BTreeMap<String, BTreeSet<String>>,
    pub models: BTreeMap<String, BTreeSet<String>>,
}

/// The cells and the parameters of the descriptor `pdk`'s classes, as an
/// extracted netlist writes them: each MOSFET class's cells with
/// `mosfet_parameters`, the PDK's cards' facts' (ledare/toolbox/spice), each
/// resistor's cell and each capacitor's, and its extracted cell, with their
/// `SpiceGeometry`'s width and length, and each diode's cell with its
/// `DiodeSpice`'s area and perimeter, a subcircuit's or a model's. None
/// without a PDK. The words of the ValueError of a cell that may be given a
/// parameter of the netlister's own, the first of the cells in the order
/// that the Python's dicts kept them, and of its parameters in their order.
pub fn vocabulary(pdk: Option<(&Pdk, &[String])>) -> Result<Vocabulary, String> {
    let Some((pdk, mosfet_parameters)) = pdk else {
        return Ok(Vocabulary::default());
    };
    let mut found = Vocabulary::default();
    // The cells in the order that the Python's dicts first held them.
    let mut order: Vec<(bool, String)> = Vec::new();
    let named = |names: &[&str]| -> BTreeSet<String> {
        names
            .iter()
            .filter(|name| !name.is_empty())
            .map(|name| name.to_string())
            .collect()
    };
    let mut put = |model: bool, cell: &str, parameters: BTreeSet<String>| {
        let cells = if model {
            &mut found.models
        } else {
            &mut found.subcircuits
        };
        if cells.insert(cell.to_string(), parameters).is_none() {
            order.push((model, cell.to_string()));
        }
    };
    let mosfets: BTreeSet<String> = mosfet_parameters.iter().cloned().collect();
    for class in &pdk.device_classes {
        for mosfet in [&class.nmos, &class.pmos] {
            put(false, &mosfet.cell, mosfets.clone());
        }
    }
    for resistor in &pdk.resistor_classes {
        put(
            false,
            &resistor.cell,
            named(&[&resistor.spice.width, &resistor.spice.length]),
        );
    }
    for capacitor in &pdk.capacitor_classes {
        for cell in [&capacitor.cell, &capacitor.extracted_cell] {
            if !cell.is_empty() {
                put(
                    false,
                    cell,
                    named(&[&capacitor.spice.width, &capacitor.spice.length]),
                );
            }
        }
    }
    for diode in &pdk.diode_classes {
        put(
            !diode.spice.subcircuit,
            &diode.cell,
            named(&[&diode.spice.area, &diode.spice.perimeter]),
        );
    }
    // The subcircuits first, then the models, as the Python walked them.
    order.sort_by_key(|(model, _)| *model);
    for (model, cell) in &order {
        let cells = if *model {
            &found.models
        } else {
            &found.subcircuits
        };
        for parameter in &cells[cell] {
            if parameter.to_lowercase().starts_with(NETLISTER) {
                return Err(format!(
                    "{}: {cell} may be given {parameter}, but only the netlister writes a \
                     parameter whose name begins with {NETLISTER}",
                    pdk.name
                ));
            }
        }
    }
    Ok(found)
}

/// An element card: its words, as read, without its end comment; the
/// number of its line in the text; and its end comment, with the blank
/// before its ";", or none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub words: Vec<String>,
    pub line: usize,
    pub comment: String,
}

/// A card's parts, as external_spice.py's `Card` gave them of its public
/// fields as they stand, edited or not: None where the Python raised its
/// IndexError, of no words, or of no word but its parameters.
impl Card {
    /// Its first word.
    pub fn name(&self) -> Option<&str> {
        self.words.first().map(String::as_str)
    }

    /// Its kind, its first word's first letter: R, C, X or D.
    pub fn kind(&self) -> Option<char> {
        self.words.first()?.chars().next()
    }

    /// Its words before its parameters: its name, its nodes, and its value,
    /// its cell or its model.
    pub fn positional(&self) -> Vec<&str> {
        (self.words.iter())
            .filter(|word| !word.contains('='))
            .map(String::as_str)
            .collect()
    }

    /// Its words between its name and its last positional one, as
    /// `positional[1:-1]` slices them.
    pub fn nodes(&self) -> Vec<&str> {
        let positional = self.positional();
        match positional.len() {
            0..=2 => Vec::new(),
            n => positional[1..n - 1].to_vec(),
        }
    }

    /// An X card's cell, a D card's model, or an R or a C card's value.
    pub fn cell(&self) -> Option<&str> {
        self.positional().last().copied()
    }

    /// Its parameters' values, by their names, as a dict of them keeps
    /// them: in the order first named, the last value of a name.
    pub fn parameters(&self) -> Vec<(&str, &str)> {
        let mut found: Vec<(&str, &str)> = Vec::new();
        for word in self.words.iter().filter(|word| word.contains('=')) {
            let (name, value) = word.split_once('=').expect("a parameter's '='");
            match found.iter_mut().find(|(known, _)| *known == name) {
                Some(entry) => entry.1 = value,
                None => found.push((name, value)),
            }
        }
        found
    }

    /// The card as the text writes it.
    pub fn text(&self) -> String {
        format!("{}{}", self.words.join(" "), self.comment)
    }
}

/// An item of a subcircuit's body: an element card or a comment line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Card(Card),
    Comment(String),
}

/// A module's text, parsed: its comment lines before its subcircuit; its
/// subcircuit's name and pins, and how many of them each line of its
/// `.subckt` card has, the first's and each `+` line's; its element cards,
/// with any comment lines between them; its `.ends` card's words; and its
/// comment lines after that, the last empty where the text ends in a
/// newline.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spice {
    pub head: Vec<String>,
    pub subckt: String,
    pub pins: Vec<String>,
    pub widths: Vec<usize>,
    pub body: Vec<Item>,
    pub ends: Vec<String>,
    pub tail: Vec<String>,
}

impl Spice {
    pub fn cards(&self) -> impl Iterator<Item = &Card> {
        self.body.iter().filter_map(|item| match item {
            Item::Card(card) => Some(card),
            Item::Comment(_) => None,
        })
    }

    /// Its comment lines, each with its newline, in order.
    pub fn comments(&self) -> String {
        let body = self.body.iter().filter_map(|item| match item {
            Item::Comment(line) => Some(line),
            Item::Card(_) => None,
        });
        (self.head.iter().chain(body).chain(&self.tail))
            .map(|line| format!("{line}\n"))
            .collect()
    }

    /// The lines that ngspice reads: the `.subckt` card on one line, each
    /// element card's words, or those of `cards` in their place, separated
    /// by one blank, and the `.ends` card.
    pub fn lines(&self, cards: Option<&[Vec<String>]>) -> Vec<String> {
        let mut found = vec![
            [".subckt", &self.subckt]
                .into_iter()
                .chain(self.pins.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join(" "),
        ];
        match cards {
            Some(cards) => found.extend(cards.iter().map(|words| words.join(" "))),
            None => found.extend(self.cards().map(|card| card.words.join(" "))),
        }
        found.push(self.ends.join(" "));
        found
    }

    /// The whole text, its comment lines and its cards' end comments too,
    /// as it was read where nothing changed; of fields edited, as the Python
    /// writes them, each line of the `.subckt` card its width's pins of
    /// those that there are, as a slice past their end gives fewer or none,
    /// of any widths: summed without overflowing, as Python's ints are, a
    /// sum past every pin as good as Python's larger one.
    pub fn text(&self) -> String {
        let mut lines: Vec<String> = self.head.clone();
        let mut start = 0;
        for (index, &width) in self.widths.iter().enumerate() {
            let first: Vec<&str> = if index == 0 {
                vec![".subckt", &self.subckt]
            } else {
                vec!["+"]
            };
            let (from, to) = (
                start.min(self.pins.len()),
                start.saturating_add(width).min(self.pins.len()),
            );
            let pins = self.pins[from..to].iter().map(String::as_str);
            lines.push(first.into_iter().chain(pins).collect::<Vec<_>>().join(" "));
            start = start.saturating_add(width);
        }
        for item in &self.body {
            lines.push(match item {
                Item::Comment(line) => line.clone(),
                Item::Card(card) => card.text(),
            });
        }
        lines.push(self.ends.join(" "));
        lines.extend(self.tail.iter().cloned());
        lines.join("\n")
    }
}

/// Why a subcircuit named `name` isn't what ngspice reads, or None where it
/// is: `temper`, `gnd` and `0`, in any case (external_spice.py's
/// `reserved_subcircuit`).
pub fn reserved_subcircuit(name: &str) -> Option<&'static str> {
    match name.to_lowercase().as_str() {
        "temper" => Some(
            "on which ngspice 47 crashes, as it reads it in an X card as an expression's \
             temperature (inpcom.c, `inp_temper_compat`)",
        ),
        "gnd" => Some(
            "which ngspice reads as the global ground's, 0, in an X card but not in the .subckt \
             card, so that the instance finds no subcircuit",
        ),
        "0" => Some("the global ground's"),
        _ => None,
    }
}

/// Whether `word` is `[A-Za-z0-9_]*` from `from`.
fn alnum(word: &[u8]) -> bool {
    word.iter().all(|&b| b.is_ascii_alphanumeric() || b == b'_')
}

/// `_NAME`, `[RCXD][A-Za-z0-9_]*`, whole.
fn is_name(word: &str) -> bool {
    let bytes = word.as_bytes();
    matches!(bytes.first(), Some(b'R' | b'C' | b'X' | b'D')) && alnum(&bytes[1..])
}

/// `_CELL`, `[A-Za-z][A-Za-z0-9_]*`, whole.
fn is_cell(word: &str) -> bool {
    let bytes = word.as_bytes();
    bytes.first().is_some_and(u8::is_ascii_alphabetic) && alnum(&bytes[1..])
}

/// `_NODE`, `[A-Za-z_][A-Za-z0-9_]*(\.[A-Za-z0-9_]+)*`, whole.
fn is_node(word: &str) -> bool {
    let mut parts = word.split('.');
    let first = parts.next().unwrap_or_default().as_bytes();
    let starts = first
        .first()
        .is_some_and(|&b| b.is_ascii_alphabetic() || b == b'_');
    starts && alnum(&first[1..]) && parts.all(|part| !part.is_empty() && alnum(part.as_bytes()))
}

/// `_GENERATED`, `[A-Za-z_][A-Za-z0-9_]*#`, whole: a name that Magic made
/// up.
fn is_generated(word: &str) -> bool {
    let Some(stem) = word.strip_suffix('#') else {
        return false;
    };
    let bytes = stem.as_bytes();
    bytes
        .first()
        .is_some_and(|&b| b.is_ascii_alphabetic() || b == b'_')
        && alnum(&bytes[1..])
}

/// The words of line `number`, `line`, of a card: the SpiceError of a
/// blank where the grammar has none.
fn words<'a>(module: &str, number: usize, line: &'a str) -> Result<Vec<&'a str>, SpiceError> {
    let found: Vec<&str> = line.split(' ').collect();
    if found.contains(&"") {
        return Err(SpiceError(format!(
            "{module}: line {number} has a blank where the grammar has none: {}",
            ledare_literals::quoted(line)
        )));
    }
    Ok(found)
}

/// That `value` is a number of the grammar, of a card of `kind`'s value or
/// parameter (`_check_value`); else `refuse`'s error. A C card's value and a
/// parameter may have any of the number's scale's suffixes, those of Magic's
/// `esSIvalue` from femto to milli; an R card's value has none.
fn check_value(
    kind: char,
    value: &str,
    refuse: &dyn Fn(String) -> SpiceError,
) -> Result<(), SpiceError> {
    let Some(suffix) = parts(value)
        .filter(|found| found.digits <= DIGITS)
        .map(|found| found.suffix)
    else {
        return Err(refuse(format!(
            "has a value that isn't a number of the grammar: {value}"
        )));
    };
    if kind == 'R' && suffix.is_some() {
        return Err(refuse(format!(
            "has a value whose scale's suffix the grammar doesn't have on an R card (none): \
             {value}"
        )));
    }
    Ok(())
}

/// That `node` is a node of the grammar (`_check_node`).
fn check_node(
    module: &str,
    number: usize,
    line: &str,
    node: &str,
    generated: bool,
) -> Result<(), SpiceError> {
    // The line's repr only where it is refused, so that a header of many
    // pins is checked in time linear in it.
    let shown = || ledare_literals::quoted(line);
    if !is_node(node) && !(generated && is_generated(node)) {
        return Err(SpiceError(format!(
            "{module}: line {number} has a node outside the grammar: {node}: {}",
            shown()
        )));
    }
    let lower = node.to_ascii_lowercase();
    if lower == "0" || lower == "gnd" {
        return Err(SpiceError(format!(
            "{module}: line {number} has the node {node}, which ngspice takes as the global \
             ground: {}",
            shown()
        )));
    }
    if lower == "temper" {
        return Err(SpiceError(format!(
            "{module}: line {number} has the node {node}, which ngspice reads as an \
             expression's temperature: {}",
            shown()
        )));
    }
    Ok(())
}

/// Line `number`, `line`, read as an element card (`_element`); with
/// `least`, an R card's value at least `LEAST_OHMS`.
fn element(
    module: &str,
    number: usize,
    line: &str,
    vocabulary: &Vocabulary,
    generated: bool,
    least: bool,
) -> Result<Card, SpiceError> {
    let (body, comment) = match line.find(" ;") {
        Some(at) => (&line[..at], &line[at..]),
        None => (line, ""),
    };
    if comment.is_empty() && line.contains(';') {
        return Err(SpiceError(format!(
            "{module}: line {number} has a ';' that doesn't begin an end comment: {}",
            ledare_literals::quoted(line)
        )));
    }
    let found = words(module, number, body)?;
    let refuse = |what: String| {
        SpiceError(format!(
            "{module}: line {number} {what}: {}",
            ledare_literals::quoted(line)
        ))
    };
    if !is_name(found[0]) {
        return Err(refuse(
            "isn't an element card of the grammar, whose name begins with R, C, X or D and is \
             letters, digits and _"
                .to_string(),
        ));
    }
    let positional: Vec<&str> = found.iter().copied().filter(|w| !w.contains('=')).collect();
    if positional[..] != found[..positional.len()] {
        return Err(refuse(
            "has a positional word after a parameter".to_string(),
        ));
    }
    let kind = found[0].chars().next().expect("a name's letter");
    let empty = BTreeSet::new();
    let allowed: &BTreeSet<String> = match kind {
        'R' | 'C' => {
            if positional.len() != 4 {
                return Err(refuse(format!(
                    "is an {kind} card without two nodes and a value"
                )));
            }
            check_value(kind, positional[3], &refuse)?;
            if least
                && kind == 'R'
                && circuit_cards::number(positional[3], 0).is_ok_and(|ohms| ohms < LEAST_OHMS)
            {
                return Err(refuse(format!(
                    "has a resistance below {LEAST_OHMS_WRITTEN} ohm, the least that the \
                     grammar has"
                )));
            }
            if found.len() > 4 {
                return Err(refuse(format!(
                    "gives an {kind} card a parameter, which the grammar has none of"
                )));
            }
            &empty
        }
        'X' => {
            if positional.len() < 3 {
                return Err(refuse(
                    "is an X card without its nodes and its cell".to_string(),
                ));
            }
            let cell = positional[positional.len() - 1];
            let Some(parameters) = vocabulary.subcircuits.get(cell) else {
                return Err(refuse(format!(
                    "instantiates {cell}, which isn't one of the PDK's cells"
                )));
            };
            parameters
        }
        _ => {
            if positional.len() != 4 {
                return Err(refuse(
                    "is a D card without its anode, its cathode and its model".to_string(),
                ));
            }
            let model = positional[3];
            let Some(parameters) = vocabulary.models.get(model) else {
                return Err(refuse(format!(
                    "is of {model}, which isn't one of the PDK's diodes' models"
                )));
            };
            parameters
        }
    };
    let end = if kind == 'X' { positional.len() - 1 } else { 3 };
    for node in &positional[1..end] {
        check_node(module, number, line, node, generated)?;
    }
    let mut seen: HashSet<&str> = HashSet::new();
    for word in &found[positional.len()..] {
        let (name, value) = word.split_once('=').expect("a parameter's '='");
        if name.to_ascii_lowercase().starts_with(NETLISTER) {
            return Err(refuse(format!(
                "gives {name}, a parameter of the netlister's own, which only it writes"
            )));
        }
        if !allowed.contains(name) {
            // `', '.join(sorted(allowed)) or 'none'`: of no name, or of an
            // empty one alone, "none".
            let joined = allowed.iter().cloned().collect::<Vec<_>>().join(", ");
            let named = if joined.is_empty() {
                "none".to_string()
            } else {
                joined
            };
            return Err(refuse(format!(
                "gives {name}, which isn't one of the parameters that the grammar gives {} \
                 ({named})",
                positional[positional.len() - 1]
            )));
        }
        if !seen.insert(name) {
            return Err(refuse(format!("gives {name} twice")));
        }
        check_value(kind, value, &refuse)?;
    }
    Ok(Card {
        words: found.iter().map(|w| w.to_string()).collect(),
        line: number,
        comment: comment.to_string(),
    })
}

/// That no two of `names` differ in case alone, and, of the cards' names,
/// that none is twice (`_check_cases`).
fn check_cases(module: &str, what: &str, names: &[&str]) -> Result<(), SpiceError> {
    let mut by_lower: HashMap<String, &str> = HashMap::new();
    for name in names {
        let other = *by_lower.entry(name.to_ascii_lowercase()).or_insert(name);
        if other != *name {
            return Err(SpiceError(format!(
                "{module}: {what} {other} and {name} differ in case alone, which ngspice doesn't \
                 tell apart"
            )));
        }
    }
    if what == "cards' names" {
        let twice = twice(names);
        if !twice.is_empty() {
            return Err(SpiceError(format!(
                "{module}: two cards are named {}",
                twice.join(", ")
            )));
        }
    }
    Ok(())
}

/// The names that `names` holds more than once, sorted.
fn twice<'a>(names: &[&'a str]) -> Vec<&'a str> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for name in names {
        *counts.entry(name).or_default() += 1;
    }
    let found: BTreeSet<&str> = (counts.into_iter())
        .filter(|(_, n)| *n > 1)
        .map(|(name, _)| name)
        .collect();
    found.into_iter().collect()
}

/// `text`, the SPICE text of module `module`, parsed by the grammar, with
/// the cells of `vocabulary`; with `generated`, Magic's own text, whose
/// nodes may have the names that it made up (external_spice.py's `parse`).
/// The SpiceError, naming the module and the line, of a text outside the
/// grammar.
pub fn parse(
    module: &str,
    text: &str,
    vocabulary: &Vocabulary,
    generated: bool,
) -> Result<Spice, SpiceError> {
    parse_with(module, text, vocabulary, generated, true)
}

/// Magic's own text of module `module`, `text`, as its extraction writes
/// it, parsed as `parse` parses it with `generated`, but for an R card's
/// value, which may be under `LEAST_OHMS`: Magic leaves a resistor under its
/// `minres` where its method can't fold it, and the extraction joins each
/// such resistor's two nodes before the netlist leaves it
/// (ledare/toolbox/extraction/small_resistors.rs).
pub fn parse_extracted(
    module: &str,
    text: &str,
    vocabulary: &Vocabulary,
) -> Result<Spice, SpiceError> {
    parse_with(module, text, vocabulary, true, false)
}

/// `parse`, an R card's value at least `LEAST_OHMS` where `least`.
fn parse_with(
    module: &str,
    text: &str,
    vocabulary: &Vocabulary,
    generated: bool,
    least: bool,
) -> Result<Spice, SpiceError> {
    if let Some((at, bad)) = text
        .char_indices()
        .find(|&(_, c)| c != '\n' && !(' '..='~').contains(&c))
    {
        let number = text[..at].matches('\n').count() + 1;
        return Err(SpiceError(format!(
            "{module}: line {number} has the character {}, which the grammar doesn't have",
            ledare_literals::quoted(&bad.to_string())
        )));
    }
    let mut head: Vec<String> = Vec::new();
    let mut header: Option<Vec<&str>> = None;
    let mut pins: Vec<&str> = Vec::new();
    let mut widths: Vec<usize> = Vec::new();
    let mut body: Vec<Item> = Vec::new();
    let mut ends: Option<Vec<&str>> = None;
    let mut tail: Vec<String> = Vec::new();
    let mut continuing = false;
    for (index, line) in text.split('\n').enumerate() {
        let number = index + 1;
        if line.is_empty() || line.starts_with('*') {
            continuing = false;
            if header.is_none() {
                head.push(line.to_string());
            } else if ends.is_none() {
                body.push(Item::Comment(line.to_string()));
            } else {
                tail.push(line.to_string());
            }
            continue;
        }
        if ends.is_some() {
            return Err(SpiceError(format!(
                "{module}: line {number} follows the subcircuit's .ends: {}",
                ledare_literals::quoted(line)
            )));
        }
        let found = words(module, number, line)?;
        if found[0] == "+" {
            if !continuing {
                return Err(SpiceError(format!(
                    "{module}: line {number} continues no .subckt card right before it: {}",
                    ledare_literals::quoted(line)
                )));
            }
            for pin in &found[1..] {
                check_node(module, number, line, pin, generated)?;
            }
            pins.extend(&found[1..]);
            widths.push(found.len() - 1);
            continue;
        }
        continuing = false;
        let Some(subckt) = header.as_ref() else {
            if found[0] != ".subckt" || found.len() < 2 {
                return Err(SpiceError(format!(
                    "{module}: line {number} isn't the .subckt card that begins the text: {}",
                    ledare_literals::quoted(line)
                )));
            }
            if !is_cell(found[1]) {
                return Err(SpiceError(format!(
                    "{module}: line {number} names a subcircuit outside the grammar: {}",
                    found[1]
                )));
            }
            if let Some(reserved) = reserved_subcircuit(found[1]) {
                return Err(SpiceError(format!(
                    "{module}: line {number} names the subcircuit {}, {reserved}",
                    found[1]
                )));
            }
            for pin in &found[2..] {
                check_node(module, number, line, pin, generated)?;
            }
            pins = found[2..].to_vec();
            widths = vec![found.len() - 2];
            header = Some(found);
            continuing = true;
            continue;
        };
        if found[0] == ".ends" {
            if found.len() > 2 || (found.len() == 2 && found[1] != subckt[1]) {
                return Err(SpiceError(format!(
                    "{module}: line {number} isn't the .ends of {}: {}",
                    subckt[1],
                    ledare_literals::quoted(line)
                )));
            }
            ends = Some(found);
            continue;
        }
        body.push(Item::Card(element(
            module, number, line, vocabulary, generated, least,
        )?));
    }
    let (Some(header), Some(ends)) = (header, ends) else {
        return Err(SpiceError(format!(
            "{module}: the text holds no subcircuit from .subckt to .ends"
        )));
    };
    let doubled = twice(&pins);
    if !doubled.is_empty() {
        return Err(SpiceError(format!(
            "{module}: the subcircuit has the pin {} twice",
            doubled.join(", ")
        )));
    }
    let cards: Vec<&Card> = (body.iter())
        .filter_map(|item| match item {
            Item::Card(card) => Some(card),
            Item::Comment(_) => None,
        })
        .collect();
    let mut nodes: Vec<&str> = pins.clone();
    for card in &cards {
        nodes.extend(card.nodes());
    }
    check_cases(module, "pins and nodes", &nodes)?;
    let names: Vec<&str> = cards
        .iter()
        .map(|card| card.name().unwrap_or_default())
        .collect();
    check_cases(module, "cards' names", &names)?;
    let instances: HashMap<String, &Card> = (cards.iter())
        .filter(|card| card.kind() == Some('X'))
        .map(|card| (card.name().unwrap_or_default().to_ascii_lowercase(), *card))
        .collect();
    let mut checked: HashSet<&str> = HashSet::new();
    for node in &nodes {
        if !checked.insert(node) {
            continue;
        }
        // ngspice names a node inside an instance by the instance's name, a
        // dot and its own, so only a node of a dot can be one; `x0` alone
        // beside X0 is a node of its own.
        let Some((first, _)) = node.split_once('.') else {
            continue;
        };
        if let Some(instance) = instances.get(&first.to_ascii_lowercase()) {
            return Err(SpiceError(format!(
                "{module}: the node {node} is named as a node inside {}, line {}, which ngspice \
                 would join it to; rename the net",
                instance.name().unwrap_or_default(),
                instance.line
            )));
        }
    }
    let owned = |words: Vec<&str>| words.into_iter().map(str::to_string).collect::<Vec<_>>();
    Ok(Spice {
        head,
        subckt: header[1].to_string(),
        pins: owned(pins),
        widths,
        body,
        ends: owned(ends),
        tail,
    })
}
