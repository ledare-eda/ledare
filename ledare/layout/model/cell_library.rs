// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! cell.py's library, its encoding and its decoding (proposals/done/
//! layout_in_rust.md, step 2): a cell as cell.proto's message, its
//! fingerprint, a library of cells, and a library's drawing read back
//! (`read_library`), each a function of plain data, which the extension
//! calls with a cell's geometry and the bytes of its records, or with a
//! library's bytes.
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
//!
//! It reads the wire as protobuf reads it, whatever wrote it: a group, which
//! a proto3 message holds only as an unknown field, is read to its end and
//! kept whole (`fields`), in a library read back and in a canonical form,
//! a fingerprint or a shape's identity alike; a field of a number or a wire
//! type that the reader doesn't take is skipped, as protobuf skips it.

use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::Hash;

/// cell.proto's `Rect`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x0: i64,
    pub y0: i64,
    pub x1: i64,
    pub y1: i64,
}

/// cell.proto's `Shape`, its strs as their text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement<'a> {
    pub name: &'a str,
    pub cell: &'a str,
    pub x: i64,
    pub y: i64,
    pub rotation: i32,
    pub mirror: bool,
}

/// cell.proto's `Pin`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pin<'a> {
    pub net: &'a str,
    pub layer: &'a str,
    pub rect: Rect,
    pub scope: &'a str,
}

/// The message given isn't one that protobuf parses, as no message that
/// protobuf or this crate wrote is: its bytes end within a field or a
/// group, a group ends with another number than its own or never began, a
/// field has a wire type that the wire format has none of, or a str field
/// that the reader takes isn't UTF-8.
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
const START_GROUP: u8 = 3;
const END_GROUP: u8 = 4;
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

/// Past the field at `at` of `message`, its key and its value, as protobuf
/// reads a field: a group, which a proto3 message holds only as an unknown
/// field, to its end of its own number, the groups in it too.
fn skip(message: &[u8], at: &mut usize) -> Result<(), Malformed> {
    let mut open = Vec::new();
    loop {
        let key = read_varint(message, at)?;
        let number = u32::try_from(key >> 3).map_err(|_| Malformed)?;
        let width = match (key & 7) as u8 {
            VARINT => {
                read_varint(message, at)?;
                0
            }
            LEN => usize::try_from(read_varint(message, at)?).map_err(|_| Malformed)?,
            FIXED64 => 8,
            FIXED32 => 4,
            START_GROUP => {
                open.push(number);
                0
            }
            END_GROUP if open.last() == Some(&number) => {
                open.pop();
                0
            }
            _ => return Err(Malformed),
        };
        *at = at
            .checked_add(width)
            .filter(|&end| end <= message.len())
            .ok_or(Malformed)?;
        if open.is_empty() {
            return Ok(());
        }
    }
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
        if wire == LEN {
            // The value past its length.
            read_varint(message, &mut at)?;
        }
        let value_start = at;
        at = start;
        skip(message, &mut at)?;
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

/// A cell of a library as its message holds it (`read_library`): its
/// name, and its drawing or its GDS.
#[derive(Debug)]
pub struct CellRead<'a> {
    pub name: &'a str,
    pub body: BodyRead<'a>,
}

#[derive(Debug)]
pub enum BodyRead<'a> {
    /// A cell drawn here: its shapes, placements and pins; its records,
    /// `Geometry`'s every other field, are cell.py's to read, of the
    /// message as protobuf parsed it. A cell of neither body is one drawn
    /// here, empty.
    Drawn {
        shapes: Vec<Shape<'a>>,
        placements: Vec<Placement<'a>>,
        pins: Vec<Pin<'a>>,
    },
    /// A cell drawn elsewhere: its GDS, the cell in it and its pins.
    Elsewhere {
        gds: &'a [u8],
        in_gds: &'a str,
        pins: Vec<Pin<'a>>,
    },
}

/// A library as its message holds it: its cells, in their order, its top
/// cell's name and its PDK's.
#[derive(Debug)]
pub struct LibraryRead<'a> {
    pub cells: Vec<CellRead<'a>>,
    pub top: &'a str,
    pub pdk: &'a str,
}

