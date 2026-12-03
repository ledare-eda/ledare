// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Reads a plot's Arrow IPC file, as `waveforms_write` writes it, through a
//! memory map: a column's values are its record batches' slices of the map,
//! which nothing copies (decisions/netlists_and_simulation.md, "A simulated
//! series is an Arrow IPC file, ...").
//!
//! The crate `waveforms_read`, apart from the writer, so that the solver's
//! kernel, which is to link the writer, links no map and no decoder. It
//! requires what the writer guarantees and refuses any other file, saying
//! what is wrong: float64 columns that are never null, no compression and no
//! dictionaries, buffers aligned to 64 bytes, the format's version, and
//! every message, buffer and batch within the file, which it checks before
//! it reads a batch, so that a file cut short is an error and not a fault.
//! It decodes only the columns that it is asked for.

use std::fmt;
use std::fs::File;
use std::path::Path;
use std::ptr::NonNull;
use std::sync::Arc;

use arrow_array::{Array, Float64Array};
use arrow_buffer::{Buffer, ScalarBuffer};
use arrow_ipc::convert::try_fb_to_schema;
use arrow_ipc::reader::{FileDecoder, read_footer_length};
use arrow_ipc::{Block, MessageHeader, MetadataVersion, root_as_footer, root_as_message};
use arrow_schema::{DataType, SchemaRef};

use waveforms_write::{ALIGNMENT, KIND_KEY, NAME_KEY, PART_KEY, PLOT_KEY, VERSION, VERSION_KEY};
pub use waveforms_write::{Column, Part, Vector};

/// Arrow's magic, which begins and ends an IPC file.
const MAGIC: &[u8; 6] = b"ARROW1";

/// The bytes before a file's first message: its magic, padded to 8.
const HEAD: usize = 8;

/// The bytes after its footer: the footer's length and the magic.
const TAIL: usize = 10;

/// The marker that begins an encapsulated message, before its length.
const CONTINUATION: [u8; 4] = [0xff; 4];

/// Why a file can't be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadError(pub String);

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ReadError {}

/// An error of `what`.
fn error(what: impl Into<String>) -> ReadError {
    ReadError(what.into())
}

/// A column's values: its record batches' slices, borrowed from the file's
/// map, in the order of the points.
#[derive(Clone, Debug)]
pub struct Series {
    slices: Vec<ScalarBuffer<f64>>,
}

impl Series {
    /// The number of values, the plot's points.
    pub fn len(&self) -> usize {
        self.slices.iter().map(|slice| slice.len()).sum()
    }

    /// Whether it holds no value.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Its slices, one for each record batch, in order.
    pub fn slices(&self) -> impl Iterator<Item = &[f64]> {
        self.slices.iter().map(|slice| &slice[..])
    }

    /// Its values copied into one vector.
    pub fn to_vec(&self) -> Vec<f64> {
        let mut values = Vec::with_capacity(self.len());
        for slice in self.slices() {
            values.extend_from_slice(slice);
        }
        values
    }
}

/// A vector's values: a real plot's one series, or a complex plot's two,
/// its real and its imaginary parts.
#[derive(Clone, Debug)]
pub enum Values {
    Real(Series),
    Complex { real: Series, imaginary: Series },
}

/// A record batch's place in the file and its points.
#[derive(Clone, Copy, Debug)]
struct Batch {
    block: Block,
    rows: usize,
}

/// A plot's file, mapped.
pub struct Waveforms {
    buffer: Buffer,
    schema: SchemaRef,
    batches: Vec<Batch>,
    plot: String,
    complex: bool,
    vectors: Vec<Vector>,
    columns: Vec<Column>,
    points: usize,
}

impl fmt::Debug for Waveforms {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Waveforms")
            .field("plot", &self.plot)
            .field("complex", &self.complex)
            .field("columns", &self.columns)
            .field("points", &self.points)
            .finish_non_exhaustive()
    }
}

/// A little-endian i32 of `bytes` at `at`, which the caller has bounded.
fn le_i32(bytes: &[u8], at: usize) -> i32 {
    let mut word = [0u8; 4];
    word.copy_from_slice(&bytes[at..at + 4]);
    i32::from_le_bytes(word)
}

/// A field's metadata value of `key`, or an error that names the column.
fn metadata<'a>(
    field: &'a arrow_schema::Field,
    index: usize,
    key: &str,
) -> Result<&'a str, ReadError> {
    field
        .metadata()
        .get(key)
        .map(String::as_str)
        .ok_or_else(|| {
            error(format!(
                "column {index}, {:?}, has no {key} in its metadata",
                field.name()
            ))
        })
}

