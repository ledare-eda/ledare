// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the extraction reads of Magic's `.ext` and `.res.ext` files (see
//! Magic's ext(5)), as extraction.py read them: each transistor's point
//! (`points`), each MIM capacitor's top plate (`plate_points`), the
//! substrate's nodes (`substrates`) and the nodes' locations (`nodes`); and,
//! which the Python didn't read, each diode's junction, exact
//! (`diode_junctions`), and each PDK resistor's point (`resistor_points`).
//! Words are Python's `str.split`'s, quoted nodes `re.findall(r'"([^"]*)"')`'s,
//! numbers Rust's parse's and Python's `round`'s; what Python raised, it raises.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use card_format_rust_proto::ledare::toolbox::spice::CardFormat;
use circuit::devices;
use magic_ext2spice::Scaling;
use magic_netlist::{Card as Parsed, Spice};
use net_names::{Card, Raised};
use pdk_rust_proto::ledare::Pdk;

/// `line`'s words, as Python's `str.split()` parts them: at runs of
/// whitespace, none empty.
pub fn words(line: &str) -> Vec<&str> {
    line.split(python_format::is_space)
        .filter(|word| !word.is_empty())
        .collect()
}

/// The quoted strings of `text`, each between a pair of `"`, left to right,
/// as `re.findall(r'"([^"]*)"', text)` finds them.
pub fn quoted(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('"') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('"') else {
            break;
        };
        found.push(&after[..close]);
        rest = &after[close + 1..];
    }
    found
}

/// The kinds of record of a `.ext` file that the extraction reads or
/// passes by on purpose, each as Magic 8.3 writes it of a flat cell
/// (ext(5)): its tech, version, style, scale, resistance classes and
/// timestamp; the devices' parameters' names; its ports, nodes, substrate,
/// capacitances and devices; and the other names of a node of two labels,
/// which the extraction passes by, as it names a net by its place. Another
/// kind is refused, by its name.
pub const EXT_KINDS: [&str; 13] = [
    "tech",
    "version",
    "style",
    "scale",
    "resistclasses",
    "timestamp",
    "parameters",
    "port",
    "node",
    "substrate",
    "cap",
    "device",
    "equiv",
];

/// The kinds of record of a `.res.ext` file, as Magic's resistance
/// extraction writes them: its scale, the networks' nodes, resistors and
/// capacitances, the devices on them, and the nodes that the networks
/// replace.
pub const RES_EXT_KINDS: [&str; 6] = ["scale", "rnode", "resist", "cap", "device", "killnode"];

/// The cells of the PDK's devices, by the kind of device that Magic writes
/// of each (`device_cells`): of a MOSFET, a capacitor, a resistor and a
/// diode.
#[derive(Debug, Clone, Default)]
pub struct DeviceCells<'a> {
    pub mosfets: HashSet<&'a str>,
    pub capacitors: HashSet<&'a str>,
    pub resistors: HashSet<&'a str>,
    pub diodes: HashSet<&'a str>,
}

/// The cells of `pdk`'s devices: its MOSFETs', its capacitors' as the
/// schematic and as Magic name them, its resistors' and its diodes'.
#[must_use]
pub fn device_cells(pdk: &Pdk) -> DeviceCells<'_> {
    fn named<'a>(names: impl Iterator<Item = &'a str>) -> HashSet<&'a str> {
        names.filter(|name| !name.is_empty()).collect()
    }
    DeviceCells {
        mosfets: named(
            (pdk.device_classes.iter()).flat_map(|c| [c.nmos.cell.as_str(), c.pmos.cell.as_str()]),
        ),
        capacitors: named(
            (pdk.capacitor_classes.iter())
                .flat_map(|c| [c.cell.as_str(), c.extracted_cell.as_str()]),
        ),
        resistors: named(pdk.resistor_classes.iter().map(|c| c.cell.as_str())),
        diodes: named(pdk.diode_classes.iter().map(|c| c.cell.as_str())),
    }
}

fn refused(words: String) -> Raised {
    Raised::new("refused", words)
}

/// What a word of a record is, as Magic writes it: a name in quotes, which
/// opens and closes them, of no other quote; a whole number; a number; a
/// word of no quote; or two whole numbers, a comma between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Quoted,
    Whole,
    Number,
    Word,
    Pair,
}

impl Field {
    fn holds(self, word: &str) -> bool {
        match self {
            Field::Quoted => {
                word.len() >= 2
                    && word.starts_with('"')
                    && word.ends_with('"')
                    && !word[1..word.len() - 1].contains('"')
            }
            Field::Whole => word.parse::<i64>().is_ok(),
            Field::Number => word.parse::<f64>().is_ok_and(f64::is_finite),
            Field::Word => !word.is_empty() && !word.contains('"'),
            Field::Pair => word
                .split_once(',')
                .is_some_and(|(a, b)| Field::Whole.holds(a) && Field::Whole.holds(b)),
        }
    }
}

/// Whether `given`, a record's words after its kind, are `shape` exactly,
/// then each of `rest` as many as follow.
fn shaped(given: &[&str], shape: &[Field], rest: Option<&[Field]>) -> bool {
    if given.len() < shape.len() || (rest.is_none() && given.len() != shape.len()) {
        return false;
    }
    let (head, tail) = given.split_at(shape.len());
    head.iter().zip(shape).all(|(w, f)| f.holds(w))
        && tail
            .iter()
            .all(|w| rest.is_some_and(|r| r.iter().any(|f| f.holds(w))))
}

/// Why a device's record isn't one that Magic writes of Ledare's layouts,
/// of its words after its kind (`given`), none where it is: its class, its
/// model, its corners in whole units, its parameters, each a name and a
/// value, then its terminals, each quoted, of as many as its kind has, the
/// substrate first where it has one, each with its numbers.
fn device_problem(given: &[&str], cells: &DeviceCells<'_>) -> Option<String> {
    use Field::{Pair, Quoted, Whole, Word};
    if !shaped(
        &given[..given.len().min(6)],
        &[Word, Word, Whole, Whole, Whole, Whole],
        None,
    ) {
        return Some("a device without its class, its model and its corners in whole units".into());
    }
    let (class, model) = (given[0], given[1]);
    // The classes that Magic writes of the PDKs' cells: of each cell that a
    // descriptor names, its `device` lines in its tech file's extract
    // section, of the first style's default variant `()`, which the
    // extraction reads, each by the name that Magic writes of its keyword
    // (extDevTable): a MOSFET `msubckt` on both PDKs; a MIM capacitor
    // `csubckt`; a resistor `rsubckt`; a diode `msubckt` (sky130A's
    // pw2nd), `subckt` (sky130A's pd2nw), `ndiode` or `pdiode` (gf180mcuD's).
    let terminals = match class {
        "msubckt" if cells.mosfets.contains(model) => 4,
        "msubckt" | "subckt" | "ndiode" | "pdiode" if cells.diodes.contains(model) => 3,
        "csubckt" if cells.capacitors.contains(model) => 3,
        "rsubckt" if cells.resistors.contains(model) => 4,
        _ => {
            return Some(format!(
                "a device of class {class} of {model}, which Magic writes of no device of the \
                 PDK's"
            ));
        }
    };
    let rest = &given[6..];
    let first = rest
        .iter()
        .position(|w| w.contains('"'))
        .unwrap_or(rest.len());
    let parameters = rest[..first]
        .iter()
        .all(|w| w.split_once('=').is_some_and(|(n, _)| !n.is_empty()) && !w.contains('"'));
    let groups = rest[first..]
        .iter()
        .all(|w| Quoted.holds(w) || Whole.holds(w) || Pair.holds(w));
    let quoted = rest[first..].iter().filter(|w| Quoted.holds(w)).count();
    if !parameters || !groups || rest.get(first).is_none_or(|w| !Quoted.holds(w)) {
        return Some("a device whose parameters and terminals aren't Magic's".into());
    }
    (quoted != terminals).then(|| {
        format!(
            "a device of class {class} of {model} of {quoted} quoted terminals, not {terminals}"
        )
    })
}

