// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes a table of strings, numbers and nulls as an Arrow IPC file: the
//! look's tables of calls, figures and plots (proposals/done/looks.md, "The
//! tables"; decisions/netlists_and_simulation.md, "A simulated series is an
//! Arrow IPC file, ...").
//!
//! The crate `waveforms_table`, a third crate of the plots' package beside
//! `waveforms_write` and `waveforms_read`: a plot is written by the first,
//! and a table of other kinds of column by this one, which the solver's
//! kernel doesn't link, so that an edit of it reruns no simulation. Its
//! interface is a table, its columns and their values, and names no Arrow
//! type. A column is utf8, float64 or int64, each nullable; its metadata and
//! the table's are the caller's. The file is written as a plot's is, its
//! buffers and messages aligned to 64 bytes, without compression, in one
//! record batch, as a table of calls is small beside a plot.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::{BufWriter, Write};
use std::sync::Arc;

use arrow_array::{ArrayRef, Float64Array, Int64Array, RecordBatch, StringArray};
use arrow_ipc::MetadataVersion;
use arrow_ipc::writer::{FileWriter, IpcWriteOptions};
use arrow_schema::{DataType, Field, Schema};

/// The alignment of every buffer and message, in bytes, as a plot's.
pub const ALIGNMENT: usize = 64;

/// Why a table can't be written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriteError(pub String);

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for WriteError {}

/// A column's values, one for each row, none where the row has no value.
#[derive(Clone, Debug, PartialEq)]
pub enum Values {
    /// Text, utf8.
    Strings(Vec<Option<String>>),
    /// Numbers, float64: a quantity's in the unit that the column's metadata
    /// states.
    Numbers(Vec<Option<f64>>),
    /// Whole numbers, int64: a stage, a place, a count.
    Integers(Vec<Option<i64>>),
}

impl Values {
    /// Its number of rows.
    pub fn len(&self) -> usize {
        match self {
            Values::Strings(values) => values.len(),
            Values::Numbers(values) => values.len(),
            Values::Integers(values) => values.len(),
        }
    }

    /// Whether it has no rows.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// A column of a table: its name, its values and its metadata.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub name: String,
    pub values: Values,
    /// Its field's metadata, `ledare.waveforms.unit` of a quantity's column.
    pub metadata: Vec<(String, String)>,
}

impl Column {
    /// A column of `values` named `name`, with no metadata.
    pub fn new(name: &str, values: Values) -> Column {
        Column {
            name: name.to_string(),
            values,
            metadata: Vec::new(),
        }
    }

    /// The column with `key` set to `value` in its metadata.
    pub fn with(mut self, key: &str, value: &str) -> Column {
        self.metadata.push((key.to_string(), value.to_string()));
        self
    }
}

/// A table: its columns, each of the same number of rows, and its schema's
/// metadata.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub metadata: Vec<(String, String)>,
    pub columns: Vec<Column>,
}

impl Table {
    /// Its number of rows, its first column's; none of a table of no
    /// columns.
    pub fn rows(&self) -> usize {
        self.columns.first().map_or(0, |column| column.values.len())
    }
}

/// `pairs` as a field's or a schema's metadata, each key once, which the
/// file holds in its keys' order.
fn metadata(pairs: &[(String, String)], of: &str) -> Result<BTreeMap<String, String>, WriteError> {
    let mut found = BTreeMap::new();
    for (key, value) in pairs {
        if found.insert(key.clone(), value.clone()).is_some() {
            return Err(WriteError(format!(
                "{of} states the metadata {key:?} twice"
            )));
        }
    }
    Ok(found)
}

