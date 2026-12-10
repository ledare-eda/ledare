// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The table writer's files, read back by arrow-rs's own reader: each kind
//! of column, its nulls, the schema's and the fields' metadata, a table of
//! no rows, and the alignment of its messages.

use std::io::Cursor;

use arrow_array::{Array, Float64Array, Int64Array, StringArray};
use arrow_ipc::reader::FileReader;
use arrow_schema::DataType;
use waveforms_table::{ALIGNMENT, Column, Table, Values, write_table};

fn table(rows: usize) -> Table {
    Table {
        metadata: vec![
            (
                "ledare.look.block".to_string(),
                "//blocks/strongarm".to_string(),
            ),
            ("ledare.look.pdk".to_string(), "gf180mcuD".to_string()),
        ],
        columns: vec![
            Column::new(
                "call",
                Values::Strings(
                    (0..rows)
                        .map(|row| (row != 1).then(|| format!("t/{row}/m/0")))
                        .collect(),
                ),
            ),
            Column::new(
                "temperature",
                Values::Numbers(
                    (0..rows)
                        .map(|row| (row != 2).then_some(row as f64 - 0.5))
                        .collect(),
                ),
            )
            .with("ledare.waveforms.unit", "degC"),
            Column::new(
                "seed",
                Values::Integers(
                    (0..rows)
                        .map(|row| (row != 0).then_some(row as i64))
                        .collect(),
                ),
            ),
        ],
    }
}

#[test]
fn each_kind_of_column_reads_back_with_its_nulls_and_metadata() {
    let written = write_table(&table(4), Vec::new()).unwrap();
    // Its schema's message starts after the magic padded to the alignment.
    assert_eq!(&written[6..ALIGNMENT], &[0u8; ALIGNMENT - 6][..]);
    let reader = FileReader::try_new(Cursor::new(written), None).unwrap();
    let schema = reader.schema();
    assert_eq!(schema.metadata()["ledare.look.pdk"], "gf180mcuD");
    let kinds: Vec<(&str, &DataType, bool)> = schema
        .fields()
        .iter()
        .map(|field| {
            (
                field.name().as_str(),
                field.data_type(),
                field.is_nullable(),
            )
        })
        .collect();
    assert_eq!(
        kinds,
        [
            ("call", &DataType::Utf8, true),
            ("temperature", &DataType::Float64, true),
            ("seed", &DataType::Int64, true),
        ]
    );
    assert_eq!(schema.field(1).metadata()["ledare.waveforms.unit"], "degC");
    let batches: Vec<_> = reader.map(Result::unwrap).collect();
    assert_eq!(batches.len(), 1);
    let batch = &batches[0];
    let calls = batch
        .column(0)
        .as_any()
        .downcast_ref::<StringArray>()
        .unwrap();
    assert_eq!(calls.value(0), "t/0/m/0");
    assert!(calls.is_null(1));
    let temperatures = batch
        .column(1)
        .as_any()
        .downcast_ref::<Float64Array>()
        .unwrap();
    assert_eq!(temperatures.value(3), 2.5);
    assert!(temperatures.is_null(2));
    let seeds = batch
        .column(2)
        .as_any()
        .downcast_ref::<Int64Array>()
        .unwrap();
    assert!(seeds.is_null(0));
    assert_eq!(seeds.value(3), 3);
}

#[test]
fn a_table_of_no_rows_has_its_schema_and_no_batch() {
    let written = write_table(&table(0), Vec::new()).unwrap();
    let reader = FileReader::try_new(Cursor::new(written), None).unwrap();
    assert_eq!(reader.schema().fields().len(), 3);
    assert_eq!(reader.count(), 0);
}

#[test]
fn the_same_table_is_the_same_bytes() {
    assert_eq!(
        write_table(&table(5), Vec::new()).unwrap(),
        write_table(&table(5), Vec::new()).unwrap()
    );
}
