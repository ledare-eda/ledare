// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The card writer of an extraction's typed result (extraction.proto): the
//! cards of the message as the grammar of Magic's netlist parses one
//! (magic_netlist.rs's `Spice`), and the text written of them; and the
//! message of a netlist that the extraction parsed and named
//! (proposals/done/pdk_packages.md, step 3). The extraction's program builds
//! the message of Magic's netlist and checks Magic's connectivity of the text
//! that it writes of the message (`text`); the symmetry check's readings
//! record the netlist of the message (`spice`). A circuit holds the
//! message's cards as a body of typed cards (ledare/circuit/cards.rs's
//! `of_extraction`), which the deck compiler writes (decisions/signoff.md,
//! "The extraction writes a typed result, ...").
//!
//! The marks of the message's fields are the comment lines that the text
//! has before Magic's (`marks`), each of them as extracted_marks.py reads
//! it.

use std::collections::BTreeSet;

use buffa::MessageField;
use extraction_rust_proto::ledare::Extraction;
use extraction_rust_proto::ledare::extraction::{
    self, Device, EstimatedSquares, OwnFill, Parameter, Parasitic, Point, Text, card,
};
use magic_netlist::{Card, Item, Spice};

#[cfg(test)]
#[path = "extraction_cards_tests.rs"]
mod tests;

/// A message that no netlist of the grammar is the message of, or a netlist
/// whose cards a message can't hold as they are: its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Malformed(pub String);

impl std::fmt::Display for Malformed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Malformed {}

/// The comment lines that identify an extracted netlist and locate its
/// devices, as extracted_marks.py reads them: the GDS's hash, the problem
/// with its names, each transistor's point, the transistors' estimated
/// squares and the block's own fill.
pub mod marks {
    use super::{Extraction, Malformed};

    /// The first line of an extracted netlist, which says which GDS it is
    /// of.
    pub const EXTRACTED_FROM: &str = "* ledare: extracted from the GDS with sha256 ";
    /// The lines of the problem with an extracted netlist's names.
    pub const UNNAMED: &str = "* ledare: not named as the schematic: ";
    /// A line per transistor, with a point of its channel.
    pub const DEVICE: &str = "* ledare: device ";
    /// How many of an extracted netlist's transistors have an nrd or an
    /// nrs, as written, other than the wide-contact reading alone gives, of
    /// how many, and the most that it adds to a terminal at the models' rsh.
    pub const ESTIMATED_SQUARES: &str = "* ledare: estimated squares ";
    /// How many squares of the block's own fill the extraction took out, and
    /// how many areas the block's cells state fill-sensitive.
    pub const OWN_FILL: &str = "* ledare: own fill ";

    /// The mark of the block's own fill (the old extracted_marks.py's
    /// `own_fill_line`).
    #[must_use]
    pub fn own_fill_line(squares: u64, stated: u64) -> String {
        format!("{OWN_FILL}{squares} squares, {stated} stated exclusions\n")
    }

    /// The lines of the problem with an extracted netlist's names, `words`,
    /// each line of them after `UNNAMED`, as `str.splitlines` parts them.
    #[must_use]
    pub fn unnamed_lines(words: &str) -> String {
        (python_format::splitlines(words).into_iter())
            .map(|line| format!("{UNNAMED}{line}\n"))
            .collect()
    }

    /// The mark of how many transistors' squares rest on Ledare's estimate
    /// (the old extracted_marks.py's `estimated_squares_line`).
    #[must_use]
    pub fn estimated_squares_line(estimated: u64, total: u64, ohms: f64) -> String {
        format!(
            "{ESTIMATED_SQUARES}{estimated} of {total}, at most {} ohms a terminal\n",
            python_format::format_general(ohms, 6)
        )
    }

    /// The first line of an extracted netlist, of the GDS's SHA-256, `sha`,
    /// in hex (extracted_marks.py's `extracted_from` reads it).
    #[must_use]
    pub fn extracted_from_line(sha: &str) -> String {
        format!("{EXTRACTED_FROM}{sha}\n")
    }