/// The plot's columns as its schema's fields describe them, each float64
/// and never null, and whether the plot is complex: every field with a part,
/// a real part and an imaginary part of one vector in turn, or none.
fn columns(schema: &SchemaRef) -> Result<(Vec<Column>, bool), ReadError> {
    let mut found = Vec::with_capacity(schema.fields().len());
    for (index, field) in schema.fields().iter().enumerate() {
        if field.data_type() != &DataType::Float64 {
            return Err(error(format!(
                "column {index}, {:?}, is {}, where every column is float64",
                field.name(),
                field.data_type()
            )));
        }
        if field.is_nullable() {
            return Err(error(format!(
                "column {index}, {:?}, may hold nulls, where no column does",
                field.name()
            )));
        }
        let part = match field.metadata().get(PART_KEY) {
            None => None,
            Some(word) => Some(Part::parse(word).ok_or_else(|| {
                error(format!(
                    "column {index}, {:?}, is a part {word:?}, neither real nor imaginary",
                    field.name()
                ))
            })?),
        };
        found.push(Column {
            name: metadata(field, index, NAME_KEY)?.to_string(),
            kind: metadata(field, index, KIND_KEY)?.to_string(),
            part,
        });
    }
    if found.is_empty() {
        return Err(error("the plot has no columns"));
    }
    let complex = found[0].part.is_some();
    for (index, column) in found.iter().enumerate() {
        let expected = match (complex, index % 2) {
            (false, _) => None,
            (true, 0) => Some(Part::Real),
            (true, _) => Some(Part::Imaginary),
        };
        if column.part != expected {
            return Err(error(format!(
                "column {index}, {:?}, is the part {:?}, where a {} plot's is {:?}",
                column.name,
                column.part.map(Part::as_str),
                if complex { "complex" } else { "real" },
                expected.map(Part::as_str)
            )));
        }
        if complex && index % 2 == 1 {
            let real = &found[index - 1];
            if (&real.name, &real.kind) != (&column.name, &column.kind) {
                return Err(error(format!(
                    "column {index}, the imaginary part of {:?}, follows the real part of {:?}",
                    column.name, real.name
                )));
            }
        }
    }
    if complex && found.len() % 2 == 1 {
        return Err(error("a complex plot's last vector has no imaginary part"));
    }
    Ok((found, complex))
}

/// The record batch of `block` checked against the file of `bytes` whose
/// footer begins at `end`, of `columns` columns: its message and body within
/// the file before the footer, aligned; a record batch, uncompressed, of a
/// node of no nulls for each column, each buffer within the body and
/// aligned.
fn batch(
    bytes: &[u8],
    end: usize,
    index: usize,
    block: &Block,
    columns: usize,
) -> Result<Batch, ReadError> {
    let short = || {
        error(format!(
            "record batch {index} lies past the file's data: the file is cut short or corrupt"
        ))
    };
    let offset = usize::try_from(block.offset()).map_err(|_| short())?;
    let meta = usize::try_from(block.metaDataLength()).map_err(|_| short())?;
    let body = usize::try_from(block.bodyLength()).map_err(|_| short())?;
    let stop = offset
        .checked_add(meta)
        .and_then(|at| at.checked_add(body))
        .ok_or_else(short)?;
    if offset < HEAD || stop > end || meta < 8 {
        return Err(short());
    }
    if offset % ALIGNMENT != 0 || meta % ALIGNMENT != 0 {
        return Err(error(format!(
            "record batch {index} is at {offset}, its body {meta} bytes after, \
             where both are multiples of {ALIGNMENT}"
        )));
    }
    if bytes[offset..offset + 4] != CONTINUATION {
        return Err(error(format!(
            "record batch {index}'s message has no continuation marker"
        )));
    }
    let length = usize::try_from(le_i32(bytes, offset + 4)).map_err(|_| short())?;
    if 8 + length > meta {
        return Err(short());
    }
    let message = root_as_message(&bytes[offset + 8..offset + 8 + length])
        .map_err(|e| error(format!("record batch {index}'s message: {e}")))?;
    if message.version() != MetadataVersion::V5 {
        return Err(error(format!(
            "record batch {index}'s metadata is of version {:?}, where it is V5",
            message.version()
        )));
    }
    if message.header_type() != MessageHeader::RecordBatch {
        return Err(error(format!(
            "message {index} is a {:?}, not a record batch",
            message.header_type()
        )));
    }
    let header = message
        .header_as_record_batch()
        .ok_or_else(|| error(format!("record batch {index} has no header")))?;
    if header.compression().is_some() {
        return Err(error(format!(
            "record batch {index} is compressed, where no batch is"
        )));
    }
    let rows = usize::try_from(header.length())
        .map_err(|_| error(format!("record batch {index} has a negative length")))?;
    let nodes = header.nodes().map_or(0, |nodes| nodes.len());
    if nodes != columns {
        return Err(error(format!(
            "record batch {index} has {nodes} columns, where the schema has {columns}"
        )));
    }
    for (column, node) in header.nodes().into_iter().flatten().enumerate() {
        if node.null_count() != 0 {
            return Err(error(format!(
                "column {column} holds {} nulls in record batch {index}, where no column holds one",
                node.null_count()
            )));
        }
        if usize::try_from(node.length()) != Ok(rows) {
            return Err(error(format!(
                "column {column} holds {} values in record batch {index} of {rows} rows",
                node.length()
            )));
        }
    }
    for buffer in header.buffers().into_iter().flatten() {
        let (Ok(at), Ok(length)) = (
            usize::try_from(buffer.offset()),
            usize::try_from(buffer.length()),
        ) else {
            return Err(short());
        };
        if at.checked_add(length).is_none_or(|stop| stop > body) {
            return Err(short());
        }
        if at % ALIGNMENT != 0 {
            return Err(error(format!(
                "a buffer of record batch {index} is at {at} in its body, where every \
                 buffer is at a multiple of {ALIGNMENT}"
            )));
        }
    }
    Ok(Batch {
        block: *block,
        rows,
    })
}

