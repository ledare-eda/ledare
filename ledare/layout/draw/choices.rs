// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a stick diagram's lowering chose, in the diagram's names, as the
//! drawing step writes it beside the cell (`--choices`;
//! proposals/done/layout_in_rust.md, step 6d-4c): diagram_choices.py's
//! `reported`, each of the lowering's records of its open choices with
//! each name in it at its place in the diagram, as the expansion's
//! provenance and index place the graph's names, the rows' objects and the
//! frames, and, of a room and of a gap, the statement that would state it;
//! and its `text_of`, the message in protobuf's text format, as Python's
//! writes it (the crate `reports`), after the header that names it.
//!
//! Word characters use `char::is_alphanumeric() || '_'`, leading-digit checks
//! use ASCII digits, whitespace uses `python_format::is_space`, and
//! identifiers use `file_format::is_identifier` (`_` or `XID_Start` followed
//! by `XID_Continue`).

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, LazyLock};

use buffa::{Enumeration, Message};
use buffa_descriptor::{DescriptorPool, DynamicMessage};
use choices_rust_proto::ledare::stick::{
    DiagramChoices, FrameGap, Gap, Order, Place, Room, RoomJoin, Side,
};
use expansion_rust_proto::ledare::stick::{Expanded, FrameIndex, Origin};
use lowering_rust_proto::ledare::lowering::{Choices, cut_choice};
use reference_kinds::Kind as Reference;

#[cfg(test)]
#[path = "choices_tests.rs"]
mod tests;

/// What a side names the shapes drawn before the routing that no object
/// holds, which the diagram places nowhere (statements.proto's `Sided`).
pub const EXISTING: &str = "existing geometry";

/// What a frame's gap's statement writes in the stead of a frame's label
/// where the frame has none, for the designer to write.
pub const LABEL: &str = "<label>";

/// choices.proto's descriptors and every file that it imports, compiled
/// in (`choices_descriptors`).
static DESCRIPTORS: &[u8] = include_bytes!(env!("CHOICES_DESCRIPTORS"));

static POOL: LazyLock<Arc<DescriptorPool>> = LazyLock::new(|| {
    Arc::new(
        DescriptorPool::decode_with_options(DESCRIPTORS, &build_decode::options())
            .expect("choices.proto's descriptors decode"),
    )
});

/// `found` as its file holds it, with the header that names its message
/// (`text_of`).
pub fn text_of(found: &DiagramChoices) -> String {
    let pool = POOL.clone();
    let index = pool
        .message_index("ledare.stick.DiagramChoices")
        .expect("the descriptors hold DiagramChoices");
    let message = DynamicMessage::decode_with_options(
        pool,
        index,
        &found.encode_to_vec(),
        &build_decode::options(),
    )
    .expect("a message's own bytes decode");
    format!(
        "# proto-file: ledare/layout/stick/choices.proto\n\
         # proto-message: ledare.stick.DiagramChoices\n{}",
        reports::text_format::text(&message)
    )
}

/// The `cuts` that states each way of a room's (stick_format.md, "Stating
/// a choice"); the lowering reports no room of no way (its `way_number`).
fn cuts_of(way: i32) -> &'static str {
    match cut_choice::Way::from_i32(way) {
        Some(cut_choice::Way::X) => "two_x",
        Some(cut_choice::Way::Y) => "two_y",
        Some(cut_choice::Way::ONE_CUT) => "one",
        _ => "",
    }
}

/// Why the choices can't be said in the diagram's names: the words of the
/// UnicodeDecodeError that Python's strict decoding of a slice of the
/// diagram's text raised, a ValueError, which the step says after its
/// banner, as where the expansion places a name within a character.
#[derive(Debug, PartialEq)]
pub struct Undecoded(pub String);

/// `text`'s bytes from `start` to `end`, decoded strictly as UTF-8, reporting
/// invalid bytes in Rust's `Utf8Error` wording.
fn decoded(text: &[u8], start: usize, end: usize) -> Result<String, Undecoded> {
    let end = end.min(text.len());
    let start = start.min(end);
    let slice = &text[start..end];
    std::str::from_utf8(slice)
        .map(str::to_owned)
        .map_err(|error| Undecoded(error.to_string()))
}

