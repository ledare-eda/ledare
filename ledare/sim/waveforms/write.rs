// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes a simulated plot as an Arrow IPC file: one float64 column for each
//! vector, two, its real and its imaginary parts, for each vector of a
//! complex plot, without nulls, compression or dictionaries, its buffers
//! aligned to 64 bytes, and its points in record batches of 8 MiB of values
//! (decisions/netlists_and_simulation.md, "A simulated series is an Arrow
//! IPC file, ...").
//!
//! The crate `waveforms_write`, which the solver's kernel is to link: it
//! names no reader, no map and no decoder, so that an edit of the reader
//! (`waveforms_read`) reruns no simulation. No other crate of Ledare names an
//! Arrow type; this one's interface is a plot, its vectors and its values,
//! and the keys that its caller adds to its schema's metadata, the mark of
//! a plot of an analysis that failed among them ([`FAILED_KEY`]).

use std::fmt;
use std::io::{BufWriter, ErrorKind, Read, Write};
use std::sync::Arc;

use arrow_array::{ArrayRef, Float64Array, RecordBatch};
use arrow_ipc::MetadataVersion;
use arrow_ipc::writer::{FileWriter, IpcWriteOptions};
use arrow_schema::{DataType, Field, Metadata, Schema, SchemaRef};

/// The format's version, which a file's schema states under
/// [`VERSION_KEY`] and which the reader requires: 3, whose plots and vectors
/// are named in Ledare's words, a plot by its role and a vector by its
/// label, kind and unit, a label's path's parts joined by `/`
/// (proposals/done/names_and_terminals.md, "Vector labels"), where 2's were
/// joined by `.` and 1's names were ngspice's
/// (proposals/done/pdk_packages.md, "Version 2, a cutover").
pub const VERSION: &str = "3";

/// The schema's metadata key of the format's version.
pub const VERSION_KEY: &str = "ledare.waveforms.version";

/// The schema's metadata key of the plot's name, its role: `tran`.
pub const PLOT_KEY: &str = "ledare.waveforms.plot";

/// The schema's metadata key of the mark of a plot of an analysis that
/// failed, as its session records it (proposals/looks.md, "What the solve
/// program writes"): what became of the analysis, `aborted` ([`ABORTED`]) or
/// `failed after` ([`FAILED_AFTER`]). Such a plot holds the rows that
/// ngspice wrote of its analysis, or none; the reader refuses it unless its
/// caller asks for it (`waveforms_read::Waveforms::open_file_as_stored`).
pub const FAILED_KEY: &str = "ledare.waveforms.failed";

/// The marks of a plot of an analysis that failed ([`FAILED_KEY`]): that
/// ngspice aborted it, or that it followed an analysis that ngspice aborted
/// in the same reading of the circuit.
pub const ABORTED: &str = "aborted";
pub const FAILED_AFTER: &str = "failed after";

/// A field's metadata key of its vector's name, its label: `v(DUT/X1/mid)`.
pub const NAME_KEY: &str = "ledare.waveforms.name";

/// A field's metadata key of its vector's kind, Ledare's: `voltage`.
pub const KIND_KEY: &str = "ledare.waveforms.kind";

/// A field's metadata key of its vector's unit, its kind's of Ledare's
/// registry (`ledare/quantity`): `V`.
pub const UNIT_KEY: &str = "ledare.waveforms.unit";

/// A field's metadata key of the part of a complex vector that it holds,
/// `real` or `imaginary`; a real plot's fields have none.
pub const PART_KEY: &str = "ledare.waveforms.part";

/// The values that a record batch holds, every batch but the last: 8 MiB,
/// which the prototype of proposals/done/arrow_waveforms.md chose (the writer
/// holds two batches, about 20 MiB for a plot of 810 vectors; the metadata
/// of a batch, 48 bytes a column, is 0.5% of the file).
pub const BATCH_BYTES: usize = 8 << 20;

/// The alignment of every buffer and message, in bytes.
pub const ALIGNMENT: usize = 64;

/// Why a plot can't be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriteError(pub String);

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for WriteError {}

/// The part of a complex vector that a column holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Real,
    Imaginary,
}

