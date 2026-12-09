// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows' declarations of a message as Python read them
//! (ledare/layout/rows/from_message.py, `declared`), for the Rust that reads
//! a declarations message whole, as the drawing step's `Layout.
//! place_declarations` read it: the rows step (rows/placing.rs) and the
//! drawing program.
//!
//! Python made its declarations of the message, each value read by its
//! type, a value that is none of its types refused, and an unset one given
//! its default; and its constructors checked each declaration as it was
//! made; then the placement's request was written again of those
//! declarations. So the message is read here in the same order, refused in
//! the same words, and given back as Python's declarations wrote it into
//! the request: each value of the type that Python held, an unset one its
//! default, and every row checked by its constructor's own checks
//! (`messages::declared_row`).
//!
//! The order is from_message.py's: the gaps between the frames first; then,
//! of one frame of no name, `place_rows`'s, its rows, each read and then
//! made, and its gaps; of frames side by side, each frame's rows, its gaps
//! and the frame, then their alignment. The declarations, their frames,
//! rows, values and gaps are written again of what Python read of them, as
//! its request was, so that a field that the schema doesn't know is left
//! out; the meets, the fill groups and each frame's row images are copied
//! whole, as Python copied them, and so are the line-ups, which no Python
//! states, so that a lowering's placing again, which reads the declarations
//! so, keeps them. A declaration's source given as "" is none, as
//! from_message.py reads it too.

use crate::Error;
use crate::declarations::{self, CellRow};
use crate::messages::{declared_row, native_of, row_message, value_message, value_of};
use crate::native::{Failure, Native};
use crate::text::Value;
use ledare_literals::quoted;
use placed::Gap;
use placement_rust_proto::ledare::rows as message;

/// What reading a message gives: its value, or why Python refused it.
type Read<T> = Result<T, Failure>;

/// A `RowsError` of `words`.
fn refused(words: String) -> Failure {
    Failure::Error(Error::Rows(words))
}

/// The declarations that `declarations` holds as Python made them of it,
/// as the placement's request carries them; or Python's refusal of it, a
/// `RowsError` or a constructor's `DeclarationError`, in its words.
pub fn declared(declarations: &message::Declarations) -> Read<message::Declarations> {
    let between = declarations
        .gaps
        .iter()
        .map(|gap| stated_gap(gap, "the frames' gaps"))
        .collect::<Read<Vec<_>>>()?;
    let mut found = message::Declarations {
        meets: declarations.meets.clone(),
        line_ups: declarations.line_ups.clone(),
        fill_groups: declarations.fill_groups.clone(),
        ..Default::default()
    };
    if let [frame] = declarations.frames.as_slice()
        && frame.name.is_empty()
        && !frame.other
    {
        if declarations.align.is_set()
            || !declarations.align_links.is_empty()
            || !declarations.gaps.is_empty()
        {
            return Err(refused(
                "the rows of one frame of no name, place_rows's, have no gaps between frames \
                 and no alignment"
                    .to_string(),
            ));
        }
        found.frames.push(made_frame(frame)?);
        return Ok(found);
    }
    for (k, frame) in declarations.frames.iter().enumerate() {
        if frame.other {
            return Err(refused(format!("frames[{k}] is no frame")));
        }
        let made = made_frame(frame)?;
        let name = Value::Str(frame.name.clone());
        declarations::check_frame(&name, frame.rows.len())
            .map_err(|wrong| refused(format!("{}: {wrong}", declarations::frame_call(&name))))?;
        found.frames.push(made);
    }
    found.gaps = between;
    if !declarations.align_links.is_empty() {
        if declarations.align.is_set() {
            return Err(refused(
                "the frames' align and align_links cannot both be set".to_string(),
            ));
        }
        found.align_links = declarations.align_links.clone();
    } else {
        found.align =
            buffa::MessageField::some(value_message(&align(declarations.align.as_option())?));
    }
    Ok(found)
}

/// `frame` as Python made it (`Frame`, or `place_rows`'s rows): its name,
/// its rows and its gaps, read in turn, and its row images, copied whole.
fn made_frame(frame: &message::DeclaredFrame) -> Read<message::DeclaredFrame> {
    let rows = rows(frame)?;
    let gaps = frame_gaps(frame)?;
    Ok(message::DeclaredFrame {
        name: frame.name.clone(),
        rows,
        gaps,
        images: frame.images.clone(),
        ..Default::default()
    })
}

