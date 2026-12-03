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
/// plot of `directory`'s session `session`, a row before the start and a
/// row at each time after it, and named in it, as the readings action names
/// a channel: its current signed by its drain less its source, then its
/// drain's and its source's voltages, each with its first point.
pub(crate) fn stored_channel(
    directory: &Path,
    session: &str,
    times: &[f64],
    magnitude: &[f64],
    drain: &[f64],
    source: &[f64],
) -> Stored {
    let columns: [(&str, &[f64]); 4] = [
        ("time", times),
        ("i(@mmetered0[id])", magnitude),
        ("v(metered0_d)", drain),
        ("v(metered0_s)", source),
    ];
    let plot = Plot {
        name: "Transient Analysis".to_string(),
        complex: false,
        vectors: columns
            .iter()
            .map(|(name, _)| Vector {
                name: name.to_string(),
                kind: "voltage".to_string(),
            })
            .collect(),
    };
    let points = times.len();
    let mut raw = Vec::with_capacity(points * 4 * 8);
    for row in 0..points {
        for (c, (_, values)) in columns.iter().enumerate() {
            let value = match (row, c) {
                (0, 0) => times[0] - 1.0,
                (0, _) => 5.0,
                (row, _) => values[row],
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
    Stored {
        session: session.to_string(),
        plot: "0_0.arrow".to_string(),
        row: 1,
        start: times[0],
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
    unsafe { Plots::new(Vec::new(), Vec::new(), vec![directory.to_path_buf()]) }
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

#[cfg(feature = "memory_test")]
#[path = "hot_carriers_memory_tests.rs"]
mod memory;
