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
//! what is wrong: a schema message without a body that agrees with the
//! footer's schema, little-endian; float64 columns that are never null, each field named as
//! its metadata says; no compression and no dictionaries; the format's
//! version; and every message, body and buffer within the file and aligned
//! to 64 bytes, each column of each batch with its two buffers, its values'
//! buffer holding the batch's rows, a batch's buffers in their columns'
//! order, each after the one before, none overlapping; the batches one after
//! another from the schema's message, in the footer's order, then nothing
//! or the end of the stream, then the footer; each message framed to end
//! where the footer says its body begins; and each flatbuffer verified with
//! limits that its own size sets, so that a plot of any width that the
//! writer writes opens. It checks all of it
//! when it opens the file, and then decodes every batch once, every column,
//! with arrow-rs's own decoder, dropping each before the next, verifying that
//! each column's decoded buffer lies at the byte offset its batch's flatbuffer
//! states: so that a file cut short or corrupt is an error and not a fault,
//! and a file that it opens reads any vector, column slice or point directly
//! from the map in O(1) per batch without re-decoding the batch's flatbuffer
//! or stepping over unprojected columns.
//! It refuses a plot that is marked as of an analysis that failed
//! (`waveforms_write::FAILED_KEY`) unless its caller asks for one
//! ([`Waveforms::open_file_as_stored`]), so that a reader that never looked
//! at what its session records can't measure an analysis cut short.

use std::fmt;
use std::fs::File;
use std::path::Path;
use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use arrow_array::{Array, Float64Array, RecordBatch};
use arrow_buffer::{Buffer, ScalarBuffer};
use arrow_ipc::convert::try_fb_to_schema;
use arrow_ipc::reader::{FileDecoder, read_footer_length};
use arrow_ipc::{
    Block, Endianness, Message, MessageHeader, MetadataVersion, root_as_footer_with_opts,
    root_as_message_with_opts,
};
use arrow_schema::{DataType, SchemaRef};

use waveforms_write::{
    ALIGNMENT, FAILED_KEY, KIND_KEY, NAME_KEY, PART_KEY, PLOT_KEY, UNIT_KEY, VERSION, VERSION_KEY,
    field_name,
};
pub use waveforms_write::{Column, Part, Vector};

/// Arrow's magic, which begins and ends an IPC file.
const MAGIC: &[u8; 6] = b"ARROW1";

/// The bytes before a file's first message, its schema's: its magic, padded
/// with zeros to the format's alignment, as arrow-rs pads it.
const HEAD: usize = ALIGNMENT;

/// The bytes after its footer: the footer's length and the magic.
const TAIL: usize = 10;

/// The marker that begins an encapsulated message, before its length.
const CONTINUATION: [u8; 4] = [0xff; 4];

/// The size, in bytes, of an Arrow IPC FlatBuffers `Buffer` struct: two
/// little-endian i64 fields, its offset in the batch's body and its length.
const FB_BUFFER_BYTES: usize = 16;

const _: () = {
    assert!(cfg!(target_endian = "little"));
    assert!(std::mem::size_of::<arrow_ipc::Buffer>() == FB_BUFFER_BYTES);
};

/// Whose fault a [`ReadError`] is: of the data, what the file holds; or of
/// the machine, what the filesystem failed to give, as a file that won't
/// open, its metadata or a map that the system refuses, which a reader's
/// caller fails its action of, rather than record, as a different machine
/// would give the file (decisions/netlists_and_simulation.md, "ngspice's raw
/// plots are read by the solver's kernel, ...").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Data,
    Machine,
}

/// Why a file can't be read, in words, and whose fault that is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadError(pub String, pub Fault);

