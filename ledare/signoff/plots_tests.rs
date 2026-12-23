// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A period that names its plot's rows, as a report reads it: its times
//! and each series, a column's or a channel's current signed by its
//! columns, from its row, first its start's point; none of the rows where
//! its row is the plot's end; across a plot's record batches; held whole as
//! the readings action would have written it; what a report refuses of it,
//! as a fault of the build's; and a plot that isn't the one that the
//! readings were read of, refused.

use std::path::{Path, PathBuf};

use buffa::MessageField;
use readings_rust_proto::ledare::pool_readings::{
    Cycled, CycledDevice, CycledTerminal, Signed, Stored, StoredDevice, StoredShare,
    StoredTerminal, StoredWire,
};
use waveforms_read::Waveforms;
use waveforms_write::{Plot, Vector, write_points};

use super::{Plots, shape_of};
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
                unit: "V".to_string(),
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

/// `found` with the shape of the plot that it names in `directory`, the
/// results directory at its position, as the readings action records it
/// (`shape_of`).
pub(crate) fn bound(directory: &Path, found: Stored) -> Stored {
    let path = directory.join(&found.session).join(&found.plot);
    // SAFETY: the test's own file, which nothing writes while it reads it;
    // the map is dropped before this returns.
    let plot = unsafe { Waveforms::open(&path) }.expect("the plot");
    Stored {
        shape: MessageField::some(shape_of(&plot)),
        ..found
    }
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
    unsafe { Plots::new(vec![("ordinary".to_string(), directory.to_path_buf())]) }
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
    let found = bound(
        &directory,
        stored(
            2,
            1.5,
            vec![terminal("d", 1, None, 11.5), terminal("s", 2, None, 21.5)],
        ),
    );
    let plots = plots(&directory);
    let period = plots.period(&found).expect("the period");
    assert_eq!(period.points(), 3);
    assert_eq!(period.times(), Ok(vec![1.5, 2.0, 3.0]));
    assert_eq!(period.series(0, 0), Ok(vec![11.5, 12.0, 13.0]));
    assert_eq!(
        bits(&period.series(0, 1).expect("the source's")),
        bits(&[21.5, 22.0, 23.0])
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
                        values: vec![21.5, 22.0, 23.0],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        })
    );
    // From the plot's end: its start's point alone.
    let at_end = bound(
        &directory,
        stored(4, 3.0, vec![terminal("d", 1, None, 13.0)]),
    );
    let period = plots.period(&at_end).expect("the period");
    assert_eq!(period.points(), 1);
    assert_eq!(period.times(), Ok(vec![3.0]));
    assert_eq!(period.series(0, 0), Ok(vec![13.0]));
    let _ = std::fs::remove_dir_all(&directory);
}

