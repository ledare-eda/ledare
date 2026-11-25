//! cell.py's library, its encoding (proposals/layout_in_rust.md, step 2): a
//! cell as cell.proto's message, its fingerprint, and a library of cells,
//! each a function of plain data, which the extension calls with a cell's
//! geometry and the bytes of its records.
//!
//! A cell's message is made of two parts. Its drawing, `Geometry`'s fields
//! 1 to 3 (shapes, placements, pins), this crate writes from its data; its
//! records, the fields after them (dummies, statements, rows' records, ...),
//! its Python writes, with protobuf's deterministic serializer, and this
//! crate appends their bytes to the drawing's. A deterministic message
//! writes its fields in their numbers' order, so the two together are the
//! message that protobuf writes of the whole, byte for byte, as long as
//! every drawn field is numbered before every record, which cell_test.py
//! holds to cell.proto (`test_the_drawing_is_numbered_before_the_records`).
//!
//! It writes proto3's wire format as protobuf's serializer does: a scalar
//! field left out where it has its default value (0, false, ""), a message
//! field written where it is set, even empty, a repeated field's every
//! element, a negative int as its 64-bit two's complement. It reads a
//! message's fields as raw bytes, so that what it doesn't write (the
//! records) it keeps as Python wrote them.

use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap};

/// cell.proto's `Rect`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x0: i64,
    pub y0: i64,
    pub x1: i64,
    pub y1: i64,
}

/// cell.proto's `Shape`, its strs as their text.
#[derive(Clone, Copy, Debug)]
pub struct Shape<'a> {
    pub layer: &'a str,
    pub net: &'a str,
    pub rect: Rect,
    /// `Shape.Source`, any int32, as an open enum holds it.
    pub source: i32,
    pub relaxed_strip: bool,
    pub scope: &'a str,
}

/// cell.proto's `Placement`: an instance's name, its cell's name and its
/// transform.
#[derive(Clone, Copy, Debug)]
pub struct Placement<'a> {
    pub name: &'a str,
    pub cell: &'a str,
    pub x: i64,
    pub y: i64,
    pub rotation: i32,
    pub mirror: bool,
}

/// cell.proto's `Pin`.
#[derive(Clone, Copy, Debug)]
pub struct Pin<'a> {
    pub net: &'a str,
    pub layer: &'a str,
    pub rect: Rect,
    pub scope: &'a str,
}

/// The message given isn't proto3's wire format, as no message that
/// protobuf or this crate wrote is: its bytes end within a field, or a
/// field has a wire type that cell.proto's don't.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Malformed;

/// A shape's source that cell.py's priority of sources doesn't have, of
/// `Shape.Source`'s three: Python's KeyError of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnknownSource(pub i32);

// The fields' numbers of cell.proto that this crate writes or reads.
const CELL_NAME: u32 = 1;
const CELL_GEOMETRY: u32 = 2;
const CELL_EXTERNAL: u32 = 3;
const GEOMETRY_SHAPES: u32 = 1;
const GEOMETRY_PLACEMENTS: u32 = 2;
const GEOMETRY_PINS: u32 = 3;
const GEOMETRY_DUMMIES: u32 = 4;
const GEOMETRY_OPEN_LAYERS: u32 = 15;
const GEOMETRY_TOP_TO_BOTTOM: u32 = 16;
const GEOMETRY_ABUTTING: u32 = 21;
const GEOMETRY_TURNED: u32 = 22;
const OPEN_LAYERS_LAYERS: u32 = 1;
const SHAPE_SOURCE: u32 = 4;
const LIBRARY_CELLS: u32 = 1;
const LIBRARY_TOP: u32 = 2;
const LIBRARY_PDK: u32 = 3;

const VARINT: u8 = 0;
const FIXED64: u8 = 1;
const LEN: u8 = 2;
const FIXED32: u8 = 5;

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn tag(out: &mut Vec<u8>, field: u32, wire: u8) {
    varint(out, (u64::from(field) << 3) | u64::from(wire));
}

fn int64_field(out: &mut Vec<u8>, field: u32, value: i64) {
    if value != 0 {
        tag(out, field, VARINT);
        varint(out, value as u64);
    }
}

/// An int32 or an enum, sign-extended to 64 bits, as protobuf writes a
/// negative one.
fn int32_field(out: &mut Vec<u8>, field: u32, value: i32) {
    int64_field(out, field, i64::from(value));
}

fn bool_field(out: &mut Vec<u8>, field: u32, value: bool) {
    if value {
        tag(out, field, VARINT);
        varint(out, 1);
    }
}