impl ReadError {
    /// Whether the filesystem failed to give the file, rather than the file
    /// holding what the reader refuses.
    pub fn is_machine(&self) -> bool {
        self.1 == Fault::Machine
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ReadError {}

/// An error of `what`, which the file holds.
fn error(what: impl Into<String>) -> ReadError {
    ReadError(what.into(), Fault::Data)
}

/// An error of `what`, which the filesystem failed to give.
fn machine(what: impl Into<String>) -> ReadError {
    ReadError(what.into(), Fault::Machine)
}

/// The number of the next private copy of this process's.
static COPIES: AtomicU64 = AtomicU64::new(0);

/// A private copy of `source`, open, for a reader of a file that another
/// process may rewrite (`Waveforms::open_file`'s contract): a file created
/// anew with mode 0600 in a directory of this process's own, created anew
/// with mode 0700 in the system's temporary directory, so that no process
/// of another user can reach it; the file unlinked (`unlink`,
/// `std::fs::remove_file` but in a test) and its directory removed before
/// anything is copied into it, so that no process can name it once it holds
/// the plot. Where either removal fails, it fails, in words that say so,
/// and gives nothing to map: a file that still has a name is no private
/// copy. A process of this user could open it in the moment before the
/// unlink, when it is empty, and write through what it opened after,
/// which no file's permissions can exclude: the framework trusts the
/// processes of its own user. Its every error is the machine's.
pub fn private_copy(
    mut source: File,
    unlink: impl Fn(&Path) -> std::io::Result<()>,
) -> Result<File, String> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let n = COPIES.fetch_add(1, Ordering::Relaxed);
    let directory = std::env::temp_dir().join(format!("ledare-plot-{}-{n}", std::process::id()));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&directory)
        .map_err(|error| format!("{}: {error}", directory.display()))?;
    let path = directory.join("plot.arrow");
    let mut copy = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .map_err(|error| {
            // The directory, made above and still empty, goes with it.
            let _ = std::fs::remove_dir(&directory);
            format!("{}: {error}", path.display())
        })?;
    unlink(&path).map_err(|error| {
        format!(
            "{}: {error}; a private copy of a plot that can't be unlinked isn't mapped",
            path.display()
        )
    })?;
    std::fs::remove_dir(&directory).map_err(|error| {
        format!(
            "{}: {error}; a private copy of a plot whose directory can't be removed isn't mapped",
            directory.display()
        )
    })?;
    std::io::copy(&mut source, &mut copy)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(copy)
}

/// One record batch's slice of a column, borrowed from the file's map without
/// copying or allocating.
#[derive(Clone, Debug)]
pub struct BatchSlice(ScalarBuffer<f64>);

impl std::ops::Deref for BatchSlice {
    type Target = [f64];