impl Part {
    /// The part's word in a field's metadata.
    pub fn as_str(self) -> &'static str {
        match self {
            Part::Real => "real",
            Part::Imaginary => "imaginary",
        }
    }

    /// The part that `word` names in a field's metadata, if any.
    pub fn parse(word: &str) -> Option<Part> {
        match word {
            "real" => Some(Part::Real),
            "imaginary" => Some(Part::Imaginary),
            _ => None,
        }
    }
}

/// A vector of a plot: its name, its label `v(DUT/X1/mid)`, its kind,
/// `voltage`, and its unit, `V`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Vector {
    pub name: String,
    pub kind: String,
    pub unit: String,
}

/// A column of a plot's file: its vector's name, kind and unit, and, of a
/// complex plot, which part of the vector it holds.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Column {
    pub name: String,
    pub kind: String,
    pub unit: String,
    pub part: Option<Part>,
}

/// A plot: its name, its role, whether its values are complex, and its
/// vectors in ngspice's order, the first the sweep where it has one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plot {
    pub name: String,
    pub complex: bool,
    pub vectors: Vec<Vector>,
}

impl Plot {
    /// The float64 values of a point: one a vector, or two of a complex
    /// plot, its real part, then its imaginary part.
    pub fn width(&self) -> usize {
        self.vectors.len() * if self.complex { 2 } else { 1 }
    }

    /// The file's columns, in the order of a point's values.
    pub fn columns(&self) -> Vec<Column> {
        let parts: &[Option<Part>] = if self.complex {
            &[Some(Part::Real), Some(Part::Imaginary)]
        } else {
            &[None]
        };
        self.vectors
            .iter()
            .flat_map(|vector| {
                parts.iter().map(|&part| Column {
                    name: vector.name.clone(),
                    kind: vector.kind.clone(),
                    unit: vector.unit.clone(),
                    part,
                })
            })
            .collect()
    }
}

/// The rows of every record batch but the last, of a file of `columns`
/// columns: as many as [`BATCH_BYTES`] of values hold, rounded down to a
/// multiple of 8, so that every column's slice of a batch is a multiple of
/// 64 bytes and none is padded, and at least 8.
pub fn rows_per_batch(columns: usize) -> usize {
    // BATCH_BYTES / 8 / C is BATCH_BYTES / (8 C), rounded down alike, and
    // can't overflow for any C.
    (BATCH_BYTES / 8 / columns.max(1) / 8 * 8).max(8)
}

/// The writer's options, `IpcWriteOptions::try_new(64, false,
/// MetadataVersion::V5)`: buffers and messages aligned to [`ALIGNMENT`], the
/// current format, not the legacy one, and its metadata version 5; no
/// compression, which these options leave unset. They leave the handling of
/// dictionaries at the library's default, which no float64 column uses. A
/// change of them moves the files' bytes (pinned_bytes_test).
fn options() -> Result<IpcWriteOptions, WriteError> {
    IpcWriteOptions::try_new(ALIGNMENT, false, MetadataVersion::V5)
        .map_err(|error| WriteError(format!("the writer's options: {error}")))
}

/// The name of `column`'s field: the vector's name, its label, or of a
/// complex plot `real(<label>)` or `imag(<label>)`, as ngspice names the
/// parts in its expressions. A reader finds a vector by the field's metadata, not by
/// this name, which is for other tools; a name that a plot repeats repeats
/// a field's.
pub fn field_name(column: &Column) -> String {
    match column.part {
        None => column.name.clone(),
        Some(Part::Real) => format!("real({})", column.name),
        Some(Part::Imaginary) => format!("imag({})", column.name),
    }
}

/// The field of `column`: float64, never null, named by [`field_name`]; its
/// metadata the vector's name, kind and unit, and its part.
fn field(column: &Column) -> Field {
    let label = field_name(column);
    let mut metadata = vec![
        (NAME_KEY, column.name.as_str()),
        (KIND_KEY, column.kind.as_str()),
        (UNIT_KEY, column.unit.as_str()),
    ];
    if let Some(part) = column.part {
        metadata.push((PART_KEY, part.as_str()));
    }
    Field::new(label, DataType::Float64, false)
        .with_metadata(metadata.into_iter().collect::<Metadata>())
}

/// Keys that a caller adds to a plot's schema's metadata, beside the
/// format's own, each its key and its value: the mark of a plot of an
/// analysis that failed ([`FAILED_KEY`]), or a look's block and PDK. None
/// is the format's own key, [`VERSION_KEY`] or [`PLOT_KEY`], and none is
/// given twice.
pub type Keys<'a> = &'a [(&'a str, &'a str)];

