// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The reader's lookups, and its refusals of every file that the writer
//! doesn't write: written by arrow-rs with another type, with a null, with
//! another alignment or version, with dictionaries, forged compressed, and
//! the writer's own file cut short at many places, which it refuses with an
//! error, never a fault.

use std::path::PathBuf;
use std::sync::Arc;

use arrow_array::{
    ArrayRef, DictionaryArray, Float32Array, Float64Array, RecordBatch, types::Int32Type,
};
use arrow_ipc::convert::{schema_to_fb_offset, try_fb_to_schema};
use arrow_ipc::writer::{FileWriter, IpcWriteOptions};
use arrow_ipc::{
    Block, BodyCompressionBuilder, BodyCompressionMethod, CompressionType, FieldNode,
    FooterBuilder, MessageBuilder, MessageHeader, MetadataVersion, RecordBatchBuilder,
    root_as_footer, root_as_message,
};
use arrow_schema::{DataType, Field, Metadata, Schema};
use flatbuffers::FlatBufferBuilder;
use waveforms_read::{ReadError, Values, Waveforms};
use waveforms_write::{
    KIND_KEY, NAME_KEY, PLOT_KEY, Plot, VERSION, VERSION_KEY, Vector, write_points,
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
    let read = Waveforms::open(&path);
    std::fs::remove_file(&path).expect("removed");
    read
}

/// The reader's error of `bytes`, which it must refuse.
fn refused(name: &str, bytes: &[u8]) -> String {
    match read(name, bytes) {
        Ok(file) => panic!("{name} was read: {file:?}"),
        Err(error) => error.0,
    }
}

/// A small plot of three points: `time`, then `names`' voltages.
fn small(names: &[&str]) -> (Plot, Vec<u8>) {
    let mut vectors = vec![Vector {
        name: "time".to_string(),
        kind: "time".to_string(),
    }];
    vectors.extend(names.iter().map(|name| Vector {
        name: name.to_string(),
        kind: "voltage".to_string(),
    }));
    let plot = Plot {
        name: "Transient Analysis".to_string(),
        complex: false,
        vectors,
    };
    let mut raw = Vec::new();
    for point in 0..3 {
        for column in 0..plot.width() {
            raw.extend_from_slice(&((column * 10 + point) as f64).to_le_bytes());
        }
    }
    let bytes = write_points(&plot, 3, &raw[..], Vec::new()).expect("written");
    (plot, bytes)
}