    #[inline]
    fn deref(&self) -> &[f64] {
        &self.0
    }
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

/// A record batch's place in the file and its points: its first point
/// `start_row`, its body's start `body_offset`, the start in the file of its
/// flatbuffer's `buffers` vector `buffers_offset` (two 16-byte `(offset,
/// length)` entries per column, validity then values), and its `rows`.
#[derive(Clone, Copy, Debug)]
struct Batch {
    start_row: usize,
    body_offset: usize,
    buffers_offset: usize,
    rows: usize,
}

impl Batch {
    /// The byte offset in the file of `column`'s values buffer in this batch.
    /// Every field it reads was bounds-, alignment- and range-checked when the
    /// file opened.
    #[inline]
    fn column_body_offset(&self, bytes: &[u8], column: usize) -> usize {
        let entry = self.buffers_offset + (2 * column + 1) * FB_BUFFER_BYTES;
        // Non-negative and within the batch's body, checked as it opened.
        let at = le_i64(bytes, entry) as usize;
        self.body_offset + at
    }
}

/// A plot's file, mapped.
pub struct Waveforms {
    buffer: Buffer,
    schema: SchemaRef,
    footer: std::ops::Range<usize>,
    batches: Vec<Batch>,
    plot: String,
    complex: bool,
    vectors: Vec<Vector>,
    columns: Vec<Column>,
    points: usize,
    /// Its mark, where it is of an analysis that failed
    /// (`waveforms_write::FAILED_KEY`).
    failed: Option<String>,
}

impl fmt::Debug for Waveforms {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Waveforms")
            .field("plot", &self.plot)
            .field("failed", &self.failed)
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

/// A little-endian i64 of `bytes` at `at`, which the caller has bounded.
#[inline]
fn le_i64(bytes: &[u8], at: usize) -> i64 {
    let mut word = [0u8; 8];
    word.copy_from_slice(&bytes[at..at + 8]);
    i64::from_le_bytes(word)
}

/// A little-endian f64 of `bytes` at `at`, which the caller has bounded.
#[inline]
fn le_f64(bytes: &[u8], at: usize) -> f64 {
    let mut word = [0u8; 8];
    word.copy_from_slice(&bytes[at..at + 8]);
    f64::from_le_bytes(word)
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
        let column = Column {
            name: metadata(field, index, NAME_KEY)?.to_string(),
            kind: metadata(field, index, KIND_KEY)?.to_string(),
            unit: metadata(field, index, UNIT_KEY)?.to_string(),
            part,
        };
        if field.name() != &field_name(&column) {
            return Err(error(format!(
                "column {index} is named {:?}, where its metadata names it {:?}",
                field.name(),
                field_name(&column)
            )));
        }
        found.push(column);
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
            if (&real.name, &real.kind, &real.unit) != (&column.name, &column.kind, &column.unit) {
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

/// The verifier's charge of a flatbuffer's apparent size, at most, as a
/// multiple of its length, for every flatbuffer that the writer writes.
///
/// The pinned verifier charges what it reads each time it reads it: a shared
/// vtable again on every table that uses it (its length, 2 bytes, its bytes,
/// and 2 bytes for each field that the verifier looks up), and each element
/// of a vector of offsets twice (the vector's range, then each offset as it
/// follows it). A column of the writer's schema is a `Field` table, its
/// `FloatingPoint` type, its name, an empty vector of children, a vector of
/// two or three `KeyValue` tables, their keys and values, and an entry of
/// the schema's vector of fields: about 156 bytes for a vector named `x` of
/// kind `v`, charged about 220, of which the vtables' re-charges are about
/// 80; 1.41 times. Longer names lower the ratio as they lengthen the
/// flatbuffer, but a longer name can first fill padding that a shorter one
/// left for alignment, which raises the charge a little while the length
/// stays the same; a complex plot's parts give about 1.35. Neither comes
/// near four times, which leaves more than twice the ratio.
const APPARENT_SIZE_PER_BYTE: usize = 4;

/// The limits of verifying a flatbuffer of `length` bytes, its tables and
/// its apparent size: a table takes 4 bytes at least, so that no flatbuffer
/// that a writer wrote holds more tables than a quarter of its bytes, and
/// none that the writer wrote is charged more than
/// [`APPARENT_SIZE_PER_BYTE`] times its length; and the library's default
/// depth, which a schema of float64 fields nears not. Both limits are
/// proportional to the flatbuffer's length, so that its verification's work
/// is too, however its tables share, and every plot that the writer writes
/// verifies, of any width: its width is bounded by FlatBuffers' own limit of
/// 2 GiB on a buffer, which the footer's length, an i32, states.
fn verifier(length: usize) -> flatbuffers::VerifierOptions {
    flatbuffers::VerifierOptions {
        max_tables: length / 4 + 1,
        max_apparent_size: length.saturating_mul(APPARENT_SIZE_PER_BYTE),
        ..flatbuffers::VerifierOptions::default()
    }
}

/// The end-of-stream marker that arrow-rs writes after the last batch.
const END_OF_STREAM: [u8; 8] = [0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0];

/// The message framed at `offset` of `bytes`, which ends no later than
/// `end`: its continuation marker, its length, and its flatbuffer, verified;
/// and where the framed message ends.
fn message<'a>(
    bytes: &'a [u8],
    offset: usize,
    end: usize,
    what: &str,
) -> Result<(Message<'a>, usize), ReadError> {
    let short = || {
        error(format!(
            "{what} lies past the file's data: cut short or corrupt"
        ))
    };
    if offset.checked_add(8).is_none_or(|at| at > end) {
        return Err(short());
    }
    if bytes[offset..offset + 4] != CONTINUATION {
        return Err(error(format!("{what} has no continuation marker")));
    }
    let length = usize::try_from(le_i32(bytes, offset + 4)).map_err(|_| short())?;
    let stop = (offset + 8).checked_add(length).ok_or_else(short)?;
    if stop > end {
        return Err(short());
    }
    let data = &bytes[offset + 8..stop];
    let message = root_as_message_with_opts(&verifier(data.len()), data)
        .map_err(|e| error(format!("{what}: {e}")))?;
    if message.version() != MetadataVersion::V5 {
        return Err(error(format!(
            "{what}'s metadata is of version {:?}, where it is V5",
            message.version()
        )));
    }
    Ok((message, stop))
}

/// The record batch of `block` checked against the file of `bytes`, whose
/// footer begins at `end`, of `columns` columns, its place in the file
/// checked with the others': its message and body before the footer,
/// aligned, the message framed to end where the footer says its body
/// begins; a record batch, uncompressed, whose body is the footer's length,
/// with a node of no nulls for each column, and for each column two
/// buffers, its validity and its values, within the body, aligned and in
/// order, its values' buffer holding the batch's rows.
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
    if stop > end || meta < 8 {
        return Err(short());
    }
    if offset % ALIGNMENT != 0 || meta % ALIGNMENT != 0 {
        return Err(error(format!(
            "record batch {index} is at {offset}, its body {meta} bytes after, \
             where both are multiples of {ALIGNMENT}"
        )));
    }
    let what = format!("record batch {index}'s message");
    let (message, framed) = message(bytes, offset, offset + meta, &what)?;
    if framed != offset + meta {
        return Err(error(format!(
            "record batch {index}'s message says that it ends at {framed}, where the footer \
             says that its body begins at {}",
            offset + meta
        )));
    }
    if message.header_type() != MessageHeader::RecordBatch {
        return Err(error(format!(
            "message {index} is a {:?}, not a record batch",
            message.header_type()
        )));
    }
    if usize::try_from(message.bodyLength()) != Ok(body) {
        return Err(error(format!(
            "record batch {index}'s message says that its body is {} bytes, where the \
             footer says {body}",
            message.bodyLength()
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
    if header
        .variadicBufferCounts()
        .is_some_and(|counts| !counts.is_empty())
    {
        return Err(error(format!(
            "record batch {index} has variadic buffer counts, where no float64 column has any"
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
    let fb_buffers = header.buffers().ok_or_else(|| {
        error(format!(
            "record batch {index} has 0 buffers, where its {columns} columns have two each, \
             their validity and their values"
        ))
    })?;
    if fb_buffers.len() != 2 * columns {
        return Err(error(format!(
            "record batch {index} has {} buffers, where its {columns} columns have two each, \
             their validity and their values",
            fb_buffers.len()
        )));
    }
    let raw_buffers = fb_buffers.bytes();
    let expected_raw_len = fb_buffers
        .len()
        .checked_mul(FB_BUFFER_BYTES)
        .ok_or_else(short)?;
    let buffers_offset = (raw_buffers.as_ptr() as usize)
        .checked_sub(bytes.as_ptr() as usize)
        .ok_or_else(short)?;
    if raw_buffers.len() != expected_raw_len
        || buffers_offset < offset + 8
        || buffers_offset
            .checked_add(raw_buffers.len())
            .is_none_or(|stop| stop > offset + meta)
    {
        return Err(error(format!(
            "record batch {index}'s buffer table lies outside its message"
        )));
    }
    // Each buffer after the one before, as the writer lays them out: in
    // their columns' order, none overlapping another, so that no two
    // columns read the same bytes.
    let mut previous = 0;
    for (position, buffer) in fb_buffers.iter().enumerate() {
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
        if at < previous {
            return Err(error(format!(
                "buffer {position} of record batch {index}, at {at} in its body, overlaps the \
                 one before it, which ends at {previous}: a batch's buffers are in their \
                 columns' order, each after the one before"
            )));
        }
        if position % 2 == 1 {
            let entry = buffers_offset + position * FB_BUFFER_BYTES;
            if le_i64(bytes, entry) != buffer.offset() {
                return Err(error(format!(
                    "record batch {index}'s buffer {position} offset disagrees with its flatbuffer"
                )));
            }
        }
        previous = at + length;
    }
    let needed = rows.checked_mul(8).ok_or_else(|| {
        error(format!(
            "record batch {index}'s {rows} rows are more than any file holds"
        ))
    })?;
    for column in 0..columns {
        let values = fb_buffers.get(2 * column + 1);
        // Within the body, so not negative.
        let length = values.length() as usize;
        if length < needed {
            return Err(error(format!(
                "column {column}'s values in record batch {index} are {length} bytes, \
                 where its {rows} rows take {needed}"
            )));
        }
    }
    Ok(Batch {
        start_row: 0,
        body_offset: offset + meta,
        buffers_offset,
        rows,
    })
}

/// Record batch `index`, `block`, of the file in `buffer`, decoded by
/// `decoder`: its place checked within the file when it was opened.
fn decode(
    decoder: &FileDecoder,
    buffer: &Buffer,
    index: usize,
    block: &Block,
) -> Result<RecordBatch, ReadError> {
    let data = buffer.slice_with_length(
        block.offset() as usize,
        block.metaDataLength() as usize + block.bodyLength() as usize,
    );
    decoder
        .read_record_batch(block, &data)
        .map_err(|e| error(format!("record batch {index} doesn't decode: {e}")))?
        .ok_or_else(|| error(format!("record batch {index} is empty")))
}

/// The points of batches of `rows`, their sum, unless it overflows.
fn total(rows: impl IntoIterator<Item = usize>) -> Result<usize, ReadError> {
    rows.into_iter()
        .try_fold(0usize, usize::checked_add)
        .ok_or_else(|| error("the batches' rows sum to more than any file holds"))
}

impl Waveforms {
    /// Maps the plot's file at `path` and checks it whole but its values,
    /// decoding every batch once. Where it returns a `Waveforms`, reading
    /// any of its vectors or columns returns its values, and fails on
    /// nothing of the file's contents.
    ///
    /// # Safety
    ///
    /// The file must not be modified or truncated, by this process or any
    /// other, from the call to `open` until it has returned and every
    /// `Waveforms`, [`Series`] and slice of values obtained from it is gone,
    /// whether it returns `Ok` or `Err`: it reads the file through a map from
    /// the start of its checks, and its values are borrowed from the map, so
    /// that a change would change them under a shared reference and a
    /// truncation would make a read fault, as with `memmap2::Mmap::map`. A
    /// Bazel output, which a build doesn't change once written, meets it
    /// while the build that reads it runs; a file that another process may
    /// rewrite doesn't, and is to be read from a private copy
    /// ([`private_copy`]). A file that won't open, its metadata and a map
    /// that the system refuses are the machine's errors ([`Fault`]), and
    /// all else the data's.
    /// A plot marked as of an analysis that failed it refuses, saying so,
    /// which [`Waveforms::open_as_stored`] gives.
    pub unsafe fn open(path: &Path) -> Result<Waveforms, ReadError> {
        let file = File::open(path).map_err(|e| machine(format!("{}: {e}", path.display())))?;
        // SAFETY: the caller's contract, which is open_file's own.
        unsafe { Waveforms::open_file(&file) }
    }

    /// Maps and checks the plot's file at `path` as [`Waveforms::open`]
    /// does, a plot marked as of an analysis that failed too, which its
    /// caller asks for knowing it ([`Waveforms::failed`]).
    ///
    /// # Safety
    ///
    /// As [`Waveforms::open`]'s.
    pub unsafe fn open_as_stored(path: &Path) -> Result<Waveforms, ReadError> {
        let file = File::open(path).map_err(|e| machine(format!("{}: {e}", path.display())))?;
        // SAFETY: the caller's contract, which is open_file_as_stored's own.
        unsafe { Waveforms::open_file_as_stored(&file) }
    }

    /// Maps the plot's file `file` and checks it as [`Waveforms::open`]
    /// does; the map keeps the file open once `file` is closed.
    ///
    /// # Safety
    ///
    /// As [`Waveforms::open`]'s: the file must not be modified or truncated
    /// from the call until it has returned and every `Waveforms`, [`Series`]
    /// and slice of values obtained from it is gone, whether it returns `Ok`
    /// or `Err`.
    pub unsafe fn open_file(file: &File) -> Result<Waveforms, ReadError> {
        // SAFETY: the caller's contract, which is this function's own.
        let found = unsafe { Waveforms::open_file_as_stored(file) }?;
        match &found.failed {
            None => Ok(found),
            Some(mark) => Err(error(format!(
                "the plot is marked as of an analysis that failed ({FAILED_KEY} {mark:?}): it \
                 holds what ngspice stored of it, which its session's result records"
            ))),
        }
    }

    /// Maps and checks the plot's file `file` as [`Waveforms::open_file`]
    /// does, a plot marked as of an analysis that failed too, which its
    /// caller asks for knowing it ([`Waveforms::failed`]).
    ///
    /// # Safety
    ///
    /// As [`Waveforms::open_file`]'s.
    pub unsafe fn open_file_as_stored(file: &File) -> Result<Waveforms, ReadError> {
        let length = file.metadata().map_err(|e| machine(e.to_string()))?.len();
        if length < (HEAD + TAIL) as u64 {
            return Err(error(format!(
                "the file is {length} bytes, too short for an Arrow file: cut short?"
            )));
        }
        // SAFETY: the caller's contract, which is this function's own.
        let map = unsafe { memmap2::Mmap::map(file) }
            .map_err(|e| machine(format!("mapping the file: {e}")))?;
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
        if !(bytes.as_ptr() as usize).is_multiple_of(std::mem::align_of::<f64>()) {
            return Err(error(format!(
                "the file's mapping is not aligned to {} bytes",
                std::mem::align_of::<f64>()
            )));
        }
        let len = bytes.len();
        if &bytes[..MAGIC.len()] != MAGIC {
            return Err(error("the file doesn't begin as an Arrow file does"));
        }
        if bytes[MAGIC.len()..HEAD].iter().any(|&byte| byte != 0) {
            return Err(error(format!(
                "the file's magic isn't padded with zeros to {HEAD} bytes, the format's alignment"
            )));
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
        let data = &bytes[end..len - TAIL];
        let footer = root_as_footer_with_opts(&verifier(data.len()), data)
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
        let footer_schema = footer
            .schema()
            .ok_or_else(|| error("the file's footer has no schema"))?;
        if footer_schema.endianness() != Endianness::Little {
            return Err(error(format!(
                "the file's schema is {:?}-endian, where it is little-endian",
                footer_schema.endianness()
            )));
        }
        let schema = Arc::new(
            try_fb_to_schema(footer_schema)
                .map_err(|e| error(format!("the file's schema: {e}")))?,
        );
        // The schema's message, which opens the file, agrees with the
        // footer's.
        let (opening, first) = message(bytes, HEAD, end, "the file's schema message")?;
        let opened = opening.header_as_schema().ok_or_else(|| {
            error(format!(
                "the file's first message is a {:?}, not its schema",
                opening.header_type()
            ))
        })?;
        if opening.bodyLength() != 0 {
            return Err(error(format!(
                "the file's schema message says that it has a body of {} bytes, where it has none",
                opening.bodyLength()
            )));
        }
        if opened.endianness() != Endianness::Little {
            return Err(error(format!(
                "the file's schema message is {:?}-endian, where it is little-endian",
                opened.endianness()
            )));
        }
        let opened = try_fb_to_schema(opened)
            .map_err(|e| error(format!("the file's schema message: {e}")))?;
        if &opened != schema.as_ref() {
            return Err(error(
                "the file's schema message and its footer's schema differ",
            ));
        }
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
        let failed = schema.metadata().get(FAILED_KEY).cloned();
        let (columns, complex) = columns(&schema)?;
        // The batches' places first, together, as the writer lays them out:
        // one after another from the schema's message, in the footer's
        // order, then nothing or the end-of-stream marker, then the footer;
        // so that no batch is another, or overlaps another, the schema's
        // message or the footer.
        let blocks: Vec<Block> = footer
            .recordBatches()
            .into_iter()
            .flatten()
            .copied()
            .collect();
        let mut next = first;
        for (index, block) in blocks.iter().enumerate() {
            let place = |value: i64| usize::try_from(value).ok();
            let (Some(offset), Some(meta), Some(body)) = (
                place(block.offset()),
                place(i64::from(block.metaDataLength())),
                place(block.bodyLength()),
            ) else {
                return Err(error(format!(
                    "record batch {index} has a negative place or length in the footer"
                )));
            };
            if offset != next {
                return Err(error(format!(
                    "record batch {index} is at {offset}, where the batches lie one after \
                     another from the schema's message, and it would be at {next}"
                )));
            }
            next = offset
                .checked_add(meta)
                .and_then(|at| at.checked_add(body))
                .filter(|&stop| stop <= end)
                .ok_or_else(|| {
                    error(format!(
                        "record batch {index} lies past the file's data: the file is cut short \
                         or corrupt"
                    ))
                })?;
        }
        let between = &bytes[next..end];
        if !between.is_empty() && between != END_OF_STREAM {
            return Err(error(format!(
                "{} bytes lie between the last batch and the footer, where there is nothing \
                 or the end of the stream",
                between.len()
            )));
        }
        let mut batches = blocks
            .iter()
            .enumerate()
            .map(|(index, block)| batch(bytes, end, index, block, columns.len()))
            .collect::<Result<Vec<Batch>, ReadError>>()?;
        let points = total(batches.iter().map(|batch| batch.rows))?;
        let mut start_row = 0usize;
        for batch in &mut batches {
            batch.start_row = start_row;
            start_row += batch.rows;
        }
        let buffer_ref = &buffer;
        // Every batch decoded once, every column, by arrow-rs's own decoder
        // with the alignment required, and dropped before the next: so that
        // whatever it would refuse of a column read later, the file is
        // refused now, and each non-empty column is verified to borrow from
        // the exact byte offset in the map that direct slicing reads.
        // Decoding reads no value, only the batch's metadata.
        let decoder =
            FileDecoder::new(schema.clone(), MetadataVersion::V5).with_require_alignment(true);
        for (index, (block, found)) in blocks.iter().zip(&batches).enumerate() {
            let columns_found = decode(&decoder, buffer_ref, index, block)?;
            for (column, values) in columns_found.columns().iter().enumerate() {
                let values = values
                    .as_any()
                    .downcast_ref::<Float64Array>()
                    .ok_or_else(|| {
                        error(format!(
                            "column {column} of record batch {index} decodes as no float64"
                        ))
                    })?;
                if values.null_count() != 0 || values.len() != found.rows {
                    return Err(error(format!(
                        "column {column} of record batch {index} decodes as {} values, {} \
                         of them null, where the batch has {} rows and no nulls",
                        values.len(),
                        values.null_count(),
                        found.rows
                    )));
                }
                if found.rows > 0 {
                    let expected = bytes
                        .as_ptr()
                        .wrapping_add(found.column_body_offset(bytes, column));
                    if values.values().as_ptr() as *const u8 != expected {
                        return Err(error(format!(
                            "column {column} of record batch {index} does not borrow its values \
                             from the file's buffer"
                        )));
                    }
                }
            }
        }
        let vectors = columns
            .iter()
            .step_by(if complex { 2 } else { 1 })
            .map(|column| Vector {
                name: column.name.clone(),
                kind: column.kind.clone(),
                unit: column.unit.clone(),
            })
            .collect();
        Ok(Waveforms {
            buffer,
            schema,
            footer: end..len - TAIL,
            batches,
            plot,
            complex,
            vectors,
            columns,
            points,
            failed,
        })
    }

    /// The plot's name, its role: `tran`.
    pub fn plot(&self) -> &str {
        &self.plot
    }

    /// Its mark, where it is of an analysis that failed, what became of the
    /// analysis (`waveforms_write::ABORTED`, `FAILED_AFTER`); none of a plot
    /// of one that completed.
    pub fn failed(&self) -> Option<&str> {
        self.failed.as_deref()
    }

    /// The value of `key` in its schema's metadata, the format's own keys
    /// and those that its writer's caller added (`waveforms_write::Keys`).
    pub fn key(&self, key: &str) -> Option<&str> {
        self.schema.metadata().get(key).map(String::as_str)
    }

    /// The keys of its schema's metadata that its writer's caller added,
    /// each with its value, in the keys' order: every key but the format's
    /// own, its version and its plot's name, the mark among them.
    pub fn keys(&self) -> Vec<(&str, &str)> {
        let mut found: Vec<(&str, &str)> = self
            .schema
            .metadata()
            .iter()
            .filter(|(key, _)| ![VERSION_KEY, PLOT_KEY].contains(&key.as_str()))
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect();
        found.sort_unstable();
        found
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

    /// Its file's length, in bytes.
    pub fn file_length(&self) -> usize {
        self.buffer.len()
    }

    /// Its file's footer, as the file holds it, before the footer's length
    /// and the magic that end the file: its schema and each record batch's
    /// place, which it was checked against as it opened.
    pub fn footer(&self) -> &[u8] {
        &self.buffer.as_slice()[self.footer.clone()]
    }

    /// The points of each of its record batches, in order.
    pub fn batch_rows(&self) -> Vec<usize> {
        self.batches.iter().map(|batch| batch.rows).collect()
    }

    /// The number of record batches in the file.
    pub fn batch_count(&self) -> usize {
        self.batches.len()
    }

    /// The batch index and within-batch row offset of the first record batch
    /// visited by [`Self::column_from`] at `row`, matching its slice
    /// boundaries (including leading zero-row batches when `row == 0`).
    pub fn first_batch_from(&self, row: usize) -> Result<(usize, usize), ReadError> {
        if row > self.points {
            return Err(error(format!(
                "the plot has {} points, and the points from {row} were asked for",
                self.points
            )));
        }
        let first = if row == 0 {
            0
        } else {
            self.batches
                .partition_point(|batch| batch.start_row + batch.rows <= row)
        };
        let skip = self
            .batches
            .get(first)
            .map_or(0, |batch| row.saturating_sub(batch.start_row));
        Ok((first, skip))
    }

    /// The values of column `index` in record batch `batch`, from within-batch
    /// offset `skip` to the batch's end, borrowed directly from the map without
    /// copying or allocating.
    pub fn batch_column(
        &self,
        index: usize,
        batch: usize,
        skip: usize,
    ) -> Result<BatchSlice, ReadError> {
        self.column_index(index)?;
        let found = self.batches.get(batch).ok_or_else(|| {
            error(format!(
                "the plot has {} record batches, and batch {batch} was asked for",
                self.batches.len()
            ))
        })?;
        if skip > found.rows {
            return Err(error(format!(
                "record batch {batch} has {} rows, and rows from {skip} were asked for",
                found.rows
            )));
        }
        let count = found.rows - skip;
        let bytes = self.buffer.as_slice();
        let byte_start = found.column_body_offset(bytes, index) + skip * 8;
        let slice = self.buffer.slice_with_length(byte_start, count * 8);
        Ok(BatchSlice(ScalarBuffer::<f64>::new(slice, 0, count)))
    }

    /// The position of the first vector named `name`, its label.
    pub fn first(&self, name: &str) -> Option<usize> {
        self.vectors.iter().position(|vector| vector.name == name)
    }

    /// The position of the last vector named `name`, its label.
    pub fn last(&self, name: &str) -> Option<usize> {
        self.vectors.iter().rposition(|vector| vector.name == name)
    }

    /// The position of the first vector of `vector`'s name, kind and unit.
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

    /// The values of the file's column at `index` from the point `row` to
    /// the plot's end, none where `row` is its points: the slices of the
    /// record batches that hold them, the first from `row`, each batch
    /// before it left undecoded.
    pub fn column_from(&self, index: usize, row: usize) -> Result<Series, ReadError> {
        self.column_index(index)?;
        self.decoded_from(&[index], row)?
            .into_iter()
            .next()
            .ok_or_else(|| error("a column decoded empty"))
    }

    /// The value of the file's column at `index` at the point `row`, read
    /// directly from the record batch that holds it.
    pub fn value(&self, index: usize, row: usize) -> Result<f64, ReadError> {
        self.column_index(index)?;
        if row >= self.points {
            return Err(error(format!(
                "the plot has {} points, and point {row} was asked for",
                self.points
            )));
        }
        let at = self
            .batches
            .partition_point(|batch| batch.start_row + batch.rows <= row);
        let batch = self
            .batches
            .get(at)
            .ok_or_else(|| error(format!("no record batch holds point {row}")))?;
        let bytes = self.buffer.as_slice();
        let offset = batch.column_body_offset(bytes, index) + (row - batch.start_row) * 8;
        Ok(le_f64(bytes, offset))
    }

    /// The values of the file's columns at `indices` at each of the points
    /// `rows`, by column and then by point, in their orders, read directly
    /// from the record batches that hold them.
    pub fn values(&self, indices: &[usize], rows: &[usize]) -> Result<Vec<Vec<f64>>, ReadError> {
        for &index in indices {
            self.column_index(index)?;
        }
        if let Some(&row) = rows.iter().find(|&&row| row >= self.points) {
            return Err(error(format!(
                "the plot has {} points, and point {row} was asked for",
                self.points
            )));
        }
        if indices.is_empty() || rows.is_empty() {
            return Ok(vec![vec![0.0; rows.len()]; indices.len()]);
        }
        let bytes = self.buffer.as_slice();
        let locations: Vec<(&Batch, usize)> = rows
            .iter()
            .map(|&row| {
                let at = self
                    .batches
                    .partition_point(|batch| batch.start_row + batch.rows <= row);
                let batch = self
                    .batches
                    .get(at)
                    .ok_or_else(|| error(format!("no record batch holds point {row}")))?;
                Ok((batch, (row - batch.start_row) * 8))
            })
            .collect::<Result<_, ReadError>>()?;
        let mut found = Vec::with_capacity(indices.len());
        for &index in indices {
            let mut column = Vec::with_capacity(rows.len());
            for &(batch, within) in &locations {
                let offset = batch.column_body_offset(bytes, index) + within;
                column.push(le_f64(bytes, offset));
            }
            found.push(column);
        }
        Ok(found)
    }

    /// `index`, where the file has a column of it.
    fn column_index(&self, index: usize) -> Result<(), ReadError> {
        if index >= self.columns.len() {
            return Err(error(format!(
                "the file has {} columns, and column {index} was asked for",
                self.columns.len()
            )));
        }
        Ok(())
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

    /// The series of the columns at `indices`, sliced directly from the map
    /// using the buffer offsets verified when the file opened, so that nothing
    /// is copied.
    fn decoded(&self, indices: &[usize]) -> Result<Vec<Series>, ReadError> {
        self.decoded_from(indices, 0)
    }

    /// The series of the columns at `indices` from the point `row` on, as
    /// `decoded` gives them whole: of `row` 0, every batch; of a later one,
    /// the batches that hold a point from it on, the first slice from it.
    fn decoded_from(&self, indices: &[usize], row: usize) -> Result<Vec<Series>, ReadError> {
        for &index in indices {
            self.column_index(index)?;
        }
        if row > self.points {
            return Err(error(format!(
                "the plot has {} points, and the points from {row} were asked for",
                self.points
            )));
        }
        let first = if row == 0 {
            0
        } else {
            self.batches
                .partition_point(|batch| batch.start_row + batch.rows <= row)
        };
        let remaining = &self.batches[first..];
        let bytes = self.buffer.as_slice();
        let mut series: Vec<Series> = indices
            .iter()
            .map(|_| Series {
                slices: Vec::with_capacity(remaining.len()),
            })
            .collect();
        for batch in remaining {
            let skip = row.saturating_sub(batch.start_row);
            let count = batch.rows - skip;
            let byte_len = count * 8;
            for (found, &index) in series.iter_mut().zip(indices) {
                let byte_start = batch.column_body_offset(bytes, index) + skip * 8;
                let slice = self.buffer.slice_with_length(byte_start, byte_len);
                found.slices.push(ScalarBuffer::<f64>::new(slice, 0, count));
            }
        }
        Ok(series)
    }
}

#[cfg(test)]
mod tests {
    use arrow_buffer::Buffer;

    use super::{Waveforms, total, verifier};

    #[test]
    fn the_verifiers_limits_are_proportional_to_a_flatbuffers_length() {
        let limits = verifier(1000);
        assert_eq!(limits.max_tables, 251);
        assert_eq!(limits.max_apparent_size, 4000);
        assert_eq!(
            limits.max_depth,
            flatbuffers::VerifierOptions::default().max_depth
        );
        assert_eq!(verifier(0).max_tables, 1);
        assert_eq!(verifier(usize::MAX).max_apparent_size, usize::MAX);
    }

    #[test]
    fn the_points_are_a_checked_sum() {
        assert_eq!(total([3, 4]), Ok(7));
        assert_eq!(total([]), Ok(0));
        assert!(total([usize::MAX, 1]).is_err_and(|e| e.0.contains("more than any file")));
    }

    #[test]
    fn a_misaligned_buffer_is_refused() {
        let bytes = Buffer::from_vec(vec![0u8; 128]).slice(1);
        let err = Waveforms::checked(bytes).expect_err("misaligned buffer");
        assert!(err.0.contains("not aligned"), "{err}");
    }
}
