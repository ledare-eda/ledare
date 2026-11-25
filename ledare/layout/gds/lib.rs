//! GDS files: read into Ledare's own values, written from them, and checked
//! for what the tools that read a GDS would refuse. This crate knows
//! nothing of Ledare's cells.
//!
//! The bytes are framed, and the 8-byte reals converted, by a crate from
//! crates.io, gdsii, which only the module `stream` names, so that another
//! can take its place by a change to that module alone
//! (decisions/layout_library.md, "GDS's records are framed, and its reals
//! converted, by the gdsii crate, ..."). The grammar is Ledare's (`records`): each record's data
//! type and payload's length, and the records' order and count, as the
//! format gives them, which it holds before it builds a value, and the
//! records written again from the values, each a header and its payload.
//!
//! A file is a [`Library`]: its units and its structures, each held once
//! with its elements, a reference naming the structure that it places, as
//! the file does, so that a reader such as the GDS view draws through the
//! hierarchy rather than a flat copy of it. The values hold every record
//! that the format has, the library header's optional ones as their bytes
//! ([`Record`]), the reals as their eight bytes ([`Real`]), a layer as the
//! unsigned number that its two bytes hold, and which of an element's
//! optional records were there. Written, a library is its records again: a
//! string padded with one NUL to an even length, a polygon's points in XY
//! records of at most 8,190 points. So a file that its writer wrote so is
//! written as the same bytes, but what follows its ENDLIB; one that pads a
//! string otherwise, or splits a polygon's XY elsewhere, isn't. On every
//! block's GDS, as drawn and as filled, it is the same bytes, which
//! framework_tests' round trip holds. [`check`] says what in a file the
//! tools would refuse.

mod check;
mod records;
mod stream;

#[cfg(test)]
mod tests;

pub use check::{ElementProblem, FileProblem, check, check_file};

use std::collections::HashMap;
use std::fmt;

/// Why a file can't be read, or a [`Library`] written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

impl Error {
    fn new(message: String) -> Self {
        Self { message }
    }
}

/// Reads the GDS file that `bytes` hold, from its HEADER to its ENDLIB.
/// Anything after the ENDLIB, such as the zeros that pad some writers'
/// files to a block, is no record and isn't kept.
///
/// # Errors
///
/// Where the bytes aren't a GDS file as the format gives it: a record cut
/// short, of a type that the format hasn't, of another data type or
/// payload's length than its type has, out of its place or more often than
/// once where it comes once; a label or a reference with another count of
/// points than its kind has; a string that isn't text; or a file that ends
/// before its ENDLIB. The error names the record and its offset.
pub fn read(bytes: &[u8]) -> Result<Library, Error> {
    records::read(bytes)
}

/// Where a file's structures stand in `bytes`, as the file frames its
/// records: from its first BGNSTR to the end of its last ENDSTR, or, where
/// it has none, an empty span at its ENDLIB, so that a writer can copy
/// another's structures byte for byte, each record as it was written,
/// which reading and writing them again needn't keep (a string's padding),
/// and nothing that stands after them. The records' contents aren't judged.
///
/// # Errors
///
/// Where the bytes can't be framed into records up to an ENDLIB.
pub fn structures_span(bytes: &[u8]) -> Result<std::ops::Range<usize>, Error> {
    let (records, _) = stream::frame(bytes)?;
    let end = |record: &stream::Framed<'_>| record.offset + 4 + record.payload.len();
    let first = records
        .iter()
        .find(|record| record.record_type == records::BGNSTR);
    let last = records
        .iter()
        .rev()
        .find(|record| record.record_type == records::ENDSTR);
    Ok(match (first, last) {
        (Some(first), Some(last)) if first.offset < end(last) => first.offset..end(last),
        _ => {
            let at = records
                .iter()
                .find(|record| record.record_type == records::ENDLIB)
                .map_or(bytes.len(), |record| record.offset);
            at..at
        }
    })
}