/// A length-delimited field, written whatever its length: a message that is
/// set, or an element of a repeated field.
fn delimited(out: &mut Vec<u8>, field: u32, payload: &[u8]) {
    tag(out, field, LEN);
    varint(out, payload.len() as u64);
    out.extend_from_slice(payload);
}

/// A singular str or bytes field, left out where it is empty.
fn text_field(out: &mut Vec<u8>, field: u32, text: &[u8]) {
    if !text.is_empty() {
        delimited(out, field, text);
    }
}

/// `rect` as cell.proto's message.
pub fn rect(rect: &Rect) -> Vec<u8> {
    let mut out = Vec::new();
    int64_field(&mut out, 1, rect.x0);
    int64_field(&mut out, 2, rect.y0);
    int64_field(&mut out, 3, rect.x1);
    int64_field(&mut out, 4, rect.y1);
    out
}

/// `shape` as cell.proto's message, with its source or, as cell.py's
/// fingerprint and library key it, without.
pub fn shape(shape: &Shape<'_>, with_source: bool) -> Vec<u8> {
    let mut out = Vec::new();
    text_field(&mut out, 1, shape.layer.as_bytes());
    text_field(&mut out, 2, shape.net.as_bytes());
    delimited(&mut out, 3, &rect(&shape.rect));
    if with_source {
        int32_field(&mut out, SHAPE_SOURCE, shape.source);
    }
    bool_field(&mut out, 5, shape.relaxed_strip);
    text_field(&mut out, 6, shape.scope.as_bytes());
    out
}

/// `placement` as cell.proto's message.
pub fn placement(placement: &Placement<'_>) -> Vec<u8> {
    let mut out = Vec::new();
    text_field(&mut out, 1, placement.name.as_bytes());
    text_field(&mut out, 2, placement.cell.as_bytes());
    int64_field(&mut out, 3, placement.x);
    int64_field(&mut out, 4, placement.y);
    int32_field(&mut out, 5, placement.rotation);
    bool_field(&mut out, 6, placement.mirror);
    out
}

/// `pin` as cell.proto's message.
pub fn pin(pin: &Pin<'_>) -> Vec<u8> {
    let mut out = Vec::new();
    text_field(&mut out, 1, pin.net.as_bytes());
    text_field(&mut out, 2, pin.layer.as_bytes());
    delimited(&mut out, 3, &rect(&pin.rect));
    text_field(&mut out, 4, pin.scope.as_bytes());
    out
}

/// A cell's drawing, `Geometry`'s fields 1 to 3, in their order: its
/// shapes, its placements and its pins, each in the order given.
pub fn drawn(shapes: &[Shape<'_>], placements: &[Placement<'_>], pins: &[Pin<'_>]) -> Vec<u8> {
    let mut out = Vec::new();
    for found in shapes {
        delimited(&mut out, GEOMETRY_SHAPES, &shape(found, true));
    }
    for found in placements {
        delimited(&mut out, GEOMETRY_PLACEMENTS, &placement(found));
    }
    for found in pins {
        delimited(&mut out, GEOMETRY_PINS, &pin(found));
    }
    out
}

/// A cell drawn here, cell.proto's `Cell`: its name and its geometry, set
/// even where it is empty, of its drawing (`drawn`) and its records' bytes,
/// `Geometry`'s fields after the drawing's, as protobuf wrote them.
pub fn cell(name: &str, drawn: &[u8], records: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    text_field(&mut out, CELL_NAME, name.as_bytes());
    tag(&mut out, CELL_GEOMETRY, LEN);
    varint(&mut out, (drawn.len() + records.len()) as u64);
    out.extend_from_slice(drawn);
    out.extend_from_slice(records);
    out
}

/// A cell drawn elsewhere, cell.proto's `Cell` of its `ExternalGds`: its
/// GDS, the name of the cell in it and its pins.
pub fn external(name: &str, gds: &[u8], in_gds: &str, pins: &[Pin<'_>]) -> Vec<u8> {
    let mut body = Vec::new();
    text_field(&mut body, 1, gds);
    text_field(&mut body, 2, in_gds.as_bytes());
    for found in pins {
        delimited(&mut body, 3, &pin(found));
    }
    let mut out = Vec::new();
    text_field(&mut out, CELL_NAME, name.as_bytes());
    delimited(&mut out, CELL_EXTERNAL, &body);
    out
}

/// A library, cell.proto's `Library`: its cells' messages, in the order
/// given, its top cell's name and its PDK's.
pub fn library(cells: &[Vec<u8>], top: &str, pdk: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for found in cells {
        delimited(&mut out, LIBRARY_CELLS, found);
    }
    text_field(&mut out, LIBRARY_TOP, top.as_bytes());
    text_field(&mut out, LIBRARY_PDK, pdk.as_bytes());
    out
}

/// A field of a message as its bytes hold it: its number, its wire type,
/// its value (a length-delimited field's payload, a varint's bytes, a fixed
/// field's bytes) and the whole field, its tag too.
#[derive(Clone, Copy, Debug)]
struct Field<'a> {
    number: u32,
    wire: u8,
    value: &'a [u8],
    whole: &'a [u8],
}

fn read_varint(bytes: &[u8], at: &mut usize) -> Result<u64, Malformed> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *bytes.get(*at).ok_or(Malformed)?;
        *at += 1;
        value |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Ok(value);
        }
    }
    Err(Malformed)
}