/// Why `given`, a record's words after its kind `kind`, isn't one that
/// Magic writes, none where it is: each kind's words, each its field.
fn record_problem(kind: &str, given: &[&str], cells: &DeviceCells<'_>) -> Option<String> {
    use Field::{Number, Quoted, Whole, Word};
    let held = match kind {
        "tech" | "version" | "style" => shaped(given, &[Word], None),
        "timestamp" => shaped(given, &[Whole], None),
        "scale" => shaped(given, &[Number, Number, Number], None),
        "resistclasses" => shaped(given, &[Whole], Some(&[Whole])),
        "parameters" => {
            shaped(given, &[Word], Some(&[Word]))
                && given.len() > 1
                && given[1..].iter().all(|w| w.contains('='))
        }
        "port" => shaped(
            given,
            &[Quoted, Whole, Whole, Whole, Whole, Whole, Word],
            None,
        ),
        "node" | "substrate" => shaped(
            given,
            &[Quoted, Number, Number, Whole, Whole, Word],
            Some(&[Whole]),
        ),
        "cap" | "resist" => shaped(given, &[Quoted, Quoted, Number], None),
        "equiv" => shaped(given, &[Quoted, Quoted], None),
        "killnode" => shaped(given, &[Quoted], None),
        "rnode" => shaped(given, &[Quoted, Whole, Number, Whole, Whole, Whole], None),
        "device" => return device_problem(given, cells),
        _ => {
            return Some(format!(
                "a record of kind {kind}, which the extraction doesn't read"
            ));
        }
    };
    (!held).then(|| format!("a {kind} record whose words aren't Magic's"))
}

/// The scale record of `text`, its words, as `check_records` read it; or,
/// by its file `file`, its line and why, the refusal of a record that the
/// extraction doesn't read as Magic writes it (ext(5)): of a kind not of
/// `kinds`, or whose words aren't its kind's, each its field, a name in
/// quotes that closes them and stands alone, a whole number, a number or a
/// word (`record_problem`); a device of a class that Magic writes of no
/// device of the PDK's of its model, `cells`, or of another count of quoted
/// terminals than that kind's (`device_problem`); and a file of other than
/// one scale record. The extraction reads lengths at Magic's CIF scale, not
/// by the scale record, whose units differ from one tech file to another:
/// it holds that each of its files gives one, three numbers, the same.
///
/// # Errors
///
/// As said.
pub fn check_records(
    text: &str,
    file: &str,
    kinds: &[&str],
    cells: &DeviceCells<'_>,
) -> Result<Vec<String>, Raised> {
    let mut scale: Option<Vec<String>> = None;
    let mut scales = 0;
    for (k, line) in python_format::splitlines(text).into_iter().enumerate() {
        let given = words(line);
        let Some(&kind) = given.first() else {
            continue;
        };
        let problem = if kinds.contains(&kind) {
            record_problem(kind, &given[1..], cells)
        } else {
            Some(format!(
                "a record of kind {kind}, which the extraction doesn't read"
            ))
        };
        if let Some(why) = problem {
            return Err(refused(format!("{file}:{}: {why}: {line}", k + 1)));
        }
        if kind == "scale" {
            scales += 1;
            scale = Some(given.iter().map(|w| w.to_string()).collect());
        }
    }
    match scale {
        Some(scale) if scales == 1 => Ok(scale),
        _ => Err(refused(format!(
            "{file} has {scales} scale records, where Magic writes one"
        ))),
    }
}

/// `text`, a word of Magic's, as Rust reads a float: it has no space, as
/// `words` splits a line at them, and Magic writes no underscore in a
/// number; a ValueError, "<text> isn't a number", else.
pub fn float(text: &str) -> Result<f64, Raised> {
    text.parse::<f64>().map_err(|_| {
        Raised::new(
            "ValueError",
            format!("{} isn't a number", ledare_literals::quoted(text)),
        )
    })
}

/// `value` as Python's `round` makes an int of it: to the nearest, a half
/// to the even; its ValueError of a NaN and OverflowError of an infinity,
/// and a refusal past 64 bits, which Python's ints would have held.
pub fn round(value: f64) -> Result<i64, Raised> {
    if value.is_nan() {
        return Err(Raised::new(
            "ValueError",
            "cannot convert float NaN to integer",
        ));
    }
    if value.is_infinite() {
        return Err(Raised::new(
            "OverflowError",
            "cannot convert float infinity to integer",
        ));
    }
    let rounded = value.round_ties_even();
    if rounded.abs() >= 2f64.powi(63) {
        return Err(Raised::new(
            "refused",
            format!("{rounded} is past the 64 bits that the extraction holds"),
        ));
    }
    Ok(rounded as i64)
}

/// A point of Magic's, `x` and `y` in its units, in nm, `um_per_unit`
/// micrometres a unit.
fn nm(x: &str, y: &str, um_per_unit: f64) -> Result<(i64, i64), Raised> {
    Ok((
        round(float(x)? * um_per_unit * 1000.0)?,
        round(float(y)? * um_per_unit * 1000.0)?,
    ))
}

/// `word` without the `#` that ends Magic's generated names, all of them,
/// as `rstrip("#")` strips them.
pub fn bare(word: &str) -> &str {
    word.trim_end_matches('#')
}

/// The transistors of `spice`, the netlist that Magic extracted with
/// resistance, parsed, before its nets are named, each by its name with a
/// point of its channel, in nm, sorted (extraction.py's `_points`): from the
/// `device` lines of the cell's .res.ext file, `res_ext`, each of its model,
/// its point in Magic's units (`um_per_unit`), its substrate, gate and other
/// terminals, and its width and length, which Magic writes after its
/// terminals' names (`channel_size`); a transistor of the netlist is the
/// device of its model on the same nodes, of the width and the length that
/// its card gives in `cards`' unit of length, and those that share all of
/// these, which are in parallel and alike, are paired in the order of their
/// names and points.
///
/// # Errors
///
/// What Python raised: a point that isn't a number, or a card without its
/// parts.
pub fn points(
    spice: &Spice,
    res_ext: &str,
    um_per_unit: f64,
    cards: &CardFormat,
) -> Result<Vec<(String, i64, i64)>, Raised> {
    type Size = Option<(i64, i64)>;
    type Key = (String, String, String, BTreeSet<String>, Size);
    let mut by_nodes: HashMap<Key, Vec<(i64, i64)>> = HashMap::new();
    for line in python_format::splitlines(res_ext) {
        let found = words(line);
        if found.len() < 7 || found[0] != "device" {
            continue;
        }
        let terminals: Vec<&str> = quoted(line).into_iter().map(bare).collect();
        let [substrate, gate, one, other] = terminals[..] else {
            continue;
        };
        let point = nm(found[3], found[4], um_per_unit)?;
        let key = (
            found[2].to_string(),
            gate.to_string(),
            substrate.to_string(),
            [one.to_string(), other.to_string()].into(),
            channel_size(&found, um_per_unit)?,
        );
        by_nodes.entry(key).or_default().push(point);
    }
    let prefixes = devices::facts(devices::Kind::Mosfet).extracted_prefixes;
    let mut by_device: Vec<(Key, Vec<String>)> = Vec::new();
    let mut at: HashMap<Key, usize> = HashMap::new();
    for card in spice.cards() {
        let nodes = Card::nodes(card);
        if nodes.len() != 4 || !prefixes.contains(Card::kind(card)?) {
            continue;
        }
        let [d, g, s, b] = [0, 1, 2, 3].map(|k| bare(nodes[k]).to_string());
        let parameters = card.parameters();
        let size = |name: &str| -> Result<Option<i64>, Raised> {
            (parameters.iter())
                .find(|(known, _)| known.eq_ignore_ascii_case(name))
                .and_then(|(_, value)| circuit_cards::number(value, 0).ok())
                .map(|number| round(number * cards.length_unit_m * 1e9))
                .transpose()
        };
        let size = size("w")?.zip(size("l")?);
        let key = (Card::value(card)?.to_string(), g, b, [d, s].into(), size);
        let name = Card::name(card)?.to_string();
        match at.get(&key) {
            Some(&k) => by_device[k].1.push(name),
            None => {
                at.insert(key.clone(), by_device.len());
                by_device.push((key, vec![name]));
            }
        }
    }
    let mut found = Vec::new();
    for (key, mut names) in by_device {
        let mut places = by_nodes.remove(&key).unwrap_or_default();
        places.sort_unstable();
        names.sort();
        found.extend(
            names
                .into_iter()
                .zip(places)
                .map(|(name, (x, y))| (name, x, y)),
        );
    }
    found.sort();
    Ok(found)
}

