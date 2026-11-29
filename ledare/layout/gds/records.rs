// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The stream format's grammar, Ledare's own: the records that `stream`
//! frames read into a [`Library`], each record's data type, its payload's
//! length, its place and how often it comes held to what the format allows,
//! and a library written as records again, which refuses to write what
//! reading would refuse. Each record is a two-byte length, which counts its
//! four-byte header, its type, its data type and its payload, big-endian.
//! Names no crate.
//!
//! The grammar, after the format's description (Calma's GDSII Stream
//! Format, release 6.0, and its BNF), where `[x]` is optional and `{x}+`
//! repeats:
//!
//! ```text
//! library   HEADER BGNLIB [LIBDIRSIZE] [SRFNAME] [LIBSECUR] LIBNAME [REFLIBS]
//!           [FONTS] [ATTRTABLE] [GENERATIONS] [FORMAT [{MASK}+ ENDMASKS]]
//!           UNITS {structure} ENDLIB
//! structure BGNSTR STRNAME [STRCLASS] {element} ENDSTR
//! element   (boundary | path | sref | aref | text | node | box)
//!           {PROPATTR PROPVALUE} ENDEL
//! boundary  BOUNDARY [ELFLAGS] [PLEX] LAYER DATATYPE XY
//! path      PATH [ELFLAGS] [PLEX] LAYER DATATYPE [PATHTYPE] [WIDTH]
//!           [BGNEXTN] [ENDEXTN] XY
//! sref      SREF [ELFLAGS] [PLEX] SNAME [strans] XY
//! aref      AREF [ELFLAGS] [PLEX] SNAME [strans] COLROW XY
//! text      TEXT [ELFLAGS] [PLEX] LAYER TEXTTYPE [PRESENTATION] [PATHTYPE]
//!           [WIDTH] [strans] XY STRING
//! node      NODE [ELFLAGS] [PLEX] LAYER NODETYPE XY
//! box       BOX [ELFLAGS] [PLEX] LAYER BOXTYPE XY
//! strans    STRANS [MAG] [ANGLE]
//! ```
//!
//! What reading holds beyond the grammar's order and counts: each record's
//! data type and payload's length by its type (`shape`: FONTS is four
//! fields of 44 bytes, REFLIBS a positive count of them, XY a positive
//! count of points); FORMAT 0, an archive, with no MASKs, and FORMAT 1, a
//! filtered file, with at least one, and no other FORMAT; one point in a
//! label's or an SREF's XY, three in an AREF's, five in a box's and one to
//! fifty in a node's; a string's bytes text (ASCII or UTF-8), and a NUL in
//! a string that is read into a value only in the padding after its text.
//! A boundary's or a path's XY may be several XY records
//! in a row, as gdstk and KLayout write a polygon of more than 8,190
//! points; every other element's is one.

use crate::stream::{self, Framed};
use crate::{
    Array, Boundary, BoxElement, Element, ElementKind, Error, Library, Node, Path, Point, Property,
    Real, Record, Reference, Structure, Text, Transform, Units,
};

/// The data types that a record's header names.
pub(crate) const NO_DATA: u8 = 0;
pub(crate) const BIT_ARRAY: u8 = 1;
pub(crate) const INT16: u8 = 2;
pub(crate) const INT32: u8 = 3;
pub(crate) const REAL8: u8 = 5;
pub(crate) const ASCII: u8 = 6;

pub(crate) const HEADER: u8 = 0x00;
pub(crate) const BGNLIB: u8 = 0x01;
pub(crate) const LIBNAME: u8 = 0x02;
pub(crate) const UNITS: u8 = 0x03;
pub(crate) const ENDLIB: u8 = 0x04;
pub(crate) const BGNSTR: u8 = 0x05;
pub(crate) const STRNAME: u8 = 0x06;
pub(crate) const ENDSTR: u8 = 0x07;
pub(crate) const BOUNDARY: u8 = 0x08;
pub(crate) const PATH: u8 = 0x09;
pub(crate) const SREF: u8 = 0x0A;
pub(crate) const AREF: u8 = 0x0B;
pub(crate) const TEXT: u8 = 0x0C;
pub(crate) const LAYER: u8 = 0x0D;
pub(crate) const DATATYPE: u8 = 0x0E;
pub(crate) const WIDTH: u8 = 0x0F;
pub(crate) const XY: u8 = 0x10;
pub(crate) const ENDEL: u8 = 0x11;
pub(crate) const SNAME: u8 = 0x12;
pub(crate) const COLROW: u8 = 0x13;
pub(crate) const NODE: u8 = 0x15;
pub(crate) const TEXTTYPE: u8 = 0x16;
pub(crate) const PRESENTATION: u8 = 0x17;
pub(crate) const STRING: u8 = 0x19;
pub(crate) const STRANS: u8 = 0x1A;
pub(crate) const MAG: u8 = 0x1B;
pub(crate) const ANGLE: u8 = 0x1C;
pub(crate) const REFLIBS: u8 = 0x1F;
pub(crate) const FONTS: u8 = 0x20;
pub(crate) const PATHTYPE: u8 = 0x21;
pub(crate) const GENERATIONS: u8 = 0x22;
pub(crate) const ATTRTABLE: u8 = 0x23;
pub(crate) const ELFLAGS: u8 = 0x26;
pub(crate) const NODETYPE: u8 = 0x2A;
pub(crate) const PROPATTR: u8 = 0x2B;
pub(crate) const PROPVALUE: u8 = 0x2C;
pub(crate) const BOX: u8 = 0x2D;
pub(crate) const BOXTYPE: u8 = 0x2E;
pub(crate) const PLEX: u8 = 0x2F;
pub(crate) const BGNEXTN: u8 = 0x30;
pub(crate) const ENDEXTN: u8 = 0x31;
pub(crate) const STRCLASS: u8 = 0x34;
pub(crate) const FORMAT: u8 = 0x36;
pub(crate) const MASK: u8 = 0x37;
pub(crate) const ENDMASKS: u8 = 0x38;
pub(crate) const LIBDIRSIZE: u8 = 0x39;
pub(crate) const SRFNAME: u8 = 0x3A;
pub(crate) const LIBSECUR: u8 = 0x3B;

