// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The reader's lookups, its reading of a file that arrow-rs writes in
//! batches that the writer wouldn't, and its refusals of every file that the
//! writer doesn't write: written by arrow-rs with another type, with a null,
//! with dictionaries, another version or alignment, or a field named apart
//! from its metadata; forged, taken apart and written anew with one thing
//! changed (compressed, big-endian, without its schema's message or with one
//! that differs, a buffer aligned to 8 bytes, a buffer missing, more rows
//! than its values hold, a body whose length the message and the footer
//! disagree on, variadic buffer counts, two columns' buffers at one place
//! or overlapping, a batch that two footer entries name or that overlaps
//! another, the schema's message or the footer, bytes between the last batch
//! and the footer, a message's prefix that disagrees with the footer); and the writer's own file cut short at many places. Each
//! is refused when it is opened, with an error, never a fault, so that no
//! column of it, read alone, can be read. And the reader's guarantee itself,
//! over 8,000 forged files of a real plot and a complex one, of one field,
//! one footer entry or one byte changed: what `open` accepts reads whole,
//! and, where nothing that it changed could change a value, reads the valid
//! file's values.

use std::path::PathBuf;
use std::sync::Arc;

use arrow_array::{
    ArrayRef, DictionaryArray, Float32Array, Float64Array, RecordBatch, types::Int32Type,
};
use arrow_ipc as ipc;
use arrow_ipc::convert::try_fb_to_schema;
use arrow_ipc::writer::{FileWriter, IpcWriteOptions};
use arrow_ipc::{
    Block, BodyCompressionBuilder, BodyCompressionMethod, CompressionType, Endianness, FieldNode,
    MessageHeader, MetadataVersion, root_as_footer, root_as_message,
};
use arrow_schema::{DataType, Field, Metadata, Schema};
use flatbuffers::{FlatBufferBuilder, WIPOffset};
use waveforms_read::{ReadError, Values, Waveforms};
use waveforms_write::{
    KIND_KEY, NAME_KEY, PLOT_KEY, Plot, UNIT_KEY, VERSION, VERSION_KEY, Vector, write_points,
};

/// A path for a test's file, in the test's temporary directory.
fn scratch(name: &str) -> PathBuf {
    let directory = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    directory.join(name)
}

/// The reader's reading of `bytes`, saved as `name`.
fn read(name: &str, bytes: &[u8]) -> Result<Waveforms, ReadError> {
    let path = scratch(name);
    std::fs::write(&path, bytes).expect("saved");
    // SAFETY: the file is this test's own, in its temporary directory, and
    // nothing modifies or truncates it; removing it below unlinks its name,
    // which leaves the mapped file as it is.
    let read = unsafe { Waveforms::open(&path) };
    std::fs::remove_file(&path).expect("removed");
    read
}

/// The reader's error of `bytes`, which it must refuse.
fn refused(name: &str, bytes: &[u8]) -> String {
    match read(name, bytes) {
        Ok(file) => panic!("{name} was read: {file:?}"),
        Err(error) => {
            assert!(!error.is_machine(), "{name}: {error} is the data's");
            error.0
        }
    }
}

/// A small plot of three points: `time`, then `names`' voltages.
fn small(names: &[&str]) -> (Plot, Vec<u8>) {
    plot_file(false, names, 0.0)
}

/// A plot of three points, real or complex, of `time` (or `frequency`) and
/// `names`' voltages, each value its column, its point and `base`, so that
/// two files of other bases hold other values.
fn plot_file(complex: bool, names: &[&str], base: f64) -> (Plot, Vec<u8>) {
    let (sweep, unit) = if complex {
        ("frequency", "Hz")
    } else {
        ("time", "s")
    };
    let mut vectors = vec![Vector {
        name: sweep.to_string(),
        kind: sweep.to_string(),
        unit: unit.to_string(),
    }];
    vectors.extend(names.iter().map(|name| Vector {
        name: name.to_string(),
        kind: "voltage".to_string(),
        unit: "V".to_string(),
    }));
    let plot = Plot {
        name: if complex {
            "AC Analysis"
        } else {
            "Transient Analysis"
        }
        .to_string(),
        complex,
        vectors,
    };
    let mut raw = Vec::new();
    for point in 0..3 {
        for column in 0..plot.width() {
            raw.extend_from_slice(&((column * 10 + point) as f64 + base).to_le_bytes());
        }
    }
    let bytes = write_points(&plot, 3, &raw[..], Vec::new()).expect("written");
    (plot, bytes)
}

/// A file that arrow-rs writes of one column, `array`, of `field`, with the
/// format's metadata, written with `options`.
fn arrow_file(field: Field, array: ArrayRef, version: &str, options: IpcWriteOptions) -> Vec<u8> {
    let field = field.with_metadata(
        [(NAME_KEY, "v(a)"), (KIND_KEY, "voltage"), (UNIT_KEY, "V")]
            .into_iter()
            .collect::<Metadata>(),
    );
    let schema = Arc::new(
        Schema::new(vec![field]).with_metadata(
            [(VERSION_KEY, version), (PLOT_KEY, "Transient Analysis")]
                .into_iter()
                .collect::<Metadata>(),
        ),
    );
    let batch = RecordBatch::try_new(schema.clone(), vec![array]).expect("a batch");
    let mut writer =
        FileWriter::try_new_with_options(Vec::new(), &schema, options).expect("writer");
    // Two batches of the same short rows, the first of which the writer
    // would have made a whole batch's.
    writer.write(&batch).expect("written");
    writer.write(&batch).expect("written");
    writer.into_inner().expect("finished")
}

/// The writer's options.
fn options() -> IpcWriteOptions {
    IpcWriteOptions::try_new(64, false, MetadataVersion::V5).expect("options")
}

/// A float64 column of `values`, never null.
fn doubles(values: &[f64]) -> (Field, ArrayRef) {
    (
        Field::new("v(a)", DataType::Float64, false),
        Arc::new(Float64Array::from(values.to_vec())),
    )
}

#[test]
fn a_vector_is_found_by_position_metadata_or_name() {
    let (plot, bytes) = small(&["v(a)", "v(b)", "v(a)"]);
    let file = read("lookups.arrow", &bytes).expect("read");
    assert_eq!(file.plot(), "Transient Analysis");
    assert!(!file.complex());
    assert_eq!(file.vectors(), &plot.vectors[..]);
    assert_eq!(file.first("v(a)"), Some(1));
    assert_eq!(file.last("v(a)"), Some(3));
    assert_eq!(file.first("v(b)"), file.last("v(b)"));
    assert_eq!(file.first("V(A)"), None);
    assert_eq!(file.find(&plot.vectors[3]), Some(1));
    let other = Vector {
        name: "v(a)".to_string(),
        kind: "current".to_string(),
        unit: "A".to_string(),
    };
    assert_eq!(file.find(&other), None);
    let Values::Real(series) = file.vector(3).expect("vector 3") else {
        panic!("a real vector read as complex");
    };
    assert!(file.borrows(&series));
    assert_eq!(series.to_vec(), vec![30.0, 31.0, 32.0]);
    assert!(file.vector(4).is_err_and(|e| e.0.contains("has 4 vectors")));
    assert!(file.column(4).is_err_and(|e| e.0.contains("has 4 columns")));
}

