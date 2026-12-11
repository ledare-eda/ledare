// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The writer's properties, read back with the reader: the same plot writes
//! the same bytes, from its points or from its columns; its record batches
//! follow the rule of `rows_per_batch`, for a plot of fewer points than a
//! batch, of exactly one batch, of several, and of a plot so wide that 8 MiB
//! is fewer than 8 rows; and what it refuses.

use std::path::PathBuf;

use waveforms_read::{Values, Waveforms};
use waveforms_write::{
    ABORTED, BATCH_BYTES, FAILED_AFTER, FAILED_KEY, PLOT_KEY, Plot, VERSION_KEY, Vector,
    WriteError, rows_per_batch, write_columns, write_columns_with, write_points, write_points_with,
};

/// A plot of `vectors` vectors, named `v(n<k>)`, the first `time`.
fn plot(vectors: usize, complex: bool) -> Plot {
    Plot {
        name: if complex {
            "AC Analysis"
        } else {
            "Transient Analysis"
        }
        .to_string(),
        complex,
        vectors: (0..vectors)
            .map(|k| Vector {
                name: if k == 0 {
                    "time".to_string()
                } else {
                    format!("v(n{k})")
                },
                kind: if k == 0 { "time" } else { "voltage" }.to_string(),
                unit: if k == 0 { "s" } else { "V" }.to_string(),
            })
            .collect(),
    }
}

/// A value of every column at every point, which no two share: the column
/// and the point in its bits.
fn value(column: usize, point: usize) -> f64 {
    (column as f64) * 1e6 + (point as f64) * 0.25 - 3.5
}

/// `plot`'s `points` points laid out as ngspice's raw plot holds them.
fn points_of(plot: &Plot, points: usize) -> Vec<u8> {
    let width = plot.width();
    let mut bytes = Vec::with_capacity(points * width * 8);
    for point in 0..points {
        for column in 0..width {
            bytes.extend_from_slice(&value(column, point).to_le_bytes());
        }
    }
    bytes
}

/// The plot's columns' values, as [`points_of`] lays them out.
fn columns_of(plot: &Plot, points: usize) -> Vec<Vec<f64>> {
    (0..plot.width())
        .map(|column| (0..points).map(|point| value(column, point)).collect())
        .collect()
}

/// A path for a test's file, in the test's temporary directory.
fn scratch(name: &str) -> PathBuf {
    let directory = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    directory.join(name)
}

/// `plot` of `points` points written from its points to a file, opened.
fn written(name: &str, plot: &Plot, points: usize) -> (PathBuf, Waveforms) {
    let bytes =
        write_points(plot, points, &points_of(plot, points)[..], Vec::new()).expect("written");
    let path = scratch(name);
    std::fs::write(&path, bytes).expect("saved");
    // SAFETY: the file is this test's own, in its temporary directory, and
    // nothing modifies or truncates it; removing it unlinks its name, which
    // leaves the mapped file as it is.
    let file = unsafe { Waveforms::open(&path) }.expect("read");
    (path, file)
}

#[test]
fn the_same_plot_writes_the_same_bytes_from_points_or_columns() {
    for complex in [false, true] {
        let plot = plot(5, complex);
        let points = 3 * rows_per_batch(plot.width()) + 11;
        let raw = points_of(&plot, points);
        let first = write_points(&plot, points, &raw[..], Vec::new()).expect("first");
        let second = write_points(&plot, points, &raw[..], Vec::new()).expect("second");
        assert_eq!(first, second);
        let columns = columns_of(&plot, points);
        let borrowed: Vec<&[f64]> = columns.iter().map(Vec::as_slice).collect();
        let third = write_columns(&plot, &borrowed, Vec::new()).expect("third");
        assert_eq!(first, third);
    }
}

#[test]
fn the_values_read_back_as_written() {
    let plot = plot(4, true);
    let points = 2 * rows_per_batch(plot.width()) + 3;
    let (path, file) = written("complex.arrow", &plot, points);
    assert_eq!(file.points(), points);
    assert!(file.complex());
    assert_eq!(file.vectors(), &plot.vectors[..]);
    assert_eq!(file.columns(), &plot.columns()[..]);
    let Values::Complex { real, imaginary } = file.vector(2).expect("vector 2") else {
        panic!("a complex vector read as real");
    };
    assert!(file.borrows(&real) && file.borrows(&imaginary));
    assert_eq!(real.slices().count(), 3);
    let expected = |column: usize| (0..points).map(|p| value(column, p)).collect::<Vec<_>>();
    assert_eq!(real.to_vec(), expected(4));
    assert_eq!(imaginary.to_vec(), expected(5));
    assert_eq!(file.column(5).expect("column 5").to_vec(), expected(5));
    std::fs::remove_file(path).expect("removed");
}