/// How long a record's payload may be, in bytes.
#[derive(Clone, Copy)]
enum Length {
    Exact(usize),
    /// A positive multiple.
    Multiple(usize),
    /// Even, up to the count.
    UpTo(usize),
    /// Even.
    Even,
}

/// The record's name, its data type and its payload's length, for each
/// record type that the grammar reads.
fn shape(record_type: u8) -> Option<(&'static str, u8, Length)> {
    use Length::{Even, Exact, Multiple, UpTo};
    Some(match record_type {
        HEADER => ("HEADER", INT16, Exact(2)),
        BGNLIB => ("BGNLIB", INT16, Exact(24)),
        LIBNAME => ("LIBNAME", ASCII, Even),
        UNITS => ("UNITS", REAL8, Exact(16)),
        ENDLIB => ("ENDLIB", NO_DATA, Exact(0)),
        BGNSTR => ("BGNSTR", INT16, Exact(24)),
        STRNAME => ("STRNAME", ASCII, Even),
        ENDSTR => ("ENDSTR", NO_DATA, Exact(0)),
        BOUNDARY => ("BOUNDARY", NO_DATA, Exact(0)),
        PATH => ("PATH", NO_DATA, Exact(0)),
        SREF => ("SREF", NO_DATA, Exact(0)),
        AREF => ("AREF", NO_DATA, Exact(0)),
        TEXT => ("TEXT", NO_DATA, Exact(0)),
        LAYER => ("LAYER", INT16, Exact(2)),
        DATATYPE => ("DATATYPE", INT16, Exact(2)),
        WIDTH => ("WIDTH", INT32, Exact(4)),
        XY => ("XY", INT32, Multiple(8)),
        ENDEL => ("ENDEL", NO_DATA, Exact(0)),
        SNAME => ("SNAME", ASCII, Even),
        COLROW => ("COLROW", INT16, Exact(4)),
        NODE => ("NODE", NO_DATA, Exact(0)),
        TEXTTYPE => ("TEXTTYPE", INT16, Exact(2)),
        PRESENTATION => ("PRESENTATION", BIT_ARRAY, Exact(2)),
        STRING => ("STRING", ASCII, Even),
        STRANS => ("STRANS", BIT_ARRAY, Exact(2)),
        MAG => ("MAG", REAL8, Exact(8)),
        ANGLE => ("ANGLE", REAL8, Exact(8)),
        REFLIBS => ("REFLIBS", ASCII, Multiple(44)),
        // Four fields of 44 bytes, one for each font's file.
        FONTS => ("FONTS", ASCII, Exact(176)),
        PATHTYPE => ("PATHTYPE", INT16, Exact(2)),
        GENERATIONS => ("GENERATIONS", INT16, Exact(2)),
        ATTRTABLE => ("ATTRTABLE", ASCII, UpTo(44)),
        ELFLAGS => ("ELFLAGS", BIT_ARRAY, Exact(2)),
        NODETYPE => ("NODETYPE", INT16, Exact(2)),
        PROPATTR => ("PROPATTR", INT16, Exact(2)),
        PROPVALUE => ("PROPVALUE", ASCII, Even),
        BOX => ("BOX", NO_DATA, Exact(0)),
        BOXTYPE => ("BOXTYPE", INT16, Exact(2)),
        PLEX => ("PLEX", INT32, Exact(4)),
        BGNEXTN => ("BGNEXTN", INT32, Exact(4)),
        ENDEXTN => ("ENDEXTN", INT32, Exact(4)),
        STRCLASS => ("STRCLASS", BIT_ARRAY, Exact(2)),
        FORMAT => ("FORMAT", INT16, Exact(2)),
        MASK => ("MASK", ASCII, Even),
        ENDMASKS => ("ENDMASKS", NO_DATA, Exact(0)),
        LIBDIRSIZE => ("LIBDIRSIZE", INT16, Exact(2)),
        SRFNAME => ("SRFNAME", ASCII, Even),
        LIBSECUR => ("LIBSECUR", INT16, Multiple(6)),
        _ => return None,
    })
}