#[test]
fn a_column_of_another_type_is_refused() {
    let file = arrow_file(
        Field::new("v(a)", DataType::Float32, false),
        Arc::new(Float32Array::from(vec![1.0f32, 2.0])),
        VERSION,
        options(),
    );
    let error = refused("float32.arrow", &file);
    assert!(
        error.contains("is Float32, where every column is float64"),
        "{error}"
    );
}

#[test]
fn a_column_with_a_null_is_refused() {
    let file = arrow_file(
        Field::new("v(a)", DataType::Float64, true),
        Arc::new(Float64Array::from(vec![Some(1.0), None])),
        VERSION,
        options(),
    );
    let error = refused("null.arrow", &file);
    assert!(error.contains("may hold nulls"), "{error}");
}

#[test]
fn a_dictionary_is_refused() {
    let values = Arc::new(Float64Array::from(vec![1.0, 2.0]));
    let array: DictionaryArray<Int32Type> =
        DictionaryArray::try_new(vec![0, 1, 0].into(), values).expect("a dictionary");
    let file = arrow_file(
        Field::new(
            "v(a)",
            DataType::Dictionary(Box::new(DataType::Int32), Box::new(DataType::Float64)),
            false,
        ),
        Arc::new(array),
        VERSION,
        options(),
    );
    let error = refused("dictionary.arrow", &file);
    assert_eq!(error, "the file has dictionaries, where it has none");
}

#[test]
fn another_version_is_refused() {
    let (field, array) = doubles(&[1.0, 2.0]);
    // Version 1, whose names were ngspice's, and version 2, whose labels
    // joined their paths' parts by `.`, are other versions.
    for former in ["1", "2"] {
        let file = arrow_file(field.clone(), array.clone(), former, options());
        let error = refused("version.arrow", &file);
        assert_eq!(
            error,
            format!(
                "the file is of the format's version Some({former:?}), where this reader reads \"3\""
            ),
        );
    }
    let v4 = IpcWriteOptions::try_new(64, false, MetadataVersion::V4).expect("V4");
    let error = refused("v4.arrow", &arrow_file(field, array, VERSION, v4));
    assert!(error.contains("version V4, where it is V5"), "{error}");
}

#[test]
fn a_misaligned_file_is_refused() {
    // Three values, 24 bytes, padded to 8, not to 64.
    let (field, array) = doubles(&[1.0, 2.0, 3.0]);
    let eight = IpcWriteOptions::try_new(8, false, MetadataVersion::V5).expect("8");
    let error = refused("aligned8.arrow", &arrow_file(field, array, VERSION, eight));
    assert_eq!(
        error,
        "the file's magic isn't padded with zeros to 64 bytes, the format's alignment"
    );
}

#[test]
fn a_field_named_apart_from_its_metadata_is_refused() {
    let (_, array) = doubles(&[1.0]);
    let field = Field::new("v(b)", DataType::Float64, false);
    let error = refused("named.arrow", &arrow_file(field, array, VERSION, options()));
    assert_eq!(
        error,
        "column 0 is named \"v(b)\", where its metadata names it \"v(a)\""
    );
}

#[test]
fn a_file_of_arrow_rs_with_the_writers_options_is_read() {
    // The refusals above are of what differs, not of arrow-rs's own files:
    // two batches of three rows, which the writer, whose batches but the
    // last are 8 MiB, wouldn't write, read as they are.
    let (field, array) = doubles(&[1.0, -0.0, 3.0]);
    let file = read("own.arrow", &arrow_file(field, array, VERSION, options())).expect("read");
    assert_eq!(file.batch_rows(), vec![3, 3]);
    assert_eq!(file.points(), 6);
    let Values::Real(series) = file.vector(0).expect("vector 0") else {
        panic!("real");
    };
    assert_eq!(series.slices().count(), 2);
    assert_eq!(
        series
            .to_vec()
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        [1.0f64, -0.0, 3.0, 1.0, -0.0, 3.0]
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>()
    );
}

/// A column from a point on, and one value, of a file of two batches: the
/// batches that hold them alone, borrowed from the map, the first slice from
/// the point; none from the plot's points; and what is past them refused.
#[test]
fn a_column_from_a_point_and_a_value_read_the_batches_that_hold_them() {
    let values = [1.0, -0.0, 3.0];
    let (field, array) = doubles(&values);
    let file = read("from.arrow", &arrow_file(field, array, VERSION, options())).expect("read");
    let whole: Vec<u64> = values.iter().chain(&values).map(|v| v.to_bits()).collect();
    for row in 0..=6 {
        let series = file.column_from(0, row).expect("the column from the point");
        assert!(file.borrows(&series), "from {row}");
        let bits: Vec<u64> = series.to_vec().iter().map(|v| v.to_bits()).collect();
        assert_eq!(bits, whole[row..], "from {row}");
        let slices: Vec<usize> = series.slices().map(<[f64]>::len).collect();
        let expected: &[usize] = match row {
            0 => &[3, 3],
            1 | 2 => &[3 - row, 3],
            6 => &[],
            _ => &[6 - row],
        };
        assert_eq!(slices, expected, "from {row}");
    }
    for (row, bits) in whole.iter().enumerate() {
        let found = file.value(0, row).expect("a value");
        assert_eq!(found.to_bits(), *bits, "at {row}");
    }
    assert!(
        file.value(0, 6)
            .is_err_and(|e| e.0.contains("has 6 points"))
    );
    assert!(
        file.column_from(0, 7)
            .is_err_and(|e| e.0.contains("has 6 points"))
    );
    assert!(
        file.value(1, 0)
            .is_err_and(|e| e.0.contains("has 1 columns"))
    );
    assert!(
        file.column_from(1, 0)
            .is_err_and(|e| e.0.contains("has 1 columns"))
    );
}

/// The little-endian i32 of `bytes` at `at`.
/// Several columns' values at several points, in the orders asked, a
/// column asked twice given twice, across the batches that hold them: each
/// the value that `value` reads; and a point or a column past the plot's
/// refused.
#[test]
fn columns_values_at_points_are_their_values() {
    let mut names = vec!["time".to_string()];
    names.extend((1..4096).map(|c| format!("v(n{c})")));
    let plot = Plot {
        name: "Transient Analysis".to_string(),
        complex: false,
        vectors: names
            .iter()
            .map(|name| Vector {
                name: name.clone(),
                kind: "voltage".to_string(),
                unit: "V".to_string(),
            })
            .collect(),
    };
    // 4,096 columns, so 256 rows a batch: 600 points are three batches.
    let mut raw = Vec::new();
    for point in 0..600 {
        for column in 0..4096 {
            raw.extend_from_slice(&((column * 1000 + point) as f64).to_le_bytes());
        }
    }
    let bytes = write_points(&plot, 600, &raw[..], Vec::new()).expect("written");
    let file = read("values.arrow", &bytes).expect("read");
    let (indices, rows) = ([4095, 7, 4095, 0], [599, 255, 256, 0, 255]);
    let found = file.values(&indices, &rows).expect("the values");
    for (c, &index) in indices.iter().enumerate() {
        for (k, &row) in rows.iter().enumerate() {
            assert_eq!(found[c][k], (index * 1000 + row) as f64);
            assert_eq!(
                found[c][k].to_bits(),
                file.value(index, row).expect("a value").to_bits()
            );
        }
    }
    assert!(
        file.values(&[1], &[600])
            .is_err_and(|e| e.0.contains("has 600 points"))
    );
    assert!(
        file.values(&[4096], &[0])
            .is_err_and(|e| e.0.contains("has 4096 columns"))
    );
}