    /// The line of a transistor's point, `name` at `(x, y)` in nm
    /// (extracted_marks.py's `device_points` reads it).
    #[must_use]
    pub fn device_line(name: &str, x: i64, y: i64) -> String {
        format!("{DEVICE}{name} at {x} {y}\n")
    }

    /// The marks of `extraction`'s fields, each a line without its newline,
    /// in the order that the text has them: the GDS's hash, the problem
    /// with the names, the points, the estimated squares, where there are
    /// transistors, and the own fill.
    ///
    /// # Errors
    ///
    /// Malformed of a message without its own fill, which every extraction
    /// writes, or of a mark that would be more than its line.
    pub fn lines(extraction: &Extraction) -> Result<Vec<String>, Malformed> {
        let Some(own) = extraction.own_fill.as_option() else {
            return Err(Malformed(
                "the extraction gives no own fill, which every extraction writes".to_string(),
            ));
        };
        let mut written = extracted_from_line(&extraction.gds_sha256);
        written.push_str(&unnamed_lines(&extraction.naming_problem));
        for point in &extraction.points {
            written.push_str(&device_line(&point.device, point.x_nm, point.y_nm));
        }
        if let Some(squares) = extraction.estimated_squares.as_option() {
            written.push_str(&estimated_squares_line(
                squares.estimated,
                squares.transistors,
                squares.ohms,
            ));
        }
        written.push_str(&own_fill_line(own.squares, own.stated_exclusions));
        let lines: Vec<String> = written
            .strip_suffix('\n')
            .unwrap_or(&written)
            .split('\n')
            .map(str::to_string)
            .collect();
        // A field's newline, as a device's or the hash's, would part its
        // mark into lines that no reader reads as one.
        let expected = 2
            + python_format::splitlines(&extraction.naming_problem).len()
            + extraction.points.len()
            + usize::from(extraction.estimated_squares.is_set());
        if lines.len() != expected {
            return Err(Malformed(
                "a mark of the extraction's fields holds a newline".to_string(),
            ));
        }
        Ok(lines)
    }
}

/// The marks that the extraction writes of what it found, beside its
/// netlist: the fields of the message that aren't its cards.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// The GDS's SHA-256, in hex.
    pub gds_sha256: String,
    /// The names check's words, where the nets aren't named as the
    /// schematic's.
    pub naming_problem: Option<String>,
    /// Each transistor's point, by its card's name, in nm.
    pub points: Vec<(String, i64, i64)>,
    /// How many transistors' squares are estimated, of how many, and the
    /// most that the estimate adds to a terminal, in ohms; None of no
    /// transistor.
    pub estimated_squares: Option<(u64, u64, f64)>,
    /// The squares of the block's own fill taken out, and the areas that its
    /// cells state fill-sensitive.
    pub own_fill: (u64, u64),
}

/// The card of `item` as a message holds it, or Malformed where it can't
/// hold its words as they are: a card whose name isn't an R, C, X or D
/// card's, an R or a C card of other than two nodes and a value, a
/// positional word after a parameter.
fn card_of(item: &Item) -> Result<extraction::Card, Malformed> {
    let card = match item {
        Item::Comment(line) => {
            return Ok(extraction::Card {
                element: Some(card::Element::Comment(line.clone())),
                ..Default::default()
            });
        }
        Item::Card(card) => card,
    };
    let refused = |why: &str| {
        Malformed(format!(
            "line {}, {}, {why}",
            card.line,
            ledare_literals::quoted(&card.words.join(" "))
        ))
    };
    let name = card.name().ok_or_else(|| refused("has no words"))?;
    let positional = card.positional();
    let parameters: Vec<Parameter> = (card.words[positional.len()..].iter())
        .map(|word| match word.split_once('=') {
            Some((name, value)) => Ok(Parameter {
                name: name.to_string(),
                value: value.to_string(),
                ..Default::default()
            }),
            None => Err(refused("has a positional word after a parameter")),
        })
        .collect::<Result<_, _>>()?;
    let owned = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let element = match card.kind() {
        Some('X' | 'D') => {
            if positional.len() < 2 {
                return Err(refused("is a device without its cell"));
            }
            card::Element::Device(Box::new(Device {
                cell: positional[positional.len() - 1].to_string(),
                nets: owned(&positional[1..positional.len() - 1]),
                parameters,
                ..Default::default()
            }))
        }
        Some(kind @ ('R' | 'C')) => {
            if positional.len() != 4 || !parameters.is_empty() {
                return Err(refused("isn't of two nodes and a value"));
            }
            let parasitic = Box::new(Parasitic {
                nets: owned(&positional[1..3]),
                value: positional[3].to_string(),
                ..Default::default()
            });
            if kind == 'R' {
                card::Element::Resistor(parasitic)
            } else {
                card::Element::Capacitor(parasitic)
            }
        }
        _ => return Err(refused("isn't an R, a C, an X or a D card")),
    };
    let found = extraction::Card {
        name: name.to_string(),
        element: Some(element),
        end_comment: card.comment.clone(),
        ..Default::default()
    };
    // Each card's words as the message writes them again, so that a message
    // holds what it is given or refuses it.
    if words_of(&found)? != card.words {
        return Err(refused("isn't written again as it is"));
    }
    Ok(found)
}

