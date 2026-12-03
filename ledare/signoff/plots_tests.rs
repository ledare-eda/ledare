// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A period that names its plot's rows, as a report reads it: its times
//! and each series, a column's or a channel's current signed by its
//! columns, from its row, first its start's point; none of the rows where
//! its row is the plot's end; across a plot's record batches; held whole as
//! the readings action would have written it; and what a report refuses of
//! it, as a fault of the build's.

use std::path::{Path, PathBuf};

use buffa::MessageField;
use readings_rust_proto::ledare::pool_readings::{
    Cycled, CycledDevice, CycledTerminal, Signed, Stored, StoredDevice, StoredTerminal,
};
use waveforms_write::{Plot, Vector, write_points};

use super::{Plots, Pool};
use crate::channel_current;

/// A directory of the test's own, emptied first.
pub(crate) fn scratch(name: &str) -> PathBuf {
    let base = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let path = base.join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("a scratch directory");
    path
}

/// A transient's plot of `names`' columns, `time` first, of `points`
/// points, column `c` at point `p` `value(c, p)`, written as the kernel
/// writes it into `<directory>/<session>/<file>`.
pub(crate) fn written(
    directory: &Path,
    session: &str,
    file: &str,
    names: &[&str],
    points: usize,
    value: impl Fn(usize, usize) -> f64,
) {
    let plot = Plot {
        name: "Transient Analysis".to_string(),
        complex: false,
        vectors: names
            .iter()
            .map(|name| Vector {
                name: name.to_string(),
                kind: "voltage".to_string(),
            })
            .collect(),
    };
    let mut raw = Vec::with_capacity(points * names.len() * 8);
    for p in 0..points {
        for c in 0..names.len() {
            raw.extend_from_slice(&value(c, p).to_le_bytes());
        }
    }
    let bytes = write_points(&plot, points, &raw[..], Vec::new()).expect("written");
    let session = directory.join(session);
    std::fs::create_dir_all(&session).expect("the session's directory");
    std::fs::write(session.join(file), bytes).expect("the plot");
}

/// A terminal named `name` of `column`, signed where `signed`, of `first`.
fn terminal(name: &str, column: u32, signed: Option<(u32, u32)>, first: f64) -> StoredTerminal {
    StoredTerminal {
        name: name.to_string(),
        column,
        signed: match signed {
            Some((drain, source)) => MessageField::some(Signed {
                drain,
                source,
                ..Default::default()
            }),
            None => MessageField::none(),
        },
        first,
        ..Default::default()
    }
}