/// A file's length is its bytes', and its footer is the flatbuffer that the
/// file's last ten bytes give the length of: of two plots of other values,
/// the same; of a vector renamed alike in length, another footer in a file
/// of the same length.
#[test]
fn a_files_length_and_footer_are_as_it_holds_them() {
    let (_, bytes) = small(&["v(a)"]);
    let file = read("footer.arrow", &bytes).expect("read");
    assert_eq!(file.file_length(), bytes.len());
    let length = usize::try_from(le_i32(&bytes, bytes.len() - 10)).expect("a length");
    assert_eq!(
        file.footer(),
        &bytes[bytes.len() - 10 - length..bytes.len() - 10]
    );
    let (_, other_values) = plot_file(false, &["v(a)"], 0.5);
    let other = read("footer_values.arrow", &other_values).expect("read");
    assert_eq!(other.file_length(), file.file_length());
    assert_eq!(other.footer(), file.footer());
    let (_, renamed) = small(&["v(b)"]);
    let renamed = read("footer_renamed.arrow", &renamed).expect("read");
    assert_eq!(renamed.file_length(), file.file_length());
    assert_ne!(renamed.footer(), file.footer());
}

fn le_i32(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"))
}

/// A record batch taken apart: its rows, its nodes and buffers, and its
/// body; and what a forgery changes of its message: the body's length that
/// it states, and a compression.
#[derive(Clone)]
struct BatchParts {
    length: i64,
    nodes: Vec<FieldNode>,
    buffers: Vec<ipc::Buffer>,
    body: Vec<u8>,
    body_length: Option<i64>,
    compress: bool,
    variadic: Vec<i64>,
    block: (Option<i64>, Option<i32>, Option<i64>),
    short_prefix: bool,
}

/// A file of float64 columns taken apart: its schema, as its footer and its
/// opening message state it, each with its endianness, and its batches.
#[derive(Clone)]
struct Parts {
    schema: Schema,
    footer_schema: Option<Schema>,
    footer_endianness: Endianness,
    message_endianness: Endianness,
    schema_message: bool,
    batches: Vec<BatchParts>,
    block_copy: Option<(usize, usize)>,
    trailing: Vec<u8>,
    schema_body: i64,
}

/// `valid`, a file that arrow-rs or the writer wrote, taken apart.
fn parts(valid: &[u8]) -> Parts {
    let len = valid.len();
    let footer_len = le_i32(valid, len - 10) as usize;
    let footer = root_as_footer(&valid[len - 10 - footer_len..len - 10]).expect("a footer");
    let schema = try_fb_to_schema(footer.schema().expect("a schema")).expect("schema");
    let batches = footer
        .recordBatches()
        .expect("batches")
        .iter()
        .map(|block| {
            let (offset, meta, body) = (
                block.offset() as usize,
                block.metaDataLength() as usize,
                block.bodyLength() as usize,
            );
            let length = le_i32(valid, offset + 4) as usize;
            let message =
                root_as_message(&valid[offset + 8..offset + 8 + length]).expect("a message");
            let batch = message.header_as_record_batch().expect("a record batch");
            BatchParts {
                length: batch.length(),
                nodes: batch.nodes().expect("nodes").iter().copied().collect(),
                buffers: batch.buffers().expect("buffers").iter().copied().collect(),
                // Padded to 64 bytes, as the writer pads it, where arrow-rs
                // padded it to less.
                body: {
                    let mut found = valid[offset + meta..offset + meta + body].to_vec();
                    found.resize(body.div_ceil(64) * 64, 0);
                    found
                },
                body_length: None,
                compress: false,
                variadic: Vec::new(),
                block: (None, None, None),
                short_prefix: false,
            }
        })
        .collect();
    Parts {
        schema,
        footer_schema: None,
        footer_endianness: Endianness::Little,
        message_endianness: Endianness::Little,
        schema_message: true,
        batches,
        block_copy: None,
        trailing: Vec::new(),
        schema_body: 0,
    }
}

/// The key-value pairs of `metadata`, built.
fn key_values<'a>(
    fbb: &mut FlatBufferBuilder<'a>,
    metadata: &Metadata,
) -> WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<ipc::KeyValue<'a>>>> {
    let pairs: Vec<_> = metadata
        .iter()
        .map(|(key, value)| {
            let key = fbb.create_string(key);
            let value = fbb.create_string(value);
            let mut builder = ipc::KeyValueBuilder::new(fbb);
            builder.add_key(key);
            builder.add_value(value);
            builder.finish()
        })
        .collect();
    fbb.create_vector(&pairs)
}

/// The flatbuffer of `schema`, every field float64, of `endianness`.
fn fb_schema<'a>(
    fbb: &mut FlatBufferBuilder<'a>,
    schema: &Schema,
    endianness: Endianness,
) -> WIPOffset<ipc::Schema<'a>> {
    let mut fields = Vec::new();
    for field in schema.fields() {
        let name = fbb.create_string(field.name());
        let metadata = key_values(fbb, field.metadata());
        let children = fbb.create_vector::<WIPOffset<ipc::Field>>(&[]);
        let double = {
            let mut builder = ipc::FloatingPointBuilder::new(fbb);
            builder.add_precision(ipc::Precision::DOUBLE);
            builder.finish()
        };
        let mut builder = ipc::FieldBuilder::new(fbb);
        builder.add_name(name);
        builder.add_nullable(field.is_nullable());
        builder.add_type_type(ipc::Type::FloatingPoint);
        builder.add_type_(double.as_union_value());
        builder.add_children(children);
        builder.add_custom_metadata(metadata);
        fields.push(builder.finish());
    }
    let fields = fbb.create_vector(&fields);
    let metadata = key_values(fbb, schema.metadata());
    let mut builder = ipc::SchemaBuilder::new(fbb);
    builder.add_endianness(endianness);
    builder.add_fields(fields);
    builder.add_custom_metadata(metadata);
    builder.finish()
}

/// Appends `data`, a message's flatbuffer, framed and padded so that its
/// framing is a multiple of 64 bytes; gives that framing's length. Where
/// `short`, and its padding is 8 bytes or more, its prefix states it 8 bytes
/// shorter, which leaves a flatbuffer that verifies.
fn framed(out: &mut Vec<u8>, data: &[u8], short: bool) -> usize {
    let padded = (8 + data.len()).div_ceil(64) * 64;
    let start = out.len();
    let shrink = if short && padded - 8 - data.len() >= 8 {
        8
    } else {
        0
    };
    out.extend_from_slice(&[0xff; 4]);
    out.extend_from_slice(&((padded - 8 - shrink) as i32).to_le_bytes());
    out.extend_from_slice(data);
    out.resize(start + padded, 0);
    padded
}