/// A record type's name, or its number where the grammar reads none.
pub(crate) fn name(record_type: u8) -> String {
    shape(record_type).map_or_else(
        || format!("record type 0x{record_type:02X}"),
        |(name, _, _)| name.to_owned(),
    )
}

/// What is wrong with a record of `record_type`, `data_type` and a payload
/// of `length` bytes, where the format allows neither its data type nor its
/// length.
pub(crate) fn record_problem(record_type: u8, data_type: u8, length: usize) -> Option<String> {
    let Some((name, expected, allowed)) = shape(record_type) else {
        return Some(format!(
            "{} isn't a record that the format has",
            self::name(record_type)
        ));
    };
    if data_type != expected {
        return Some(format!(
            "{name} has data type {data_type} where it has {expected}"
        ));
    }
    let (ok, words) = match allowed {
        Length::Exact(n) => (length == n, format!("{n}")),
        Length::Multiple(n) => (
            length > 0 && length.is_multiple_of(n),
            format!("a positive multiple of {n}"),
        ),
        Length::UpTo(n) => (
            length <= n && length.is_multiple_of(2),
            format!("an even count up to {n}"),
        ),
        Length::Even => (length.is_multiple_of(2), "an even count".to_owned()),
    };
    (!ok).then(|| format!("{name} has a payload of {length} bytes where it has {words}"))
}

/// What is wrong with a string record's payload, if anything: bytes that
/// aren't text (ASCII or UTF-8), which reading refuses as gdsii's framing
/// does. Records of other data types have none.
pub(crate) fn text_problem(record_type: u8, data_type: u8, payload: &[u8]) -> Option<String> {
    (data_type == ASCII && std::str::from_utf8(payload).is_err()).then(|| {
        format!(
            "{} holds bytes that aren't text (ASCII or UTF-8)",
            name(record_type)
        )
    })
}

/// The optional records of the library's header in the format's order: a
/// record of a type may follow only those of later types in this list, and
/// each comes once but MASK, which repeats between FORMAT and ENDMASKS.
const HEADER_OPTIONS: [u8; 10] = [
    LIBDIRSIZE,
    SRFNAME,
    LIBSECUR,
    REFLIBS,
    FONTS,
    ATTRTABLE,
    GENERATIONS,
    FORMAT,
    MASK,
    ENDMASKS,
];

/// Those that come before LIBNAME; the rest come after it.
pub(crate) const BEFORE_LIBNAME: [u8; 3] = [LIBDIRSIZE, SRFNAME, LIBSECUR];

/// A record of the library header's optional ones: its type, its data type
/// and its payload.
#[derive(Clone, Copy)]
pub(crate) struct HeaderRecord<'a> {
    pub(crate) record_type: u8,
    pub(crate) data_type: u8,
    pub(crate) payload: &'a [u8],
}

/// FORMAT's values: an archive, which holds every layer, and a filtered
/// file, which holds those that its MASK records name (Calma's GDSII Stream
/// Format Manual, release 6.0).
const ARCHIVE: i16 = 0;
const FILTERED: i16 = 1;