/// A period of the plot `s/0_0.arrow` of results directory 0, its times
/// column 0, from `row`, starting at `start`, of `terminals`, of one device,
/// `M1`.
fn stored(row: u64, start: f64, terminals: Vec<StoredTerminal>) -> Stored {
    Stored {
        session: "s".to_string(),
        plot: "0_0.arrow".to_string(),
        row,
        start,
        devices: vec![StoredDevice {
            name: "M1".to_string(),
            terminals,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The plots of `directory`, the pool's one results directory.
fn plots(directory: &Path) -> Plots {
    // SAFETY: the test's own directory, which nothing else writes while it
    // reads it.
    unsafe { Plots::new(vec![directory.to_path_buf()], Vec::new(), Vec::new()) }
}

/// `values`' bits.
fn bits(values: &[f64]) -> Vec<u64> {
    values.iter().map(|v| v.to_bits()).collect()
}

#[test]
fn a_period_is_its_start_and_the_rows_from_its_row() {
    let directory = scratch("period");
    written(
        &directory,
        "s",
        "0_0.arrow",
        &["time", "v(d)", "v(s)"],
        4,
        |c, p| (10 * c + p) as f64,
    );
    let found = stored(
        2,
        1.5,
        vec![terminal("d", 1, None, 11.5), terminal("s", 2, None, -0.0)],
    );
    let plots = plots(&directory);
    let period = plots.period(Pool::Pool, &found).expect("the period");
    assert_eq!(period.points(), 3);
    assert_eq!(period.times(), Ok(vec![1.5, 2.0, 3.0]));
    assert_eq!(period.series(0, 0), Ok(vec![11.5, 12.0, 13.0]));
    assert_eq!(
        bits(&period.series(0, 1).expect("the source's")),
        bits(&[-0.0, 22.0, 23.0])
    );
    assert_eq!(
        period.cycled(),
        Ok(Cycled {
            times: vec![1.5, 2.0, 3.0],
            devices: vec![CycledDevice {
                name: "M1".to_string(),
                terminals: vec![
                    CycledTerminal {
                        name: "d".to_string(),
                        values: vec![11.5, 12.0, 13.0],
                        ..Default::default()
                    },
                    CycledTerminal {
                        name: "s".to_string(),
                        values: vec![-0.0, 22.0, 23.0],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        })
    );
    // From the plot's end: its start's point alone.
    let at_end = stored(4, 3.0, vec![terminal("d", 1, None, 13.0)]);
    let period = plots.period(Pool::Pool, &at_end).expect("the period");
    assert_eq!(period.points(), 1);
    assert_eq!(period.times(), Ok(vec![3.0]));
    assert_eq!(period.series(0, 0), Ok(vec![13.0]));
    let _ = std::fs::remove_dir_all(&directory);
}

/// A channel's current is its magnitude's column signed at each row by its
/// drain's column less its source's: positive where the drain is above,
/// negative below, zero where they are equal, NaN of a NaN; its first point
/// as given.
#[test]
fn a_channels_current_is_signed_by_its_drain_less_its_source() {
    let directory = scratch("signed");
    let drains = [0.0, 1.0, 0.0, 0.5, f64::NAN];
    let sources = [0.0, 0.0, 1.0, 0.5, 0.0];
    let magnitudes = [9.0, -2e-6, -3e-6, 4e-6, 5e-6];
    written(
        &directory,
        "s",
        "0_0.arrow",
        &["time", "id", "v(d)", "v(s)"],
        5,
        |c, p| match c {
            0 => p as f64,
            1 => magnitudes[p],
            2 => drains[p],
            _ => sources[p],
        },
    );
    let found = stored(1, 0.5, vec![terminal("id", 1, Some((2, 3)), 7.0)]);
    let plots = plots(&directory);
    let period = plots.period(Pool::Pool, &found).expect("the period");
    let series = period.series(0, 0).expect("the current");
    let expected: Vec<f64> = std::iter::once(7.0)
        .chain((1..5).map(|p| channel_current(drains[p], sources[p], magnitudes[p])))
        .collect();
    assert_eq!(bits(&series), bits(&expected));
    assert_eq!(series[1], 2e-6);
    assert_eq!(series[2], -3e-6);
    assert_eq!(series[3], 0.0);
    assert!(series[4].is_nan());
    let _ = std::fs::remove_dir_all(&directory);
}

/// The pool's results directories are one list, the PDK models' and then
/// the mismatch models', by whose position a period names one.
#[test]
fn a_period_names_its_directory_in_the_pools_list() {
    let (first, mismatch) = (scratch("list_first"), scratch("list_mismatch"));
    written(&mismatch, "s", "0_0.arrow", &["time", "v(d)"], 2, |c, p| {
        (100 * c + p) as f64
    });
    // SAFETY: the test's own directories, which nothing else writes while
    // it reads them.
    let plots = unsafe { Plots::new(vec![first.clone()], vec![mismatch.clone()], Vec::new()) };
    let found = Stored {
        results: 1,
        ..stored(1, 0.5, vec![terminal("d", 1, None, 100.5)])
    };
    let period = plots.period(Pool::Pool, &found).expect("the period");
    assert_eq!(period.series(0, 0), Ok(vec![100.5, 101.0]));
    let _ = std::fs::remove_dir_all(&first);
    let _ = std::fs::remove_dir_all(&mismatch);
}

/// A plot so wide that it is several record batches: a period from within
/// the second reads the batches from it, each slice of the same rows.
#[test]
fn a_period_reads_its_rows_across_record_batches() {
    let directory = scratch("batches");
    // 4,096 columns, so 256 rows a batch: 600 points are three batches.
    let mut names = vec!["time".to_string()];
    names.extend((1..4096).map(|c| format!("v(n{c})")));
    let named: Vec<&str> = names.iter().map(String::as_str).collect();
    written(&directory, "s", "0_0.arrow", &named, 600, |c, p| {
        (c * 1000 + p) as f64
    });
    let found = stored(
        300,
        299.5,
        vec![
            terminal("a", 7, None, 7299.5),
            terminal("b", 4095, Some((1, 2)), 0.0),
        ],
    );
    let plots = plots(&directory);
    let period = plots.period(Pool::Pool, &found).expect("the period");
    let mut sizes = Vec::new();
    let mut times = Vec::new();
    let mut first = Vec::new();
    period
        .batches::<crate::Raised>(&[&found.devices[0].terminals[0]], |at, series| {
            sizes.push(at.len());
            assert_eq!(series[0].len(), at.len());
            times.extend_from_slice(at);
            first.extend_from_slice(series[0]);
            Ok(())
        })
        .expect("read");
    assert_eq!(sizes, [1, 212, 88]);
    let expected: Vec<f64> = std::iter::once(299.5)
        .chain((300..600).map(|p| p as f64))
        .collect();
    assert_eq!(times, expected);
    let expected: Vec<f64> = std::iter::once(7299.5)
        .chain((300..600).map(|p| (7000 + p) as f64))
        .collect();
    assert_eq!(first, expected);
    let signed = period.series(0, 1).expect("the signed");
    assert_eq!(signed.len(), 301);
    // The drain, column 1, is below the source, column 2: negative.
    assert_eq!(signed[1], -(4_095_000.0 + 300.0));
    let _ = std::fs::remove_dir_all(&directory);
}

/// What the check refuses of a period, a ValueError, which fails its
/// action: a directory that it isn't given, a name that isn't one entry, a
/// plot that isn't there, a recipe of a column that the plot lacks, and a
/// row past the plot's end.
#[test]
fn what_a_report_refuses_of_a_period() {
    let directory = scratch("refused");
    written(
        &directory,
        "s",
        "0_0.arrow",
        &["time", "v(d)"],
        2,
        |c, p| (c + p) as f64,
    );
    let plots = plots(&directory);
    let words = |pool: Pool, found: &Stored| -> String {
        match plots.period(pool, found) {
            Ok(_) => panic!("read"),
            Err(raised) => {
                assert_eq!(raised.class, crate::Class::ValueError);
                raised.words
            }
        }
    };
    let base = stored(1, 0.5, vec![terminal("d", 1, None, 1.5)]);
    assert!(
        words(
            Pool::Pool,
            &Stored {
                results: 1,
                ..base.clone()
            }
        )
        .contains("directory 1, of the 1 that the check is given")
    );
    assert!(words(Pool::Channels, &base).contains("directory 0, of the 0"));
    // A recipe of a column past the plot's.
    let mut wide = base.clone();
    wide.devices[0].terminals[0].column = 2;
    assert!(
        words(Pool::Pool, &wide).contains("has 2 columns, where a period's recipe names column 2")
    );
    let mut signed = base.clone();
    signed.devices[0].terminals[0].signed = MessageField::some(Signed {
        drain: 1,
        source: 5,
        ..Default::default()
    });
    assert!(words(Pool::Pool, &signed).contains("names column 5"));
    let late = Stored {
        time: 3,
        ..base.clone()
    };
    assert!(words(Pool::Pool, &late).contains("names column 3"));
    for (session, plot) in [("..", "0_0.arrow"), ("s", "../s/0_0.arrow"), ("", "x")] {
        let found = Stored {
            session: session.to_string(),
            plot: plot.to_string(),
            ..base.clone()
        };
        assert!(words(Pool::Pool, &found).contains("isn't one entry of a directory"));
    }
    let missing = Stored {
        plot: "0_1.arrow".to_string(),
        ..base.clone()
    };
    assert!(words(Pool::Pool, &missing).contains("doesn't read"));
    let past = Stored { row: 3, ..base };
    assert!(words(Pool::Pool, &past).contains("begins at row 3, of its 2 points"));
    let _ = std::fs::remove_dir_all(&directory);
}

/// The readings resolved: each period that names its plot's rows held
/// whole in its place, of the pool's results or the pool of channels' by the
/// field that holds it, and every other byte as it is, a shared reading's
/// `same_as` among them, so that a file resolves to the bytes of the same
/// readings with each period held; of the hot carrier check's, its pool's
/// part and its channels alike; and of bytes of no message, a DecodeError.
#[test]
fn readings_resolve_to_the_periods_that_they_name() {
    use buffa::Message;
    use channel_readings_rust_proto::ledare::HotCarriersReadings;
    use readings_rust_proto::ledare::PoolReadings;
    use readings_rust_proto::ledare::pool_readings::Reading;
    use readings_rust_proto::ledare::pool_readings::reading::Measured;

    let pool = scratch("resolved_pool");
    let channels = scratch("resolved_channels");
    for (directory, base) in [(&pool, 0.0), (&channels, 100.0)] {
        written(directory, "s", "0_0.arrow", &["time", "v(d)"], 3, |c, p| {
            base + (10 * c + p) as f64
        });
    }
    let stored = stored(1, 0.5, vec![terminal("d", 1, None, 10.5)]);
    let reading = |condition: &str, measured: Measured| Reading {
        state: "cycling".to_string(),
        condition: condition.to_string(),
        measured: Some(measured),
        ..Default::default()
    };
    let cycled = |base: f64| Cycled {
        times: vec![0.5, base + 1.0, base + 2.0],
        devices: vec![CycledDevice {
            name: "M1".to_string(),
            terminals: vec![CycledTerminal {
                name: "d".to_string(),
                values: vec![10.5, base + 11.0, base + 12.0],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let readings = |measured: Measured| {
        vec![
            reading("tt", measured),
            reading("tt, passives ll", Measured::SameAs(0)),
        ]
    };
    let of = |measured: Measured, error: &str| PoolReadings {
        spec: true,
        read: true,
        currents: readings(measured.clone()),
        voltages: readings(measured),
        error: error.to_string(),
        ..Default::default()
    };
    // SAFETY: the test's own directories, which nothing else writes while it
    // reads them.
    let plots = unsafe { Plots::new(vec![pool.clone()], Vec::new(), vec![channels.clone()]) };
    let named = of(Measured::Stored(Box::new(stored.clone())), "");
    let held = of(Measured::Cycled(Box::new(cycled(0.0))), "");
    assert_eq!(
        super::resolved(&named.encode_to_vec(), false, &plots),
        Ok(held.encode_to_vec())
    );
    let hot = |measured: Measured, part: PoolReadings| HotCarriersReadings {
        pool: MessageField::some(part),
        channels: readings(measured),
        ..Default::default()
    };
    let named = hot(Measured::Stored(Box::new(stored)), named);
    let held = hot(Measured::Cycled(Box::new(cycled(100.0))), held);
    assert_eq!(
        super::resolved(&named.encode_to_vec(), true, &plots),
        Ok(held.encode_to_vec())
    );
    // Readings that name no plot are as they are.
    let bytes = of(Measured::Cycled(Box::new(cycled(0.0))), "an error").encode_to_vec();
    assert_eq!(super::resolved(&bytes, false, &Plots::none()), Ok(bytes));
    assert!(
        super::resolved(&[0x32, 0x05, 0x0a], false, &plots)
            .is_err_and(|raised| raised.class == crate::Class::DecodeError)
    );
    let _ = std::fs::remove_dir_all(&pool);
    let _ = std::fs::remove_dir_all(&channels);
}