impl Waveforms {
    /// Maps the plot's file at `path` and checks it whole but its values.
    pub fn open(path: &Path) -> Result<Waveforms, ReadError> {
        let file = File::open(path).map_err(|e| error(format!("{}: {e}", path.display())))?;
        let length = file
            .metadata()
            .map_err(|e| error(format!("{}: {e}", path.display())))?
            .len();
        if length < (HEAD + TAIL) as u64 {
            return Err(error(format!(
                "the file is {length} bytes, too short for an Arrow file: cut short?"
            )));
        }
        // SAFETY: Bazel's outputs, which these files are, don't change once
        // written; a file that another process truncated while mapped would
        // fault, which this reader can't prevent (proposals/arrow_waveforms.md,
        // "Risks").
        let map = unsafe { memmap2::Mmap::map(&file) }
            .map_err(|e| error(format!("mapping {}: {e}", path.display())))?;
        let pointer =
            NonNull::new(map.as_ptr() as *mut u8).ok_or_else(|| error("the map has no address"))?;
        let len = map.len();
        // SAFETY: the map lives as long as the buffer, which owns it, and
        // nothing writes it.
        let buffer = unsafe { Buffer::from_custom_allocation(pointer, len, Arc::new(map)) };
        Waveforms::checked(buffer)
    }