/// What is wrong with the library header's optional records, in their
/// order, if anything, with the index of the record where it shows: a
/// record that isn't one of them or isn't of its type's data type and
/// length, one out of the format's order or repeated where it comes once,
/// a FORMAT that is neither an archive nor a filtered file, MASK records
/// after an archive's FORMAT or none after a filtered file's, and ENDMASKS
/// without MASKs or MASKs without ENDMASKS.
pub(crate) fn header_records_problem(records: &[HeaderRecord<'_>]) -> Option<(usize, String)> {
    let mut last: Option<usize> = None;
    let mut format = None;
    for (index, record) in records.iter().enumerate() {
        let record_type = record.record_type;
        let Some(rank) = HEADER_OPTIONS
            .iter()
            .position(|&option| option == record_type)
        else {
            return Some((
                index,
                format!(
                    "{} isn't one of the library header's optional records",
                    name(record_type)
                ),
            ));
        };
        if let Some(problem) = record_problem(record_type, record.data_type, record.payload.len())
            .or_else(|| text_problem(record_type, record.data_type, record.payload))
        {
            return Some((index, problem));
        }
        if let Some(previous) = last
            && (rank < previous || (rank == previous && record_type != MASK))
        {
            return Some((
                index,
                format!(
                    "{} follows {}, out of the format's order",
                    name(record_type),
                    name(records[index - 1].record_type)
                ),
            ));
        }
        last = Some(rank);
        match record_type {
            FORMAT => {
                let value = i16_at(record.payload, 0);
                if value != ARCHIVE && value != FILTERED {
                    return Some((
                        index,
                        format!("FORMAT {value} is neither 0, an archive, nor 1, a filtered file"),
                    ));
                }
                format = Some(value);
            }
            MASK => match format {
                None => return Some((index, "MASK without a FORMAT before it".to_owned())),
                Some(ARCHIVE) => {
                    return Some((
                        index,
                        "MASK after FORMAT 0, an archive, which holds every layer: only a filtered file has MASKs"
                            .to_owned(),
                    ));
                }
                Some(_) => {}
            },
            _ => {}
        }
    }
    let masks = records
        .iter()
        .filter(|record| record.record_type == MASK)
        .count();
    if let Some(index) = records
        .iter()
        .position(|record| record.record_type == ENDMASKS)
        && masks == 0
    {
        return Some((index, "ENDMASKS without a MASK before it".to_owned()));
    }
    if masks > 0 && !records.iter().any(|record| record.record_type == ENDMASKS) {
        return Some((
            records.len() - 1,
            "MASK without an ENDMASKS after it".to_owned(),
        ));
    }
    if format == Some(FILTERED)
        && masks == 0
        && let Some(index) = records
            .iter()
            .position(|record| record.record_type == FORMAT)
    {
        return Some((
            index,
            "FORMAT 1, a filtered file, without the MASK records that name its layers".to_owned(),
        ));
    }
    None
}

fn i16_at(payload: &[u8], index: usize) -> i16 {
    i16::from_be_bytes([payload[2 * index], payload[2 * index + 1]])
}

fn i32_at(payload: &[u8], index: usize) -> i32 {
    let at = 4 * index;
    i32::from_be_bytes([
        payload[at],
        payload[at + 1],
        payload[at + 2],
        payload[at + 3],
    ])
}

fn u16_of(payload: &[u8]) -> u16 {
    u16::from_be_bytes([payload[0], payload[1]])
}

fn real_at(payload: &[u8], index: usize) -> Real {
    let mut bytes = [0; 8];
    bytes.copy_from_slice(&payload[8 * index..8 * index + 8]);
    Real::from_bytes(bytes)
}

fn dates_of(payload: &[u8]) -> [i16; 12] {
    std::array::from_fn(|index| i16_at(payload, index))
}

/// Why no GDS string holds a NUL but in the padding after its text.
const NUL_INSIDE: &str =
    "a NUL inside its text, which no GDS string holds: a NUL pads a string after its text alone";

/// A string's characters: its payload without the NULs that pad it, which
/// must be the only NULs that it has.
fn text_of(record: Framed<'_>) -> Result<String, Error> {
    text_where(record, String::new)
}

/// `text_of`, its refusal of a NUL naming the record's place, which `place`
/// gives only then, as " of property 3 of a BOUNDARY in structure `top`",
/// after its type.
fn text_where(record: Framed<'_>, place: impl FnOnce() -> String) -> Result<String, Error> {
    let payload = record.payload;
    let trimmed = payload
        .iter()
        .rposition(|&byte| byte != 0)
        .map_or(&payload[..0], |end| &payload[..=end]);
    if trimmed.contains(&0) {
        return Err(unreadable(
            record.offset,
            format!("{}{} has {NUL_INSIDE}", name(record.record_type), place()),
        ));
    }
    String::from_utf8(trimmed.to_vec()).map_err(|_| {
        unreadable(
            record.offset,
            format!(
                "{} holds bytes that aren't text (ASCII or UTF-8)",
                name(record.record_type)
            ),
        )
    })
}

fn unreadable(offset: usize, message: String) -> Error {
    Error::new(format!("not a GDS file: {message}, at byte {offset}"))
}

/// The records of a file, read in their order against the grammar.
struct Reader<'a> {
    records: Vec<Framed<'a>>,
    next: usize,
    /// The byte after the last record, where a file cut short ends.
    end: usize,
}

impl<'a> Reader<'a> {
    fn peek(&self) -> Option<u8> {
        self.records.get(self.next).map(|record| record.record_type)
    }

    fn at(&self) -> usize {
        self.records
            .get(self.next)
            .map_or(self.end, |record| record.offset)
    }