/// The line and the column, each from 1, the column in characters, of the
/// byte `offset` in `text`, as a diagnostic names a place (as Python's `_line_column` did):
/// refused where the line's text before it doesn't decode.
pub(crate) fn line_column(text: &[u8], offset: usize) -> Result<(u32, u32), Undecoded> {
    let offset = offset.min(text.len());
    let start = text[..offset]
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |at| at + 1);
    let line = text[..offset].iter().filter(|&&b| b == b'\n').count() + 1;
    let column = decoded(text, start, offset)?.chars().count() + 1;
    Ok((line as u32, column as u32))
}

/// Whether `c` is a word character (alphanumeric or `_`).
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether `c` is an ASCII digit.
fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

/// A call's text, `text`, on one line, as a message quotes it: each run of
/// whitespace one space, none after an opening bracket or before a closing
/// one, and a trailing comma before it dropped (`one_line`).
pub fn one_line(text: &str) -> String {
    // Each run of whitespace one space.
    let mut one = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        if python_format::is_space(c) {
            if !space {
                one.push(' ');
            }
            space = true;
        } else {
            one.push(c);
            space = false;
        }
    }
    // No space after an opening bracket.
    let mut opened = String::with_capacity(one.len());
    let mut chars = one.chars().peekable();
    while let Some(c) = chars.next() {
        opened.push(c);
        if matches!(c, '(' | '[' | '{') && chars.peek() == Some(&' ') {
            chars.next();
        }
    }
    // None before a closing one, and a comma before it dropped: `,? ` and
    // the bracket, left to right, as `re.sub` replaces.
    let chars: Vec<char> = opened.chars().collect();
    let mut closed = String::with_capacity(opened.len());
    let mut k = 0;
    while k < chars.len() {
        let comma = chars[k] == ',' && chars.get(k + 1) == Some(&' ');
        let spaced = if comma { k + 1 } else { k };
        if chars[spaced] == ' ' && matches!(chars.get(spaced + 1), Some(')' | ']' | '}')) {
            closed.push(chars[spaced + 1]);
            k = spaced + 2;
            continue;
        }
        closed.push(chars[k]);
        k += 1;
    }
    closed
}

/// A join's text that makes a via, read as `_CALL` reads it: its label,
/// where it has one, its word and its arguments.
struct Call<'a> {
    label: Option<&'a str>,
    word: &'a str,
    arguments: &'a str,
}

/// `written` as `_CALL` matches it whole: an optional label, a word of
/// letters, digits and underscores that starts with no digit, and ` := `;
/// then `contacts`, `gate` or `via`, and its arguments in brackets, the
/// last closing one the text's last character.
fn call(written: &str) -> Option<Call<'_>> {
    let word_end = written
        .char_indices()
        .find(|&(_, c)| !is_word(c))
        .map_or(written.len(), |(at, _)| at);
    let first = written.chars().next();
    if word_end > 0
        && first.is_some_and(|c| !is_digit(c))
        && let Some(rest) = written[word_end..].strip_prefix(" := ")
        && let Some((word, arguments)) = called(rest)
    {
        return Some(Call {
            label: Some(&written[..word_end]),
            word,
            arguments,
        });
    }
    called(written).map(|(word, arguments)| Call {
        label: None,
        word,
        arguments,
    })
}

/// `rest` as a `contacts`, `gate` or `via` call, whole: its word and its
/// arguments.
fn called(rest: &str) -> Option<(&str, &str)> {
    ["contacts", "gate", "via"].iter().find_map(|word| {
        let arguments = rest
            .strip_prefix(word)?
            .strip_prefix('(')?
            .strip_suffix(')')?;
        Some((&rest[..word.len()], arguments))
    })
}

/// Whether `arguments` write a `cuts`: the word at a word's start, then
/// any whitespace and `=` (`\bcuts\s*=`).
fn writes_cuts(arguments: &str) -> bool {
    let mut from = 0;
    while let Some(found) = arguments[from..].find("cuts") {
        let at = from + found;
        let bounded = arguments[..at]
            .chars()
            .next_back()
            .is_none_or(|c| !is_word(c));
        let after = arguments[at + 4..].trim_start_matches(python_format::is_space);
        if bounded && after.starts_with('=') {
            return true;
        }
        from = at + 4;
    }
    false
}

/// Whether a single top-level argument `arg` (already trimmed) is an `only =`,
/// `without =` or `key =` keyword argument of `contacts(...)`.
fn is_filter_arg(arg: &str) -> bool {
    ["only", "without", "key"].iter().any(|keyword| {
        arg.strip_prefix(keyword).is_some_and(|rest| {
            rest.trim_start_matches(python_format::is_space)
                .starts_with('=')
        })
    })
}