/// The width and the length, in nm, of the transistor whose `device` line of
/// a .res.ext file is `found`, its words: Magic writes no `w` or `l` of a
/// `msubckt` there, as it does in the .ext file, but after the gate's name
/// twice the length, the edges that the gate's terminal has of the channel,
/// and after the source's its width (`resis/ResPrint.c`, `ResPrintExtDev`),
/// each in its units (`um_per_unit`), whichever way the gate runs; None of a
/// line that doesn't give them.
fn channel_size(found: &[&str], um_per_unit: f64) -> Result<Option<(i64, i64)>, Raised> {
    // The words before the substrate's name, and then each terminal's name,
    // number and attribute, the substrate's name alone.
    let given = |at: usize| found.get(at).and_then(|word| word.parse::<i64>().ok());
    let (Some(twice), Some(width)) = (given(9), given(12)) else {
        return Ok(None);
    };
    let nm = |units: f64| round(units * um_per_unit * 1000.0);
    Ok(Some((nm(width as f64)?, nm(twice as f64 / 2.0)?)))
}

/// The cells of `pdk`'s MIM capacitors, as Magic extracts them or as the
/// schematic names them, each with its width's and its length's
/// parameters, the last class's of a cell.
fn capacitor_cells(pdk: &Pdk) -> HashMap<&str, (&str, &str)> {
    let mut found = HashMap::new();
    for class in &pdk.capacitor_classes {
        for name in [&class.cell, &class.extracted_cell] {
            if !name.is_empty() {
                found.insert(
                    name.as_str(),
                    (class.spice.width.as_str(), class.spice.length.as_str()),
                );
            }
        }
    }
    found
}

/// The MIM capacitors of `spice`, the netlist that Magic extracted with
/// resistance, parsed, before its nets are named, each by its name with a
/// point of its top plate, its lower left corner, in nm
/// (extraction.py's `_plate_points`): the device of its cell of the
/// .res.ext file, `res_ext`, at the corner that Magic gives it, in its units
/// (`um_per_unit`), on the card's nodes, of the width and the length that
/// the .ext file, `ext`, gives at that corner, which the card writes; cards
/// that share all of these are paired in the order of their names and
/// corners, and a card that no device is is left out.
///
/// # Errors
///
/// What Python raised: a corner or a size that isn't a number, or a card
/// without its parts.
pub fn plate_points(
    spice: &Spice,
    ext: &str,
    res_ext: &str,
    um_per_unit: f64,
    pdk: &Pdk,
    cards: &CardFormat,
) -> Result<HashMap<String, (i64, i64)>, Raised> {
    let geometry = capacitor_cells(pdk);
    let unit = cards.length_unit_m;
    // A capacitor's `device` line: its words and its cell, none of another
    // line; read with its corner, in nm, line by line, as Python's generator
    // read them.
    let device = |line: &str| -> Option<Vec<String>> {
        let given = words(line);
        (given.len() >= 7 && given[0] == "device" && geometry.contains_key(given[2]))
            .then(|| given.into_iter().map(String::from).collect())
    };
    let mut read: HashMap<(String, (i64, i64)), (i64, i64)> = HashMap::new();
    for line in python_format::splitlines(ext) {
        let Some(given) = device(line) else {
            continue;
        };
        let corner = nm(&given[3], &given[4], um_per_unit)?;
        let mut parameters: HashMap<&str, &str> = HashMap::new();
        for word in &given {
            if let Some((name, value)) = word.split_once('=')
                && !value.is_empty()
            {
                parameters.insert(name, value);
            }
        }
        // Magic writes a capacitor's width and length, which Python read
        // where both were there: one without them is refused.
        let (Some(w), Some(l)) = (parameters.get("w"), parameters.get("l")) else {
            return Err(refused(format!(
                "a MIM capacitor's device without its width and length: {line}"
            )));
        };
        let size = (
            round(float(w)? * um_per_unit * 1000.0)?,
            round(float(l)? * um_per_unit * 1000.0)?,
        );
        read.insert((given[2].clone(), corner), size);
    }
    type Key = (String, Vec<String>, (i64, i64));
    let mut by_device: HashMap<Key, Vec<(i64, i64)>> = HashMap::new();
    for line in python_format::splitlines(res_ext) {
        let Some(given) = device(line) else {
            continue;
        };
        let corner = nm(&given[3], &given[4], um_per_unit)?;
        // The substrate, then the terminals, each in quotes, of the words
        // joined again by blanks.
        let joined = given.join(" ");
        let terminals: Vec<String> = quoted(&joined)
            .into_iter()
            .skip(1)
            .map(|node| bare(node).to_string())
            .collect();
        let cell = given[2].clone();
        if let Some(&size) = read.get(&(cell.clone(), corner)) {
            by_device
                .entry((cell, terminals, size))
                .or_default()
                .push(corner);
        }
    }
    let mut by_card: Vec<(Key, Vec<String>)> = Vec::new();
    let mut at: HashMap<Key, usize> = HashMap::new();
    for card in spice.cards() {
        let cell = Card::value(card)?;
        let Some(&(width, length)) = geometry.get(cell) else {
            continue;
        };
        let parameters = card.parameters();
        let given = |name: &str| {
            parameters
                .iter()
                .find(|(known, _)| *known == name)
                .map(|p| p.1)
        };
        let size = |name: &str| -> Result<Option<i64>, Raised> {
            let Some(value) = given(name) else {
                return Ok(None);
            };
            match circuit_cards::number(value, 0) {
                Ok(number) => Ok(Some(round(number * unit * 1e9)?)),
                Err(_) => Ok(None),
            }
        };
        // The width first, the length only where the width was read.
        let Some(w) = size(width)? else {
            continue;
        };
        let Some(l) = size(length)? else {
            continue;
        };
        let nodes: Vec<String> = (Card::nodes(card).iter())
            .map(|node| bare(node).to_string())
            .collect();
        let key = (cell.to_string(), nodes, (w, l));
        let name = Card::name(card)?.to_string();
        match at.get(&key) {
            Some(&k) => by_card[k].1.push(name),
            None => {
                at.insert(key.clone(), by_card.len());
                by_card.push((key, vec![name]));
            }
        }
    }
    let mut found = HashMap::new();
    for (key, mut names) in by_card {
        let mut corners = by_device.remove(&key).unwrap_or_default();
        corners.sort_unstable();
        names.sort();
        for (name, corner) in names.into_iter().zip(corners) {
            found.insert(name, corner);
        }
    }
    Ok(found)
}