#[test]
fn batches_follow_the_rule() {
    // 1,024 columns: 1,024 rows a batch, 8 MiB.
    let wide = plot(1024, false);
    let rows = rows_per_batch(1024);
    assert_eq!(rows * 1024 * 8, BATCH_BYTES);
    for (points, expected) in [
        (0, vec![]),
        (1, vec![1]),
        (rows - 1, vec![rows - 1]),
        (rows, vec![rows]),
        (rows + 1, vec![rows, 1]),
        (2 * rows + rows / 2, vec![rows, rows, rows / 2]),
    ] {
        let (path, file) = written("batches.arrow", &wide, points);
        assert_eq!(file.batch_rows(), expected, "{points} points");
        assert_eq!(file.points(), points);
        std::fs::remove_file(path).expect("removed");
    }
    // A complex plot's batches count its columns, two a vector: 512
    // complex vectors make 1,024 columns.
    let (path, file) = written("complex_batches.arrow", &plot(512, true), rows + 2);
    assert_eq!(file.batch_rows(), vec![rows, 2]);
    std::fs::remove_file(path).expect("removed");
}

#[test]
fn a_plot_under_8_mib_can_be_two_batches() {
    // 810 columns and 1,290 rows are 8,359,200 bytes of values, under 8
    // MiB; but a batch is 1,288 rows, 8 MiB rounded down to a multiple of 8
    // rows, so the plot is two batches.
    let (columns, points) = (810, 1290);
    assert!(columns * points * 8 < BATCH_BYTES);
    let (path, file) = written("boundary.arrow", &plot(columns, false), points);
    assert_eq!(file.batch_rows(), vec![1288, 2]);
    std::fs::remove_file(path).expect("removed");
}

#[test]
fn a_plot_so_wide_that_8_mib_is_fewer_than_8_rows_has_batches_of_8() {
    let columns = BATCH_BYTES / 64 + 1;
    assert_eq!(rows_per_batch(columns), 8);
    let (path, file) = written("wide.arrow", &plot(columns, false), 17);
    assert_eq!(file.batch_rows(), vec![8, 8, 1]);
    let last = file.column(columns - 1).expect("the last column");
    assert_eq!(
        last.to_vec(),
        (0..17).map(|p| value(columns - 1, p)).collect::<Vec<_>>()
    );
    std::fs::remove_file(path).expect("removed");
}

#[test]
fn a_plot_of_300_000_vectors_and_no_points_opens_and_reads() {
    // Its schema, a field, a type and two metadata pairs of each column,
    // in the schema's message and in the footer, is more than the million
    // tables that a flatbuffer's verifier allows by default; the reader
    // allows a quarter of a flatbuffer's bytes, which no flatbuffer exceeds,
    // so that every plot that the writer writes opens, however wide.
    let vectors = 300_000;
    let wide = Plot {
        name: "Operating Point".to_string(),
        complex: false,
        vectors: (0..vectors)
            .map(|k| Vector {
                name: format!("v{k}"),
                kind: "voltage".to_string(),
                unit: "V".to_string(),
            })
            .collect(),
    };
    let (path, file) = written("widest.arrow", &wide, 0);
    assert_eq!(file.vectors().len(), vectors);
    assert_eq!(file.points(), 0);
    for index in [0, vectors / 2, vectors - 1] {
        assert!(file.column(index).expect("a column").is_empty());
    }
    assert_eq!(file.last("v299999"), Some(vectors - 1));
    std::fs::remove_file(path).expect("removed");
}

#[test]
fn what_the_writer_refuses() {
    let two = plot(2, false);
    assert_eq!(
        write_points(&two, 3, &[0u8; 40][..], Vec::new()).map(|_| ()),
        Err(WriteError(
            "the plot's values end within points 0 to 3 of 3".to_string()
        ))
    );
    let empty = Plot {
        name: "Operating Point".to_string(),
        complex: false,
        vectors: vec![],
    };
    assert!(
        write_points(&empty, 0, &[][..], Vec::new())
            .is_err_and(|error| error.0.contains("has no vectors"))
    );
    let short: &[f64] = &[1.0];
    let long: &[f64] = &[1.0, 2.0];
    assert!(
        write_columns(&two, &[short, long], Vec::new())
            .is_err_and(|error| error.0 == "column 1 holds 2 points, where column 0 holds 1")
    );
    assert!(
        write_columns(&two, &[short], Vec::new())
            .is_err_and(|error| error.0.contains("has 2 columns, and 1 were given"))
    );
}