/// `arguments` of a `contacts(...)` call with any top-level `only = ...` or
/// `without = ...` keyword argument removed, preserving the remaining
/// arguments in their written order.
fn strip_filter_args(arguments: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let bytes = arguments.as_bytes();
    let mut start = 0;
    let mut depth: usize = 0;
    let mut quote: Option<u8> = None;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'\'' | b'"' => quote = Some(b),
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                let part = arguments[start..i].trim_matches(python_format::is_space);
                if !part.is_empty() && !is_filter_arg(part) {
                    kept.push(part);
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    let tail = arguments[start..].trim_matches(python_format::is_space);
    if !tail.is_empty() && !is_filter_arg(tail) {
        kept.push(tail);
    }
    kept.join(", ")
}

/// The join that makes a via, at `origin` in `text`, with `cuts` written
/// on it, on one line: a `contacts`, `gate` or `via` call with the keyword
/// after its arguments, or a column's label, in a `via` of its own; "" where
/// it is neither, or writes a `cuts` already (`_join`); refused where its
/// text doesn't decode.
#[cfg(test)]
pub(crate) fn join(text: &[u8], origin: Option<&Origin>, cuts: &str) -> Result<String, Undecoded> {
    join_with_pins(text, origin, cuts, None)
}

/// Like [`join`], and when `only_items` gives pre-formatted selector items
/// (`port("X1.y")`, `site(port("X1.y"), key = "top")` or `term("R1.a")`) on a `contacts(...)`
/// call whose vias
/// split across multiple cut choices, narrows the suggestion with
/// `only = [...]` (stripping any existing `only`/`without`/`key` and omitting
/// any join label so split rooms don't duplicate it).
fn join_with_pins(
    text: &[u8],
    origin: Option<&Origin>,
    cuts: &str,
    only_items: Option<&[String]>,
) -> Result<String, Undecoded> {
    let Some(origin) = origin else {
        return Ok(String::new());
    };
    let written = one_line(&decoded(text, origin.start as usize, origin.end as usize)?);
    if file_format::is_identifier(&written) {
        return Ok(format!("via({written}, {cuts})"));
    }
    let Some(call) = call(&written) else {
        return Ok(String::new());
    };
    if writes_cuts(call.arguments) {
        return Ok(String::new());
    }
    if call
        .label
        .is_some_and(|label| !file_format::is_identifier(label))
    {
        return Ok(String::new());
    }
    if call.word == "contacts"
        && let Some(items) = only_items
        && !items.is_empty()
    {
        let base = strip_filter_args(call.arguments);
        if !base.is_empty() {
            let listed = items.join(", ");
            return Ok(format!("contacts({base}, only = [{listed}], {cuts})"));
        }
    }
    let labelled = call
        .label
        .map_or_else(String::new, |label| format!("{label} := "));
    Ok(format!(
        "{labelled}{}({}, {cuts})",
        call.word, call.arguments
    ))
}

/// `choices`, a lowering's of `expanded`, in the diagram's names, each name
/// at its place in `text`, the file named `source` that `expanded` was
/// expanded from: its records each as it is, in the lowering's order; of
/// `subcell`, by its def's name, where it is a subcell's own (`reported`).
/// Each slice of `text` is decoded strictly, in the Python's order, the
/// first that doesn't decode refused in its words.
pub fn reported(
    choices: &Choices,
    expanded: &Expanded,
    source: &str,
    text: &[u8],
    subcell: &str,
) -> Result<DiagramChoices, Undecoded> {
    // The last of a name, as a dict of them keeps it.
    let traced: HashMap<&str, &Origin> = expanded
        .provenance
        .iter()
        .map(|o| (o.name.as_str(), o))
        .collect();
    // Each row's band, at its definition, which every object of the row's
    // is traced to: the first of a row's.
    let mut bands: HashMap<&str, &Origin> = HashMap::new();
    for o in &expanded.provenance {
        if !o.row.is_empty() {
            bands.entry(o.row.as_str()).or_insert(o);
        }
    }
    let frames: HashMap<&str, &FrameIndex> = expanded
        .frames
        .iter()
        .filter(|f| !f.name.is_empty())
        .map(|f| (f.name.as_str(), f))
        .collect();
    let at = |name: &str, start: u32, end: u32, what: String| {
        let (line, column) = line_column(text, start as usize)?;
        Ok(Place {
            name: name.to_string(),
            line,
            column,
            start,
            end,
            what,
            ..Default::default()
        })
    };
    let named = |name: &str| Place {
        name: name.to_string(),
        ..Default::default()
    };
    let place = |name: &str| match traced.get(name) {
        Some(o) => at(name, o.start, o.end, o.what.clone()),
        None => Ok(named(name)),
    };
    let band = |name: &str| match bands.get(name) {
        Some(o) => at(name, o.start, o.end, format!("the band `{name}`")),
        None => Ok(named(name)),
    };
    // Whether the band of the row `name` is labelled so, its definition
    // starting with its label (`labelled`).
    let labelled = |name: &str| -> Result<bool, Undecoded> {
        let written = match bands.get(name) {
            Some(o) => decoded(text, o.start as usize, o.end as usize)?,
            None => String::new(),
        };
        Ok(written.strip_prefix(name).is_some_and(|rest| {
            rest.trim_start_matches(python_format::is_space)
                .starts_with(":=")
        }))
    };
    let frame = |name: &str| match frames.get(name) {
        None => Ok((named(name), LABEL.to_string())),
        Some(found) => {
            let what = if found.label.is_empty() {
                format!(
                    "a frame without a label, which the rows' declarations name by its top \
                     labelled band's label, `{name}`: label it here (`{LABEL} := frame(...)`) \
                     to state its gap"
                )
            } else {
                format!("the frame `{}`", found.label)
            };
            let label = if found.label.is_empty() {
                LABEL.to_string()
            } else {
                found.label.clone()
            };
            Ok((at(name, found.start, found.end, what)?, label))
        }
    };
    let mut found = DiagramChoices {
        subcell: subcell.to_string(),
        source: source.to_string(),
        ..Default::default()
    };
    // Spans whose vias split across more than one cut choice (`room.way`), and
    // per-(span, pin, site_key) ways so multi-shape ports, capacitor units, or
    // checked child sites whose contacts split across ways are narrowed with
    // the least specific exact filter without reintroducing excluded sites.
    type SpanSiteKey<'a> = ((u32, u32), &'a str, &'a str);
    let mut span_ways: HashMap<(u32, u32), BTreeSet<i32>> = HashMap::new();
    let mut span_site_ways: HashMap<SpanSiteKey<'_>, BTreeSet<i32>> = HashMap::new();
    for room in &choices.rooms {
        let way = room.way.to_i32();
        for v in &room.vias {
            if let Some(o) = traced.get(v.via.as_str()) {
                let span = (o.start, o.end);
                span_ways.entry(span).or_default().insert(way);
                if !o.pin.is_empty() {
                    span_site_ways
                        .entry((span, o.pin.as_str(), o.site_key.as_str()))
                        .or_default()
                        .insert(way);
                }
            }
        }
    }
    for room in &choices.rooms {
        // Its choice placed first, then each via and its join, as the
        // Python's arguments are evaluated.
        let choice = place(&room.choice)?;
        let cuts = format!("cuts = \"{}\"", cuts_of(room.way.to_i32()));
        // Per split span: maps pin -> (pin_default_sites, non_optional site keys, optional site keys).
        type PinSites<'a> =
            std::collections::BTreeMap<&'a str, (u32, BTreeSet<&'a str>, BTreeSet<&'a str>)>;
        let mut room_sites: HashMap<(u32, u32), Option<PinSites<'_>>> = HashMap::new();
        for v in &room.vias {
            let Some(o) = traced.get(v.via.as_str()) else {
                continue;
            };
            let span = (o.start, o.end);
            if span_ways.get(&span).is_none_or(|ways| ways.len() <= 1) {
                continue;
            }
            let entry = room_sites
                .entry(span)
                .or_insert_with(|| Some(std::collections::BTreeMap::new()));
            if o.pin.is_empty()
                || span_site_ways
                    .get(&(span, o.pin.as_str(), o.site_key.as_str()))
                    .is_none_or(|ways| ways.len() > 1)
            {
                *entry = None;
            } else if let Some(by_pin) = entry {
                let pin_entry = by_pin
                    .entry(o.pin.as_str())
                    .or_insert_with(|| (o.pin_default_sites, BTreeSet::new(), BTreeSet::new()));
                pin_entry.0 = pin_entry.0.max(o.pin_default_sites);
                if o.optional_site {
                    pin_entry.2.insert(o.site_key.as_str());
                } else {
                    pin_entry.1.insert(o.site_key.as_str());
                }
            }
        }
        let mut room_items: HashMap<(u32, u32), Vec<String>> = HashMap::new();
        for (span, maybe_pins) in room_sites {
            let Some(by_pin) = maybe_pins else {
                continue;
            };
            let mut items: Vec<String> = Vec::new();
            for (pin, (default_count, non_opt, opt)) in by_pin {
                // A child has a default site or a named one, as every layout
                // that a build places has a checked interface, and a passive
                // device has neither.
                let block = default_count > 0
                    || !opt.is_empty()
                    || non_opt.iter().any(|key| !key.is_empty());
                let pin = Reference::connection(block).written(pin);
                let can_collapse_bare = !non_opt.is_empty()
                    && if default_count == 0 {
                        // Legacy/device pin or single unnamed site.
                        non_opt.iter().all(|k| k.is_empty())
                    } else {
                        non_opt.len() == default_count as usize
                    };
                if can_collapse_bare {
                    items.push(pin.clone());
                } else {
                    for key in non_opt {
                        if key.is_empty() {
                            items.push(pin.clone());
                        } else {
                            items.push(format!("site({pin}, key = {key:?})"));
                        }
                    }
                }
                for key in opt {
                    if key.is_empty() {
                        items.push(pin.clone());
                    } else {
                        items.push(format!("site({pin}, key = {key:?})"));
                    }
                }
            }
            if !items.is_empty() {
                room_items.insert(span, items);
            }
        }
        let mut vias = Vec::with_capacity(room.vias.len());
        for v in &room.vias {
            let origin = traced.get(v.via.as_str()).copied();
            let only: Option<&[String]> = origin
                .and_then(|o| room_items.get(&(o.start, o.end)))
                .map(Vec::as_slice);
            vias.push(RoomJoin {
                via: buffa::MessageField::some(place(&v.via)?),
                join: join_with_pins(text, origin, &cuts, only)?,
                ..Default::default()
            });
        }
        found.rooms.push(Room {
            taken: buffa::MessageField::some(room.clone()),
            choice: buffa::MessageField::some(choice),
            cuts,
            vias,
            ..Default::default()
        });
    }
    for order in &choices.orders {
        let ordered = order.order.as_option();
        let first = place(ordered.map_or("", |o| o.first.as_str()))?;
        let second = place(ordered.map_or("", |o| o.second.as_str()))?;
        found.orders.push(Order {
            taken: buffa::MessageField::some(order.clone()),
            first: buffa::MessageField::some(first),
            second: buffa::MessageField::some(second),
            ..Default::default()
        });
    }
    for side in &choices.sides {
        // The other placed before the via, as the Python places it.
        let other = if side.other == EXISTING {
            Place {
                name: EXISTING.to_string(),
                what: "the shapes drawn before the routing that no object holds".to_string(),
                ..Default::default()
            }
        } else {
            place(&side.other)?
        };
        let via = place(&side.via)?;
        found.sides.push(Side {
            taken: buffa::MessageField::some(side.clone()),
            via: buffa::MessageField::some(via),
            other: buffa::MessageField::some(other),
            ..Default::default()
        });
    }
    for gap in &choices.gaps {
        // The statement first, the lower band read only where the upper is
        // labelled, then the bands placed.
        let statement = if labelled(&gap.upper)? && labelled(&gap.lower)? {
            format!("exact_gap({}, {}, {})", gap.upper, gap.lower, gap.nm)
        } else {
            String::new()
        };
        let upper = band(&gap.upper)?;
        let lower = band(&gap.lower)?;
        found.gaps.push(Gap {
            taken: buffa::MessageField::some(gap.clone()),
            upper: buffa::MessageField::some(upper),
            lower: buffa::MessageField::some(lower),
            statement,
            ..Default::default()
        });
    }
    for gap in &choices.frame_gaps {
        let (left, left_label) = frame(&gap.left)?;
        let (right, right_label) = frame(&gap.right)?;
        found.frame_gaps.push(FrameGap {
            taken: buffa::MessageField::some(gap.clone()),
            left: buffa::MessageField::some(left),
            right: buffa::MessageField::some(right),
            statement: format!("exact_gap({left_label}, {right_label}, {})", gap.nm),
            ..Default::default()
        });
    }
    Ok(found)
}