impl Library {
    /// The library's records, from its HEADER to its ENDLIB (see the
    /// crate's documentation for when a library that was read isn't
    /// written as the bytes that it was read from).
    ///
    /// # Errors
    ///
    /// Where the library header's optional records are out of the format's
    /// order, or a string is longer than a record holds.
    pub fn write(&self) -> Result<Vec<u8>, Error> {
        records::write(self)
    }

    /// Each structure's index in `structures` by its name, the first's
    /// where two have one name, which [`check`] refuses.
    #[must_use]
    pub fn indices(&self) -> HashMap<&str, usize> {
        let mut indices = HashMap::with_capacity(self.structures.len());
        for (index, structure) in self.structures.iter().enumerate() {
            indices.entry(structure.name.as_str()).or_insert(index);
        }
        indices
    }

    /// The structures that no reference of the file places, in the file's
    /// order: what a viewer shows of it.
    #[must_use]
    pub fn tops(&self) -> Vec<&Structure> {
        let placed: std::collections::HashSet<&str> = self
            .structures
            .iter()
            .flat_map(|structure| &structure.elements)
            .filter_map(|element| match &element.kind {
                ElementKind::Reference(reference) => Some(reference.structure.as_str()),
                _ => None,
            })
            .collect();
        self.structures
            .iter()
            .filter(|structure| !placed.contains(structure.name.as_str()))
            .collect()
    }
}

/// A GDS file: its library's header, then its structures in the file's
/// order.
#[derive(Debug, Clone, PartialEq)]
pub struct Library {
    /// The stream format's version, HEADER: 3, 5, 600 or 7, as writers put it.
    pub version: i16,
    /// BGNLIB's dates, the last modification's and the last access's, each
    /// year, month, day, hour, minute and second.
    pub dates: [i16; 12],
    /// LIBNAME.
    pub name: String,
    /// The library header's optional records, as the file has them, in its
    /// order: LIBDIRSIZE, SRFNAME and LIBSECUR, which come before LIBNAME,
    /// and REFLIBS, FONTS, ATTRTABLE, GENERATIONS and FORMAT with its MASKs
    /// and ENDMASKS, which come after it. No drawing reads them; each keeps
    /// its bytes, as REFLIBS and FONTS have fields of a fixed width.
    pub options: Vec<Record>,
    pub units: Units,
    pub structures: Vec<Structure>,
}

/// A record as its bytes: its type, its data type and its payload, for the
/// library header's optional records, which no drawing reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub record_type: u8,
    pub data_type: u8,
    pub payload: Vec<u8>,
}

impl Record {
    /// What the format calls the record: REFLIBS, FONTS, ...
    #[must_use]
    pub fn name(&self) -> String {
        records::name(self.record_type)
    }
}

/// An 8-byte real as GDS encodes it: a sign, a base-16 exponent and a
/// 56-bit fraction, more digits than an `f64` holds, kept as its bytes so
/// that it is written as it was read. [`Real::to_f64`] gives its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Real([u8; 8]);

impl Real {
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 8]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub const fn bytes(self) -> [u8; 8] {
        self.0
    }
}

/// UNITS: the size of a database unit, which the coordinates count, in the
/// file's user unit and in metres. Ledare writes 1 nm in µm: 0.001 and 1e-9
/// (decisions/layout_library.md, "GDS files are written in 1 nm units").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Units {
    pub user_units_per_database_unit: Real,
    pub metres_per_database_unit: Real,
}

/// A structure, a cell: its name, its BGNSTR's dates, its STRCLASS where
/// the file has one, and its elements.
#[derive(Debug, Clone, PartialEq)]
pub struct Structure {
    pub name: String,
    /// As [`Library::dates`].
    pub dates: [i16; 12],
    pub class: Option<u16>,
    pub elements: Vec<Element>,
}