/// Refused, where a capacitor's plate stands turned (`turned`), a MIM
/// capacitor of `spice` that `plate_points` found no plate of, as which of
/// them stands turned can't then be told (extraction.py's
/// `_check_plates`): eda.py's ToolError's words.
///
/// # Errors
///
/// As said; and a card without its parts, as Python raised it.
pub fn check_plates(
    spice: &Spice,
    points: &HashMap<String, (i64, i64)>,
    turned: &[turned::Box4],
    pdk: &Pdk,
) -> Result<Option<String>, Raised> {
    if turned.is_empty() {
        return Ok(None);
    }
    let cells = capacitor_cells(pdk);
    let mut lost = Vec::new();
    for card in spice.cards() {
        if cells.contains_key(Card::value(card)?) && !points.contains_key(Card::name(card)?) {
            lost.push(Card::name(card)?.to_string());
        }
    }
    lost.sort();
    if lost.is_empty() {
        return Ok(None);
    }
    Ok(Some(format!(
        "the extraction can't tell the top plates of MIM capacitors {}, so not which of them \
         stands turned a quarter: Magic's .ext and .res.ext files give no device on their nodes \
         of their width and length",
        lost.join(", ")
    )))
}

/// The names of a PDK diode's parameters of its area and its perimeter, as
/// its class's `DiodeSpice` names them, lower case.
struct Named {
    area: String,
    perimeter: String,
}

/// Each of `pdk`'s diodes' cells' names of its junction's parameters, by the
/// cell's name; refused, as extract.rs's `in_netlist_units` refuses it, where
/// a factor is under 1.
fn diode_cells(pdk: &Pdk) -> Result<HashMap<&str, Named>, Raised> {
    let mut found = HashMap::new();
    for class in &pdk.diode_classes {
        let given = &class.spice;
        for (what, factor) in [
            ("area", given.extracted_area_factor),
            ("perimeter", given.extracted_perimeter_factor),
        ] {
            if factor < 1 {
                return Err(refused(format!(
                    "the diode class of {} has an extracted {what} factor of {factor}, where it \
                     is 1 at least",
                    class.cell
                )));
            }
        }
        found.insert(
            class.cell.as_str(),
            Named {
                area: given.area.to_ascii_lowercase(),
                perimeter: given.perimeter.to_ascii_lowercase(),
            },
        );
    }
    Ok(found)
}

/// A diode cell's parameters of its area and its perimeter as Magic's .ext
/// file declares them, `a` and `p`: each one's name, which its card prints
/// it by, and its scaling (`magic_ext2spice::declared`).
#[derive(Clone, Debug)]
struct Declared {
    area: (String, Scaling),
    perimeter: (String, Scaling),
}

/// The `parameters` records of `ext`, Magic's .ext file, of the cells of
/// `cells`: each one's area's parameter, `a`, and perimeter's, `p`, by the
/// cell's name, where it declares both; refused where one isn't a number,
/// or is a factor of 1, which takes Magic's branch of an offset that it
/// leaves unset, and where a cell declares its junction by indexed keys,
/// `a0` and `p0`, which the extraction doesn't read: pinned Magic still
/// writes such a device's record by `a` and `p`, and its card's junction
/// as 0, and no shipped PDK declares one so.
fn declared(ext: &str, cells: &HashMap<&str, Named>) -> Result<HashMap<String, Declared>, Raised> {
    let mut found = HashMap::new();
    for line in python_format::splitlines(ext) {
        let given = words(line);
        if given.len() < 2 || given[0] != "parameters" || !cells.contains_key(given[1]) {
            continue;
        }
        let (mut area, mut perimeter) = (None, None);
        // Its junction's keys of an index, `a0` and `p0`, `a1` and so on.
        let indexed: Vec<&str> = (given[2..].iter())
            .filter_map(|parameter| parameter.split_once('=').map(|(key, _)| key))
            .filter(|key| {
                key.len() > 1
                    && key.starts_with(['a', 'p'])
                    && key[1..].bytes().all(|byte| byte.is_ascii_digit())
            })
            .collect();
        if !indexed.is_empty() {
            return Err(refused(format!(
                "Magic's .ext file declares the junction of {} by the indexed keys {}, where the \
                 extraction reads a diode's junction of `a` and `p` alone: {line}",
                given[1],
                indexed.join(", ")
            )));
        }
        for parameter in &given[2..] {
            let Some((key, value)) = parameter.split_once('=') else {
                continue;
            };
            let slot = match key {
                "a" => &mut area,
                "p" => &mut perimeter,
                _ => continue,
            };
            let (name, scaling) = magic_ext2spice::declared(value)
                .filter(|(_, scaling)| *scaling != Scaling::Factor(1.0))
                .ok_or_else(|| {
                    refused(format!(
                        "Magic's .ext file declares the parameter {parameter} of {}, which the \
                         extraction can't read: {line}",
                        given[1]
                    ))
                })?;
            *slot = Some((name.to_ascii_lowercase(), scaling));
        }
        if let (Some(area), Some(perimeter)) = (area, perimeter) {
            found.insert(given[1].to_string(), Declared { area, perimeter });
        }
    }
    Ok(found)
}

/// ext2spice's scale of a length, `esScale`, of the .ext file's `scale`
/// record (`magic_ext2spice::es_scale`): 5000 on SKY130, whose extraction
/// style gives `lambda 1E6`, and 0.005 on GF180MCU. None where the file has
/// no such record.
fn print_scale(ext: &str) -> Option<f32> {
    python_format::splitlines(ext).into_iter().find_map(|line| {
        let given = words(line);
        (given.len() == 4 && given[0] == "scale")
            .then(|| magic_ext2spice::es_scale(given[3]))
            .flatten()
    })
}

/// What ext2spice prints of a device's area, `area` of Magic's units
/// squared, and its perimeter, `perimeter` of its units, at `es`
/// (`print_scale`), as `declared` scales each: the port of Magic's code
/// reads each value through a float (`device_value`) and multiplies it as
/// ext2spice does (`factored_area`, `si_area` and their perimeters'); a
/// factor's product is printed with C's `%g`, which is Python's `g`
/// (`python_format::format_g`). Refused past an int, which Magic doesn't
/// read.
fn printed_junction(
    area: i64,
    perimeter: i64,
    es: f32,
    declared: &Declared,
) -> Result<(String, String), Raised> {
    let int = |value: i64| {
        magic_ext2spice::device_value(value).ok_or_else(|| {
            refused(format!(
                "{value} of Magic's units is past the int that Magic reads it into"
            ))
        })
    };
    let (area, perimeter) = (int(area)?, int(perimeter)?);
    let area = match declared.area.1 {
        Scaling::Factor(factor) => {
            python_format::format_g(magic_ext2spice::factored_area(area, es, factor))
        }
        Scaling::Offset(offset) => magic_ext2spice::si_area(area, offset, es),
    };
    let perimeter = match declared.perimeter.1 {
        Scaling::Factor(factor) => {
            python_format::format_g(magic_ext2spice::factored_perimeter(perimeter, es, factor))
        }
        Scaling::Offset(offset) => magic_ext2spice::si_perimeter(perimeter, offset, es),
    };
    Ok((area, perimeter))
}