/// The schema of `plot`'s file: its columns' fields, and its name and the
/// format's version in its metadata, and `keys` beside them; or why there is
/// none: a plot of no vectors, a key of the format's own or one given twice.
fn schema(plot: &Plot, keys: Keys<'_>) -> Result<SchemaRef, WriteError> {
    if plot.vectors.is_empty() {
        return Err(WriteError(format!(
            "the plot {:?} has no vectors",
            plot.name
        )));
    }
    let fields: Vec<Field> = plot.columns().iter().map(field).collect();
    let mut metadata: Metadata = [(VERSION_KEY, VERSION), (PLOT_KEY, plot.name.as_str())]
        .into_iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    for (key, value) in keys {
        if [VERSION_KEY, PLOT_KEY].contains(key) {
            return Err(WriteError(format!(
                "the plot {:?} is given the format's own key {key:?}",
                plot.name
            )));
        }
        if metadata
            .insert(key.to_string(), value.to_string())
            .is_some()
        {
            return Err(WriteError(format!(
                "the plot {:?} is given the key {key:?} twice",
                plot.name
            )));
        }
    }
    Ok(Arc::new(Schema::new(fields).with_metadata(metadata)))
}

/// An Arrow file of one plot being written, a record batch at a time.
struct Batches<W: Write> {
    schema: SchemaRef,
    file: FileWriter<BufWriter<W>>,
}

impl<W: Write> Batches<W> {
    /// Starts `plot`'s file on `output`: its magic and its schema, of
    /// `keys` beside the format's own.
    fn start(plot: &Plot, keys: Keys<'_>, output: W) -> Result<Self, WriteError> {
        let schema = schema(plot, keys)?;
        let file = FileWriter::try_new_with_options(BufWriter::new(output), &schema, options()?)
            .map_err(|error| WriteError(format!("writing the plot's schema: {error}")))?;
        Ok(Batches { schema, file })
    }

    /// Writes one record batch of `columns`, the file's columns' values at
    /// the same points, which it takes without copying.
    fn write(&mut self, columns: Vec<Vec<f64>>) -> Result<(), WriteError> {
        let arrays: Vec<ArrayRef> = columns
            .into_iter()
            .map(|values| Arc::new(Float64Array::from(values)) as ArrayRef)
            .collect();
        let batch = RecordBatch::try_new(self.schema.clone(), arrays)
            .map_err(|error| WriteError(format!("a record batch: {error}")))?;
        self.file
            .write(&batch)
            .map_err(|error| WriteError(format!("writing a record batch: {error}")))
    }

    /// Writes the footer, flushes, and gives the output back.
    fn finish(self) -> Result<W, WriteError> {
        let buffered = self
            .file
            .into_inner()
            .map_err(|error| WriteError(format!("writing the footer: {error}")))?;
        buffered
            .into_inner()
            .map_err(|error| WriteError(format!("flushing the file: {}", error.error())))
    }
}

/// Writes `plot`'s file to `output` from `input`, which holds `points` points
/// laid out as ngspice's binary raw plot holds them: for every point, one
/// little-endian float64 for each vector, or two, its real and its imaginary
/// part, of a complex plot. It reads a batch's points at a time, turns them
/// into columns and writes them as one record batch, so that it holds no
/// more than the batch that it reads and the batch that it writes. It reads
/// no more of `input` than the plot's values, and gives `output` back. A
/// plot of no points is its schema alone, no record batch.
pub fn write_points<R: Read, W: Write>(
    plot: &Plot,
    points: usize,
    input: R,
    output: W,
) -> Result<W, WriteError> {
    write_points_with(plot, &[], points, input, output)
}