/// A varint field's value, as protobuf reads it: its 64 bits, of which an
/// int32 or an enum is the low 32.
fn varint_value(field: &Field<'_>) -> Result<u64, Malformed> {
    if field.wire != VARINT {
        return Err(Malformed);
    }
    read_varint(field.value, &mut 0)
}

/// A length-delimited field's text, which must be UTF-8, as every str
/// that protobuf wrote is.
fn text_value<'a>(field: &Field<'a>) -> Result<&'a str, Malformed> {
    if field.wire != LEN {
        return Err(Malformed);
    }
    std::str::from_utf8(field.value).map_err(|_| Malformed)
}

/// A length-delimited field's bytes.
fn bytes_value<'a>(field: &Field<'a>) -> Result<&'a [u8], Malformed> {
    if field.wire != LEN {
        return Err(Malformed);
    }
    Ok(field.value)
}

/// A message field's payloads, every occurrence's, which protobuf merges
/// into one message, as their concatenation reads.
fn merged(payloads: &[&[u8]]) -> Vec<u8> {
    payloads.concat()
}

fn read_rect(message: &[u8]) -> Result<Rect, Malformed> {
    let mut rect = Rect {
        x0: 0,
        y0: 0,
        x1: 0,
        y1: 0,
    };
    for field in fields(message)? {
        let edge = match (field.number, field.wire) {
            (1, VARINT) => &mut rect.x0,
            (2, VARINT) => &mut rect.y0,
            (3, VARINT) => &mut rect.x1,
            (4, VARINT) => &mut rect.y1,
            _ => continue,
        };
        *edge = varint_value(&field)? as i64;
    }
    Ok(rect)
}

fn read_shape(message: &[u8]) -> Result<Shape<'_>, Malformed> {
    let mut shape = Shape {
        layer: "",
        net: "",
        rect: Rect {
            x0: 0,
            y0: 0,
            x1: 0,
            y1: 0,
        },
        source: 0,
        relaxed_strip: false,
        scope: "",
    };
    let mut rect = Vec::new();
    for field in fields(message)? {
        match (field.number, field.wire) {
            (1, LEN) => shape.layer = text_value(&field)?,
            (2, LEN) => shape.net = text_value(&field)?,
            (3, LEN) => rect.push(bytes_value(&field)?),
            (SHAPE_SOURCE, VARINT) => shape.source = varint_value(&field)? as i32,
            (5, VARINT) => shape.relaxed_strip = varint_value(&field)? != 0,
            (6, LEN) => shape.scope = text_value(&field)?,
            _ => {}
        }
    }
    shape.rect = read_rect(&merged(&rect))?;
    Ok(shape)
}

fn read_placement(message: &[u8]) -> Result<Placement<'_>, Malformed> {
    let mut placement = Placement {
        name: "",
        cell: "",
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };
    for field in fields(message)? {
        match (field.number, field.wire) {
            (1, LEN) => placement.name = text_value(&field)?,
            (2, LEN) => placement.cell = text_value(&field)?,
            (3, VARINT) => placement.x = varint_value(&field)? as i64,
            (4, VARINT) => placement.y = varint_value(&field)? as i64,
            (5, VARINT) => placement.rotation = varint_value(&field)? as i32,
            (6, VARINT) => placement.mirror = varint_value(&field)? != 0,
            _ => {}
        }
    }
    Ok(placement)
}

fn read_pin(message: &[u8]) -> Result<Pin<'_>, Malformed> {
    let mut pin = Pin {
        net: "",
        layer: "",
        rect: Rect {
            x0: 0,
            y0: 0,
            x1: 0,
            y1: 0,
        },
        scope: "",
    };
    let mut rect = Vec::new();
    for field in fields(message)? {
        match (field.number, field.wire) {
            (1, LEN) => pin.net = text_value(&field)?,
            (2, LEN) => pin.layer = text_value(&field)?,
            (3, LEN) => rect.push(bytes_value(&field)?),
            (4, LEN) => pin.scope = text_value(&field)?,
            _ => {}
        }
    }
    pin.rect = read_rect(&merged(&rect))?;
    Ok(pin)
}