/// Magic's unit of `um_per_unit` micrometres, in whole picometres. Magic
/// gives its CIF scale as a single-precision float: 0.005 um a unit is
/// 0.004999999888241291, 5 nm to about a ten-thousandth of a picometre. A
/// unit's whole picometres are exact where the float squared isn't: it
/// is 4.5e-8 short, which rounds an area of about 11 um² or more to the
/// wrong square nanometre. Refused where it is under a picometre.
fn picometres(um_per_unit: f64) -> Result<i64, Raised> {
    let pm = round(um_per_unit * 1e6)?;
    if pm < 1 {
        return Err(refused(format!(
            "Magic's unit of {um_per_unit} um is under a picometre"
        )));
    }
    Ok(pm)
}

/// `value`, in Magic's units to the power `power`, at `pm` picometres a
/// unit, in whole nanometres to that power, rounded half to even: exact,
/// in integers, and refused past 64 bits.
fn in_nanometres(value: i64, power: u32, pm: i64) -> Result<i64, Raised> {
    let past = || {
        refused(format!(
            "{value} of Magic's units is past the 64 bits that the extraction holds"
        ))
    };
    let scaled = (i128::from(pm).checked_pow(power))
        .and_then(|per_unit| i128::from(value).checked_mul(per_unit))
        .ok_or_else(past)?;
    let per = 1000_i128.pow(power);
    let (whole, part) = (scaled.div_euclid(per), scaled.rem_euclid(per));
    let rounded = match (2 * part).cmp(&per) {
        std::cmp::Ordering::Less => whole,
        std::cmp::Ordering::Greater => whole + 1,
        std::cmp::Ordering::Equal => whole + (whole & 1),
    };
    i64::try_from(rounded).map_err(|_| past())
}