/// A file that arrow-rs writes of one column, `array`, of `field`, with the
/// format's metadata, written with `options`.
fn arrow_file(field: Field, array: ArrayRef, version: &str, options: IpcWriteOptions) -> Vec<u8> {
    let field = field.with_metadata(
        [(NAME_KEY, "v(a)"), (KIND_KEY, "voltage")]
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
    let file = arrow_file(field.clone(), array.clone(), "2", options());
    let error = refused("version.arrow", &file);
    assert!(
        error.contains("of the format's version Some(\"2\")"),
        "{error}"
    );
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
    assert!(error.contains("multiple"), "{error}");
}

#[test]
fn a_file_of_arrow_rs_with_the_writers_options_is_read() {
    // The refusals above are of what differs, not of arrow-rs's own files.
    let (field, array) = doubles(&[1.0, -0.0, 3.0]);
    let file = read("own.arrow", &arrow_file(field, array, VERSION, options())).expect("read");
    let Values::Real(series) = file.vector(0).expect("vector 0") else {
        panic!("real");
    };
    assert_eq!(
        series
            .to_vec()
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        [1.0f64, -0.0, 3.0]
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>()
    );
}

/// The little-endian i32 of `bytes` at `at`.
fn le_i32(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"))
}

/// `valid`, a file of one record batch, with that batch's message written
/// anew at the next multiple of 64 bytes and padded to 64, its body as it
/// was; and, where `compress`, saying that its body is compressed with LZ4
/// frames, buffer by buffer, as arrow-rs writes no compressed file without
/// its compression features.
fn reframed(valid: &[u8], compress: bool) -> Vec<u8> {
    let len = valid.len();
    let footer_len = le_i32(valid, len - 10) as usize;
    let footer = root_as_footer(&valid[len - 10 - footer_len..len - 10]).expect("a footer");
    let block = footer.recordBatches().expect("batches").get(0);
    let (offset, meta, body) = (
        block.offset() as usize,
        block.metaDataLength() as usize,
        block.bodyLength() as usize,
    );
    let length = le_i32(valid, offset + 4) as usize;
    let message = root_as_message(&valid[offset + 8..offset + 8 + length]).expect("a message");
    let batch = message.header_as_record_batch().expect("a record batch");

    let mut fbb = FlatBufferBuilder::new();
    let nodes: Vec<FieldNode> = batch.nodes().expect("nodes").iter().copied().collect();
    let buffers: Vec<arrow_ipc::Buffer> =
        batch.buffers().expect("buffers").iter().copied().collect();
    let nodes = fbb.create_vector(&nodes);
    let buffers = fbb.create_vector(&buffers);
    let compression = compress.then(|| {
        let mut builder = BodyCompressionBuilder::new(&mut fbb);
        builder.add_codec(CompressionType::LZ4_FRAME);
        builder.add_method(BodyCompressionMethod::BUFFER);
        builder.finish()
    });
    let header = {
        let mut builder = RecordBatchBuilder::new(&mut fbb);
        builder.add_length(batch.length());
        builder.add_nodes(nodes);
        builder.add_buffers(buffers);
        if let Some(compression) = compression {
            builder.add_compression(compression);
        }
        builder.finish()
    };
    let forged = {
        let mut builder = MessageBuilder::new(&mut fbb);
        builder.add_version(MetadataVersion::V5);
        builder.add_header_type(MessageHeader::RecordBatch);
        builder.add_header(header.as_union_value());
        builder.add_bodyLength(body as i64);
        builder.finish()
    };
    fbb.finish(forged, None);
    let data = fbb.finished_data();
    let padded = (8 + data.len()).div_ceil(64) * 64;

    let mut out = valid[..offset].to_vec();
    out.resize(offset.div_ceil(64) * 64, 0);
    let offset = out.len();
    out.extend_from_slice(&[0xff; 4]);
    out.extend_from_slice(&((padded - 8) as i32).to_le_bytes());
    out.extend_from_slice(data);
    out.resize(offset + padded, 0);
    let old = block.offset() as usize;
    out.extend_from_slice(&valid[old + meta..old + meta + body]);

    let schema = try_fb_to_schema(footer.schema().expect("a schema")).expect("schema");
    let mut fbb = FlatBufferBuilder::new();
    let schema = schema_to_fb_offset(&mut fbb, &schema);
    let blocks = fbb.create_vector(&[Block::new(offset as i64, padded as i32, body as i64)]);
    let root = {
        let mut builder = FooterBuilder::new(&mut fbb);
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

#[test]
fn a_compressed_batch_is_refused() {
    let (_, valid) = small(&["v(a)"]);
    // The forgery without its compression reads: the refusal is of that.
    read("reframed.arrow", &reframed(&valid, false)).expect("the forgery, uncompressed");
    let error = refused("compressed.arrow", &reframed(&valid, true));
    assert_eq!(error, "record batch 0 is compressed, where no batch is");
}

#[test]
fn a_buffer_aligned_to_8_bytes_not_64_is_refused() {
    // Two columns of three values, written aligned to 8: the second
    // column's values begin 24 bytes into the body. arrow-rs's
    // `with_require_alignment` holds a buffer to a float64's own 8 bytes
    // alone, so the reader checks the format's 64 itself. Its batch
    // reframed at a multiple of 64, the buffer's place is what is wrong.
    let field = |name: &str| {
        Field::new(name, DataType::Float64, false).with_metadata(
            [(NAME_KEY, name), (KIND_KEY, "voltage")]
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
    let error = refused("buffer8.arrow", &reframed(&valid, false));
    assert_eq!(
        error,
        "a buffer of record batch 0 is at 24 in its body, where every buffer is at a \
         multiple of 64"
    );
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
    let error = refused("text.arrow", b"Title: * an ngspice raw file, not Arrow\n");
    assert_eq!(error, "the file doesn't begin as an Arrow file does");
    assert!(
        Waveforms::open(&scratch("missing.arrow")).is_err_and(|e| e.0.contains("missing.arrow"))
    );
}