/// The file of `parts`: its magic, its schema's message, its batches each
/// at a multiple of 64 bytes, and its footer.
fn forged(parts: &Parts) -> Vec<u8> {
    let mut out = b"ARROW1".to_vec();
    out.resize(64, 0);
    if parts.schema_message {
        let mut fbb = FlatBufferBuilder::new();
        let schema = fb_schema(&mut fbb, &parts.schema, parts.message_endianness);
        let message = {
            let mut builder = ipc::MessageBuilder::new(&mut fbb);
            builder.add_version(MetadataVersion::V5);
            builder.add_header_type(MessageHeader::Schema);
            builder.add_header(schema.as_union_value());
            builder.add_bodyLength(parts.schema_body);
            builder.finish()
        };
        fbb.finish(message, None);
        framed(&mut out, fbb.finished_data(), false);
    }
    out.resize(out.len().div_ceil(64) * 64, 0);
    let mut blocks = Vec::new();
    for batch in &parts.batches {
        let offset = out.len();
        let mut fbb = FlatBufferBuilder::new();
        let nodes = fbb.create_vector(&batch.nodes);
        let buffers = fbb.create_vector(&batch.buffers);
        let variadic = (!batch.variadic.is_empty()).then(|| fbb.create_vector(&batch.variadic));
        let compression = batch.compress.then(|| {
            let mut builder = BodyCompressionBuilder::new(&mut fbb);
            builder.add_codec(CompressionType::LZ4_FRAME);
            builder.add_method(BodyCompressionMethod::BUFFER);
            builder.finish()
        });
        let header = {
            let mut builder = ipc::RecordBatchBuilder::new(&mut fbb);
            builder.add_length(batch.length);
            builder.add_nodes(nodes);
            builder.add_buffers(buffers);
            if let Some(compression) = compression {
                builder.add_compression(compression);
            }
            if let Some(variadic) = variadic {
                builder.add_variadicBufferCounts(variadic);
            }
            builder.finish()
        };
        let message = {
            let mut builder = ipc::MessageBuilder::new(&mut fbb);
            builder.add_version(MetadataVersion::V5);
            builder.add_header_type(MessageHeader::RecordBatch);
            builder.add_header(header.as_union_value());
            builder.add_bodyLength(batch.body_length.unwrap_or(batch.body.len() as i64));
            builder.finish()
        };
        fbb.finish(message, None);
        let meta = framed(&mut out, fbb.finished_data(), batch.short_prefix);
        out.extend_from_slice(&batch.body);
        out.resize(out.len().div_ceil(64) * 64, 0);
        blocks.push(Block::new(
            batch.block.0.unwrap_or(offset as i64),
            batch.block.1.unwrap_or(meta as i32),
            batch.block.2.unwrap_or(batch.body.len() as i64),
        ));
    }
    out.extend_from_slice(&parts.trailing);
    if let Some((to, from)) = parts.block_copy {
        blocks[to] = blocks[from];
    }
    let mut fbb = FlatBufferBuilder::new();
    let schema = fb_schema(
        &mut fbb,
        parts.footer_schema.as_ref().unwrap_or(&parts.schema),
        parts.footer_endianness,
    );
    let blocks = fbb.create_vector(&blocks);
    let root = {
        let mut builder = ipc::FooterBuilder::new(&mut fbb);
        builder.add_version(MetadataVersion::V5);
        builder.add_schema(schema);
        builder.add_recordBatches(blocks);
        builder.finish()
    };
    fbb.finish(root, None);
    let data = fbb.finished_data();
    out.extend_from_slice(data);
    out.extend_from_slice(&(data.len() as i32).to_le_bytes());
    out.extend_from_slice(b"ARROW1");
    out
}

/// The writer's file of a small plot of three columns, taken apart.
fn small_parts() -> Parts {
    let (_, valid) = small(&["v(a)", "v(b)"]);
    parts(&valid)
}

#[test]
fn a_forgery_that_changes_nothing_is_read() {
    // The refusals below are of what each forgery changes.
    let (_, valid) = small(&["v(a)", "v(b)"]);
    let file = read("unchanged.arrow", &forged(&parts(&valid))).expect("the forgery, unchanged");
    let original = read("original.arrow", &valid).expect("the original");
    for column in 0..3 {
        assert_eq!(
            file.column(column).expect("forged").to_vec(),
            original.column(column).expect("original").to_vec()
        );
    }
}

#[test]
fn a_compressed_batch_is_refused() {
    let mut parts = small_parts();
    parts.batches[0].compress = true;
    let error = refused("compressed.arrow", &forged(&parts));
    assert_eq!(error, "record batch 0 is compressed, where no batch is");
}

#[test]
fn a_buffer_aligned_to_8_bytes_not_64_is_refused() {
    // Two columns of three values, written aligned to 8: the second
    // column's values begin 24 bytes into the body. arrow-rs's
    // `with_require_alignment` holds a buffer to a float64's own 8 bytes
    // alone, so the reader checks the format's 64 itself. Its batch forged
    // at a multiple of 64, the buffer's place is what is wrong.
    let field = |name: &str| {
        Field::new(name, DataType::Float64, false).with_metadata(
            [(NAME_KEY, name), (KIND_KEY, "voltage"), (UNIT_KEY, "V")]
                .into_iter()
                .collect::<Metadata>(),
        )
    };
    let schema = Arc::new(
        Schema::new(vec![field("v(a)"), field("v(b)")]).with_metadata(
            [(VERSION_KEY, VERSION), (PLOT_KEY, "Transient Analysis")]
                .into_iter()
                .collect::<Metadata>(),
        ),
    );
    let columns: Vec<ArrayRef> = vec![
        Arc::new(Float64Array::from(vec![1.0, 2.0, 3.0])),
        Arc::new(Float64Array::from(vec![4.0, 5.0, 6.0])),
    ];
    let batch = RecordBatch::try_new(schema.clone(), columns).expect("a batch");
    let eight = IpcWriteOptions::try_new(8, false, MetadataVersion::V5).expect("8");
    let mut writer = FileWriter::try_new_with_options(Vec::new(), &schema, eight).expect("writer");
    writer.write(&batch).expect("written");
    let valid = writer.into_inner().expect("finished");
    let error = refused("buffer8.arrow", &forged(&parts(&valid)));
    assert_eq!(
        error,
        "a buffer of record batch 0 is at 24 in its body, where every buffer is at a \
         multiple of 64"
    );
}

#[test]
fn a_batch_of_more_rows_than_its_values_hold_is_refused() {
    // Three rows' values, 24 bytes padded to 64, stated as nine rows: the
    // first column's values hold them not, though a column read alone
    // that skipped it would have read.
    let mut parts = small_parts();
    let batch = &mut parts.batches[0];
    batch.length = 9;
    for node in &mut batch.nodes {
        *node = FieldNode::new(9, 0);
    }
    let error = refused("rows.arrow", &forged(&parts));
    assert!(
        error.starts_with("column 0's values in record batch 0 are "),
        "{error}"
    );
    assert!(error.ends_with("where its 9 rows take 72"), "{error}");
}

#[test]
fn a_batch_whose_rows_no_file_holds_is_refused() {
    // Rows whose bytes overflow, in two batches whose rows' sum would too:
    // refused by each batch's own, before any sum (whose check is the
    // reader's unit test).
    let mut parts = small_parts();
    let mut batch = parts.batches[0].clone();
    batch.length = i64::MAX;
    batch.nodes = batch
        .nodes
        .iter()
        .map(|_| FieldNode::new(i64::MAX, 0))
        .collect();
    parts.batches = vec![batch.clone(), batch];
    let error = refused("huge.arrow", &forged(&parts));
    assert!(error.contains("are more than any file holds"), "{error}");
}

#[test]
fn a_batch_missing_a_buffer_is_refused() {
    let mut parts = small_parts();
    parts.batches[0].buffers.pop();
    let error = refused("buffers.arrow", &forged(&parts));
    assert_eq!(
        error,
        "record batch 0 has 5 buffers, where its 3 columns have two each, their validity \
         and their values"
    );
}