    /// The next record, which must be of `record_type`, `context` saying
    /// where in the grammar it is.
    fn expect(&mut self, record_type: u8, context: &str) -> Result<Framed<'a>, Error> {
        match self.records.get(self.next).copied() {
            Some(record) if record.record_type == record_type => {
                self.next += 1;
                Ok(record)
            }
            Some(record) => Err(unreadable(
                record.offset,
                format!(
                    "{} where {context} has {}",
                    name(record.record_type),
                    name(record_type)
                ),
            )),
            None => Err(unreadable(
                self.end,
                format!("the file ends where {context} has {}", name(record_type)),
            )),
        }
    }

    /// The next record if it is of `record_type`.
    fn optional(&mut self, record_type: u8) -> Option<Framed<'a>> {
        (self.peek() == Some(record_type)).then(|| {
            self.next += 1;
            self.records[self.next - 1]
        })
    }

    /// An element's XY: one record, or, where `several`, consecutive ones.
    fn points(&mut self, context: &str, several: bool) -> Result<Vec<Point>, Error> {
        let mut points = Vec::new();
        let first = self.expect(XY, context)?;
        let mut push = |payload: &[u8]| {
            for index in 0..payload.len() / 8 {
                points.push(Point {
                    x: i32_at(payload, 2 * index),
                    y: i32_at(payload, 2 * index + 1),
                });
            }
        };
        push(first.payload);
        while self.peek() == Some(XY) {
            if !several {
                return Err(unreadable(
                    self.at(),
                    format!("a second XY in {context}, which has one"),
                ));
            }
            push(self.expect(XY, context)?.payload);
        }
        Ok(points)
    }

    fn transform(&mut self) -> Option<Transform> {
        let strans = self.optional(STRANS)?;
        Some(Transform {
            flags: u16_of(strans.payload),
            magnification: self.optional(MAG).map(|record| real_at(record.payload, 0)),
            angle: self
                .optional(ANGLE)
                .map(|record| real_at(record.payload, 0)),
        })
    }

    fn library(&mut self) -> Result<Library, Error> {
        let context = "the library's header";
        let version = i16_at(self.expect(HEADER, context)?.payload, 0);
        let dates = dates_of(self.expect(BGNLIB, context)?.payload);
        let mut framed = Vec::new();
        let mut take_options = |reader: &mut Self, allowed: &[u8]| {
            while reader.peek().is_some_and(|t| allowed.contains(&t)) {
                framed.push(reader.records[reader.next]);
                reader.next += 1;
            }
        };
        take_options(self, &BEFORE_LIBNAME);
        let libname = self.expect(LIBNAME, context)?;
        let name = text_of(libname)?;
        take_options(self, &HEADER_OPTIONS[3..]);
        let header: Vec<HeaderRecord<'_>> = framed
            .iter()
            .map(|record| HeaderRecord {
                record_type: record.record_type,
                data_type: record.data_type,
                payload: record.payload,
            })
            .collect();
        if let Some((index, problem)) = header_records_problem(&header) {
            return Err(unreadable(
                framed[index].offset,
                format!("in the library's header, {problem}"),
            ));
        }
        let options = framed
            .iter()
            .map(|record| Record {
                record_type: record.record_type,
                data_type: record.data_type,
                payload: record.payload.to_vec(),
            })
            .collect();
        let units = self.expect(UNITS, context)?;
        let units = Units {
            user_units_per_database_unit: real_at(units.payload, 0),
            metres_per_database_unit: real_at(units.payload, 1),
        };
        let mut structures = Vec::new();
        while self.peek() == Some(BGNSTR) {
            structures.push(self.structure()?);
        }
        self.expect(ENDLIB, "the library, after its structures,")?;
        Ok(Library {
            version,
            dates,
            name,
            options,
            units,
            structures,
        })
    }

    fn structure(&mut self) -> Result<Structure, Error> {
        let context = "a structure";
        let dates = dates_of(self.expect(BGNSTR, context)?.payload);
        let strname = self.expect(STRNAME, context)?;
        let name = text_of(strname)?;
        let class = self.optional(STRCLASS).map(|record| u16_of(record.payload));
        let mut elements = Vec::new();
        while let Some(record_type) = self.peek().filter(|&t| t != ENDSTR) {
            elements.push(self.element(record_type, &name)?);
        }
        self.expect(ENDSTR, context)?;
        Ok(Structure {
            name,
            dates,
            class,
            elements,
        })
    }

    fn element(&mut self, record_type: u8, structure: &str) -> Result<Element, Error> {
        let offset = self.at();
        let context = format!("{} in structure `{structure}`", name(record_type));
        let context = context.as_str();
        if ![BOUNDARY, PATH, SREF, AREF, TEXT, NODE, BOX].contains(&record_type) {
            return Err(unreadable(
                offset,
                format!(
                    "{} where structure `{structure}` has an element or ENDSTR",
                    name(record_type)
                ),
            ));
        }
        self.next += 1;
        let flags = self.optional(ELFLAGS).map(|record| u16_of(record.payload));
        let plex = self.optional(PLEX).map(|record| i32_at(record.payload, 0));
        let layer_of = |record: Framed<'_>| i16_at(record.payload, 0).cast_unsigned();
        let kind = match record_type {
            BOUNDARY => {
                let layer = layer_of(self.expect(LAYER, context)?);
                let datatype = layer_of(self.expect(DATATYPE, context)?);
                ElementKind::Boundary(Boundary {
                    layer,
                    datatype,
                    points: self.points(context, true)?,
                })
            }
            PATH => {
                let layer = layer_of(self.expect(LAYER, context)?);
                let datatype = layer_of(self.expect(DATATYPE, context)?);
                ElementKind::Path(Path {
                    layer,
                    datatype,
                    path_type: self
                        .optional(PATHTYPE)
                        .map(|record| i16_at(record.payload, 0)),
                    width: self.optional(WIDTH).map(|record| i32_at(record.payload, 0)),
                    begin_extension: self
                        .optional(BGNEXTN)
                        .map(|record| i32_at(record.payload, 0)),
                    end_extension: self
                        .optional(ENDEXTN)
                        .map(|record| i32_at(record.payload, 0)),
                    points: self.points(context, true)?,
                })
            }
            SREF | AREF => {
                let sname = self.expect(SNAME, context)?;
                let structure = text_of(sname)?;
                let transform = self.transform();
                let colrow = if record_type == AREF {
                    Some(self.expect(COLROW, context)?)
                } else {
                    None
                };
                let xy_offset = self.at();
                let points = self.points(context, false)?;
                let wanted = if colrow.is_some() { 3 } else { 1 };
                if points.len() != wanted {
                    return Err(unreadable(
                        xy_offset,
                        format!(
                            "{context} has {} points in its XY where it has {wanted}",
                            points.len()
                        ),
                    ));
                }
                ElementKind::Reference(Reference {
                    structure,
                    transform,
                    origin: points[0],
                    array: colrow.map(|record| Array {
                        columns: i16_at(record.payload, 0),
                        rows: i16_at(record.payload, 1),
                        columns_end: points[1],
                        rows_end: points[2],
                    }),
                })
            }
            TEXT => {
                let layer = layer_of(self.expect(LAYER, context)?);
                let text_type = layer_of(self.expect(TEXTTYPE, context)?);
                let presentation = self
                    .optional(PRESENTATION)
                    .map(|record| u16_of(record.payload));
                let path_type = self
                    .optional(PATHTYPE)
                    .map(|record| i16_at(record.payload, 0));
                let width = self.optional(WIDTH).map(|record| i32_at(record.payload, 0));
                let transform = self.transform();
                let xy_offset = self.at();
                let points = self.points(context, false)?;
                if points.len() != 1 {
                    return Err(unreadable(
                        xy_offset,
                        format!(
                            "{context} has {} points in its XY where it has 1",
                            points.len()
                        ),
                    ));
                }
                let string = self.expect(STRING, context)?;
                ElementKind::Text(Text {
                    layer,
                    text_type,
                    presentation,
                    path_type,
                    width,
                    transform,
                    position: points[0],
                    string: text_of(string)?,
                })
            }
            NODE => {
                let layer = layer_of(self.expect(LAYER, context)?);
                let node_type = layer_of(self.expect(NODETYPE, context)?);
                let xy_offset = self.at();
                let points = self.points(context, false)?;
                if !NODE_POINTS.contains(&points.len()) {
                    return Err(unreadable(
                        xy_offset,
                        format!(
                            "{context} has {} points in its XY where it has 1 to 50",
                            points.len()
                        ),
                    ));
                }
                ElementKind::Node(Node {
                    layer,
                    node_type,
                    points,
                })
            }
            _ => {
                let layer = layer_of(self.expect(LAYER, context)?);
                let box_type = layer_of(self.expect(BOXTYPE, context)?);
                let xy_offset = self.at();
                let points = self.points(context, false)?;
                if points.len() != BOX_POINTS {
                    return Err(unreadable(
                        xy_offset,
                        format!(
                            "{context} has {} points in its XY where it has 5",
                            points.len()
                        ),
                    ));
                }
                ElementKind::Box(BoxElement {
                    layer,
                    box_type,
                    points,
                })
            }
        };
        let mut properties = Vec::new();
        while let Some(attribute) = self.optional(PROPATTR) {
            let value = self.expect(PROPVALUE, context)?;
            let attribute = i16_at(attribute.payload, 0);
            let article = if matches!(record_type, SREF | AREF) {
                "an"
            } else {
                "a"
            };
            let place = || format!(" of property {attribute} of {article} {context}");
            properties.push(Property {
                attribute,
                value: text_where(value, place)?,
            });
        }
        self.expect(ENDEL, context)?;
        Ok(Element {
            kind,
            flags,
            plex,
            properties,
        })
    }
}