/// The junction of each diode of `spice`, the netlist that Magic extracted
/// with resistance, parsed, before its nets are named, by its card's name:
/// its area in nm² and its perimeter in nm.
///
/// They are the `a` and the `p` of Magic's record of its device in the
/// .ext file, `ext`, in Magic's units (`um_per_unit`), at a unit's whole
/// picometres (`picometres`), exact, where the card prints them rounded: a
/// junction 1.005 um square prints `area=1.01002e+12` on SKY130, where its
/// record gives 40401 units of 5 nm squared, 1,010,025 nm², its schematic's
/// `w·l` exactly.
///
/// A device's nodes are those of its record in the .res.ext file,
/// `res_ext`, at its corner, which Magic writes of a device one of whose
/// terminals it gave a network, keeping the .ext record's area and
/// perimeter (EFbuild.c, `efBuildDevice`), else those of its record in the
/// .ext file. A card is a device of its cell on its nodes, in either order,
/// whose area and perimeter it prints as ext2spice prints that record's,
/// exactly (`printed_junction`, of the .ext file's `scale` and `parameters`
/// records): so diodes in parallel are told apart by what each card prints,
/// and those of one junction are paired in the order of their names and
/// corners.
///
/// # Errors
///
/// A diode's record in the .ext file without its area and perimeter, each a
/// whole number above 0, or past an int; a corner that isn't a number; a
/// unit under a picometre; a junction past 64 bits; a factor of a diode
/// class under 1; a card without its parts; a .ext file of a diode's record
/// and no `scale` record, or no `parameters` record of its cell's area and
/// perimeter that the extraction reads, or one whose names aren't the PDK's
/// class's. And, located by cell, nodes, cards and corners: a card that
/// prints no record's junction on its nodes, naming what each record there
/// prints; cards that print alike the junctions of two records that differ,
/// as diodes in parallel whose areas Magic prints alike, which can't be told
/// apart (a known limit, which no block draws); and a record that no card
/// is, or a junction that more cards print than records give.
pub fn diode_junctions(
    spice: &Spice,
    ext: &str,
    res_ext: &str,
    um_per_unit: f64,
    pdk: &Pdk,
) -> Result<HashMap<String, (i64, i64)>, Raised> {
    let cells = diode_cells(pdk)?;
    let pm = picometres(um_per_unit)?;
    let declarations = declared(ext, &cells)?;
    let es = print_scale(ext);
    // A diode's `device` line: its words, none of another line.
    let device = |line: &str| -> Option<Vec<String>> {
        let given = words(line);
        (given.len() >= 7 && given[0] == "device" && cells.contains_key(given[2]))
            .then(|| given.into_iter().map(String::from).collect())
    };
    // Its terminals after the substrate, without the `#` of generated
    // names, sorted.
    let terminals = |line: &str| -> Vec<String> {
        let mut found: Vec<String> = (quoted(line).into_iter().skip(1))
            .map(|node| bare(node).to_string())
            .collect();
        found.sort();
        found
    };
    // Each record's junction, what ext2spice prints of it, and its nodes.
    type Recorded = ((i64, i64), (String, String), Vec<String>);
    let mut recorded: HashMap<(String, (i64, i64)), Recorded> = HashMap::new();
    for line in python_format::splitlines(ext) {
        let Some(given) = device(line) else {
            continue;
        };
        let corner = nm(&given[3], &given[4], um_per_unit)?;
        // Its parameters, the words before its first terminal.
        let parameters: HashMap<&str, &str> = (given[7..].iter())
            .take_while(|word| !word.contains('"'))
            .filter_map(|word| word.split_once('='))
            .collect();
        let whole = |name: &str| {
            (parameters.get(name))
                .and_then(|value| value.parse::<i64>().ok())
                .filter(|value| *value > 0)
        };
        let cell = given[2].as_str();
        let (Some(area), Some(perimeter)) = (whole("a"), whole("p")) else {
            return Err(refused(format!(
                "a diode's device without its area and perimeter, each a whole number above 0: \
                 {line}"
            )));
        };
        let Some(es) = es else {
            return Err(refused(format!(
                "Magic's .ext file records a diode of {cell} and no scale, by which ext2spice \
                 prints its junction"
            )));
        };
        let Some(declaration) = declarations.get(cell) else {
            return Err(refused(format!(
                "Magic's .ext file records a diode of {cell} and declares no parameters of its \
                 area and perimeter, as `a=` and `p=`, by which ext2spice prints its junction"
            )));
        };
        let named = &cells[cell];
        if declaration.area.0 != named.area || declaration.perimeter.0 != named.perimeter {
            return Err(refused(format!(
                "Magic's .ext file declares the junction of {cell} as {} and {}, where the PDK's \
                 diode class names it {} and {}",
                declaration.area.0, declaration.perimeter.0, named.area, named.perimeter
            )));
        }
        let junction = (
            in_nanometres(area, 2, pm)?,
            in_nanometres(perimeter, 1, pm)?,
        );
        let printed = printed_junction(area, perimeter, es, declaration)?;
        recorded.insert(
            (cell.to_string(), corner),
            (junction, printed, terminals(line)),
        );
    }
    for line in python_format::splitlines(res_ext) {
        let Some(given) = device(line) else {
            continue;
        };
        let corner = nm(&given[3], &given[4], um_per_unit)?;
        if let Some(found) = recorded.get_mut(&(given[2].clone(), corner)) {
            found.2 = terminals(line);
        }
    }
    type Key = (String, Vec<String>);
    // Each record's junction, what ext2spice prints of it, and its corner.
    type Found = ((i64, i64), (String, String), (i64, i64));
    let mut devices: BTreeMap<Key, Vec<Found>> = BTreeMap::new();
    for ((cell, corner), (junction, printed, nodes)) in recorded {
        devices
            .entry((cell, nodes))
            .or_default()
            .push((junction, printed, corner));
    }
    // A number as a card or Magic prints it, NaN where it is none.
    let number = |text: &str| circuit_cards::number(text, 0).unwrap_or(f64::NAN);
    // Each card's name and its junction as its parameters print it, the
    // texts and their numbers.
    type Printing = (String, (String, String), (f64, f64));
    let mut cards: BTreeMap<Key, Vec<Printing>> = BTreeMap::new();
    for card in spice.cards() {
        let cell = Card::value(card)?;
        let Some(named) = cells.get(cell) else {
            continue;
        };
        let parameters = card.parameters();
        // A parameter as the card prints it, the last of a name given
        // twice; empty where it gives none.
        let printed = |name: &str| {
            (parameters.iter().rev())
                .find(|(known, _)| known.eq_ignore_ascii_case(name))
                .map_or(String::new(), |(_, value)| value.to_string())
        };
        let (area, perimeter) = (printed(&named.area), printed(&named.perimeter));
        let numbers = (number(&area), number(&perimeter));
        let mut nodes: Vec<String> = (Card::nodes(card).iter())
            .map(|node| bare(node).to_string())
            .collect();
        nodes.sort();
        cards.entry((cell.to_string(), nodes)).or_default().push((
            Card::name(card)?.to_string(),
            (area, perimeter),
            numbers,
        ));
    }
    let corners = |corners: &[(i64, i64)]| -> String {
        let mut words: Vec<String> = corners
            .iter()
            .map(|(x, y)| format!("({x}, {y}) nm"))
            .collect();
        words.sort();
        words.join(", ")
    };
    let mut keys: BTreeSet<Key> = cards.keys().cloned().collect();
    keys.extend(devices.keys().cloned());
    let mut found = HashMap::new();
    for key in keys {
        let (cell, nodes) = (&key.0, key.1.join(", "));
        let named = &cells[cell.as_str()];
        let printing = cards.remove(&key).unwrap_or_default();
        let records = devices.remove(&key).unwrap_or_default();
        // The records of each junction, by their corners, and what
        // ext2spice prints of each junction.
        let mut by_junction: BTreeMap<(i64, i64), Vec<(i64, i64)>> = BTreeMap::new();
        let mut prints: BTreeMap<(i64, i64), (String, String)> = BTreeMap::new();
        for (junction, printed, corner) in &records {
            by_junction.entry(*junction).or_default().push(*corner);
            prints.insert(*junction, printed.clone());
        }
        let printed_as = |printed: &(String, String)| {
            format!(
                "{}={} {}={}",
                named.area, printed.0, named.perimeter, printed.1
            )
        };
        let recorded_as = |junction: &(i64, i64)| {
            format!(
                "{} nm² and {} nm at {}, printed {}",
                junction.0,
                junction.1,
                corners(&by_junction[junction]),
                printed_as(&prints[junction])
            )
        };
        // The cards that print each junction, each card one junction's.
        let mut takers: BTreeMap<(i64, i64), Vec<String>> = BTreeMap::new();
        for (name, texts, numbers) in &printing {
            let alike = |numbers: &(f64, f64)| {
                (prints.iter())
                    .filter(|(_, printed)| {
                        number(&printed.0) == numbers.0 && number(&printed.1) == numbers.1
                    })
                    .map(|(junction, _)| *junction)
                    .collect::<Vec<(i64, i64)>>()
            };
            let junctions = alike(numbers);
            match junctions.as_slice() {
                [one] => takers.entry(*one).or_default().push(name.clone()),
                [] => {
                    let there = if by_junction.is_empty() {
                        "it records none there".to_string()
                    } else {
                        let each: Vec<String> = by_junction.keys().map(recorded_as).collect();
                        format!("its records there are {}", each.join("; "))
                    };
                    return Err(refused(format!(
                        "the diode card {name} of {cell} on {nodes} prints {}, which ext2spice \
                         prints of no record of Magic's .ext file of a device of the cell on \
                         the nodes: {there}",
                        printed_as(texts)
                    )));
                }
                _ => {
                    let tied: Vec<&str> = (printing.iter())
                        .filter(|(_, _, other)| alike(other) == junctions)
                        .map(|(name, _, _)| name.as_str())
                        .collect();
                    let each: Vec<String> = junctions.iter().map(recorded_as).collect();
                    return Err(refused(format!(
                        "can't tell which junction is whose: the diode cards {} of {cell} on \
                         {nodes} print {}, which ext2spice prints alike of the junctions of \
                         Magic's .ext file's records {}",
                        tied.join(", "),
                        printed_as(texts),
                        each.join("; ")
                    )));
                }
            }
        }
        // Each record taken by one card, and each card by one record.
        for (junction, at) in &by_junction {
            let mut names = takers.remove(junction).unwrap_or_default();
            if names.len() < at.len() {
                return Err(refused(format!(
                    "Magic's .ext file records {} diodes of {cell} on {nodes} of {} nm² and {} \
                     nm, at {}, which {} cards are",
                    at.len(),
                    junction.0,
                    junction.1,
                    corners(at),
                    names.len()
                )));
            }
            if names.len() > at.len() {
                names.sort();
                return Err(refused(format!(
                    "the diode cards {} of {cell} on {nodes} print the junction of {} nm² and {} \
                     nm, which Magic's .ext file records {} of, at {}",
                    names.join(", "),
                    junction.0,
                    junction.1,
                    at.len(),
                    corners(at)
                )));
            }
            // Cards of one junction are alike, whichever record each is.
            for name in names {
                found.insert(name, *junction);
            }
        }
    }
    Ok(found)
}

/// How a PDK resistor's card states its size, by its class (`ResistorClass`):
/// its length's and its width's parameters, lower case, as the card writes
/// them (`SpiceGeometry`), the width's empty where the class has a fixed
/// width, which its card doesn't write; and what the extraction adds to the
/// length that Magic measures to write the card's
/// (`extracted_length_added_nm`), in nm.
struct ResistorTerms<'a> {
    length: String,
    width: String,
    length_added_nm: i64,
    class: &'a str,
}

/// The terms of each of `pdk`'s resistor classes, by its cell, the last
/// class's of a cell.
fn resistor_terms(pdk: &Pdk) -> HashMap<&str, ResistorTerms<'_>> {
    (pdk.resistor_classes.iter())
        .filter(|class| !class.cell.is_empty())
        .map(|class| {
            (
                class.cell.as_str(),
                ResistorTerms {
                    length: class.spice.length.to_ascii_lowercase(),
                    width: class.spice.width.to_ascii_lowercase(),
                    length_added_nm: class.extracted_length_added_nm,
                    class: class.name.as_str(),
                },
            )
        })
        .collect()
}

/// A resistor cell's parameters of its length and its width as Magic's .ext
/// file declares them, `l` and `w`: each one's name, which its card prints
/// it by, and its scaling (`magic_ext2spice::declared`), None where the file
/// declares no such parameter.
type Lengths = (Option<(String, Scaling)>, Option<(String, Scaling)>);

