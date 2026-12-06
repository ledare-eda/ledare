// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Test-only: the typed result of an extraction (extraction.proto) of an
//! extracted netlist that a test writes as text, as Magic writes one, with
//! the marks of what the extraction found (extraction_cards.rs's `marks`),
//! read by the extraction's own reading of Magic's netlist: the grammar's
//! (magic_netlist.rs's `parse`) and the card writer's
//! (`extraction_cards::message`). So a test of a reader of the typed result
//! keeps its netlists of text, and the message is the one that the
//! extraction would write of them, but for the passives' sizes, which the
//! extraction measures and the text doesn't hold.

use extraction_cards::{Found, marks};
use extraction_rust_proto::ledare::Extraction;
use magic_netlist::Vocabulary;

#[cfg(test)]
#[path = "extraction_testing_tests.rs"]
mod tests;

/// The point of a device's mark, `<name> at <x> <y>`.
fn point(rest: &str) -> Result<(String, i64, i64), String> {
    let words: Vec<&str> = rest.split(' ').collect();
    match words.as_slice() {
        [name, "at", x, y] => Ok((
            (*name).to_string(),
            x.parse()
                .map_err(|_| format!("a device's mark of no x: {rest}"))?,
            y.parse()
                .map_err(|_| format!("a device's mark of no y: {rest}"))?,
        )),
        _ => Err(format!(
            "a device's mark isn't of a name and a point: {rest}"
        )),
    }
}

/// The estimated squares' mark, `<estimated> of <transistors>, at most
/// <ohms> ohms a terminal`.
fn squares(rest: &str) -> Result<(u64, u64, f64), String> {
    let refused = || format!("an estimated squares' mark of other words: {rest}");
    let (estimated, rest) = rest.split_once(" of ").ok_or_else(refused)?;
    let (transistors, rest) = rest.split_once(", at most ").ok_or_else(refused)?;
    let ohms = rest.strip_suffix(" ohms a terminal").ok_or_else(refused)?;
    Ok((
        estimated.parse().map_err(|_| refused())?,
        transistors.parse().map_err(|_| refused())?,
        ohms.parse().map_err(|_| refused())?,
    ))
}

/// The own fill's mark, `<squares> squares, <stated> stated exclusions`.
fn own_fill(rest: &str) -> Result<(u64, u64), String> {
    let refused = || format!("an own fill's mark of other words: {rest}");
    let (squares, rest) = rest.split_once(" squares, ").ok_or_else(refused)?;
    let stated = rest
        .strip_suffix(" stated exclusions")
        .ok_or_else(refused)?;
    Ok((
        squares.parse().map_err(|_| refused())?,
        stated.parse().map_err(|_| refused())?,
    ))
}

/// The typed result of `text`, an extracted netlist as Magic writes one of
/// the cells of `vocabulary` (`magic_netlist::vocabulary`), with the marks
/// of what the extraction found, any of them left out: its GDS's hash
/// (empty without it), the problem with its names, its transistors'
/// points, their estimated squares and the block's own fill (none without
/// it); its ports in the order of `ports`, where they are its pins, else in
/// its pins' order, as `extraction_cards::message` orders them.
///
/// # Errors
///
/// The words of a mark of other words, of a text without a `.subckt` card
/// or outside the grammar, or of a card that the message can't hold.
pub fn extraction(
    text: &str,
    vocabulary: &Vocabulary,
    ports: Option<&[String]>,
) -> Result<Extraction, String> {
    let mut found = Found {
        gds_sha256: String::new(),
        naming_problem: None,
        points: Vec::new(),
        estimated_squares: None,
        own_fill: (0, 0),
    };
    let mut unnamed: Vec<&str> = Vec::new();
    let mut kept: Vec<&str> = Vec::new();
    for line in text.split('\n') {
        if let Some(rest) = line.strip_prefix(marks::EXTRACTED_FROM) {
            found.gds_sha256 = rest.to_string();
        } else if let Some(rest) = line.strip_prefix(marks::UNNAMED) {
            unnamed.push(rest);
        } else if let Some(rest) = line.strip_prefix(marks::DEVICE) {
            found.points.push(point(rest)?);
        } else if let Some(rest) = line.strip_prefix(marks::ESTIMATED_SQUARES) {
            found.estimated_squares = Some(squares(rest)?);
        } else if let Some(rest) = line.strip_prefix(marks::OWN_FILL) {
            found.own_fill = own_fill(rest)?;
        } else {
            kept.push(line);
        }
    }
    if !unnamed.is_empty() {
        found.naming_problem = Some(unnamed.join("\n"));
    }
    let subckt = (kept.iter())
        .find_map(|line| {
            let mut words = line.split_whitespace();
            (words.next().map(str::to_lowercase).as_deref() == Some(".subckt"))
                .then(|| words.next())
                .flatten()
        })
        .ok_or_else(|| "the text has no .subckt card".to_string())?;
    let spice = magic_netlist::parse(subckt, &kept.join("\n"), vocabulary, true)
        .map_err(|error| error.0)?;
    extraction_cards::message(&spice, &found, ports).map_err(|error| error.0)
}