#[test]
fn a_body_whose_length_the_message_and_the_footer_disagree_on_is_refused() {
    let mut parts = small_parts();
    let body = parts.batches[0].body.len() as i64;
    parts.batches[0].body_length = Some(body + 64);
    let error = refused("body.arrow", &forged(&parts));
    assert_eq!(
        error,
        format!(
            "record batch 0's message says that its body is {} bytes, where the footer says {body}",
            body + 64
        )
    );
}

#[test]
fn a_file_without_its_schemas_message_is_refused() {
    let mut parts = small_parts();
    parts.schema_message = false;
    let error = refused("unopened.arrow", &forged(&parts));
    assert_eq!(
        error,
        "the file's first message is a RecordBatch, not its schema"
    );
    // Nor without a batch: a footer and nothing before it.
    parts.batches.clear();
    let error = refused("empty.arrow", &forged(&parts));
    assert!(error.starts_with("the file's schema message"), "{error}");
}

#[test]
fn a_schema_message_that_differs_from_the_footers_is_refused() {
    let mut parts = small_parts();
    let mut other = parts.schema.clone();
    other
        .metadata
        .insert(PLOT_KEY.to_string(), "AC Analysis".to_string());
    parts.footer_schema = Some(other);
    let error = refused("differs.arrow", &forged(&parts));
    assert_eq!(
        error,
        "the file's schema message and its footer's schema differ"
    );
}

#[test]
fn a_big_endian_schema_is_refused() {
    let mut parts = small_parts();
    parts.footer_endianness = Endianness::Big;
    let error = refused("big.arrow", &forged(&parts));
    assert_eq!(
        error,
        "the file's schema is Big-endian, where it is little-endian"
    );
    let mut parts = small_parts();
    parts.message_endianness = Endianness::Big;
    let error = refused("big_message.arrow", &forged(&parts));
    assert_eq!(
        error,
        "the file's schema message is Big-endian, where it is little-endian"
    );
}

/// The vectors of a file that `open` accepted, each read by position.
fn read_whole(file: &Waveforms) -> Result<Vec<Vec<u64>>, ReadError> {
    let bits = |series: &waveforms_read::Series| -> Vec<u64> {
        assert_eq!(series.len(), file.points());
        assert!(file.borrows(series));
        series.to_vec().iter().map(|v| v.to_bits()).collect()
    };
    let mut columns = Vec::new();
    for index in 0..file.columns().len() {
        columns.push(bits(&file.column(index)?));
    }
    for index in 0..file.vectors().len() {
        let read = match file.vector(index)? {
            Values::Real(series) => vec![bits(&series)],
            Values::Complex { real, imaginary } => vec![bits(&real), bits(&imaginary)],
        };
        let width = read.len();
        assert_eq!(read, columns[width * index..width * (index + 1)].to_vec());
    }
    Ok(columns)
}
#[test]
fn a_batch_with_variadic_buffer_counts_is_refused() {
    // A float64 column has no variadic buffers, and arrow-rs refuses a
    // batch whose counts are left over when it decodes it.
    let mut parts = small_parts();
    parts.batches[0].variadic = vec![1];
    let error = refused("variadic.arrow", &forged(&parts));
    assert_eq!(
        error,
        "record batch 0 has variadic buffer counts, where no float64 column has any"
    );
}

#[test]
fn two_columns_values_at_one_place_are_refused() {
    // The second column's values where the first's are: both would read
    // the first's.
    let mut parts = small_parts();
    let first = parts.batches[0].buffers[1];
    parts.batches[0].buffers[3] = first;
    let error = refused("same.arrow", &forged(&parts));
    assert!(error.contains("overlaps the one before it"), "{error}");
}

#[test]
fn overlapping_buffers_are_refused() {
    // The first column's values made long enough to reach into the
    // second's, which begin 64 bytes into the body.
    let mut parts = small_parts();
    let first = parts.batches[0].buffers[1];
    parts.batches[0].buffers[1] = ipc::Buffer::new(first.offset(), 128);
    let error = refused("overlap.arrow", &forged(&parts));
    assert!(error.contains("overlaps the one before it"), "{error}");
}

/// A generator of numbers from `seed`, the same every run.
struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    /// A value that a field might be forged to: small, at the edges of
    /// the batch's sizes, or extreme.
    fn value(&mut self) -> i64 {
        const VALUES: [i64; 16] = [
            -1,
            0,
            1,
            2,
            3,
            7,
            8,
            24,
            63,
            64,
            128,
            192,
            256,
            i32::MAX as i64,
            i64::MAX,
            i64::MIN,
        ];
        VALUES[self.below(VALUES.len())]
    }
}

/// `parts` with one of its batches' fields, or its footer's record of one,
/// forged by `seeded`.
fn mutated(parts: &Parts, seeded: &mut Seeded) -> Parts {
    let mut parts = parts.clone();
    let index = seeded.below(parts.batches.len());
    let value = seeded.value();
    let batch = &mut parts.batches[index];
    match seeded.below(12) {
        10 => batch.short_prefix = true,
        11 => {
            let count = parts.batches.len();
            let to = seeded.below(count);
            parts.block_copy = Some((to, (to + 1 + seeded.below(count - 1)) % count));
        }
        0 => batch.length = value,
        1 => {
            let node = seeded.below(batch.nodes.len());
            let old = batch.nodes[node];
            batch.nodes[node] = FieldNode::new(value, old.null_count());
        }
        2 => {
            let node = seeded.below(batch.nodes.len());
            let old = batch.nodes[node];
            batch.nodes[node] = FieldNode::new(old.length(), value);
        }
        3 => {
            let at = seeded.below(batch.buffers.len());
            let old = batch.buffers[at];
            batch.buffers[at] = ipc::Buffer::new(value, old.length());
        }
        4 => {
            let at = seeded.below(batch.buffers.len());
            let old = batch.buffers[at];
            batch.buffers[at] = ipc::Buffer::new(old.offset(), value);
        }
        5 => batch.body_length = Some(value),
        6 => batch.variadic = vec![value],
        7 => {
            if seeded.below(2) == 0 {
                batch.nodes.pop();
            } else {
                batch.nodes.push(FieldNode::new(3, 0));
            }
        }
        8 => {
            if seeded.below(2) == 0 {
                batch.buffers.pop();
            } else {
                batch.buffers.push(ipc::Buffer::new(0, 0));
            }
        }
        _ => {
            // The footer's record of the batch: its place, its message's
            // length or its body's, one of them forged.
            match seeded.below(3) {
                0 => batch.block.0 = Some(value),
                1 => batch.block.1 = Some(value as i32),
                _ => batch.block.2 = Some(value),
            }
        }
    }
    parts
}