pub(crate) fn read(bytes: &[u8]) -> Result<Library, Error> {
    let (records, end) = stream::frame(bytes)?;
    for record in &records {
        if let Some(problem) =
            record_problem(record.record_type, record.data_type, record.payload.len())
                .or_else(|| text_problem(record.record_type, record.data_type, record.payload))
        {
            return Err(unreadable(record.offset, problem));
        }
    }
    let mut reader = Reader {
        records,
        next: 0,
        end,
    };
    reader.library()
}

/// A box's count of points, and a node's.
pub(crate) const BOX_POINTS: usize = 5;
pub(crate) const NODE_POINTS: std::ops::RangeInclusive<usize> = 1..=50;

fn unwritable(message: String) -> Error {
    Error::new(format!("can't write the GDS: {message}"))
}

/// Records written in their order, each framed by its header. It refuses
/// what it can't write as records that reading accepts.
struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    fn record(&mut self, record_type: u8, data_type: u8, payload: &[u8]) -> Result<(), Error> {
        let length = u16::try_from(payload.len() + 4).map_err(|_| {
            unwritable(format!(
                "a {} of {} bytes, past a record's 65,535",
                name(record_type),
                payload.len()
            ))
        })?;
        self.bytes.extend_from_slice(&length.to_be_bytes());
        self.bytes.extend_from_slice(&[record_type, data_type]);
        self.bytes.extend_from_slice(payload);
        Ok(())
    }

    fn none(&mut self, record_type: u8) -> Result<(), Error> {
        self.record(record_type, NO_DATA, &[])
    }

    fn int16s(&mut self, record_type: u8, values: &[i16]) -> Result<(), Error> {
        let payload: Vec<u8> = values
            .iter()
            .flat_map(|value| value.to_be_bytes())
            .collect();
        self.record(record_type, INT16, &payload)
    }

    fn int32(&mut self, record_type: u8, value: i32) -> Result<(), Error> {
        self.record(record_type, INT32, &value.to_be_bytes())
    }

    fn bits(&mut self, record_type: u8, value: u16) -> Result<(), Error> {
        self.record(record_type, BIT_ARRAY, &value.to_be_bytes())
    }

    fn reals(&mut self, record_type: u8, values: &[Real]) -> Result<(), Error> {
        let payload: Vec<u8> = values.iter().flat_map(|value| value.bytes()).collect();
        self.record(record_type, REAL8, &payload)
    }

    /// A string padded with a NUL to an even length.
    fn text(&mut self, record_type: u8, value: &str) -> Result<(), Error> {
        if value.contains('\0') {
            return Err(unwritable(format!(
                "a {} with {NUL_INSIDE}",
                name(record_type)
            )));
        }
        let mut payload = value.as_bytes().to_vec();
        if !payload.len().is_multiple_of(2) {
            payload.push(0);
        }
        self.record(record_type, ASCII, &payload)
    }

    /// The points of `kind`, a boundary's or a path's, in XY records of at
    /// most 8,190 points each.
    fn points(&mut self, kind: u8, points: &[Point]) -> Result<(), Error> {
        if points.is_empty() {
            return Err(unwritable(format!(
                "a {} of no points, which an XY record can't hold",
                name(kind)
            )));
        }
        for chunk in points.chunks(stream::MAX_XY_POINTS) {
            self.xy(chunk)?;
        }
        Ok(())
    }

    /// The points of `kind`, whose one XY record holds a count of them in
    /// `allowed`, which `words` says.
    fn fixed_points(
        &mut self,
        kind: u8,
        points: &[Point],
        allowed: impl std::ops::RangeBounds<usize>,
        words: &str,
    ) -> Result<(), Error> {
        if !allowed.contains(&points.len()) {
            return Err(unwritable(format!(
                "a {} of {} points, where it has {words}",
                name(kind),
                points.len()
            )));
        }
        self.xy(points)
    }

    fn xy(&mut self, points: &[Point]) -> Result<(), Error> {
        let payload: Vec<u8> = points
            .iter()
            .flat_map(|point| [point.x.to_be_bytes(), point.y.to_be_bytes()])
            .flatten()
            .collect();
        self.record(XY, INT32, &payload)
    }

    fn transform(&mut self, transform: Option<&Transform>) -> Result<(), Error> {
        if let Some(transform) = transform {
            self.bits(STRANS, transform.flags)?;
            if let Some(magnification) = transform.magnification {
                self.reals(MAG, &[magnification])?;
            }
            if let Some(angle) = transform.angle {
                self.reals(ANGLE, &[angle])?;
            }
        }
        Ok(())
    }

    fn element(&mut self, element: &Element) -> Result<(), Error> {
        let (record_type, layer, datatype_record) = match &element.kind {
            ElementKind::Boundary(boundary) => (
                BOUNDARY,
                Some((boundary.layer, boundary.datatype)),
                DATATYPE,
            ),
            ElementKind::Path(path) => (PATH, Some((path.layer, path.datatype)), DATATYPE),
            ElementKind::Box(element) => (BOX, Some((element.layer, element.box_type)), BOXTYPE),
            ElementKind::Node(node) => (NODE, Some((node.layer, node.node_type)), NODETYPE),
            ElementKind::Text(text) => (TEXT, Some((text.layer, text.text_type)), TEXTTYPE),
            ElementKind::Reference(Reference { array: None, .. }) => (SREF, None, 0),
            ElementKind::Reference(Reference { array: Some(_), .. }) => (AREF, None, 0),
        };
        self.none(record_type)?;
        if let Some(flags) = element.flags {
            self.bits(ELFLAGS, flags)?;
        }
        if let Some(plex) = element.plex {
            self.int32(PLEX, plex)?;
        }
        if let Some((layer, datatype)) = layer {
            self.int16s(LAYER, &[layer.cast_signed()])?;
            self.int16s(datatype_record, &[datatype.cast_signed()])?;
        }
        match &element.kind {
            ElementKind::Boundary(boundary) => self.points(BOUNDARY, &boundary.points)?,
            ElementKind::Path(path) => {
                if let Some(path_type) = path.path_type {
                    self.int16s(PATHTYPE, &[path_type])?;
                }
                for (record, value) in [
                    (WIDTH, path.width),
                    (BGNEXTN, path.begin_extension),
                    (ENDEXTN, path.end_extension),
                ] {
                    if let Some(value) = value {
                        self.int32(record, value)?;
                    }
                }
                self.points(PATH, &path.points)?;
            }
            ElementKind::Box(element) => {
                self.fixed_points(BOX, &element.points, BOX_POINTS..=BOX_POINTS, "5")?
            }
            ElementKind::Node(node) => {
                self.fixed_points(NODE, &node.points, NODE_POINTS, "1 to 50")?
            }
            ElementKind::Text(text) => {
                if let Some(presentation) = text.presentation {
                    self.bits(PRESENTATION, presentation)?;
                }
                if let Some(path_type) = text.path_type {
                    self.int16s(PATHTYPE, &[path_type])?;
                }
                if let Some(width) = text.width {
                    self.int32(WIDTH, width)?;
                }
                self.transform(text.transform.as_ref())?;
                self.xy(&[text.position])?;
                self.text(STRING, &text.string)?;
            }
            ElementKind::Reference(reference) => {
                self.text(SNAME, &reference.structure)?;
                self.transform(reference.transform.as_ref())?;
                match reference.array {
                    None => self.xy(&[reference.origin])?,
                    Some(array) => {
                        self.int16s(COLROW, &[array.columns, array.rows])?;
                        self.xy(&[reference.origin, array.columns_end, array.rows_end])?;
                    }
                }
            }
        }
        for property in &element.properties {
            self.int16s(PROPATTR, &[property.attribute])?;
            self.text(PROPVALUE, &property.value)?;
        }
        self.none(ENDEL)
    }
}