/// The words of `card`, a device's or a parasitic's, as its line writes
/// them; Malformed of a comment line's or of a card whose name doesn't say
/// its element's kind.
fn words_of(card: &extraction::Card) -> Result<Vec<String>, Malformed> {
    let refused = |why: &str| {
        Malformed(format!(
            "card {}: {why}",
            ledare_literals::quoted(&card.name)
        ))
    };
    let first = card.name.chars().next();
    let words: Vec<String> = match &card.element {
        Some(card::Element::Device(device)) => {
            if !matches!(first, Some('X' | 'D')) {
                return Err(refused("is a device, which an X or a D card names"));
            }
            (std::iter::once(card.name.clone()))
                .chain(device.nets.iter().cloned())
                .chain(std::iter::once(device.cell.clone()))
                .chain(
                    (device.parameters.iter())
                        .map(|parameter| format!("{}={}", parameter.name, parameter.value)),
                )
                .collect()
        }
        Some(card::Element::Resistor(parasitic) | card::Element::Capacitor(parasitic)) => {
            let letter = if matches!(card.element, Some(card::Element::Resistor(_))) {
                'R'
            } else {
                'C'
            };
            if first != Some(letter) {
                return Err(refused(&format!(
                    "is a parasitic, which an {letter} card names"
                )));
            }
            if parasitic.nets.len() != 2 {
                return Err(refused("is a parasitic of other than two nets"));
            }
            (std::iter::once(card.name.clone()))
                .chain(parasitic.nets.iter().cloned())
                .chain(std::iter::once(parasitic.value.clone()))
                .collect()
        }
        Some(card::Element::Comment(_)) => return Err(refused("is a comment line")),
        None => return Err(refused("has no element")),
    };
    Ok(words)
}