/// The rows of `frame`, each read and made in turn (`_rows`).
fn rows(frame: &message::DeclaredFrame) -> Read<Vec<message::DeclaredRow>> {
    frame
        .rows
        .iter()
        .enumerate()
        .map(|(k, row)| {
            let at = if frame.name.is_empty() {
                format!("rows[{k}]")
            } else {
                format!("frame {}'s rows[{k}]", quoted(&frame.name))
            };
            let made = row_of(row, &at)?;
            declared_row(&made)?;
            Ok(row_message(&made))
        })
        .collect()
}

/// The declaration of `row`, at `at`, each of its values read as Python
/// read it, in the order of its constructor's arguments (`_row`).
fn row_of(row: &message::DeclaredRow, at: &str) -> Read<Native> {
    let mut made = native_of(row);
    unsourced(&mut made);
    let what = |field: &str| format!("{at}'s {field}");
    match &mut made {
        Native::Cell(CellRow::Transistors(t)) => {
            t.sd = one_of(&t.sd, &["up", "down"], || format!("{at}'s sd"))?;
            t.dummies = int(&t.dummies, Some(0), &what("dummies"))?;
            t.butted = boolean(&t.butted, &what("butted"))?;
        }
        Native::Cell(CellRow::Taps(t)) => {
            t.rail_width = int(&t.rail_width, None, &what("rail_width"))?;
            t.contact_rows = int(&t.contact_rows, Some(1), &what("contact_rows"))?;
            t.width = int(&t.width, None, &what("width"))?;
        }
        Native::Resistors(r) => {
            r.name = text(&r.name, &what("name"))?;
            r.tap = one_of(&r.tap, &["down", "up"], || what("tap"))?;
            let flipped = names(&r.flipped, &what("flipped"))?;
            r.flipped_names = flipped.clone();
            r.flipped = Value::Tuple(flipped.into_iter().map(Value::Str).collect());
        }
        Native::Capacitors(c) => {
            c.name = text(&c.name, &what("name"))?;
            c.contacts = one_of(&c.contacts, &["left", "right"], || what("contacts"))?;
        }
        Native::CapacitorUnits(u) => {
            u.name = text(&u.name, &what("name"))?;
            u.legs = one_of(&u.legs, &["down", "up"], || what("legs"))?;
        }
        Native::Diodes(d) => d.name = text(&d.name, &what("name"))?,
        Native::Instances(i) => i.name = text(&i.name, &what("name"))?,
        Native::Other(_) => return Err(refused(format!("{at} is no row's declaration"))),
    }
    Ok(made)
}

/// `row` of no source where its message gives its source as "", as
/// from_message.py reads it.
fn unsourced(row: &mut Native) {
    let source = match row {
        Native::Cell(CellRow::Transistors(t)) => &mut t.source,
        Native::Cell(CellRow::Taps(t)) => &mut t.source,
        Native::Resistors(r) => &mut r.source,
        Native::Capacitors(c) => &mut c.source,
        Native::CapacitorUnits(u) => &mut u.source,
        Native::Diodes(d) => &mut d.source,
        Native::Instances(i) => &mut i.source,
        Native::Other(_) => return,
    };
    if source.as_deref() == Some("") {
        *source = None;
    }
}

/// `value` as Python's types hold it (`_value`): refused at the first value
/// of another type, depth first.
fn held(value: &Value) -> Read<&Value> {
    let mut pending = vec![value];
    while let Some(next) = pending.pop() {
        match next {
            Value::Other { repr, .. } => {
                return Err(refused(format!(
                    "{repr}: a value of no type that a row takes"
                )));
            }
            Value::Tuple(items) | Value::List(items) => pending.extend(items.iter().rev()),
            _ => {}
        }
    }
    Ok(value)
}

/// An int, `default` where it is unset, or None where there is none
/// (`_int`, `_optional_int`).
fn int(value: &Value, default: Option<i64>, what: &str) -> Read<Value> {
    match held(value)? {
        Value::None => Ok(default.map_or(Value::None, Value::Int)),
        Value::Int(n) => Ok(Value::Int(*n)),
        found => Err(refused(format!("{what} is {}, not an int", found.repr()))),
    }
}

