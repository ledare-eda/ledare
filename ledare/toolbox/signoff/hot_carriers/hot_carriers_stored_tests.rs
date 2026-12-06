// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The frontier of channels' periods that name their plots' rows
//! (readings.proto's `Stored`), read of the plots a batch at a time
//! (`frontier_of`): the frontier of the same periods held whole, of a
//! seeded generator's values, NaNs, infinities and signed zeros among them,
//! either way, its points in their order; and what reading the periods
//! allocates, counted by an allocator of the test's own, doesn't grow with
//! the periods (`memory`, its own test binary).

use std::path::{Path, PathBuf};

use buffa::MessageField;
use readings_rust_proto::ledare::pool_readings::{Signed, StoredDevice, StoredTerminal};
use signoff_readings::channel_current;
use waveforms_write::{Plot, Vector, write_points};

use super::*;

/// A directory of the test's own, emptied first.
pub(crate) fn scratch(name: &str) -> PathBuf {
    let base = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let path = base.join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("a scratch directory");
    path
}

/// A channel's period over `times`: its static drain current, a magnitude
/// at each time, and its drain's and its source's voltages, written as a
/// plot of `directory`'s session `session`, a row before the start, a row
/// at the start and a row at each time after it, and named in it, as the
/// readings action names a channel: its current signed by its drain less
/// its source, then its drain's and its source's voltages, each with its
/// first point, which the row at the start holds, and the plot's shape.
pub(crate) fn stored_channel(
    directory: &Path,
    session: &str,
    times: &[f64],
    magnitude: &[f64],
    drain: &[f64],
    source: &[f64],
) -> Stored {
    stored_channel_beside(directory, session, times, [magnitude, drain, source], 0)
}