/// The `parameters` records of `ext`, Magic's .ext file, of the cells of
/// `terms`: each one's length's and width's parameters, by the cell's name;
/// refused where one's factor or offset isn't a number.
fn resistor_declared(
    ext: &str,
    terms: &HashMap<&str, ResistorTerms<'_>>,
) -> Result<HashMap<String, Lengths>, Raised> {
    let mut found = HashMap::new();
    for line in python_format::splitlines(ext) {
        let given = words(line);
        if given.len() < 2 || given[0] != "parameters" || !terms.contains_key(given[1]) {
            continue;
        }
        let mut lengths: Lengths = (None, None);
        for parameter in &given[2..] {
            let Some((key, value)) = parameter.split_once('=') else {
                continue;
            };
            let slot = match key {
                "l" => &mut lengths.0,
                "w" => &mut lengths.1,
                _ => continue,
            };
            let (name, scaling) = magic_ext2spice::declared(value).ok_or_else(|| {
                refused(format!(
                    "Magic's .ext file declares the parameter {parameter} of {}, which the \
                     extraction can't read: {line}",
                    given[1]
                ))
            })?;
            *slot = Some((name.to_ascii_lowercase(), scaling));
        }
        found.insert(given[1].to_string(), lengths);
    }
    Ok(found)
}

/// The offset, in Magic's units, that ext2spice adds to the length of a
/// resistor of `cell` to print it, by the .ext file's declaration of the
/// cell's size, `declared`, where that is its class's terms, `held`, at `pm`
/// picometres a unit: its length by the class's name of it, plus the length
/// that the class adds; its width, where the class writes one, by the
/// class's name of it, as measured. Refused where it isn't, naming both:
/// ext2spice prints a card by the .ext file's declaration, and the class
/// states the card's terms.
fn resistor_offset(
    cell: &str,
    declared: Option<&Lengths>,
    held: &ResistorTerms<'_>,
    pm: i64,
) -> Result<i64, Raised> {
    let Some((length, width)) = declared else {
        return Err(refused(format!(
            "Magic's .ext file records a resistor of {cell} and declares no parameters of its \
             size, by which ext2spice prints it"
        )));
    };
    // How the .ext file declares the cell's length or width, `what`.
    let as_declared = |what: &str, given: &Option<(String, Scaling)>| match given {
        None => format!("declares no parameter of the {what} of {cell}"),
        Some((name, Scaling::Offset(offset))) => {
            format!("declares the {what} of {cell} as {name} plus {offset} of Magic's units")
        }
        Some((name, Scaling::Factor(factor))) => {
            format!("declares the {what} of {cell} as {name} times {factor}")
        }
    };
    let added = match length {
        Some((name, Scaling::Offset(offset))) if *name == held.length => {
            Some((*offset, in_nanometres(*offset, 1, pm)?))
        }
        _ => None,
    };
    let offset = match added {
        Some((offset, nm)) if nm == held.length_added_nm => offset,
        _ => {
            return Err(refused(format!(
                "Magic's .ext file {}, where the PDK's resistor class {} writes its card's {} \
                 as the length that Magic measures plus {} nm",
                as_declared("length", length),
                held.class,
                held.length,
                held.length_added_nm
            )));
        }
    };
    let as_measured = matches!(width, Some((name, Scaling::Offset(0))) if *name == held.width);
    if !held.width.is_empty() && !as_measured {
        return Err(refused(format!(
            "Magic's .ext file {}, where the PDK's resistor class {} writes its card's {} as \
             the width that Magic measures",
            as_declared("width", width),
            held.class,
            held.width
        )));
    }
    Ok(offset)
}

/// A resistor's record of Magic's files, as `resistor_points` joins it: its
/// cell, its terminals' nodes in its card's order, and its size as its card
/// prints it, the bits of the number of each of its class's parameters, the
/// length's and then any width's.
type ResistorKey = (String, Vec<String>, Vec<u64>);