/// A bool, False where it is unset (`_bool`).
fn boolean(value: &Value, what: &str) -> Read<Value> {
    match held(value)? {
        Value::None => Ok(Value::Bool(false)),
        Value::Bool(b) => Ok(Value::Bool(*b)),
        found => Err(refused(format!("{what} is {}, not a bool", found.repr()))),
    }
}

/// A str (`_str`).
fn text(value: &Value, what: &str) -> Read<Value> {
    match held(value)? {
        Value::Str(s) => Ok(Value::Str(s.clone())),
        found => Err(refused(format!("{what} is {}, not a str", found.repr()))),
    }
}

/// Names: none where it is unset, one of a str, or a tuple's or a list's
/// strs (`_names`).
fn names(value: &Value, what: &str) -> Read<Vec<String>> {
    let strs = |items: &[Value]| -> Option<Vec<String>> {
        items
            .iter()
            .map(|item| item.str().map(str::to_string))
            .collect()
    };
    match held(value)? {
        Value::None => Ok(Vec::new()),
        Value::Str(s) => Ok(vec![s.clone()]),
        Value::Tuple(items) | Value::List(items) if strs(items).is_some() => {
            Ok(strs(items).unwrap_or_default())
        }
        found => Err(refused(format!(
            "{what} is {}, not a collection of names",
            found.repr()
        ))),
    }
}

/// One of the strs `words` (`_sd`, `_side`, `_legs`), refused in words
/// that list them, of what `what` names.
fn one_of(value: &Value, words: &[&str], what: impl Fn() -> String) -> Read<Value> {
    let found = held(value)?;
    match found.str() {
        Some(word) if words.contains(&word) => Ok(Value::Str(word.to_string())),
        _ => {
            let listed: Vec<String> = words.iter().map(|w| format!("'{w}'")).collect();
            Err(refused(format!(
                "{} is {}, not {}",
                what(),
                found.repr(),
                listed.join(" or ")
            )))
        }
    }
}

/// The gaps of `frame` (`_frame_gaps`).
fn frame_gaps(frame: &message::DeclaredFrame) -> Read<Vec<message::StatedGap>> {
    let at = if frame.name.is_empty() {
        "the rows' gaps".to_string()
    } else {
        format!("frame {}'s gaps", quoted(&frame.name))
    };
    frame.gaps.iter().map(|gap| stated_gap(gap, &at)).collect()
}

/// A gap, of the gaps that `at` names (`_gap`): pinned, or at least a
/// length, `AtLeast`'s refusal after its statement's place where one
/// states it; refused where it is no gap. Written again with its source,
/// as Python's request carried it.
fn stated_gap(gap: &message::StatedGap, at: &str) -> Read<message::StatedGap> {
    use message::stated_gap::Gap as G;
    let made = match &gap.gap {
        Some(G::Nm(nm)) => G::Nm(*nm),
        Some(G::AtLeast(nm)) => {
            Gap::at_least(*nm).map_err(|words| {
                refused(if gap.source.is_empty() {
                    words
                } else {
                    format!("{}: {words}", gap.source)
                })
            })?;
            G::AtLeast(*nm)
        }
        Some(G::Other(value)) => {
            let found = value_of(Some(value));
            return Err(refused(format!("{at}: {} is no gap", held(&found)?.repr())));
        }
        None => return Err(refused(format!("{at}: None is no gap"))),
    };
    Ok(message::StatedGap {
        gap: Some(made),
        source: gap.source.clone(),
        ..Default::default()
    })
}

/// The frames' alignment (`_align`): the top, the bottom or rows' names.
fn align(value: Option<&message::Value>) -> Read<Value> {
    let found = value_of(value);
    let held = held(&found)?;
    match held {
        Value::Str(word) if word == "top" || word == "bottom" => Ok(held.clone()),
        Value::Tuple(items) | Value::List(items) if items.iter().all(|i| i.str().is_some()) => {
            Ok(Value::Tuple(items.clone()))
        }
        _ => Err(refused(format!(
            "the frames' align is {}: 'top', 'bottom' or rows' names",
            held.repr()
        ))),
    }
}

#[cfg(test)]
#[path = "from_message_tests.rs"]
mod tests;