/// A channel's current is its magnitude's column signed at each row by its
/// drain's column less its source's: positive where the drain is above,
/// negative below, zero where they are equal, NaN of a NaN; its first point
/// interpolated of the signed rows at either side of the start.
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
    // Half way from 0, the first row's, signed by an equal drain and
    // source, to the second's 2e-6.
    let found = bound(
        &directory,
        stored(1, 0.5, vec![terminal("id", 1, Some((2, 3)), 1e-6)]),
    );
    let plots = plots(&directory);
    let period = plots.period(&found).expect("the period");
    let series = period.series(0, 0).expect("the current");
    let expected: Vec<f64> = std::iter::once(1e-6)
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
    let plots = unsafe {
        Plots::new(vec![
            ("ordinary".to_string(), first.clone()),
            ("mismatch".to_string(), mismatch.clone()),
        ])
    };
    let found = bound(
        &mismatch,
        Stored {
            results: 1,
            ..stored(1, 0.5, vec![terminal("d", 1, None, 100.5)])
        },
    );
    let period = plots.period(&found).expect("the period");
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
    let found = bound(
        &directory,
        stored(
            300,
            299.5,
            vec![
                terminal("a", 7, None, 7299.5),
                terminal("b", 4095, Some((1, 2)), -4_095_299.5),
            ],
        ),
    );
    let plots = plots(&directory);
    let period = plots.period(&found).expect("the period");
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
    // The period, and its one device's first terminal's series, read.
    let words = |found: &Stored| -> String {
        match plots.period(found).and_then(|period| period.series(0, 0)) {
            Ok(_) => panic!("read"),
            Err(raised) => {
                assert_eq!(raised.class, crate::Class::ValueError);
                raised.words
            }
        }
    };
    let base = bound(
        &directory,
        stored(1, 0.5, vec![terminal("d", 1, None, 1.5)]),
    );
    assert!(
        words(&Stored {
            results: 1,
            ..base.clone()
        })
        .contains("directory 1, of the 1 that the check is given")
    );
    assert!(
        Plots::none()
            .period(&base)
            .err()
            .expect("missing directory")
            .words
            .contains("directory 0, of the 0")
    );
    // A recipe of a column past the plot's.
    let mut wide = base.clone();
    wide.devices[0].terminals[0].column = 2;
    assert!(words(&wide).contains("has 2 columns, where a period's recipe names column 2"));
    let mut signed = base.clone();
    signed.devices[0].terminals[0].signed = MessageField::some(Signed {
        drain: 1,
        source: 5,
        ..Default::default()
    });
    assert!(words(&signed).contains("names column 5"));
    let late = Stored {
        time: 3,
        ..base.clone()
    };
    assert!(words(&late).contains("names column 3"));
    for (session, plot) in [("..", "0_0.arrow"), ("s", "../s/0_0.arrow"), ("", "x")] {
        let found = Stored {
            session: session.to_string(),
            plot: plot.to_string(),
            ..base.clone()
        };
        assert!(words(&found).contains("isn't one entry of a directory"));
    }
    let missing = Stored {
        plot: "0_1.arrow".to_string(),
        ..base.clone()
    };
    assert!(words(&missing).contains("doesn't read"));
    let past = Stored { row: 3, ..base };
    assert!(words(&past).contains("begins at row 3, of its 2 points"));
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
    // Of the same times, the channels' values 100 more.
    for (directory, base) in [(&pool, 0.0), (&channels, 100.0)] {
        written(directory, "s", "0_0.arrow", &["time", "v(d)"], 3, |c, p| {
            if c == 0 {
                p as f64
            } else {
                base + (10 * c + p) as f64
            }
        });
    }
    let base_stored = stored(1, 0.5, vec![terminal("d", 1, None, 10.5)]);
    let mut channel_stored = bound(
        &channels,
        stored(1, 0.5, vec![terminal("d", 1, None, 110.5)]),
    );
    channel_stored.results = 1;
    let stored = bound(&pool, base_stored);
    let reading = |condition: &str, measured: Measured| Reading {
        state: "cycling".to_string(),
        condition: condition.to_string(),
        measured: Some(measured),
        ..Default::default()
    };
    let cycled = |base: f64| Cycled {
        times: vec![0.5, 1.0, 2.0],
        devices: vec![CycledDevice {
            name: "M1".to_string(),
            terminals: vec![CycledTerminal {
                name: "d".to_string(),
                values: vec![base + 10.5, base + 11.0, base + 12.0],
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
    let plots = unsafe {
        Plots::new(vec![
            ("ordinary".to_string(), pool.clone()),
            ("ordinary".to_string(), channels.clone()),
        ])
    };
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
    let named = hot(Measured::Stored(Box::new(channel_stored)), named);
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

/// A plot that isn't the one that the readings were read of, though every
/// index that they hold is within it, is refused, in words that say that
/// the readings and the results aren't of one build, naming the plot: one
/// of the same shape whose values at the start differ, as where a PDK's
/// models changed and the request's digest didn't; one whose times put the
/// period's first row elsewhere; one of the same values about the start but
/// more points, a file of another length; one of the same length whose
/// footer differs, a vector renamed alike in length; and readings that hold
/// no shape. The plot that they were read of is read; and the resolver
/// refuses another plot as a report does.
#[test]
fn a_plot_of_another_build_is_refused() {
    use buffa::Message;
    use readings_rust_proto::ledare::PoolReadings;
    use readings_rust_proto::ledare::pool_readings::Reading;
    use readings_rust_proto::ledare::pool_readings::reading::Measured;

    let read = scratch("another_read");
    let plot = |directory: &Path, names: &[&str], points: usize, value: fn(usize, usize) -> f64| {
        written(directory, "s", "0_0.arrow", names, points, value);
    };
    plot(&read, &["time", "v(d)"], 4, |c, p| (10 * c + p) as f64);
    let found = bound(&read, stored(2, 1.5, vec![terminal("d", 1, None, 11.5)]));
    // The plot that the readings were read of.
    let plots_of = |directory: &Path| plots(directory);
    let same = plots_of(&read);
    let period = same.period(&found).expect("the period");
    assert_eq!(period.series(0, 0), Ok(vec![11.5, 12.0, 13.0]));
    // Of `directory`'s plot, what the report refuses, by the period or by
    // reading its series.
    let refused = |directory: &Path, found: &Stored| -> String {
        let plots = plots_of(directory);
        match plots.period(found).and_then(|period| period.series(0, 0)) {
            Ok(_) => panic!("read"),
            Err(raised) => {
                assert_eq!(raised.class, crate::Class::ValueError);
                assert!(
                    raised.words.starts_with(
                        "the plot 0_0.arrow of the session s isn't the one that the readings \
                         were read of: "
                    ),
                    "{}",
                    raised.words
                );
                assert!(
                    raised
                        .words
                        .ends_with("; the readings and the results aren't of one build"),
                    "{}",
                    raised.words
                );
                raised.words
            }
        }
    };
    let values = scratch("another_values");
    plot(&values, &["time", "v(d)"], 4, |c, p| {
        (10 * c + p) as f64 + if c == 1 { 0.25 } else { 0.0 }
    });
    assert_eq!(
        bound(&values, found.clone()).shape,
        found.shape,
        "the same shape"
    );
    assert!(refused(&values, &found).contains(
        "terminal d's series is 11.75 at the period's start, 1.5 s, where the readings hold 11.5"
    ));
    let times = scratch("another_times");
    plot(&times, &["time", "v(d)"], 4, |c, p| {
        if c == 0 {
            p as f64 + 0.6
        } else {
            (10 * c + p) as f64
        }
    });
    assert_eq!(bound(&times, found.clone()).shape, found.shape);
    assert!(refused(&times, &found).contains(
        "its rows after the period's start, 1.5 s, begin at row 1, where the readings name row 2"
    ));
    let longer = scratch("another_length");
    // Twelve points, whose columns' buffers are longer than four's, each
    // padded to 64 bytes.
    plot(&longer, &["time", "v(d)"], 12, |c, p| (10 * c + p) as f64);
    let held = found.shape.as_option().expect("a shape").length;
    let length = bound(&longer, found.clone())
        .shape
        .as_option()
        .expect("a shape")
        .length;
    assert!(refused(&longer, &found).contains(&format!(
        "its file is {length} bytes, where the readings hold {held}"
    )));
    let renamed = scratch("another_footer");
    plot(&renamed, &["time", "v(e)"], 4, |c, p| (10 * c + p) as f64);
    let shape = bound(&renamed, found.clone()).shape;
    let shape = shape.as_option().expect("a shape");
    assert_eq!(shape.length, held);
    assert!(refused(&renamed, &found).contains("its footer's SHA-256 is "));
    let unshaped = Stored {
        shape: MessageField::none(),
        ..found.clone()
    };
    assert!(refused(&read, &unshaped).contains("the readings hold none of its shape"));
    // The resolver holds the plot to the readings alike.
    let readings = PoolReadings {
        read: true,
        currents: vec![Reading {
            state: "cycling".to_string(),
            condition: "tt".to_string(),
            measured: Some(Measured::Stored(Box::new(found))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let bytes = readings.encode_to_vec();
    assert!(super::resolved(&bytes, false, &plots_of(&read)).is_ok());
    assert!(
        super::resolved(&bytes, false, &plots_of(&values))
            .is_err_and(|raised| raised.words.contains("aren't of one build"))
    );
    for directory in [read, values, times, longer, renamed] {
        let _ = std::fs::remove_dir_all(&directory);
    }
}

/// A reading wider than buffa's default budget of its elements' memory,
/// 32 MiB, which a block's readings pass by their terminals' names and
/// recipes alone, is decoded as a report decodes it (`build_decode::options`):
/// of a period that names the rows of 150,000 MOSFETs' four terminals,
/// and of a DC state of 250,000 devices' four, which the resolver gives
/// every byte as it is.
#[test]
fn a_reading_past_the_decoders_default_budget_resolves() {
    use buffa::{DecodeOptions, Message};
    use readings_rust_proto::ledare::PoolReadings;
    use readings_rust_proto::ledare::pool_readings::reading::Measured;
    use readings_rust_proto::ledare::pool_readings::{Held, HeldDevice, Reading};

    let reading = |measured: Measured| Reading {
        state: "rest".to_string(),
        condition: "tt".to_string(),
        measured: Some(measured),
        ..Default::default()
    };
    // Over the default, under the lifted limit.
    let decodes = |encoded: &[u8]| {
        assert!(
            DecodeOptions::new()
                .decode_from_slice::<Reading>(encoded)
                .is_err(),
            "over the default budget"
        );
        assert!(
            build_decode::options()
                .decode_from_slice::<Reading>(encoded)
                .is_ok()
        );
    };
    let named = Stored {
        devices: (0..150_000)
            .map(|k| StoredDevice {
                name: format!("M{k}"),
                terminals: ["d", "g", "s", "b"]
                    .iter()
                    .zip(1..)
                    .map(|(name, column)| terminal(name, column, None, 1e-6))
                    .collect(),
                ..Default::default()
            })
            .collect(),
        ..stored(1, 0.5, Vec::new())
    };
    decodes(&reading(Measured::Stored(Box::new(named))).encode_to_vec());
    let held = Held {
        devices: (0..250_000)
            .map(|k| HeldDevice {
                name: format!("M{k}"),
                terminals: ["d", "g", "s", "b"].map(str::to_string).to_vec(),
                values: vec![1e-6; 4],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let held = reading(Measured::Held(Box::new(held)));
    decodes(&held.encode_to_vec());
    let bytes = PoolReadings {
        read: true,
        currents: vec![held],
        ..Default::default()
    }
    .encode_to_vec();
    assert_eq!(super::resolved(&bytes, false, &Plots::none()), Ok(bytes));
}

/// A period that starts among samples that aren't numbers: the report's
/// first point, a NaN, agrees with the readings' NaN of another sign and
/// payload, of a column and of a channel's signed current, and the series
/// read gives the readings' own; a NaN against a number, either way, is
/// another plot's.
#[test]
fn a_first_point_that_isnt_a_number_agrees_with_any_nan() {
    let nan = f64::NAN;
    let directory = scratch("nan_first");
    // Rows 1 and 2, either side of the start at 1.5, aren't numbers in the
    // magnitude's column; the drain is above the source.
    let magnitude = [5.0, nan, nan, 7.0];
    written(
        &directory,
        "s",
        "0_0.arrow",
        &["time", "id", "v(d)", "v(s)"],
        4,
        |c, p| match c {
            0 => p as f64,
            1 => magnitude[p],
            2 => 1.0,
            _ => 0.0,
        },
    );
    let numbers = scratch("nan_first_numbers");
    written(
        &numbers,
        "s",
        "0_0.arrow",
        &["time", "id", "v(d)", "v(s)"],
        4,
        |c, p| match c {
            0 => p as f64,
            1 => 5.0 + p as f64,
            2 => 1.0,
            _ => 0.0,
        },
    );
    // What the report computes of each recipe: a NaN, whose bits the held
    // one's differ from.
    let recomputed = |signed: bool| {
        let rows = super::Rows {
            row: 2,
            after: 2,
            points: 4,
        };
        let value = |row: usize| -> Result<f64, ()> {
            Ok(if signed {
                channel_current(1.0, 0.0, magnitude[row])
            } else {
                magnitude[row]
            })
        };
        super::first_point(rows, 1.5, |row| Ok(row as f64), value).expect("a first point")
    };
    let other = f64::from_bits(0xfff8_0000_0000_0123);
    for signed in [false, true] {
        let found = recomputed(signed);
        assert!(found.is_nan());
        assert_ne!(found.to_bits(), other.to_bits(), "another NaN's bits");
        let recipe = if signed { Some((2, 3)) } else { None };
        let of = |directory: &Path, first: f64| {
            bound(
                directory,
                stored(2, 1.5, vec![terminal("id", 1, recipe, first)]),
            )
        };
        let read = |directory: &Path, found: &Stored| {
            plots(directory)
                .period(found)
                .and_then(|period| period.series(0, 0))
        };
        // Any NaN agrees, and the series begins with the readings' own.
        let series = read(&directory, &of(&directory, other)).expect("a NaN agrees");
        assert_eq!(series[0].to_bits(), other.to_bits(), "{signed}");
        assert_eq!(series.len(), 3);
        // A number against the report's NaN, and a NaN against its number.
        for (directory, first) in [(&directory, 0.0), (&numbers, other)] {
            let words = read(directory, &of(directory, first))
                .expect_err("another plot's")
                .words;
            assert!(words.contains("aren't of one build"), "{signed}: {words}");
        }
    }
    let _ = std::fs::remove_dir_all(&directory);
    let _ = std::fs::remove_dir_all(&numbers);
}

#[test]
fn release_drops_cached_mapping_and_stream_channels_matches_batches() {
    let directory = scratch("stream_channels");
    let rows = 600usize;
    let width = 4096usize;
    let mut names = vec!["time".to_string()];
    names.extend((1..width).map(|c| format!("v(n{c})")));
    let name_refs: Vec<&str> = names.iter().map(String::as_str).collect();
    written(
        &directory,
        "s",
        "0_0.arrow",
        &name_refs,
        rows,
        |c, r| match c {
            0 => r as f64,
            1 => (r as f64) * 1e-6,
            2 => {
                if r.is_multiple_of(2) {
                    1.8
                } else {
                    0.0
                }
            }
            3 => {
                if r.is_multiple_of(2) {
                    0.0
                } else {
                    1.8
                }
            }
            4 => {
                if r.is_multiple_of(3) {
                    1.2
                } else {
                    -0.4
                }
            }
            5 => 0.1,
            _ => 0.0,
        },
    );
    let found = bound(
        &directory,
        stored(
            300,
            299.5,
            vec![
                // Shared drain/source signed channel (columns 2, 3)
                terminal(
                    "id_shared",
                    1,
                    Some((2, 3)),
                    channel_current(0.9, 0.9, 299.5e-6),
                ),
                terminal("d", 2, None, 0.9),
                terminal("s", 3, None, 0.9),
                // Separate drain/source signed channel (columns 4, 5)
                terminal(
                    "id_other",
                    1,
                    Some((4, 5)),
                    channel_current(0.4, 0.1, 299.5e-6),
                ),
                // Direct (unsigned) current channel
                terminal("id_direct", 1, None, 299.5e-6),
            ],
        ),
    );
    // Compute exact first points via `first_point` at 299.5 (between rows 299 and 300).
    let mut found = found;
    let interp_rows = super::Rows {
        row: 300,
        after: 300,
        points: rows,
    };
    let interp = |value: &dyn Fn(usize) -> f64| -> f64 {
        super::first_point::<()>(interp_rows, 299.5, |r| Ok(r as f64), |r| Ok(value(r)))
            .expect("first_point")
    };
    let val = |col: usize, r: usize| match col {
        1 => (r as f64) * 1e-6,
        2 => {
            if r.is_multiple_of(2) {
                1.8
            } else {
                0.0
            }
        }
        3 => {
            if r.is_multiple_of(2) {
                0.0
            } else {
                1.8
            }
        }
        4 => {
            if r.is_multiple_of(3) {
                1.2
            } else {
                -0.4
            }
        }
        5 => 0.1,
        _ => 0.0,
    };
    found.devices[0].terminals[0].first =
        interp(&|r| channel_current(val(2, r), val(3, r), val(1, r)));
    found.devices[0].terminals[1].first = interp(&|r| val(2, r));
    found.devices[0].terminals[2].first = interp(&|r| val(3, r));
    found.devices[0].terminals[3].first =
        interp(&|r| channel_current(val(4, r), val(5, r), val(1, r)));
    found.devices[0].terminals[4].first = interp(&|r| val(1, r));

    let opened = plots(&directory);
    {
        let period = opened.period(&found).expect("period");
        let t = &found.devices[0].terminals;
        let triples = [
            (&t[0], &t[1], &t[2]),
            (&t[3], &t[1], &t[2]),
            (&t[4], &t[1], &t[2]),
        ];
        let mut streamed_times = vec![Vec::new(); 3];
        let mut streamed_cur = vec![Vec::new(); 3];
        let mut streamed_d = vec![Vec::new(); 3];
        let mut streamed_s = vec![Vec::new(); 3];
        period
            .stream_channels::<crate::Raised>(&triples, |idx, times, cur, d, s| {
                streamed_times[idx].extend_from_slice(times);
                for k in 0..times.len() {
                    streamed_cur[idx].push(cur.at(k));
                }
                streamed_d[idx].extend_from_slice(d);
                streamed_s[idx].extend_from_slice(s);
                Ok(())
            })
            .expect("stream_channels");
        let want_times = period.times().expect("times");
        let want_d = period.series(0, 1).expect("d");
        let want_s = period.series(0, 2).expect("s");
        for (idx, term_i) in [0usize, 3, 4].into_iter().enumerate() {
            let want_c = period.series(0, term_i).expect("c");
            assert_eq!(bits(&streamed_times[idx]), bits(&want_times));
            assert_eq!(bits(&streamed_cur[idx]), bits(&want_c));
            assert_eq!(bits(&streamed_d[idx]), bits(&want_d));
            assert_eq!(bits(&streamed_s[idx]), bits(&want_s));
        }
    }
    assert_eq!(opened.opened.borrow().len(), 1);
    opened.release(&found);
    assert_eq!(opened.opened.borrow().len(), 0);
    // Releasing an invalid or absent entry is a no-op, and re-opening works.
    let mut bad = found.clone();
    bad.session = "../nope".to_string();
    opened.release(&bad);
    let reopened = opened.period(&found).expect("reopened");
    assert_eq!(reopened.points(), 301);
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn zero_terminals_and_zero_signed_sides_decode_across_all_paths() {
    let directory = scratch("plots-zero");
    // Columns: 0=time, 1=magnitude, 2=v(d) (alternating +/- around 0)
    let mags = [1e-6, 2e-6, 3e-6, 4e-6, 5e-6];
    written(
        &directory,
        "s",
        "0_0.arrow",
        &["time", "id", "vd"],
        5,
        |c, p| match c {
            0 => p as f64,
            1 => mags[p],
            2 => match p {
                0 => 1.0,
                1 => -1.0,
                2 => 0.0,
                3 => 2.0,
                _ => -0.5,
            },
            _ => unreachable!(),
        },
    );
    let interp = |f0: f64, f1: f64| (f1 - f0) * 0.5 + f0;
    let first_id_src_zero = interp(
        channel_current(1.0, 0.0, 1e-6),
        channel_current(-1.0, 0.0, 2e-6),
    );
    let first_id_drain_zero = interp(
        channel_current(0.0, 1.0, 1e-6),
        channel_current(0.0, -1.0, 2e-6),
    );
    let first_id_both_zero = interp(
        channel_current(0.0, 0.0, 1e-6),
        channel_current(0.0, 0.0, 2e-6),
    );
    let zero_term = StoredTerminal {
        name: "s".to_string(),
        zero: true,
        first: 0.0,
        ..Default::default()
    };
    let drain_term = terminal("d", 2, None, 0.0);
    let id_src_zero = StoredTerminal {
        name: "id_sz".to_string(),
        column: 1,
        signed: MessageField::some(Signed {
            drain: 2,
            source: 0,
            drain_zero: false,
            source_zero: true,
            ..Default::default()
        }),
        first: first_id_src_zero,
        ..Default::default()
    };
    let id_drain_zero = StoredTerminal {
        name: "id_dz".to_string(),
        column: 1,
        signed: MessageField::some(Signed {
            drain: 0,
            source: 2,
            drain_zero: true,
            source_zero: false,
            ..Default::default()
        }),
        first: first_id_drain_zero,
        ..Default::default()
    };
    let id_both_zero = StoredTerminal {
        name: "id_bz".to_string(),
        column: 1,
        signed: MessageField::some(Signed {
            drain: 0,
            source: 0,
            drain_zero: true,
            source_zero: true,
            ..Default::default()
        }),
        first: first_id_both_zero,
        ..Default::default()
    };
    let found = bound(
        &directory,
        stored(
            1,
            0.5,
            vec![
                zero_term.clone(),
                drain_term.clone(),
                id_src_zero.clone(),
                id_drain_zero.clone(),
                id_both_zero.clone(),
            ],
        ),
    );
    let opened = plots(&directory);
    let period = opened.period(&found).expect("period");

    let want_zero = vec![0.0; 5];
    assert_eq!(
        bits(&period.series(0, 0).expect("zero series")),
        bits(&want_zero)
    );
    let want_sz = vec![
        first_id_src_zero,
        channel_current(-1.0, 0.0, 2e-6),
        channel_current(0.0, 0.0, 3e-6),
        channel_current(2.0, 0.0, 4e-6),
        channel_current(-0.5, 0.0, 5e-6),
    ];
    let want_dz = vec![
        first_id_drain_zero,
        channel_current(0.0, -1.0, 2e-6),
        channel_current(0.0, 0.0, 3e-6),
        channel_current(0.0, 2.0, 4e-6),
        channel_current(0.0, -0.5, 5e-6),
    ];
    let want_bz = vec![
        first_id_both_zero,
        channel_current(0.0, 0.0, 2e-6),
        channel_current(0.0, 0.0, 3e-6),
        channel_current(0.0, 0.0, 4e-6),
        channel_current(0.0, 0.0, 5e-6),
    ];
    assert_eq!(bits(&period.series(0, 2).expect("sz")), bits(&want_sz));
    assert_eq!(bits(&period.series(0, 3).expect("dz")), bits(&want_dz));
    assert_eq!(bits(&period.series(0, 4).expect("bz")), bits(&want_bz));

    // batches matches series for zero + signed-with-zero.
    let terms = &found.devices[0].terminals;
    let refs: Vec<&StoredTerminal> = terms.iter().collect();
    let mut batched = vec![Vec::new(); refs.len()];
    period
        .batches::<crate::Raised>(&refs, |_, cols| {
            for (dst, src) in batched.iter_mut().zip(cols) {
                dst.extend_from_slice(src);
            }
            Ok(())
        })
        .expect("batches");
    assert_eq!(bits(&batched[0]), bits(&want_zero));
    assert_eq!(bits(&batched[2]), bits(&want_sz));
    assert_eq!(bits(&batched[3]), bits(&want_dz));
    assert_eq!(bits(&batched[4]), bits(&want_bz));

    // stream_channels matches series for all combinations (matched & mismatched sides).
    let triples = [
        (&terms[2], &terms[1], &terms[0]), // source_zero matching zero_term
        (&terms[3], &terms[0], &terms[1]), // drain_zero matching zero_term
        (&terms[4], &terms[0], &terms[0]), // both_zero matching zero_term
        (&terms[2], &terms[0], &terms[1]), // source_zero with non-matching drain/source args
    ];
    let mut s_cur = vec![Vec::new(); 4];
    let mut s_d = vec![Vec::new(); 4];
    let mut s_s = vec![Vec::new(); 4];
    period
        .stream_channels::<crate::Raised>(&triples, |idx, times, cur, d, s| {
            for k in 0..times.len() {
                s_cur[idx].push(cur.at(k));
            }
            s_d[idx].extend_from_slice(d);
            s_s[idx].extend_from_slice(s);
            Ok(())
        })
        .expect("stream_channels");
    assert_eq!(bits(&s_cur[0]), bits(&want_sz));
    assert_eq!(bits(&s_s[0]), bits(&want_zero));
    assert_eq!(bits(&s_cur[1]), bits(&want_dz));
    assert_eq!(bits(&s_d[1]), bits(&want_zero));
    assert_eq!(bits(&s_cur[2]), bits(&want_bz));
    assert_eq!(bits(&s_cur[3]), bits(&want_sz));

    // Refuses invalid zero terminals: zero + signed, or zero with nonzero first point.
    let bad_both = bound(
        &directory,
        stored(
            1,
            0.5,
            vec![StoredTerminal {
                name: "bad".to_string(),
                zero: true,
                signed: MessageField::some(Signed {
                    drain_zero: true,
                    source_zero: true,
                    ..Default::default()
                }),
                first: 0.0,
                ..Default::default()
            }],
        ),
    );
    assert!(
        opened
            .period(&bad_both)
            .expect("period")
            .series(0, 0)
            .unwrap_err()
            .words
            .contains("both zero and signed")
    );
    let bad_first = bound(
        &directory,
        stored(
            1,
            0.5,
            vec![StoredTerminal {
                name: "bad".to_string(),
                zero: true,
                first: 1.0,
                ..Default::default()
            }],
        ),
    );
    assert!(
        opened
            .period(&bad_first)
            .expect("period")
            .series(0, 0)
            .unwrap_err()
            .words
            .contains("is 0.0 at the period's start")
    );
    let _ = std::fs::remove_dir_all(&directory);
}

/// The current into a terminal of an extraction is the sum of its units'
/// columns; and of the wire check, with its part of what its net's wiring takes,
/// what enters at the net's port less what enters every unit on it: each read
/// whole, and batch by batch, its first point interpolated of either side's.
#[test]
fn a_terminals_current_is_its_units_and_its_part_of_its_wirings() {
    let directory = scratch("summed");
    let names = ["time", "i(0)", "i(1)", "i(2)", "i(port)"];
    let columns = [
        [0.0, 1.0, 2.0, 3.0],
        [1.0, 2.0, 4.0, 8.0],
        [0.0, 2.0, 0.0, 2.0],
        [-1.0, 0.0, 1.0, 2.0],
        [4.0, 8.0, 9.0, 16.0],
    ];
    written(&directory, "s", "0_0.arrow", &names, 4, |c, p| {
        columns[c][p]
    });
    let share = |wire: u32, weight: f64| {
        MessageField::some(StoredShare {
            wire,
            weight,
            ..Default::default()
        })
    };
    let summed = StoredTerminal {
        added: vec![2],
        ..terminal("d", 1, None, 2.5)
    };
    // Of the net's wiring, 4 A at every row but the last's 4 A too: 8 - 4, 9 - 5
    // and 16 - 12; a quarter of it.
    let wired = StoredTerminal {
        added: vec![2],
        wire: share(0, 0.25),
        ..terminal("s", 1, None, 3.5)
    };
    // Of a net inside the block, what leaves its units: -4, -5 and -12 A.
    let inside = StoredTerminal {
        wire: share(1, 0.5),
        ..terminal("g", 3, None, -1.5)
    };
    let whole = Stored {
        wires: vec![
            StoredWire {
                port: vec![4],
                taken: vec![1, 2, 3],
                ..Default::default()
            },
            StoredWire {
                taken: vec![1, 2, 3],
                ..Default::default()
            },
        ],
        ..stored(1, 0.5, vec![summed.clone(), wired.clone(), inside.clone()])
    };
    let found = bound(&directory, whole);
    let plots = plots(&directory);
    let period = plots.period(&found).expect("the period");
    let expected = [
        vec![2.5, 4.0, 4.0, 10.0],
        vec![3.5, 5.0, 5.0, 11.0],
        vec![-1.5, -2.0, -1.5, -4.0],
    ];
    for (k, expected) in expected.iter().enumerate() {
        assert_eq!(period.series(0, k).as_ref(), Ok(expected), "terminal {k}");
    }
    let mut batched = vec![Vec::new(); 3];
    let terminals = [&summed, &wired, &inside];
    period
        .batches::<crate::Raised>(&terminals, |_, views| {
            for (series, view) in batched.iter_mut().zip(views) {
                series.extend_from_slice(view);
            }
            Ok(())
        })
        .expect("its batches");
    for (batched, expected) in batched.iter().zip(&expected) {
        assert_eq!(batched[..], expected[expected.len() - batched.len()..]);
    }
    // A wire that it doesn't have, and a sum that is signed too.
    let refused = |terminal: StoredTerminal| {
        let mut other = found.clone();
        other.devices[0].terminals[0] = terminal;
        let period = plots.period(&other).expect("the period");
        period.series(0, 0).expect_err("a refusal").words
    };
    let lost = StoredTerminal {
        wire: share(2, 1.0),
        ..summed.clone()
    };
    assert!(refused(lost).contains("has no wire 2"));
    let signed = StoredTerminal {
        signed: terminal("d", 1, Some((2, 3)), 0.0).signed,
        ..summed
    };
    assert!(refused(signed).contains("both a sum and signed"));
    let _ = std::fs::remove_dir_all(&directory);
}
