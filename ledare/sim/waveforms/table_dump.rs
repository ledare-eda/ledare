// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Prints an Arrow IPC table that `waveforms_table` writes, for the tests
//! that read a look's tables without PyArrow (proposals/done/looks.md, step 4):
//!
//! ```text
//! table_dump <file.arrow>
//! metadata <key> <value>
//! column <name> <utf8|float64|int64> [<key>=<value> ...]
//! row <value>\t<value>...
//! ```
//!
//! the schema's metadata, sorted by key; then each column in its order, its
//! field's metadata sorted by key; then each row, its values in the columns'
//! order, separated by tabs: a string quoted as Rust's `{:?}` writes it, a
//! number as Rust writes a float64 or an int64 in full, a null `null`.

use std::fs::File;
use std::process::ExitCode;

use arrow_array::{Array, Float64Array, Int64Array, StringArray};
use arrow_ipc::reader::FileReader;
use arrow_schema::DataType;

fn dumped(path: &str) -> Result<String, String> {
    let file = File::open(path).map_err(|error| format!("{path}: {error}"))?;
    let reader = FileReader::try_new(file, None).map_err(|error| format!("{path}: {error}"))?;
    let schema = reader.schema();
    let mut out = String::new();
    let mut keys: Vec<(&String, &String)> = schema.metadata().iter().collect();
    keys.sort();
    for (key, value) in keys {
        out.push_str(&format!("metadata {key} {value}\n"));
    }
    for field in schema.fields() {
        let kind = match field.data_type() {
            DataType::Utf8 => "utf8",
            DataType::Float64 => "float64",
            DataType::Int64 => "int64",
            other => return Err(format!("{path}: a column of {other}")),
        };
        let mut metadata: Vec<String> = field
            .metadata()
            .iter()
            .map(|(key, value)| format!(" {key}={value}"))
            .collect();
        metadata.sort();
        out.push_str(&format!(
            "column {} {kind}{}\n",
            field.name(),
            metadata.concat()
        ));
    }
    for batch in reader {
        let batch = batch.map_err(|error| format!("{path}: {error}"))?;
        for row in 0..batch.num_rows() {
            let mut cells = Vec::with_capacity(batch.num_columns());
            for column in batch.columns() {
                if column.is_null(row) {
                    cells.push("null".to_string());
                } else if let Some(found) = column.as_any().downcast_ref::<StringArray>() {
                    cells.push(format!("{:?}", found.value(row)));
                } else if let Some(found) = column.as_any().downcast_ref::<Float64Array>() {
                    cells.push(format!("{:?}", found.value(row)));
                } else if let Some(found) = column.as_any().downcast_ref::<Int64Array>() {
                    cells.push(found.value(row).to_string());
                } else {
                    return Err(format!("{path}: a column of another kind"));
                }
            }
            out.push_str(&format!("row {}\n", cells.join("\t")));
        }
    }
    Ok(out)
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [path] = arguments.as_slice() else {
        eprintln!("usage: table_dump <file.arrow>");
        return ExitCode::FAILURE;
    };
    match dumped(path) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