/// The fields of `message`, in their order.
fn fields(message: &[u8]) -> Result<Vec<Field<'_>>, Malformed> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < message.len() {
        let start = at;
        let key = read_varint(message, &mut at)?;
        let number = u32::try_from(key >> 3).map_err(|_| Malformed)?;
        let wire = (key & 7) as u8;
        let value_start;
        match wire {
            VARINT => {
                value_start = at;
                read_varint(message, &mut at)?;
            }
            LEN => {
                let length =
                    usize::try_from(read_varint(message, &mut at)?).map_err(|_| Malformed)?;
                value_start = at;
                at = at
                    .checked_add(length)
                    .filter(|&end| end <= message.len())
                    .ok_or(Malformed)?;
            }
            FIXED64 | FIXED32 => {
                value_start = at;
                let width = if wire == FIXED64 { 8 } else { 4 };
                at = at
                    .checked_add(width)
                    .filter(|&end| end <= message.len())
                    .ok_or(Malformed)?;
            }
            _ => return Err(Malformed),
        }
        found.push(Field {
            number,
            wire,
            value: &message[value_start..at],
            whole: &message[start..at],
        });
    }
    Ok(found)
}

/// `message` without its fields numbered `number`, the rest as they stand.
fn without(message: &[u8], number: u32) -> Result<Vec<u8>, Malformed> {
    let mut out = Vec::with_capacity(message.len());
    for field in fields(message)? {
        if field.number != number {
            out.extend_from_slice(field.whole);
        }
    }
    Ok(out)
}

/// A shape's message without its source, as cell.py's fingerprint and
/// library key a shape: what tells one drawn shape from another.
pub fn shape_identity(shape_message: &[u8]) -> Result<Vec<u8>, Malformed> {
    without(shape_message, SHAPE_SOURCE)
}