#[test]
fn what_open_accepts_reads_whole() {
    // Of each of two files, a real plot's and a complex one's, of two
    // batches of other values: 2,000 forgeries of one field of a batch's
    // message, or of the footer's record of one, or of where it is, and
    // 2,000 files of one byte changed. Either `open` refuses the file, or
    // every column and every vector of it reads, by position. And where
    // what changed can't change a value, a forged field or a byte outside
    // the batches' bodies, the values read are the valid file's: no batch
    // read twice, no column read for another.
    for complex in [false, true] {
        let (_, first) = plot_file(complex, &["v(a)", "v(b)"], 0.0);
        let (_, second) = plot_file(complex, &["v(a)", "v(b)"], 1000.0);
        let mut two = parts(&first);
        two.batches.extend(parts(&second).batches);
        let valid = forged(&two);
        let expected = read_whole(&read("valid.arrow", &valid).expect("valid")).expect("reads");
        let bodies = bodies_of(&valid);
        let mut seeded = Seeded(0x5eed_1e0a_7ab1_e5ee ^ u64::from(complex));
        let (mut refused_count, mut accepted) = (0, 0);
        let mut check = |name: &str, bytes: &[u8], same: bool| match read(name, bytes) {
            Err(_) => refused_count += 1,
            Ok(file) => {
                let found = read_whole(&file)
                    .unwrap_or_else(|e| panic!("{name} was accepted at open, and then: {e}"));
                if same {
                    assert_eq!(found, expected, "{name} read other values");
                }
                accepted += 1;
            }
        };
        for case in 0..2000 {
            let forgery = mutated(&two, &mut seeded);
            check(&format!("field{case}.arrow"), &forged(&forgery), true);
        }
        for case in 0..2000 {
            let mut bytes = valid.clone();
            let at = seeded.below(bytes.len());
            bytes[at] ^= 1 << seeded.below(8);
            let in_body = bodies.iter().any(|body| body.contains(&at));
            check(&format!("byte{case}.arrow"), &bytes, !in_body);
        }
        assert!(
            accepted > 0 && refused_count > 0,
            "{accepted} accepted, {refused_count} refused"
        );
    }
}

/// Where each batch's body lies in the file `bytes`, by its footer.
fn bodies_of(bytes: &[u8]) -> Vec<std::ops::Range<usize>> {
    let len = bytes.len();
    let footer_len = le_i32(bytes, len - 10) as usize;
    let footer = root_as_footer(&bytes[len - 10 - footer_len..len - 10]).expect("a footer");
    footer
        .recordBatches()
        .expect("batches")
        .iter()
        .map(|block| {
            let body = (block.offset() + i64::from(block.metaDataLength())) as usize;
            body..body + block.bodyLength() as usize
        })
        .collect()
}

/// The writer's small plot in two batches of other values: the second
/// file's batch after the first's.
fn two_batches() -> Parts {
    let (_, first) = plot_file(false, &["v(a)", "v(b)"], 0.0);
    let (_, second) = plot_file(false, &["v(a)", "v(b)"], 1000.0);
    let mut two = parts(&first);
    two.batches.extend(parts(&second).batches);
    two
}

#[test]
fn a_batch_that_two_footer_entries_name_is_refused() {
    // Both entries at the first batch: each passes alone, and the second
    // batch's values would read as the first's.
    let mut two = two_batches();
    read("two.arrow", &forged(&two)).expect("two batches");
    two.block_copy = Some((1, 0));
    let error = refused("reused.arrow", &forged(&two));
    assert!(
        error.starts_with("record batch 1 is at ") && error.contains("it would be at "),
        "{error}"
    );
}

#[test]
fn overlapping_batches_are_refused() {
    let mut two = two_batches();
    let first = forged(&two);
    let bodies = bodies_of(&first);
    // The second entry begins within the first batch's body, 64 bytes
    // into it, at a multiple of 64.
    two.batches[1].block.0 = Some(bodies[0].start as i64 + 64);
    let error = refused("overlapping.arrow", &forged(&two));
    assert!(error.contains("it would be at "), "{error}");
}

#[test]
fn a_batch_over_the_schemas_message_or_the_footer_is_refused() {
    let mut parts = small_parts();
    parts.batches[0].block.0 = Some(64);
    let error = refused("over_schema.arrow", &forged(&parts));
    assert!(
        error.starts_with("record batch 0 is at 64, where the batches lie one after another"),
        "{error}"
    );
    let mut parts = small_parts();
    let body = parts.batches[0].body.len() as i64;
    parts.batches[0].block.2 = Some(body + 64);
    let error = refused("over_footer.arrow", &forged(&parts));
    assert!(error.contains("lies past the file's data"), "{error}");
}

#[test]
fn a_prefix_that_disagrees_with_the_footer_is_refused() {
    // The message's prefix 8 bytes short, its flatbuffer still whole: the
    // prefix ends the message 8 bytes before the footer begins its body.
    let mut parts = small_parts();
    parts.batches[0].short_prefix = true;
    let error = refused("prefix.arrow", &forged(&parts));
    assert!(
        error.starts_with("record batch 0's message says that it ends at "),
        "{error}"
    );
}

#[test]
fn bytes_between_the_last_batch_and_the_footer_are_refused() {
    // Nothing or the end of the stream lies there, as arrow-rs writes it.
    let mut parts = small_parts();
    parts.trailing = vec![0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0];
    read("end.arrow", &forged(&parts)).expect("the end of the stream");
    parts.trailing = vec![0; 8];
    let error = refused("between.arrow", &forged(&parts));
    assert_eq!(
        error,
        "8 bytes lie between the last batch and the footer, where there is nothing or the end \
         of the stream"
    );
}
#[test]
fn a_schema_message_with_a_body_is_refused() {
    // A body of 64 bytes declared, which the first batch, right after the
    // schema's metadata, would overlap.
    let mut parts = small_parts();
    parts.schema_body = 64;
    let error = refused("schema_body.arrow", &forged(&parts));
    assert_eq!(
        error,
        "the file's schema message says that it has a body of 64 bytes, where it has none"
    );
}

#[test]
fn a_schema_that_shares_much_verifies_though_its_charge_exceeds_its_size() {
    // 300,000 vectors of one short name and one kind: each field's tables
    // share their vtables, which the verifier charges again at every field,
    // so that the footer's apparent size, as the verifier counts it, exceeds
    // its bytes. The reader's limit, four times its bytes, admits it; a
    // limit of its bytes alone doesn't.
    let vectors = 300_000;
    let plot = Plot {
        name: "Operating Point".to_string(),
        complex: false,
        vectors: (0..vectors)
            .map(|_| Vector {
                name: "x".to_string(),
                kind: "v".to_string(),
                unit: "V".to_string(),
            })
            .collect(),
    };
    let bytes = write_points(&plot, 0, &[][..], Vec::new()).expect("written");
    let file = read("shared.arrow", &bytes).expect("it opens");
    assert_eq!(file.vectors().len(), vectors);
    assert!(file.vector(vectors - 1).is_ok());
    assert_eq!(file.last("x"), Some(vectors - 1));
    let len = bytes.len();
    let footer_len = le_i32(&bytes, len - 10) as usize;
    let footer = &bytes[len - 10 - footer_len..len - 10];
    let limits = |apparent: usize| flatbuffers::VerifierOptions {
        max_tables: footer.len() / 4 + 1,
        max_apparent_size: apparent,
        ..flatbuffers::VerifierOptions::default()
    };
    assert!(ipc::root_as_footer_with_opts(&limits(4 * footer.len()), footer).is_ok());
    assert!(matches!(
        ipc::root_as_footer_with_opts(&limits(footer.len()), footer),
        Err(flatbuffers::InvalidFlatbuffer::ApparentSizeTooLarge)
    ));
}