/// The message of `spice`, a netlist that the extraction parsed and named,
/// and of the marks of what it `found`: its subcircuit, its cards and its
/// text's frame, and its ports in the order of `schematic_ports`, the ports
/// of the schematic's top module, where they are the subcircuit's pins,
/// else in the pins' order.
///
/// # Errors
///
/// Malformed of a card that the message can't hold as it is (`card_of`),
/// or of a `.subckt` card of more lines or pins on a line than 32 bits
/// count.
pub fn message(
    spice: &Spice,
    found: &Found,
    schematic_ports: Option<&[String]>,
) -> Result<Extraction, Malformed> {
    let pins: BTreeSet<&str> = spice.pins.iter().map(String::as_str).collect();
    let ports = match schematic_ports {
        Some(ports)
            if ports.len() == spice.pins.len()
                && ports.iter().map(String::as_str).collect::<BTreeSet<_>>() == pins =>
        {
            ports.to_vec()
        }
        _ => spice.pins.clone(),
    };
    let widths = (spice.widths.iter())
        .map(|&width| {
            u32::try_from(width)
                .map_err(|_| Malformed(format!("a line of the .subckt card has {width} pins")))
        })
        .collect::<Result<_, _>>()?;
    let (squares, stated) = found.own_fill;
    Ok(Extraction {
        gds_sha256: found.gds_sha256.clone(),
        subcircuit: spice.subckt.clone(),
        ports,
        cards: spice.body.iter().map(card_of).collect::<Result<_, _>>()?,
        points: (found.points.iter())
            .map(|(device, x_nm, y_nm)| Point {
                device: device.clone(),
                x_nm: *x_nm,
                y_nm: *y_nm,
                ..Default::default()
            })
            .collect(),
        naming_problem: found.naming_problem.clone().unwrap_or_default(),
        estimated_squares: match found.estimated_squares {
            Some((estimated, transistors, ohms)) => MessageField::some(EstimatedSquares {
                estimated,
                transistors,
                ohms,
                ..Default::default()
            }),
            None => MessageField::none(),
        },
        own_fill: MessageField::some(OwnFill {
            squares,
            stated_exclusions: stated,
            ..Default::default()
        }),
        text: MessageField::some(Text {
            head: spice.head.clone(),
            pins: spice.pins.clone(),
            widths,
            ends: spice.ends.clone(),
            tail: spice.tail.clone(),
            ..Default::default()
        }),
        ..Default::default()
    })
}

/// The netlist of `extraction` as `magic_netlist::parse` parses the text
/// that `text` writes of it: its head, the marks of its fields (`marks`)
/// and then Magic's comment lines; its subcircuit, with the `.subckt`
/// card's pins and lines; its cards, each with its words, the number of its
/// line in the text and its end comment, and the comment lines between
/// them; and its `.ends` card and the lines after it.
///
/// # Errors
///
/// Malformed of a message that no text of the grammar is of: without its
/// text's frame or its own fill, with a `.subckt` card of no line or whose
/// lines' pins aren't its pins, ports that aren't the pins, or a card that
/// `words_of` refuses.
pub fn spice(extraction: &Extraction) -> Result<Spice, Malformed> {
    let Some(text) = extraction.text.as_option() else {
        return Err(Malformed(
            "the extraction gives no text's frame, which every extraction writes".to_string(),
        ));
    };
    let widths: Vec<usize> = text.widths.iter().map(|&width| width as usize).collect();
    if widths.is_empty() || widths.iter().sum::<usize>() != text.pins.len() {
        return Err(Malformed(format!(
            "the .subckt card's lines of {widths:?} pins don't hold its {} pins",
            text.pins.len()
        )));
    }
    let mut ports: Vec<&str> = extraction.ports.iter().map(String::as_str).collect();
    let mut pins: Vec<&str> = text.pins.iter().map(String::as_str).collect();
    ports.sort_unstable();
    pins.sort_unstable();
    if ports != pins {
        return Err(Malformed(format!(
            "the ports {} aren't the .subckt card's pins {}",
            extraction.ports.join(" "),
            text.pins.join(" ")
        )));
    }
    let mut head = marks::lines(extraction)?;
    head.extend(text.head.iter().cloned());
    let first = head.len() + widths.len() + 1;
    let body = (extraction.cards.iter().enumerate())
        .map(|(index, card)| match &card.element {
            Some(card::Element::Comment(line)) => Ok(Item::Comment(line.clone())),
            _ => Ok(Item::Card(Card {
                words: words_of(card)?,
                line: first + index,
                comment: card.end_comment.clone(),
            })),
        })
        .collect::<Result<_, Malformed>>()?;
    Ok(Spice {
        head,
        subckt: extraction.subcircuit.clone(),
        pins: text.pins.clone(),
        widths,
        body,
        ends: text.ends.clone(),
        tail: text.tail.clone(),
    })
}

/// The SPICE text of `extraction`, the marks of its fields and its netlist,
/// as the extraction wrote it, `<name>_extracted.spice`, until step 6 of
/// proposals/done/pdk_packages.md: `spice`'s netlist written as `Spice::text`
/// writes it.
///
/// # Errors
///
/// What `spice` refuses.
pub fn text(extraction: &Extraction) -> Result<String, Malformed> {
    Ok(spice(extraction)?.text())
}