/// Writes `table` to `output` as an Arrow IPC file, and gives `output`
/// back: its columns' fields, nullable, in their order, its schema's
/// metadata and each field's, and its rows in one record batch, none of a
/// table of no rows. Refused: a table of no columns, two columns of one
/// name, a metadata key given twice, and columns of different lengths.
pub fn write_table<W: Write>(table: &Table, output: W) -> Result<W, WriteError> {
    if table.columns.is_empty() {
        return Err(WriteError("a table of no columns".to_string()));
    }
    let mut names = BTreeSet::new();
    let rows = table.rows();
    let mut fields = Vec::with_capacity(table.columns.len());
    let mut arrays: Vec<ArrayRef> = Vec::with_capacity(table.columns.len());
    for column in &table.columns {
        if !names.insert(column.name.as_str()) {
            return Err(WriteError(format!(
                "the table has two columns named {:?}",
                column.name
            )));
        }
        if column.values.len() != rows {
            return Err(WriteError(format!(
                "column {:?} has {} rows, where the first has {rows}",
                column.name,
                column.values.len()
            )));
        }
        let (kind, array): (DataType, ArrayRef) = match &column.values {
            Values::Strings(values) => (
                DataType::Utf8,
                Arc::new(values.iter().map(Option::as_deref).collect::<StringArray>()),
            ),
            Values::Numbers(values) => (
                DataType::Float64,
                Arc::new(values.iter().copied().collect::<Float64Array>()),
            ),
            Values::Integers(values) => (
                DataType::Int64,
                Arc::new(values.iter().copied().collect::<Int64Array>()),
            ),
        };
        fields.push(Field::new(&column.name, kind, true).with_metadata(metadata(
            &column.metadata,
            &format!("column {:?}", column.name),
        )?));
        arrays.push(array);
    }
    let schema =
        Arc::new(Schema::new(fields).with_metadata(metadata(&table.metadata, "the table")?));
    let options = IpcWriteOptions::try_new(ALIGNMENT, false, MetadataVersion::V5)
        .map_err(|error| WriteError(format!("the writer's options: {error}")))?;
    let mut file = FileWriter::try_new_with_options(BufWriter::new(output), &schema, options)
        .map_err(|error| WriteError(format!("writing the table's schema: {error}")))?;
    if rows > 0 {
        let batch = RecordBatch::try_new(schema.clone(), arrays)
            .map_err(|error| WriteError(format!("a record batch: {error}")))?;
        file.write(&batch)
            .map_err(|error| WriteError(format!("writing the table's rows: {error}")))?;
    }
    let buffered = file
        .into_inner()
        .map_err(|error| WriteError(format!("writing the footer: {error}")))?;
    buffered
        .into_inner()
        .map_err(|error| WriteError(format!("flushing the file: {}", error.error())))
}

#[cfg(test)]
mod tests {
    use super::{Column, Table, Values, write_table};

    #[test]
    fn a_table_of_no_columns_columns_of_one_name_or_of_two_lengths_is_refused() {
        let empty = Table::default();
        assert!(write_table(&empty, Vec::new()).is_err());
        let twice = Table {
            metadata: Vec::new(),
            columns: vec![
                Column::new("a", Values::Integers(vec![Some(1)])),
                Column::new("a", Values::Integers(vec![Some(2)])),
            ],
        };
        assert!(
            write_table(&twice, Vec::new())
                .unwrap_err()
                .0
                .contains("two columns named \"a\"")
        );
        let lengths = Table {
            metadata: Vec::new(),
            columns: vec![
                Column::new("a", Values::Integers(vec![Some(1)])),
                Column::new("b", Values::Numbers(vec![Some(2.0), None])),
            ],
        };
        assert!(
            write_table(&lengths, Vec::new())
                .unwrap_err()
                .0
                .contains("2 rows")
        );
        let keys = Table {
            metadata: vec![
                ("k".to_string(), "1".to_string()),
                ("k".to_string(), "2".to_string()),
            ],
            columns: vec![Column::new("a", Values::Strings(vec![None]))],
        };
        assert!(
            write_table(&keys, Vec::new())
                .unwrap_err()
                .0
                .contains("twice")
        );
    }
}