/// Writes `plot`'s file as [`write_points`] does, its schema's metadata
/// holding `keys` beside the format's own ([`Keys`]).
pub fn write_points_with<R: Read, W: Write>(
    plot: &Plot,
    keys: Keys<'_>,
    points: usize,
    mut input: R,
    output: W,
) -> Result<W, WriteError> {
    let width = plot.width();
    let mut batches = Batches::start(plot, keys, output)?;
    let rows = rows_per_batch(width);
    let mut raw = vec![0u8; rows.min(points) * width * 8];
    let mut done = 0;
    while done < points {
        let count = rows.min(points - done);
        let bytes = &mut raw[..count * width * 8];
        input.read_exact(bytes).map_err(|error| {
            WriteError(if error.kind() == ErrorKind::UnexpectedEof {
                format!(
                    "the plot's values end within points {done} to {} of {points}",
                    done + count
                )
            } else {
                format!("reading the plot's values: {error}")
            })
        })?;
        let mut columns: Vec<Vec<f64>> = (0..width).map(|_| Vec::with_capacity(count)).collect();
        for point in bytes.chunks_exact(width * 8) {
            for (column, value) in columns.iter_mut().zip(point.chunks_exact(8)) {
                let mut word = [0u8; 8];
                word.copy_from_slice(value);
                column.push(f64::from_le_bytes(word));
            }
        }
        batches.write(columns)?;
        done += count;
    }
    batches.finish()
}

/// Writes `plot`'s file to `output` from its columns' values in memory, in
/// the order of [`Plot::columns`], all of one length, the plot's points, in
/// the record batches that [`write_points`] writes; and gives `output` back.
pub fn write_columns<W: Write>(
    plot: &Plot,
    columns: &[&[f64]],
    output: W,
) -> Result<W, WriteError> {
    write_columns_with(plot, &[], columns, output)
}

/// Writes `plot`'s file as [`write_columns`] does, its schema's metadata
/// holding `keys` beside the format's own ([`Keys`]).
pub fn write_columns_with<W: Write>(
    plot: &Plot,
    keys: Keys<'_>,
    columns: &[&[f64]],
    output: W,
) -> Result<W, WriteError> {
    let width = plot.width();
    if columns.len() != width {
        return Err(WriteError(format!(
            "the plot {:?} has {width} columns, and {} were given",
            plot.name,
            columns.len()
        )));
    }
    let points = columns.first().map_or(0, |values| values.len());
    if let Some(other) = columns.iter().position(|values| values.len() != points) {
        return Err(WriteError(format!(
            "column {other} holds {} points, where column 0 holds {points}",
            columns[other].len()
        )));
    }
    let mut batches = Batches::start(plot, keys, output)?;
    let rows = rows_per_batch(width);
    let mut done = 0;
    while done < points {
        let count = rows.min(points - done);
        batches.write(
            columns
                .iter()
                .map(|values| values[done..done + count].to_vec())
                .collect(),
        )?;
        done += count;
    }
    batches.finish()
}

#[cfg(test)]
mod tests {
    use super::{BATCH_BYTES, Column, Part, Plot, Vector, rows_per_batch};

    #[test]
    fn a_batch_is_8_mib_of_values_in_a_multiple_of_8_rows() {
        assert_eq!(rows_per_batch(1), BATCH_BYTES / 8);
        // 810 columns: 1,294 rows hold 8 MiB, of which a multiple of 8 is
        // 1,288.
        assert_eq!(rows_per_batch(810), 1288);
        assert_eq!(rows_per_batch(131_072), 8);
        // So wide that 8 MiB is fewer than 8 rows: 8 rows.
        assert_eq!(rows_per_batch(131_073), 8);
        assert_eq!(rows_per_batch(10_000_000), 8);
        assert_eq!(rows_per_batch(usize::MAX), 8);
        assert_eq!(rows_per_batch(0), BATCH_BYTES / 8);
    }

    #[test]
    fn a_complex_plot_has_two_columns_for_each_vector() {
        let plot = Plot {
            name: "ac".to_string(),
            complex: true,
            vectors: vec![
                Vector {
                    name: "frequency".to_string(),
                    kind: "frequency".to_string(),
                    unit: "Hz".to_string(),
                },
                Vector {
                    name: "v(out)".to_string(),
                    kind: "voltage".to_string(),
                    unit: "V".to_string(),
                },
            ],
        };
        assert_eq!(plot.width(), 4);
        let columns = plot.columns();
        assert_eq!(
            columns[2],
            Column {
                name: "v(out)".to_string(),
                kind: "voltage".to_string(),
                unit: "V".to_string(),
                part: Some(Part::Real),
            }
        );
        assert_eq!(columns[3].part, Some(Part::Imaginary));
        assert_eq!(Part::parse(Part::Imaginary.as_str()), Some(Part::Imaginary));
        assert_eq!(Part::parse("imag"), None);
    }
}