#[test]
fn it_reads_no_more_than_the_plots_values() {
    let plot = plot(3, false);
    let mut raw = points_of(&plot, 10);
    raw.extend_from_slice(b"the next plot");
    let mut input = &raw[..];
    write_points(&plot, 10, &mut input, Vec::new()).expect("written");
    assert_eq!(input, b"the next plot");
}

#[test]
fn a_callers_keys_are_in_the_schema_and_the_same_plot_without_them_is_as_before() {
    let plot = plot(3, false);
    let points = 5;
    let raw = points_of(&plot, points);
    let keys = [
        ("ledare.look.block", "//blocks/strongarm"),
        ("ledare.look.pdk", "gf180mcuD"),
    ];
    let with = write_points_with(&plot, &keys, points, &raw[..], Vec::new()).expect("with");
    let columns = columns_of(&plot, points);
    let borrowed: Vec<&[f64]> = columns.iter().map(Vec::as_slice).collect();
    assert_eq!(
        with,
        write_columns_with(&plot, &keys, &borrowed, Vec::new()).expect("from columns")
    );
    // No key, the bytes that the writer wrote before it took keys.
    assert_eq!(
        write_points_with(&plot, &[], points, &raw[..], Vec::new()).expect("none"),
        write_points(&plot, points, &raw[..], Vec::new()).expect("as before")
    );
    let path = scratch("keyed.arrow");
    std::fs::write(&path, &with).expect("saved");
    // SAFETY: the test's own file, which nothing modifies.
    let file = unsafe { Waveforms::open(&path) }.expect("a plot of keys reads");
    assert_eq!(file.key("ledare.look.pdk"), Some("gf180mcuD"));
    assert_eq!(file.key(PLOT_KEY), Some("Transient Analysis"));
    assert_eq!(
        file.keys(),
        vec![
            ("ledare.look.block", "//blocks/strongarm"),
            ("ledare.look.pdk", "gf180mcuD")
        ]
    );
    assert_eq!(file.failed(), None);
    std::fs::remove_file(path).expect("removed");
}

#[test]
fn a_key_of_the_formats_own_or_given_twice_is_refused() {
    let plot = plot(2, false);
    for (keys, said) in [
        (
            vec![(VERSION_KEY, "3")],
            "the plot \"Transient Analysis\" is given the format's own key \"ledare.waveforms.version\"",
        ),
        (
            vec![(PLOT_KEY, "ac")],
            "the plot \"Transient Analysis\" is given the format's own key \"ledare.waveforms.plot\"",
        ),
        (
            vec![(FAILED_KEY, ABORTED), (FAILED_KEY, FAILED_AFTER)],
            "the plot \"Transient Analysis\" is given the key \"ledare.waveforms.failed\" twice",
        ),
    ] {
        assert_eq!(
            write_points_with(&plot, &keys, 0, &[][..], Vec::new()),
            Err(WriteError(said.to_string()))
        );
    }
}

#[test]
fn a_marked_plot_is_refused_unless_its_caller_asks_for_one() {
    let plot = plot(3, false);
    for (name, mark, points) in [
        ("aborted.arrow", ABORTED, 7),
        ("after.arrow", FAILED_AFTER, 2),
        // A plot that counts as not written: no rows, and the mark.
        ("none.arrow", ABORTED, 0),
    ] {
        let raw = points_of(&plot, points);
        let bytes = write_points_with(&plot, &[(FAILED_KEY, mark)], points, &raw[..], Vec::new())
            .expect("marked");
        let path = scratch(name);
        std::fs::write(&path, bytes).expect("saved");
        // SAFETY: the test's own file, which nothing modifies.
        let refused = unsafe { Waveforms::open(&path) }.expect_err("a marked plot refused");
        assert_eq!(
            refused.0,
            format!(
                "the plot is marked as of an analysis that failed (ledare.waveforms.failed \
                 {mark:?}): it holds what ngspice stored of it, which its session's result \
                 records"
            )
        );
        assert!(!refused.is_machine());
        // SAFETY: as above.
        let stored = unsafe { Waveforms::open_as_stored(&path) }.expect("asked for");
        assert_eq!(stored.failed(), Some(mark));
        assert_eq!(stored.points(), points);
        assert_eq!(stored.vectors(), &plot.vectors[..]);
        assert_eq!(stored.batch_rows().len(), usize::from(points > 0));
        let file = std::fs::File::open(&path).expect("opened");
        // SAFETY: as above.
        assert!(unsafe { Waveforms::open_file(&file) }.is_err());
        // SAFETY: as above.
        let stored = unsafe { Waveforms::open_file_as_stored(&file) }.expect("asked for");
        assert_eq!(stored.failed(), Some(mark));
        std::fs::remove_file(path).expect("removed");
    }
}