#[test]
fn a_file_cut_short_anywhere_is_refused() {
    let (_, valid) = small(&["v(a)", "v(b)"]);
    let len = valid.len();
    let mut cuts: Vec<usize> = vec![0, 1, 6, 8, 9, 17, 64, 100, len / 2, len - 11, len - 10];
    cuts.extend((1..=10).map(|k| len - k));
    // Every 7th byte too: no cut reads, and none faults.
    cuts.extend((0..len).step_by(7));
    for cut in cuts {
        let error = refused("cut.arrow", &valid[..cut]);
        assert!(!error.is_empty(), "cut at {cut}");
    }
    // And a file cut short whose last bytes are a footer's: its batch lies
    // past the data that remains.
    let footer_len = le_i32(&valid, len - 10) as usize + 10;
    let mut spliced = valid[..len - footer_len - 64].to_vec();
    spliced.extend_from_slice(&valid[len - footer_len..]);
    let error = refused("spliced.arrow", &spliced);
    assert!(error.contains("lies past the file's data"), "{error}");
}

#[test]
fn a_file_that_isnt_arrow_is_refused() {
    let text = "Title: * an ngspice raw file, not Arrow\n".repeat(4);
    let error = refused("text.arrow", text.as_bytes());
    assert_eq!(error, "the file doesn't begin as an Arrow file does");
    // SAFETY: there is no file to map.
    let missing = unsafe { Waveforms::open(&scratch("missing.arrow")) };
    // A file that won't open is the machine's, as is a map that the system
    // refuses, and all that a file holds the data's (`refused`).
    assert!(missing.is_err_and(|e| e.0.contains("missing.arrow") && e.is_machine()));
}