/// A point, or a displacement, in database units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// An element: what it is, with the records that any element may have.
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    pub kind: ElementKind,
    /// ELFLAGS, where the file has it: bit 15 for template data, bit 14 for
    /// external data.
    pub flags: Option<u16>,
    /// PLEX, where the file has it.
    pub plex: Option<i32>,
    /// Its PROPATTR and PROPVALUE pairs, in their order.
    pub properties: Vec<Property>,
}

/// A property of an element: an attribute's number, 1 to 127, and its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Property {
    pub attribute: i16,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ElementKind {
    Boundary(Boundary),
    Path(Path),
    Box(BoxElement),
    Node(Node),
    Text(Text),
    /// An SREF, or an AREF, which has an [`Array`].
    Reference(Reference),
}

impl ElementKind {
    /// The element's layer and its datatype (a label's text type, a box's
    /// box type, a node's node type), or none for a reference, which has
    /// neither. Each is the unsigned number that its two bytes hold, 0 to
    /// 65,535, as KLayout and gdstk read and write it.
    #[must_use]
    pub const fn layer(&self) -> Option<(u16, u16)> {
        match self {
            Self::Boundary(boundary) => Some((boundary.layer, boundary.datatype)),
            Self::Path(path) => Some((path.layer, path.datatype)),
            Self::Box(element) => Some((element.layer, element.box_type)),
            Self::Node(node) => Some((node.layer, node.node_type)),
            Self::Text(text) => Some((text.layer, text.text_type)),
            Self::Reference(_) => None,
        }
    }

    /// What GDS calls the kind: BOUNDARY, PATH, BOX, NODE, TEXT, SREF or
    /// AREF.
    #[must_use]
    pub const fn record_name(&self) -> &'static str {
        match self {
            Self::Boundary(_) => "BOUNDARY",
            Self::Path(_) => "PATH",
            Self::Box(_) => "BOX",
            Self::Node(_) => "NODE",
            Self::Text(_) => "TEXT",
            Self::Reference(Reference { array: None, .. }) => "SREF",
            Self::Reference(Reference { array: Some(_), .. }) => "AREF",
        }
    }
}

/// A filled polygon, its points closed: its last point is its first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Boundary {
    pub layer: u16,
    pub datatype: u16,
    pub points: Vec<Point>,
}

/// A wire along its points, of its width, its ends as its path type says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Path {
    pub layer: u16,
    pub datatype: u16,
    /// PATHTYPE, where the file has it, which reads 0 where it hasn't: 0
    /// ends flush with its end points, 1 round, 2 half its width past
    /// them, 4 by its extensions.
    pub path_type: Option<i16>,
    /// WIDTH, where the file has it, which reads 0 where it hasn't; a
    /// negative width is absolute, kept by a reference's magnification.
    pub width: Option<i32>,
    /// BGNEXTN and ENDEXTN, where the file has them: how far the path goes
    /// past its first and its last point, for path type 4.
    pub begin_extension: Option<i32>,
    pub end_extension: Option<i32>,
    pub points: Vec<Point>,
}

/// A BOX: a rectangle that some tools hold apart from boundaries, of five
/// points, closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoxElement {
    pub layer: u16,
    pub box_type: u16,
    pub points: Vec<Point>,
}

/// A NODE: an electrical point, or points, with no drawn geometry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub layer: u16,
    pub node_type: u16,
    pub points: Vec<Point>,
}

/// A label: its string, at its position, under its transform.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub layer: u16,
    pub text_type: u16,
    /// PRESENTATION, where the file has it: its font and its anchor, which
    /// [`Text::font`], [`Text::vertical`] and [`Text::horizontal`] read.
    pub presentation: Option<u16>,
    /// PATHTYPE and WIDTH, where the file has them, for a label drawn as
    /// strokes.
    pub path_type: Option<i16>,
    pub width: Option<i32>,
    pub transform: Option<Transform>,
    pub position: Point,
    pub string: String,
}

/// Where a label's anchor stands vertically: at the string's top, its
/// middle or its bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vertical {
    Top,
    Middle,
    Bottom,
}

/// Where a label's anchor stands horizontally: at the string's left, its
/// centre or its right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Horizontal {
    Left,
    Centre,
    Right,
}