pub(crate) fn write(library: &Library) -> Result<Vec<u8>, Error> {
    if let Some(problem) = options_problem(&library.options) {
        return Err(unwritable(format!("in the library's header, {problem}")));
    }
    let mut writer = Writer { bytes: Vec::new() };
    writer.int16s(HEADER, &[library.version])?;
    writer.int16s(BGNLIB, &library.dates)?;
    let (before, after): (Vec<&Record>, Vec<&Record>) = library
        .options
        .iter()
        .partition(|record| BEFORE_LIBNAME.contains(&record.record_type));
    for record in before {
        writer.record(record.record_type, record.data_type, &record.payload)?;
    }
    writer.text(LIBNAME, &library.name)?;
    for record in after {
        writer.record(record.record_type, record.data_type, &record.payload)?;
    }
    writer.reals(
        UNITS,
        &[
            library.units.user_units_per_database_unit,
            library.units.metres_per_database_unit,
        ],
    )?;
    for structure in &library.structures {
        writer.int16s(BGNSTR, &structure.dates)?;
        writer.text(STRNAME, &structure.name)?;
        if let Some(class) = structure.class {
            writer.bits(STRCLASS, class)?;
        }
        for element in &structure.elements {
            writer.element(element)?;
        }
        writer.none(ENDSTR)?;
    }
    writer.none(ENDLIB)?;
    Ok(writer.bytes)
}

/// What is wrong with a library's header records, as values hold them, if
/// anything, which reading refuses in a file and writing refuses too.
pub(crate) fn options_problem(options: &[Record]) -> Option<String> {
    let header: Vec<HeaderRecord<'_>> = options
        .iter()
        .map(|record| HeaderRecord {
            record_type: record.record_type,
            data_type: record.data_type,
            payload: &record.payload,
        })
        .collect();
    header_records_problem(&header).map(|(_, problem)| problem)
}