/// cell.py's canonical form of a cell's message, which its fingerprint
/// hashes: where it has a geometry, its shapes without their sources, its
/// placements, pins, dummies and turned devices each sorted by their bytes,
/// its abutting edges as they stand, the layers that it leaves open as one
/// statement of them sorted and once each, without the reasons, and whether
/// it is drawn top to bottom, its other records left out; a cell drawn
/// elsewhere as it is.
pub fn canonical(cell: &[u8]) -> Result<Vec<u8>, Malformed> {
    let top = fields(cell)?;
    let Some(geometry) = top
        .iter()
        .rev()
        .find(|field| field.number == CELL_GEOMETRY && field.wire == LEN)
    else {
        return Ok(cell.to_vec());
    };
    let mut shapes = Vec::new();
    let mut placements = Vec::new();
    let mut pins = Vec::new();
    let mut dummies = Vec::new();
    let mut turned = Vec::new();
    let mut open: BTreeSet<&[u8]> = BTreeSet::new();
    let mut top_to_bottom = false;
    let mut abutting = Vec::new();
    for field in fields(geometry.value)? {
        match (field.number, field.wire) {
            (GEOMETRY_SHAPES, LEN) => shapes.push(shape_identity(field.value)?),
            (GEOMETRY_PLACEMENTS, LEN) => placements.push(field.value.to_vec()),
            (GEOMETRY_PINS, LEN) => pins.push(field.value.to_vec()),
            (GEOMETRY_DUMMIES, LEN) => dummies.push(field.value.to_vec()),
            (GEOMETRY_TURNED, LEN) => turned.push(field.value.to_vec()),
            (GEOMETRY_OPEN_LAYERS, LEN) => {
                for layer in fields(field.value)? {
                    if layer.number == OPEN_LAYERS_LAYERS && layer.wire == LEN {
                        open.insert(layer.value);
                    }
                }
            }
            (GEOMETRY_TOP_TO_BOTTOM, VARINT) => {
                top_to_bottom = read_varint(field.value, &mut 0)? != 0;
            }
            // Packed, as protobuf writes a repeated enum, or one by one.
            (GEOMETRY_ABUTTING, LEN) => {
                let mut at = 0;
                while at < field.value.len() {
                    abutting.push(read_varint(field.value, &mut at)?);
                }
            }
            (GEOMETRY_ABUTTING, VARINT) => abutting.push(read_varint(field.value, &mut 0)?),
            _ => {}
        }
    }
    for found in [
        &mut shapes,
        &mut placements,
        &mut pins,
        &mut dummies,
        &mut turned,
    ] {
        found.sort();
    }
    let mut body = Vec::new();
    for (number, found) in [
        (GEOMETRY_SHAPES, &shapes),
        (GEOMETRY_PLACEMENTS, &placements),
        (GEOMETRY_PINS, &pins),
        (GEOMETRY_DUMMIES, &dummies),
    ] {
        for element in found {
            delimited(&mut body, number, element);
        }
    }
    if !open.is_empty() {
        let mut layers = Vec::new();
        for layer in &open {
            delimited(&mut layers, OPEN_LAYERS_LAYERS, layer);
        }
        delimited(&mut body, GEOMETRY_OPEN_LAYERS, &layers);
    }
    bool_field(&mut body, GEOMETRY_TOP_TO_BOTTOM, top_to_bottom);
    if !abutting.is_empty() {
        let mut packed = Vec::new();
        for edge in &abutting {
            varint(&mut packed, *edge);
        }
        delimited(&mut body, GEOMETRY_ABUTTING, &packed);
    }
    for element in &turned {
        delimited(&mut body, GEOMETRY_TURNED, element);
    }
    // The cell's fields as they stand, its geometry the canonical one.
    let mut out = Vec::with_capacity(cell.len());
    for field in &top {
        if std::ptr::eq(field.whole, geometry.whole) {
            delimited(&mut out, CELL_GEOMETRY, &body);
        } else if field.number != CELL_GEOMETRY {
            out.extend_from_slice(field.whole);
        }
    }
    Ok(out)
}

/// cell.py's fingerprint of a cell, of its message: the SHA-256, in hex, of
/// its canonical form (`canonical`), and then of the fingerprints of the
/// cells that it places, in the order given, its instances' names' order.
pub fn fingerprint(cell: &[u8], children: &[&str]) -> Result<String, Malformed> {
    let mut digest = Sha256::new();
    digest.update(canonical(cell)?);
    for child in children {
        digest.update(child.as_bytes());
    }
    Ok(digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// A source's rank, as cell.py's library merges the sources of a shape that
/// cells of one name both draw: generated below unknown below a block's.
fn rank(source: i32) -> Result<u8, UnknownSource> {
    match source {
        1 => Ok(0),
        0 => Ok(1),
        2 => Ok(2),
        other => Err(UnknownSource(other)),
    }
}

/// The sources of the shapes of a library's cells, by the name of the cell
/// that draws them and the shape without its source (`shape_identity`): of
/// every cell of the name that the library reaches, the highest of its
/// shape's sources, as cell.py's library merged them, so that a shape that
/// two cells of one name draw, built along different paths, keeps the
/// source that attributes its guideline most closely.
#[derive(Debug, Default)]
pub struct Sources {
    by_name: HashMap<String, HashMap<Vec<u8>, i32>>,
}

impl Sources {
    /// The shapes of a cell named `name`, merged in, in their order: the
    /// first of a source outside the three refused, as Python's KeyError.
    pub fn add(&mut self, name: &str, shapes: &[Shape<'_>]) -> Result<(), UnknownSource> {
        let by_shape = self.by_name.entry(name.to_owned()).or_default();
        for found in shapes {
            let given = rank(found.source)?;
            let identity = shape(found, false);
            let previous = by_shape.get(&identity).copied().unwrap_or(1);
            if given > rank(previous)? {
                by_shape.insert(identity, found.source);
            } else {
                by_shape.entry(identity).or_insert(previous);
            }
        }
        Ok(())
    }

    /// The merged source of `shape` of a cell named `name`, which `add`
    /// must have been given.
    pub fn merged(&self, name: &str, found: &Shape<'_>) -> Option<i32> {
        self.by_name.get(name)?.get(&shape(found, false)).copied()
    }
}

#[cfg(test)]
#[path = "cell_library_tests.rs"]
mod tests;