/// A cell's geometry, its every occurrence merged: its drawing read, its
/// records left.
fn read_drawn(message: &[u8]) -> Result<BodyRead<'_>, Malformed> {
    let mut shapes = Vec::new();
    let mut placements = Vec::new();
    let mut pins = Vec::new();
    for field in fields(message)? {
        match (field.number, field.wire) {
            (GEOMETRY_SHAPES, LEN) => shapes.push(read_shape(bytes_value(&field)?)?),
            (GEOMETRY_PLACEMENTS, LEN) => placements.push(read_placement(bytes_value(&field)?)?),
            (GEOMETRY_PINS, LEN) => pins.push(read_pin(bytes_value(&field)?)?),
            _ => {}
        }
    }
    Ok(BodyRead::Drawn {
        shapes,
        placements,
        pins,
    })
}

/// The names of the instances that a cell being made has placed, each
/// found by its hash, so that a name placed already is found without
/// reading every instance before it, as `Cell.place` reads them: the work
/// of a cell's placements is theirs, once each.
pub struct Names<T> {
    placed: HashSet<T>,
}

impl<T: Hash + Eq> Default for Names<T> {
    fn default() -> Names<T> {
        Names {
            placed: HashSet::new(),
        }
    }
}

impl<T: Hash + Eq> Names<T> {
    /// `name` placed: false where the cell has placed it already.
    pub fn place(&mut self, name: T) -> bool {
        self.placed.insert(name)
    }
}

fn read_elsewhere(message: &[u8]) -> Result<BodyRead<'_>, Malformed> {
    let mut gds: &[u8] = &[];
    let mut in_gds = "";
    let mut pins = Vec::new();
    for field in fields(message)? {
        match (field.number, field.wire) {
            (1, LEN) => gds = bytes_value(&field)?,
            (2, LEN) => in_gds = text_value(&field)?,
            (3, LEN) => pins.push(read_pin(bytes_value(&field)?)?),
            _ => {}
        }
    }
    Ok(BodyRead::Elsewhere { gds, in_gds, pins })
}

/// A cell's message, read as protobuf reads it: of its body, a oneof, the
/// member set last, its occurrences merged.
fn read_cell(message: &[u8]) -> Result<(&str, Vec<u8>, bool), Malformed> {
    let mut name = "";
    let mut body: Vec<&[u8]> = Vec::new();
    let mut elsewhere = false;
    for field in fields(message)? {
        match (field.number, field.wire) {
            (CELL_NAME, LEN) => name = text_value(&field)?,
            (CELL_GEOMETRY | CELL_EXTERNAL, LEN) => {
                let this = field.number == CELL_EXTERNAL;
                if this != elsewhere {
                    body.clear();
                }
                elsewhere = this;
                body.push(bytes_value(&field)?);
            }
            _ => {}
        }
    }
    Ok((name, merged(&body), elsewhere))
}

/// A library's message, cell.proto's `Library`, read as protobuf reads
/// it: its cells, each its name and its body, its top cell's name and its
/// PDK's. As protobuf, it skips an unknown field: one of a number that the
/// message has no field of, or of another wire type than its field's, or a
/// group. The bodies' bytes are `bodies`', which the reading borrows.
pub fn read_library<'a>(
    library: &'a [u8],
    bodies: &'a mut Vec<Vec<u8>>,
) -> Result<LibraryRead<'a>, Malformed> {
    let mut top = "";
    let mut pdk = "";
    let mut read = Vec::new();
    for field in fields(library)? {
        match (field.number, field.wire) {
            (LIBRARY_CELLS, LEN) => read.push(read_cell(bytes_value(&field)?)?),
            (LIBRARY_TOP, LEN) => top = text_value(&field)?,
            (LIBRARY_PDK, LEN) => pdk = text_value(&field)?,
            _ => {}
        }
    }
    let (heads, merged): (Vec<_>, Vec<_>) = read
        .into_iter()
        .map(|(name, body, elsewhere)| ((name, elsewhere), body))
        .unzip();
    *bodies = merged;
    let bodies: &'a Vec<Vec<u8>> = bodies;
    let mut cells = Vec::with_capacity(heads.len());
    for ((name, elsewhere), body) in heads.into_iter().zip(bodies.iter()) {
        cells.push(CellRead {
            name,
            body: if elsewhere {
                read_elsewhere(body)?
            } else {
                read_drawn(body)?
            },
        });
    }
    Ok(LibraryRead { cells, top, pdk })
}

#[cfg(test)]
#[path = "cell_library_tests.rs"]
mod tests;