/// The PDK resistors of `spice`, the netlist that Magic extracted with
/// resistance, parsed, before its nets are named, each by its name with a
/// point of its body, the lower left corner that Magic gives its device, in
/// nm (proposals/done/names_and_terminals.md, "Whose card a passive's is").
///
/// A card is the device of its cell of the .res.ext file, `res_ext`, at that
/// corner, in Magic's units (`um_per_unit`), whose terminals are the card's
/// nodes in order, which ext2spice writes as the device's source, its drain
/// and then its substrate, the body's node that the .res.ext file gives
/// after the substrate being no terminal of the card; and whose size the
/// card prints as ext2spice prints that of the .ext file's (`ext`) device at
/// the corner, by the numbers of its class's parameters (`ResistorTerms`).
/// The port of Magic's code reads the record's length, and its width where
/// the class writes one, through a float (`device_value`), and writes each
/// as ext2spice writes it (`si_length`), at the scale of the .ext file's
/// `scale` record (`print_scale`) and the length's offset of its
/// `parameters` record, which must declare the class's terms
/// (`resistor_offset`): SKY130's `l=l+32` of `poly_high`, 160 nm, as its
/// class adds. So a resistor past a millimetre, which ext2spice prints to
/// six digits, joins as a shorter one does: of 1000.495 um, it prints
/// `r_length=1.00049m` on GF180MCU. (SKY130's from 999.9 um prints `k`,
/// which the grammar of Magic's netlist refuses before this join.)
///
/// Cards and devices that share all of these are paired in the order of
/// their names and corners: devices of one cell and nodes whose sizes print
/// alike are cards that differ in nothing but their names. A card that no
/// device is left for, as Magic's resistance extraction writes a device
/// again only where it gave a terminal another node, has no point; a device
/// that joins no card is refused, naming it, so that a join that fails
/// isn't taken for a card without a point.
///
/// # Errors
///
/// A device of the .res.ext file that joins no card, or that the .ext file
/// gives no device at the corner of; a resistor's device of the .ext file
/// without its length, or without the width that its class's card writes,
/// each a whole number above 0, or past an int; a .ext file of a resistor's
/// device and no `scale` record, or whose `parameters` record of its cell
/// declares its size otherwise than its class's terms, or by a factor or an
/// offset that isn't a number; a corner that isn't a number; a unit under a
/// picometre; or a card without its parts.
pub fn resistor_points(
    spice: &Spice,
    ext: &str,
    res_ext: &str,
    um_per_unit: f64,
    pdk: &Pdk,
) -> Result<HashMap<String, (i64, i64)>, Raised> {
    let terms = resistor_terms(pdk);
    let pm = picometres(um_per_unit)?;
    let declarations = resistor_declared(ext, &terms)?;
    let es = print_scale(ext);
    // A resistor's `device` line: its words, none of another line.
    let device = |line: &str| -> Option<Vec<String>> {
        let given = words(line);
        (given.len() >= 7 && given[0] == "device" && terms.contains_key(given[2]))
            .then(|| given.into_iter().map(String::from).collect())
    };
    // A number as a card or ext2spice prints it, by its bits; NaN's where
    // it is none.
    let number = |text: &str| circuit_cards::number(text, 0).unwrap_or(f64::NAN).to_bits();
    // What ext2spice prints of a device's size: each of its class's
    // parameters, its name and its text.
    type Printed = Vec<(String, String)>;
    // What it prints of each device of the .ext file, by its cell and corner.
    let mut printed: HashMap<(String, (i64, i64)), Printed> = HashMap::new();
    for line in python_format::splitlines(ext) {
        let Some(given) = device(line) else {
            continue;
        };
        let cell = given[2].as_str();
        let held = &terms[cell];
        let corner = nm(&given[3], &given[4], um_per_unit)?;
        // Its parameters, the words before its first terminal.
        let parameters: HashMap<&str, &str> = (given[7..].iter())
            .take_while(|word| !word.contains('"'))
            .filter_map(|word| word.split_once('='))
            .collect();
        let Some(es) = es else {
            return Err(refused(format!(
                "Magic's .ext file records a resistor of {cell} and no scale, by which \
                 ext2spice prints its size"
            )));
        };
        let offset = resistor_offset(cell, declarations.get(cell), held, pm)?;
        // What ext2spice prints of its length or its width, `what`, of the
        // record's parameter `key` and `offset`.
        let print = |what: &str, key: &str, offset: i64| -> Result<String, Raised> {
            let Some(value) = (parameters.get(key))
                .and_then(|value| value.parse::<i64>().ok())
                .filter(|value| *value > 0)
            else {
                return Err(refused(format!(
                    "a resistor's device of class {} without its {what}, a whole number above \
                     0: {line}",
                    held.class
                )));
            };
            let read = magic_ext2spice::device_value(value).ok_or_else(|| {
                refused(format!(
                    "{value} of Magic's units is past the int that Magic reads it into"
                ))
            })?;
            Ok(magic_ext2spice::si_length(read, offset, es))
        };
        let mut sizes = vec![(held.length.clone(), print("length", "l", offset)?)];
        if !held.width.is_empty() {
            sizes.push((held.width.clone(), print("width", "w", 0)?));
        }
        printed.insert((cell.to_string(), corner), sizes);
    }
    // Each device of the .res.ext file by its key: what ext2spice prints of
    // its size, and its corners.
    let mut by_device: HashMap<ResistorKey, (String, Vec<(i64, i64)>)> = HashMap::new();
    for line in python_format::splitlines(res_ext) {
        let Some(given) = device(line) else {
            continue;
        };
        let cell = given[2].clone();
        let corner = nm(&given[3], &given[4], um_per_unit)?;
        // The substrate, the body and the two terminals, each in quotes, of
        // the words joined again by blanks.
        let joined = given.join(" ");
        let nodes: Vec<&str> = quoted(&joined).into_iter().map(bare).collect();
        let [substrate, _body, source, drain] = nodes[..] else {
            return Err(refused(format!(
                "a resistor's device of {} nodes, where Magic writes four: {line}",
                nodes.len()
            )));
        };
        let Some(sizes) = printed.get(&(cell.clone(), corner)) else {
            return Err(refused(format!(
                "a resistor's device of Magic's resistance extraction at ({}, {}) nm, of {cell}, \
                 joins no device of the .ext file there: {line}",
                corner.0, corner.1
            )));
        };
        let terminals = [source, drain, substrate].map(String::from).to_vec();
        let numbers = sizes.iter().map(|(_, text)| number(text)).collect();
        let text: Vec<String> = (sizes.iter())
            .map(|(name, text)| format!("{name}={text}"))
            .collect();
        (by_device.entry((cell, terminals, numbers)))
            .or_insert_with(|| (text.join(" "), Vec::new()))
            .1
            .push(corner);
    }
    let mut by_card: Vec<(ResistorKey, Vec<String>)> = Vec::new();
    let mut at: HashMap<ResistorKey, usize> = HashMap::new();
    for card in spice.cards() {
        let cell = Card::value(card)?;
        let Some(held) = terms.get(cell) else {
            continue;
        };
        let parameters = card.parameters();
        // The bits of a parameter's number as the card prints it, the last
        // of a name given twice; None where it gives none, or no number.
        let size = |name: &str| {
            (parameters.iter().rev())
                .find(|(known, _)| known.eq_ignore_ascii_case(name))
                .and_then(|(_, value)| circuit_cards::number(value, 0).ok())
                .map(f64::to_bits)
        };
        let Some(length) = size(&held.length) else {
            continue;
        };
        let mut numbers = vec![length];
        if !held.width.is_empty() {
            let Some(width) = size(&held.width) else {
                continue;
            };
            numbers.push(width);
        }
        let nodes: Vec<String> = (Card::nodes(card).iter())
            .map(|node| bare(node).to_string())
            .collect();
        let key = (cell.to_string(), nodes, numbers);
        let name = Card::name(card)?.to_string();
        match at.get(&key) {
            Some(&k) => by_card[k].1.push(name),
            None => {
                at.insert(key.clone(), by_card.len());
                by_card.push((key, vec![name]));
            }
        }
    }
    let mut found = HashMap::new();
    for (key, mut names) in by_card {
        let Some((text, mut corners)) = by_device.remove(&key) else {
            continue;
        };
        corners.sort_unstable();
        names.sort();
        if corners.len() > names.len() {
            let (cell, nodes, _) = &key;
            return Err(unjoined(
                cell,
                nodes,
                &text,
                corners[names.len()],
                names.len(),
            ));
        }
        for (name, corner) in names.into_iter().zip(corners) {
            found.insert(name, corner);
        }
    }
    // A device that joins no card: the first by its cell, nodes, printed
    // size and corner.
    type Left = ((String, Vec<String>, String), (i64, i64));
    let mut left: Vec<Left> = (by_device.into_iter())
        .flat_map(|((cell, nodes, _), (text, corners))| {
            (corners.into_iter())
                .map(move |corner| ((cell.clone(), nodes.clone(), text.clone()), corner))
        })
        .collect();
    left.sort();
    if let Some(((cell, nodes, text), corner)) = left.first() {
        return Err(unjoined(cell, nodes, text, *corner, 0));
    }
    Ok(found)
}

/// The refusal of a resistor's device of Magic's resistance extraction that
/// joins no card: its cell, its nodes in its card's order, its size as
/// ext2spice prints it, `printed`, and its corner, and how many cards of all
/// of these there are, each joined to a device before it.
fn unjoined(
    cell: &str,
    nodes: &[String],
    printed: &str,
    (x, y): (i64, i64),
    cards: usize,
) -> Raised {
    refused(format!(
        "a resistor's device of Magic's resistance extraction at ({x}, {y}) nm joins no card of \
         the netlist: {cell} on {} of {printed}, as ext2spice prints its record, where the \
         netlist has {cards} such cards, each joined to a device before it",
        nodes.join(" ")
    ))
}

/// The names of the substrate nodes of a .ext file, with and without the
/// `#` of generated names, as ext2spice may write either (extraction.py's
/// `_substrates`).
#[must_use]
pub fn substrates(ext: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for line in python_format::splitlines(ext) {
        let given = words(line);
        if given.len() > 1 && given[0] == "substrate" {
            let name = given[1].trim_matches('"');
            found.insert(name.to_string());
            found.insert(bare(name).to_string());
        }
    }
    found
}

/// The nodes of a .ext file, in its order (extraction.py's `_nodes`): their
/// names, without the `#` of generated names, and locations, a point of the
/// node and its type, which Magic picks from its shapes, whatever their
/// labels.
///
/// # Errors
///
/// Python's IndexError of a `node` line of fewer than seven words.
pub fn nodes(ext: &str) -> Result<Vec<(String, [String; 3])>, Raised> {
    let mut found = Vec::new();
    for line in python_format::splitlines(ext) {
        let given = words(line);
        if given.first() != Some(&"node") {
            continue;
        }
        if given.len() < 7 {
            return Err(Raised::new("IndexError", "list index out of range"));
        }
        let name = bare(given[1].trim_matches('"')).to_string();
        found.push((name, [4, 5, 6].map(|k| given[k].to_string())));
    }
    Ok(found)
}

/// The cards of `spice`, the parser's, as the trait reads them.
pub fn cards(spice: &Spice) -> Vec<&Parsed> {
    spice.cards().collect()
}