/// `stored_channel`'s period, of the series `[magnitude, drain, source]`,
/// its plot `others` columns of zeros wider, after the channel's, so that
/// it is several record batches where it is wide.
fn stored_channel_beside(
    directory: &Path,
    session: &str,
    times: &[f64],
    [magnitude, drain, source]: [&[f64]; 3],
    others: usize,
) -> Stored {
    let columns: [(&str, &[f64]); 4] = [
        ("time", times),
        ("i(@mmetered0[id])", magnitude),
        ("v(metered0_d)", drain),
        ("v(metered0_s)", source),
    ];
    let names: Vec<String> = (columns.iter().map(|(name, _)| name.to_string()))
        .chain((0..others).map(|k| format!("v(n{k})")))
        .collect();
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
    let points = times.len() + 1;
    let mut raw = Vec::with_capacity(points * names.len() * 8);
    for row in 0..points {
        for c in 0..names.len() {
            let value = match (row, columns.get(c)) {
                (_, None) => 0.0,
                (0, Some(_)) if c == 0 => times[0] - 1.0,
                (0, Some(_)) => 5.0,
                (row, Some((_, values))) => values[row - 1],
            };
            raw.extend_from_slice(&value.to_le_bytes());
        }
    }
    let bytes = write_points(&plot, points, &raw[..], Vec::new()).expect("written");
    let path = directory.join(session);
    std::fs::create_dir_all(&path).expect("the session's directory");
    std::fs::write(path.join("0_0.arrow"), bytes).expect("the plot");
    let terminal = |name: &str, column: u32, signed: bool, first: f64| StoredTerminal {
        name: name.to_string(),
        column,
        signed: if signed {
            MessageField::some(Signed {
                drain: 2,
                source: 3,
                ..Default::default()
            })
        } else {
            MessageField::none()
        },
        first,
        ..Default::default()
    };
    // SAFETY: the test's own file, which nothing writes while it reads it;
    // the map is dropped before the shape is returned.
    let plot =
        unsafe { waveforms_read::Waveforms::open(&path.join("0_0.arrow")) }.expect("the plot");
    let shape = MessageField::some(signoff_readings::shape_of(&plot));
    Stored {
        session: session.to_string(),
        plot: "0_0.arrow".to_string(),
        row: 2,
        start: times[0],
        shape,
        devices: vec![StoredDevice {
            name: "M1".to_string(),
            terminals: vec![
                terminal(
                    "id",
                    1,
                    true,
                    channel_current(drain[0], source[0], magnitude[0]),
                ),
                terminal("d", 2, false, drain[0]),
                terminal("s", 3, false, source[0]),
            ],
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The plots of `directory`, the pool of channels' one results directory.
pub(crate) fn plots_of(directory: &Path) -> Plots {
    // SAFETY: the test's own directory, which nothing else writes while it
    // reads it.
    unsafe {
        Plots::new(
            Vec::new(),
            vec![("ordinary".to_string(), directory.to_path_buf())],
        )
    }
}

/// The line of `stored`'s device, M1, at `at`.
pub(crate) fn line_of<'a>(at: &'a At, stored: &'a Stored) -> Read<'a> {
    Read::Stored(StoredLine {
        at,
        stored,
        current: (0, 0),
        drain: (0, 1),
        source: (0, 2),
    })
}

#[test]
fn a_stored_channels_frontier_is_the_held_ones() {
    let palette = [
        0.0,
        -0.0,
        1e-6,
        -1e-6,
        3e-3,
        -3e-3,
        0.5,
        1.0,
        3.3,
        -3.3,
        9.0,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        2.0 * VNTOL,
    ];
    let directory = scratch("hot_stored");
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let ats: Vec<At> = (0..6)
        .map(|k| At {
            state: "cycling".to_string(),
            condition: format!("c{k}"),
        })
        .collect();
    let mut stored = Vec::new();
    let mut held = Vec::new();
    for (k, at) in ats.iter().enumerate() {
        let points = 3 + 37 * k;
        let times: Vec<f64> = (0..points).map(|t| 1e-6 + t as f64 * 1e-9).collect();
        let mut draw = |_| drawn(&mut state, &palette);
        let magnitude: Vec<f64> = (0..points).map(&mut draw).collect();
        let drain: Vec<f64> = (0..points).map(&mut draw).collect();
        let source: Vec<f64> = (0..points).map(&mut draw).collect();
        let current: Vec<f64> = (0..points)
            .map(|t| channel_current(drain[t], source[t], magnitude[t]))
            .collect();
        let relative: Vec<f64> = times
            .iter()
            .map(|t| signoff_numpy::subtract(*t, times[0]))
            .collect();
        held.push(Read::Held(Period {
            at,
            times: Nd::line(relative),
            current: Nd::line(current),
            drain_v: Nd::line(drain.clone()),
            source_v: Nd::line(source.clone()),
            reltol: TRANSIENT_RELTOL,
        }));
        stored.push(stored_channel(
            &directory,
            &format!("s{k}"),
            &times,
            &magnitude,
            &drain,
            &source,
        ));
    }
    let plots = plots_of(&directory);
    let named: Vec<Read<'_>> = ats
        .iter()
        .zip(&stored)
        .map(|(at, s)| line_of(at, s))
        .collect();
    for sign in [1.0, -1.0] {
        let found = frontier_of(&named, sign, &plots).expect("the stored frontier");
        let expected = frontier_of(&held, sign, &Plots::none()).expect("the held frontier");
        assert!(!expected.is_empty(), "a frontier of {sign}");
        assert_eq!(found, expected, "the frontier of {sign}");
    }
    let _ = std::fs::remove_dir_all(&directory);
}

/// A channel whose plot is three record batches, 4,096 columns wide, 256
/// rows a batch: its frontier, read a batch at a time across them, is the
/// one of the period held whole; and each way's frontier has a point of
/// the last batch, its most current, and one of the first, its most
/// |V_DS|, so that it depends on the batches at both ends.
#[test]
fn a_stored_channels_frontier_across_record_batches_is_the_held_ones() {
    let palette = [0.0, 1e-6, -1e-6, 3e-3, -3e-3, 0.5, 1.0, 3.3, -3.3, 9.0];
    let directory = scratch("hot_batches");
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let at = At {
        state: "cycling".to_string(),
        condition: "tt".to_string(),
    };
    let points = 700;
    let times: Vec<f64> = (0..points).map(|t| 1e-6 + t as f64 * 1e-9).collect();
    let mut draw = |_| drawn(&mut state, &palette);
    let mut magnitude: Vec<f64> = (0..points).map(&mut draw).collect();
    let mut drain: Vec<f64> = (0..points).map(&mut draw).collect();
    let mut source: Vec<f64> = (0..points).map(&mut draw).collect();
    // The plot's row of a sample is one more than its index, after the row
    // before the start, so that the last batch, from row 512, holds the
    // samples from 511. Of each way, a sample of the last batch whose
    // current is beyond any other's, and one of the first whose |V_DS| is
    // beyond any other's (the palette's are 12.3 V at most).
    for (sample, (i, d, s)) in [
        (650, (50.0, 9.0, 0.0)),
        (660, (50.0, 0.0, 9.0)),
        (100, (1e-6, 30.0, 0.0)),
        (110, (1e-6, 0.0, 30.0)),
    ] {
        (magnitude[sample], drain[sample], source[sample]) = (i, d, s);
    }
    let current: Vec<f64> = (0..points)
        .map(|t| channel_current(drain[t], source[t], magnitude[t]))
        .collect();
    let relative: Vec<f64> = times
        .iter()
        .map(|t| signoff_numpy::subtract(*t, times[0]))
        .collect();
    let held = [Read::Held(Period {
        at: &at,
        times: Nd::line(relative),
        current: Nd::line(current),
        drain_v: Nd::line(drain.clone()),
        source_v: Nd::line(source.clone()),
        reltol: TRANSIENT_RELTOL,
    })];
    let stored =
        stored_channel_beside(&directory, "s", &times, [&magnitude, &drain, &source], 4092);
    // SAFETY: the test's own file, which nothing writes while it reads it.
    let plot = unsafe { waveforms_read::Waveforms::open(&directory.join("s").join("0_0.arrow")) }
        .expect("the plot");
    assert_eq!(plot.batch_rows(), [256, 256, 189]);
    drop(plot);
    let plots = plots_of(&directory);
    let named = [line_of(&at, &stored)];
    for sign in [1.0, -1.0] {
        let found = frontier_of(&named, sign, &plots).expect("the stored frontier");
        let expected = frontier_of(&held, sign, &Plots::none()).expect("the held frontier");
        assert!(!expected.is_empty(), "a frontier of {sign}");
        assert_eq!(found, expected, "the frontier of {sign}");
        // The samples that the frontier's points are of, by their times,
        // a nanosecond apart from the start: one of the last batch, one
        // of the first.
        let samples: Vec<usize> = found
            .iter()
            .map(|point| (point.time_s / 1e-9).round() as usize)
            .collect();
        assert!(
            samples.iter().any(|&k| k >= 511),
            "a point of the last batch, of {sign}: {samples:?}"
        );
        assert!(
            samples.iter().any(|&k| (1..255).contains(&k)),
            "a point of the first batch, of {sign}: {samples:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&directory);
}

#[cfg(feature = "memory_test")]
#[path = "hot_carriers_memory_tests.rs"]
mod memory;