impl Text {
    /// The font, 0 to 3, which bits 10 and 11 of the presentation give, in
    /// the format's numbering from the most significant bit.
    #[must_use]
    pub fn font(&self) -> u16 {
        (self.presentation.unwrap_or(0) >> 4) & 0x3
    }

    /// The anchor's vertical place, which bits 12 and 13 of the
    /// presentation give (the fourth value, which GDS leaves undefined,
    /// reads as the bottom). A label without a presentation anchors at its
    /// top left.
    #[must_use]
    pub fn vertical(&self) -> Vertical {
        match (self.presentation.unwrap_or(0) >> 2) & 0x3 {
            0 => Vertical::Top,
            1 => Vertical::Middle,
            _ => Vertical::Bottom,
        }
    }

    /// The anchor's horizontal place, which bits 14 and 15 of the
    /// presentation give (the fourth value reads as the right).
    #[must_use]
    pub fn horizontal(&self) -> Horizontal {
        match self.presentation.unwrap_or(0) & 0x3 {
            0 => Horizontal::Left,
            1 => Horizontal::Centre,
            _ => Horizontal::Right,
        }
    }
}

/// STRANS with its MAG and ANGLE: a label's or a reference's reflection
/// about the x axis, then its magnification, then its rotation, about its
/// origin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transform {
    /// STRANS's bits as the file has them, which [`Transform::reflected`],
    /// [`Transform::absolute_magnification`] and
    /// [`Transform::absolute_angle`] read.
    pub flags: u16,
    /// MAG, where the file has it, which reads 1 where it hasn't.
    pub magnification: Option<Real>,
    /// ANGLE in degrees counterclockwise, where the file has it, which
    /// reads 0 where it hasn't.
    pub angle: Option<Real>,
}

impl Transform {
    /// STRANS's bit for a reflection about the x axis, its first.
    pub const REFLECTED: u16 = 0x8000;
    /// Its bits for an absolute magnification and an absolute angle, not
    /// composed with those of the references above, its 14th and 15th.
    pub const ABSOLUTE_MAGNIFICATION: u16 = 0x0004;
    pub const ABSOLUTE_ANGLE: u16 = 0x0002;

    #[must_use]
    pub const fn reflected(&self) -> bool {
        self.flags & Self::REFLECTED != 0
    }

    #[must_use]
    pub const fn absolute_magnification(&self) -> bool {
        self.flags & Self::ABSOLUTE_MAGNIFICATION != 0
    }

    #[must_use]
    pub const fn absolute_angle(&self) -> bool {
        self.flags & Self::ABSOLUTE_ANGLE != 0
    }
}

/// A placement of the structure named `structure`: once, an SREF, or as an
/// array, an AREF.
#[derive(Debug, Clone, PartialEq)]
pub struct Reference {
    pub structure: String,
    pub transform: Option<Transform>,
    /// Where the structure's origin goes: the array's first placement's.
    pub origin: Point,
    pub array: Option<Array>,
}

/// An AREF's grid, as the file states it: its columns and rows, and the
/// points that its columns and its rows reach, `origin` plus the count
/// times the pitch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Array {
    pub columns: i16,
    pub rows: i16,
    pub columns_end: Point,
    pub rows_end: Point,
}

impl Reference {
    /// An array's step from one column to the next and from one row to the
    /// next, in database units, each a vector; none for an SREF. A step
    /// that the count doesn't divide is a fraction of a unit.
    #[must_use]
    pub fn pitches(&self) -> Option<((f64, f64), (f64, f64))> {
        let array = self.array?;
        let step = |end: Point, count: i16| {
            let count = f64::from(count.max(1));
            (
                (f64::from(end.x) - f64::from(self.origin.x)) / count,
                (f64::from(end.y) - f64::from(self.origin.y)) / count,
            )
        };
        Some((
            step(array.columns_end, array.columns),
            step(array.rows_end, array.rows),
        ))
    }
}