    /// The file of `buffer`, checked whole but its values.
    fn checked(buffer: Buffer) -> Result<Waveforms, ReadError> {
        let bytes = buffer.as_slice();
        let len = bytes.len();
        if &bytes[..MAGIC.len()] != MAGIC {
            return Err(error("the file doesn't begin as an Arrow file does"));
        }
        let mut trailer = [0u8; TAIL];
        trailer.copy_from_slice(&bytes[len - TAIL..]);
        let footer_length = read_footer_length(trailer).map_err(|_| {
            error("the file doesn't end as an Arrow file does: cut short or not written whole")
        })?;
        let end = (len - TAIL)
            .checked_sub(footer_length)
            .filter(|&end| end >= HEAD)
            .ok_or_else(|| error("the file's footer is longer than the file: cut short?"))?;
        let footer = root_as_footer(&bytes[end..len - TAIL])
            .map_err(|e| error(format!("the file's footer: {e}")))?;
        if footer.version() != MetadataVersion::V5 {
            return Err(error(format!(
                "the file's metadata is of version {:?}, where it is V5",
                footer.version()
            )));
        }
        if footer
            .dictionaries()
            .is_some_and(|blocks| !blocks.is_empty())
        {
            return Err(error("the file has dictionaries, where it has none"));
        }
        let schema = Arc::new(
            try_fb_to_schema(
                footer
                    .schema()
                    .ok_or_else(|| error("the file's footer has no schema"))?,
            )
            .map_err(|e| error(format!("the file's schema: {e}")))?,
        );
        let version = schema.metadata().get(VERSION_KEY);
        if version.map(String::as_str) != Some(VERSION) {
            return Err(error(format!(
                "the file is of the format's version {version:?}, where this reader reads {VERSION:?}"
            )));
        }
        let plot = schema
            .metadata()
            .get(PLOT_KEY)
            .ok_or_else(|| error(format!("the file's schema has no {PLOT_KEY}")))?
            .clone();
        let (columns, complex) = columns(&schema)?;
        let batches = footer
            .recordBatches()
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(index, block)| batch(bytes, end, index, block, columns.len()))
            .collect::<Result<Vec<Batch>, ReadError>>()?;
        let points = batches.iter().map(|batch| batch.rows).sum();
        let vectors = columns
            .iter()
            .step_by(if complex { 2 } else { 1 })
            .map(|column| Vector {
                name: column.name.clone(),
                kind: column.kind.clone(),
            })
            .collect();
        Ok(Waveforms {
            buffer,
            schema,
            batches,
            plot,
            complex,
            vectors,
            columns,
            points,
        })
    }

    /// The plot's name, "Transient Analysis".
    pub fn plot(&self) -> &str {
        &self.plot
    }

    /// Whether its values are complex, each vector two columns.
    pub fn complex(&self) -> bool {
        self.complex
    }

    /// Its vectors, in its order.
    pub fn vectors(&self) -> &[Vector] {
        &self.vectors
    }

    /// Its file's columns, in order: a vector's, or its real part's and its
    /// imaginary part's.
    pub fn columns(&self) -> &[Column] {
        &self.columns
    }

    /// Its points, each vector's number of values.
    pub fn points(&self) -> usize {
        self.points
    }

    /// The points of each of its record batches, in order.
    pub fn batch_rows(&self) -> Vec<usize> {
        self.batches.iter().map(|batch| batch.rows).collect()
    }

    /// The position of the first vector named `name`, as ngspice wrote it.
    pub fn first(&self, name: &str) -> Option<usize> {
        self.vectors.iter().position(|vector| vector.name == name)
    }

    /// The position of the last vector named `name`, as ngspice wrote it.
    pub fn last(&self, name: &str) -> Option<usize> {
        self.vectors.iter().rposition(|vector| vector.name == name)
    }

    /// The position of the first vector of `vector`'s name and kind.
    pub fn find(&self, vector: &Vector) -> Option<usize> {
        self.vectors.iter().position(|found| found == vector)
    }

    /// The values of the vector at `index`.
    pub fn vector(&self, index: usize) -> Result<Values, ReadError> {
        if index >= self.vectors.len() {
            return Err(error(format!(
                "the plot has {} vectors, and vector {index} was asked for",
                self.vectors.len()
            )));
        }
        Ok(if self.complex {
            let mut parts = self.decoded(&[2 * index, 2 * index + 1])?.into_iter();
            match (parts.next(), parts.next()) {
                (Some(real), Some(imaginary)) => Values::Complex { real, imaginary },
                _ => return Err(error("a complex vector decoded without its two parts")),
            }
        } else {
            let mut parts = self.decoded(&[index])?.into_iter();
            Values::Real(
                parts
                    .next()
                    .ok_or_else(|| error("a vector decoded empty"))?,
            )
        })
    }

    /// The values of the file's column at `index`.
    pub fn column(&self, index: usize) -> Result<Series, ReadError> {
        if index >= self.columns.len() {
            return Err(error(format!(
                "the file has {} columns, and column {index} was asked for",
                self.columns.len()
            )));
        }
        self.decoded(&[index])?
            .into_iter()
            .next()
            .ok_or_else(|| error("a column decoded empty"))
    }

    /// Whether every slice of `series` lies in this file's map, as every
    /// series that it gives does: nothing was copied.
    pub fn borrows(&self, series: &Series) -> bool {
        let start = self.buffer.as_ptr() as usize;
        let end = start + self.buffer.len();
        series.slices().all(|slice| {
            let at = slice.as_ptr() as usize;
            slice.is_empty() || (at >= start && at + std::mem::size_of_val(slice) <= end)
        })
    }

    /// The series of the columns at `indices`, of each record batch decoded
    /// with those columns alone, alignment required, so that nothing is
    /// copied.
    fn decoded(&self, indices: &[usize]) -> Result<Vec<Series>, ReadError> {
        let decoder = FileDecoder::new(self.schema.clone(), MetadataVersion::V5)
            .with_require_alignment(true)
            .with_projection(indices.to_vec());
        let mut series: Vec<Series> = indices
            .iter()
            .map(|_| Series {
                slices: Vec::with_capacity(self.batches.len()),
            })
            .collect();
        for (index, batch) in self.batches.iter().enumerate() {
            let block = &batch.block;
            // Checked within the file when it was opened.
            let data = self.buffer.slice_with_length(
                block.offset() as usize,
                block.metaDataLength() as usize + block.bodyLength() as usize,
            );
            let decoded = decoder
                .read_record_batch(block, &data)
                .map_err(|e| error(format!("record batch {index}: {e}")))?
                .ok_or_else(|| error(format!("record batch {index} is empty")))?;
            for (found, column) in series.iter_mut().zip(decoded.columns()) {
                let values = column
                    .as_any()
                    .downcast_ref::<Float64Array>()
                    .ok_or_else(|| error(format!("record batch {index} decoded no float64")))?;
                if values.null_count() != 0 {
                    return Err(error(format!(
                        "record batch {index} holds nulls, where no column holds one"
                    )));
                }
                found.slices.push(values.values().clone());
            }
        }
        Ok(series)
    }
}