#[test]
fn a_private_copy_that_cant_be_unlinked_is_given_to_no_map() {
    // The test refuses the copy's unlink: it fails, in words that say so,
    // having copied nothing into the file that still has a name; one that is
    // unlinked holds the plot.
    use std::io::{Read, Seek};
    let directory = scratch(&format!("unlinked_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("made");
    let source = directory.join("0_0.arrow");
    std::fs::write(&source, b"a plot").expect("written");
    let refused =
        waveforms_read::private_copy(std::fs::File::open(&source).expect("opened"), |_| {
            Err(std::io::Error::other("refused by the test"))
        })
        .expect_err("a copy that still has a name");
    let (named, why) = refused
        .split_once(": refused by the test")
        .expect("the copy's path");
    assert_eq!(
        why,
        "; a private copy of a plot that can't be unlinked isn't mapped"
    );
    let named = std::path::PathBuf::from(named);
    assert_eq!(std::fs::read(&named).expect("the named copy"), b"");
    std::fs::remove_file(&named).expect("removed");
    std::fs::remove_dir(named.parent().expect("its directory")).expect("removed");

    // The copy unlinked, but its directory not removed, as the test puts a
    // file in it: it fails, in words that say so, having read nothing of the
    // plot, which a handle that shares the source's offset shows.
    let opened = std::fs::File::open(&source).expect("opened");
    let mut offset = opened.try_clone().expect("cloned");
    let kept = std::cell::RefCell::new(None);
    let refused = waveforms_read::private_copy(opened, |path| {
        std::fs::remove_file(path)?;
        let other = path.with_file_name("other");
        std::fs::write(&other, b"")?;
        *kept.borrow_mut() = Some(other);
        Ok(())
    })
    .expect_err("a copy whose directory is still there");
    let other = kept.into_inner().expect("the file put in its directory");
    let directory_of = other.parent().expect("its directory");
    assert!(
        refused.starts_with(&format!("{}: ", directory_of.display()))
            && refused.ends_with(
                "; a private copy of a plot whose directory can't be removed isn't mapped"
            ),
        "{refused}"
    );
    assert_eq!(offset.stream_position().expect("the offset"), 0);
    std::fs::remove_file(&other).expect("removed");
    std::fs::remove_dir(directory_of).expect("removed");

    let mut copy =
        waveforms_read::private_copy(std::fs::File::open(&source).expect("opened"), |path| {
            std::fs::remove_file(path)
        })
        .expect("a private copy");
    copy.rewind().expect("rewound");
    let mut held = Vec::new();
    copy.read_to_end(&mut held).expect("read");
    assert_eq!(held, b"a plot");
}

#[test]
fn a_private_copys_directory_and_file_admit_no_other_user() {
    use std::os::unix::fs::PermissionsExt;
    let directory = scratch(&format!("modes_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("made");
    let source = directory.join("0_0.arrow");
    std::fs::write(&source, b"a plot").expect("written");
    // The hook sees the copy's path while its file and its directory are
    // still there: it reads both modes, then unlinks as the readers do.
    let modes = std::cell::RefCell::new(None);
    waveforms_read::private_copy(std::fs::File::open(&source).expect("opened"), |path| {
        let mode = |path: &std::path::Path| {
            std::fs::metadata(path).expect("there").permissions().mode() & 0o777
        };
        *modes.borrow_mut() = Some((mode(path.parent().expect("its directory")), mode(path)));
        std::fs::remove_file(path)
    })
    .expect("a private copy");
    let (directory_mode, file_mode) = modes.into_inner().expect("the hook ran");
    // A umask can only narrow them: nothing for the group or others.
    assert_eq!(directory_mode & 0o077, 0, "{directory_mode:o}");
    assert_eq!(directory_mode & 0o700, 0o700, "{directory_mode:o}");
    assert_eq!(file_mode & 0o077, 0, "{file_mode:o}");
    assert_eq!(file_mode & 0o600, 0o600, "{file_mode:o}");
}

#[test]
fn direct_slicing_matches_empty_batches_and_special_floats() {
    // Interleaved empty and non-empty batches [0, 3, 0, 2, 0] with special
    // IEEE-754 bit patterns: direct slicing preserves exact slice boundaries,
    // borrowing, bit patterns, and edge-case error checks.
    let fields: Vec<Field> = [("time", "time", "s"), ("v(a)", "voltage", "V")]
        .into_iter()
        .map(|(name, kind, unit)| {
            Field::new(name, DataType::Float64, false).with_metadata(
                [(NAME_KEY, name), (KIND_KEY, kind), (UNIT_KEY, unit)]
                    .into_iter()
                    .collect::<Metadata>(),
            )
        })
        .collect();
    let schema = Arc::new(
        Schema::new(fields).with_metadata(
            [(VERSION_KEY, VERSION), (PLOT_KEY, "Transient Analysis")]
                .into_iter()
                .collect::<Metadata>(),
        ),
    );
    let col0_batches: [&[f64]; 5] = [&[], &[0.0, 1.0, 2.0], &[], &[3.0, 4.0], &[]];
    let col1_batches: [&[f64]; 5] = [
        &[],
        &[-0.0, f64::NAN, f64::INFINITY],
        &[],
        &[f64::NEG_INFINITY, f64::MIN_POSITIVE],
        &[],
    ];
    let mut writer =
        FileWriter::try_new_with_options(Vec::new(), &schema, options()).expect("writer");
    for (c0, c1) in col0_batches.iter().zip(&col1_batches) {
        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(Float64Array::from(c0.to_vec())) as ArrayRef,
                Arc::new(Float64Array::from(c1.to_vec())) as ArrayRef,
            ],
        )
        .expect("batch");
        writer.write(&batch).expect("written");
    }
    let bytes = writer.into_inner().expect("finished");
    let file = read("empty_batches.arrow", &bytes).expect("read");
    assert_eq!(file.batch_rows(), vec![0, 3, 0, 2, 0]);
    assert_eq!(file.points(), 5);

    // Cross-check bit-for-bit against arrow-rs's FileReader.
    let arrow_reader =
        ipc::reader::FileReader::try_new(std::io::Cursor::new(&bytes), None).expect("arrow reader");
    let mut expected = [Vec::<u64>::new(), Vec::<u64>::new()];
    for batch in arrow_reader {
        let batch = batch.expect("arrow batch");
        for (col, out) in expected.iter_mut().enumerate() {
            let values = batch
                .column(col)
                .as_any()
                .downcast_ref::<Float64Array>()
                .expect("float64");
            out.extend(values.values().iter().map(|v| v.to_bits()));
        }
    }

    let expected_slice_lens: [&[usize]; 6] = [
        &[0, 3, 0, 2, 0],
        &[2, 0, 2, 0],
        &[1, 0, 2, 0],
        &[2, 0],
        &[1, 0],
        &[],
    ];
    for (col, want) in expected.iter().enumerate() {
        for (row, &want_lens) in expected_slice_lens.iter().enumerate() {
            let series = file.column_from(col, row).expect("column_from");
            assert!(file.borrows(&series), "col {col} row {row}");
            let lens: Vec<usize> = series.slices().map(<[f64]>::len).collect();
            assert_eq!(lens, want_lens, "col {col} row {row}");
            let got: Vec<u64> = series.to_vec().iter().map(|v| v.to_bits()).collect();
            assert_eq!(got, want[row..], "col {col} row {row}");
        }
        for (row, &want_bits) in want.iter().enumerate() {
            assert_eq!(
                file.value(col, row).expect("value").to_bits(),
                want_bits,
                "col {col} row {row}"
            );
        }
    }
    let cols = [1, 0, 1];
    let rows = [4, 0, 2, 3, 2];
    let got = file.values(&cols, &rows).expect("values");
    for (ci, &col) in cols.iter().enumerate() {
        for (ri, &row) in rows.iter().enumerate() {
            assert_eq!(got[ci][ri].to_bits(), expected[col][row]);
        }
    }
    assert_eq!(file.values(&[], &[0, 4]).expect("empty cols").len(), 0);
    assert_eq!(
        file.values(&[0, 1], &[]).expect("empty rows"),
        vec![vec![], vec![]]
    );
    assert!(
        file.values(&[2], &[])
            .is_err_and(|e| e.0.contains("has 2 columns"))
    );
    assert!(
        file.values(&[], &[5])
            .is_err_and(|e| e.0.contains("has 5 points"))
    );

    // `first_batch_from` + `batch_column` match `column_from` across empty and
    // non-empty batches and refuse out-of-range arguments.
    assert_eq!(file.batch_count(), 5);
    for (col, want) in expected.iter().enumerate() {
        for (row, &want_lens) in expected_slice_lens.iter().enumerate() {
            let (first_batch, first_skip) = file.first_batch_from(row).expect("first_batch_from");
            let mut got = Vec::new();
            let mut lens = Vec::new();
            for batch in first_batch..file.batch_count() {
                let skip = if batch == first_batch { first_skip } else { 0 };
                let slice = file.batch_column(col, batch, skip).expect("batch_column");
                lens.push(slice.len());
                got.extend(slice.iter().map(|v| v.to_bits()));
            }
            assert_eq!(lens, want_lens, "batch_column lens col {col} row {row}");
            assert_eq!(got, want[row..], "batch_column bits col {col} row {row}");
        }
    }
    assert!(
        file.first_batch_from(6)
            .is_err_and(|e| e.0.contains("has 5 points"))
    );
    assert!(
        file.batch_column(2, 0, 0)
            .is_err_and(|e| e.0.contains("has 2 columns"))
    );
    assert!(
        file.batch_column(0, 5, 0)
            .is_err_and(|e| e.0.contains("has 5 record batches"))
    );
    assert!(
        file.batch_column(0, 1, 4)
            .is_err_and(|e| e.0.contains("has 3 rows"))
    );
}

#[test]
fn wide_multi_batch_direct_reads_match_all_columns() {
    // 2,048 columns across 8 batches of 16 rows: exercises O(1) direct buffer
    // indexing across every column and batch boundary without re-running
    // FileDecoder::read_record_batch's O(columns) skip_field loop.
    let num_cols = 2048usize;
    let num_batches = 8usize;
    let rows_per = 16usize;
    let total_points = num_batches * rows_per;
    let fields: Vec<Field> = (0..num_cols)
        .map(|c| {
            let name = if c == 0 {
                "time".to_string()
            } else {
                format!("v(n{c})")
            };
            let (kind, unit) = if c == 0 {
                ("time", "s")
            } else {
                ("voltage", "V")
            };
            Field::new(&name, DataType::Float64, false).with_metadata(
                [
                    (NAME_KEY, name.as_str()),
                    (KIND_KEY, kind),
                    (UNIT_KEY, unit),
                ]
                .into_iter()
                .collect::<Metadata>(),
            )
        })
        .collect();
    let schema = Arc::new(
        Schema::new(fields).with_metadata(
            [(VERSION_KEY, VERSION), (PLOT_KEY, "Transient Analysis")]
                .into_iter()
                .collect::<Metadata>(),
        ),
    );
    let mut writer =
        FileWriter::try_new_with_options(Vec::new(), &schema, options()).expect("writer");
    for b in 0..num_batches {
        let arrays: Vec<ArrayRef> = (0..num_cols)
            .map(|c| {
                let vals: Vec<f64> = (0..rows_per)
                    .map(|r| {
                        let row = b * rows_per + r;
                        (c as f64) * 1024.0 + (row as f64)
                    })
                    .collect();
                Arc::new(Float64Array::from(vals)) as ArrayRef
            })
            .collect();
        let batch = RecordBatch::try_new(schema.clone(), arrays).expect("batch");
        writer.write(&batch).expect("written");
    }
    let bytes = writer.into_inner().expect("finished");
    let file = read("wide.arrow", &bytes).expect("read");
    assert_eq!(file.columns().len(), num_cols);
    assert_eq!(file.points(), total_points);
    for col in 0..num_cols {
        let start = col % (total_points + 1);
        let series = file.column_from(col, start).expect("column_from");
        assert!(file.borrows(&series), "col {col}");
        assert_eq!(series.len(), total_points - start, "col {col}");
        let mut row = start;
        for slice in series.slices() {
            for &v in slice {
                assert_eq!(
                    v.to_bits(),
                    ((col as f64) * 1024.0 + (row as f64)).to_bits()
                );
                row += 1;
            }
        }
        assert_eq!(row, total_points);
        let probe = (col * 7) % total_points;
        assert_eq!(
            file.value(col, probe).expect("value").to_bits(),
            ((col as f64) * 1024.0 + (probe as f64)).to_bits()
        );
    }
    let query_cols = [num_cols - 1, 0, num_cols / 2, num_cols - 1];
    let query_rows = [total_points - 1, rows_per - 1, rows_per, 0];
    let got = file.values(&query_cols, &query_rows).expect("values");
    for (ci, &col) in query_cols.iter().enumerate() {
        for (ri, &row) in query_rows.iter().enumerate() {
            assert_eq!(
                got[ci][ri].to_bits(),
                ((col as f64) * 1024.0 + (row as f64)).to_bits()
            );
        }
    }
}
