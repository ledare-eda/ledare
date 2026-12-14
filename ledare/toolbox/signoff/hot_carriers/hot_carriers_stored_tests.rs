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

#[test]
fn streaming_frontier_compaction_matches_full_sort_with_ties() {
    let ats: Vec<At> = (0..3)
        .map(|k| At {
            state: "cycling".to_string(),
            condition: format!("c{k}"),
        })
        .collect();
    let brute_force = |mut all: Vec<Point<'_>>| -> Vec<HotCarrierPoint> {
        all.sort_by(|a, b| (-a.0).partial_cmp(&-b.0).expect("no NaN"));
        let mut expected = Vec::new();
        let mut most = f64::NEG_INFINITY;
        for (amperes, volts, past, at, time_s) in all {
            if past > most {
                most = past;
                expected.push(HotCarrierPoint {
                    current_ua: amperes * 1e6,
                    volts,
                    beyond_v: past,
                    state: at.state.clone(),
                    condition: at.condition.clone(),
                    time_s,
                    ..Default::default()
                });
            }
        }
        expected
    };

    // Deterministic stream of >2,000 non-dominated candidates (decreasing
    // currents with increasing `past`) interleaved with equal-current ties
    // crossing compaction boundaries, forcing multiple compactions.
    let mut det_all: Vec<Point<'_>> = Vec::new();
    let mut det_streamed = Frontier::default();
    for step in 0..2_200usize {
        // Explicitly repeat the preceding current right across compaction
        // boundaries (steps 511/512 and 1023/1024) as well as within windows.
        let bucket = if step == 512 || step == 1024 {
            step - 1
        } else if step.is_multiple_of(7) {
            step - (step % 2)
        } else {
            step
        };
        let cur = 10.0 - (bucket as f64) * 1e-3;
        let past = 0.01 + (step as f64) * 1e-3;
        let pt = (
            cur,
            past + 0.01,
            past,
            &ats[step % ats.len()],
            step as f64 * 1e-9,
        );
        det_all.push(pt);
        det_streamed.push(pt);
    }
    assert!(
        det_streamed.compactions >= 2,
        "expected multiple compactions, saw {}",
        det_streamed.compactions
    );
    let det_got = det_streamed
        .finish()
        .expect("deterministic streamed frontier");
    assert_eq!(det_got, brute_force(det_all));

    // Randomized stream with ties, infinities, and NaN `past`.
    let currents = [1e-6, 1e-6, 5e-6, 1e-4, 1e-4, 2e-3, f64::INFINITY];
    let pasts = [0.1, 0.2, 0.2, 0.5, 1.5, 1.5, 3.0, f64::INFINITY, f64::NAN];
    let mut state = 0x517c_c1b7_2722_0a95u64;
    let mut all: Vec<Point<'_>> = Vec::new();
    let mut streamed = Frontier::default();
    for step in 0..2_100usize {
        let cur = drawn(&mut state, &currents);
        let past = drawn(&mut state, &pasts);
        let at = &ats[step % ats.len()];
        let pt = (cur, past + 0.01, past, at, step as f64 * 1e-9);
        all.push(pt);
        streamed.push(pt);
    }
    let got = streamed.finish().expect("streamed frontier");
    let expected = brute_force(all);
    assert!(!expected.is_empty());
    assert_eq!(got, expected);

    // A NaN current is still refused even if a compaction already ran.
    let mut with_nan = Frontier::default();
    for step in 0..600usize {
        with_nan.push((
            10.0 - step as f64 * 1e-3,
            1.0,
            0.5 + step as f64 * 1e-3,
            &ats[0],
            step as f64,
        ));
    }
    assert!(with_nan.compactions >= 1);
    with_nan.push((f64::NAN, 1.0, 0.5, &ats[0], 600.0));
    assert!(with_nan.finish().is_err());
}

#[test]
fn session_first_device_findings_matches_held_and_releases_plots() {
    use circuit_rust_proto::ledare::{Device, Mosfet, Polarity, device};
    use signoff_readings::{Dict, Voltages as ReadingVoltages};

    let directory = scratch("hot_session_first");
    let points = 300usize;
    let times0: Vec<f64> = (0..points).map(|t| 1e-6 + t as f64 * 1e-9).collect();
    let times1: Vec<f64> = (0..points).map(|t| 2e-6 + t as f64 * 1e-9).collect();

    // Two devices (M1 NMOS, M2 PMOS) stored in two sessions, plus a third
    // logical condition sharing session 0's file (as passive corners share a
    // stored session).
    let make_session = |session: &str, times: &[f64], scale: f64| -> (Stored, [Vec<f64>; 6]) {
        let m1_mag: Vec<f64> = (0..points)
            .map(|t| {
                if t.is_multiple_of(3) {
                    0.0
                } else {
                    (t as f64 + 1.0) * 1e-6 * scale
                }
            })
            .collect();
        let m1_d: Vec<f64> = (0..points)
            .map(|t| {
                if t.is_multiple_of(5) {
                    0.0
                } else {
                    2.5 * scale
                }
            })
            .collect();
        let m1_s: Vec<f64> = (0..points)
            .map(|t| {
                if t.is_multiple_of(5) {
                    2.2 * scale
                } else {
                    0.0
                }
            })
            .collect();
        let m2_mag: Vec<f64> = (0..points)
            .map(|t| (t as f64 + 2.0) * 5e-7 * scale)
            .collect();
        let m2_d: Vec<f64> = (0..points)
            .map(|t| {
                if t.is_multiple_of(4) {
                    3.0 * scale
                } else {
                    0.1
                }
            })
            .collect();
        let m2_s: Vec<f64> = (0..points)
            .map(|t| {
                if t.is_multiple_of(4) {
                    0.1
                } else {
                    2.8 * scale
                }
            })
            .collect();
        let cols: [&[f64]; 7] = [times, &m1_mag, &m1_d, &m1_s, &m2_mag, &m2_d, &m2_s];
        let names = [
            "time",
            "i(@mm1[id])",
            "v(m1_d)",
            "v(m1_s)",
            "i(@mm2[id])",
            "v(m2_d)",
            "v(m2_s)",
        ];
        let plot = Plot {
            name: "Transient Analysis".to_string(),
            complex: false,
            vectors: names
                .iter()
                .map(|n| Vector {
                    name: (*n).to_string(),
                    kind: "voltage".to_string(),
                    unit: "V".to_string(),
                })
                .collect(),
        };
        let total = points + 1;
        let mut raw = Vec::with_capacity(total * cols.len() * 8);
        for row in 0..total {
            for (c, series) in cols.iter().enumerate() {
                let v = match (row, c) {
                    (0, 0) => times[0] - 1.0,
                    (0, _) => 0.0,
                    (r, _) => series[r - 1],
                };
                raw.extend_from_slice(&v.to_le_bytes());
            }
        }
        let bytes = write_points(&plot, total, &raw[..], Vec::new()).expect("written");
        let dir = directory.join(session);
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(dir.join("0_0.arrow"), bytes).expect("plot");
        // SAFETY: test's own file, immutable while mapped.
        let opened =
            unsafe { waveforms_read::Waveforms::open(&dir.join("0_0.arrow")) }.expect("open");
        let shape = MessageField::some(signoff_readings::shape_of(&opened));
        let term =
            |name: &str, column: u32, signed: Option<(u32, u32)>, first: f64| StoredTerminal {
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
            };
        let stored = Stored {
            session: session.to_string(),
            plot: "0_0.arrow".to_string(),
            row: 2,
            start: times[0],
            shape,
            devices: vec![
                StoredDevice {
                    name: "M1".to_string(),
                    terminals: vec![
                        term(
                            "id",
                            1,
                            Some((2, 3)),
                            channel_current(m1_d[0], m1_s[0], m1_mag[0]),
                        ),
                        term("d", 2, None, m1_d[0]),
                        term("s", 3, None, m1_s[0]),
                    ],
                    ..Default::default()
                },
                StoredDevice {
                    name: "M2".to_string(),
                    terminals: vec![
                        term(
                            "id",
                            4,
                            Some((5, 6)),
                            channel_current(m2_d[0], m2_s[0], m2_mag[0]),
                        ),
                        term("d", 5, None, m2_d[0]),
                        term("s", 6, None, m2_s[0]),
                    ],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        (stored, [m1_mag, m1_d, m1_s, m2_mag, m2_d, m2_s])
    };

    let (s0, data0) = make_session("s0", &times0, 1.0);
    let (s1, data1) = make_session("s1", &times1, 1.1);
    let s0_rc = std::rc::Rc::new(s0);
    let s1_rc = std::rc::Rc::new(s1);

    let make_channels = |rc: &std::rc::Rc<Stored>| -> Channels {
        let mut amperes = Dict::new();
        let mut volts = Dict::new();
        for (di, name) in ["M1", "M2"].into_iter().enumerate() {
            amperes.insert(name.to_string(), Values::Stored(rc.clone(), Some((di, 0))));
            let mut tv = Dict::new();
            tv.insert("d".to_string(), Values::Stored(rc.clone(), Some((di, 1))));
            tv.insert("s".to_string(), Values::Stored(rc.clone(), Some((di, 2))));
            volts.insert(name.to_string(), tv);
        }
        Channels {
            times: Values::Stored(rc.clone(), None),
            amperes,
            volts,
        }
    };
    let make_held_channels = |times: &[f64], data: &[Vec<f64>; 6]| -> Channels {
        let mut amperes = Dict::new();
        let mut volts = Dict::new();
        for (di, name) in ["M1", "M2"].into_iter().enumerate() {
            let base = di * 3;
            let cur: Vec<f64> = (0..points)
                .map(|t| channel_current(data[base + 1][t], data[base + 2][t], data[base][t]))
                .collect();
            amperes.insert(name.to_string(), Values::Owned(Nd::line(cur)));
            let mut tv = Dict::new();
            tv.insert(
                "d".to_string(),
                Values::Owned(Nd::line(data[base + 1].clone())),
            );
            tv.insert(
                "s".to_string(),
                Values::Owned(Nd::line(data[base + 2].clone())),
            );
            volts.insert(name.to_string(), tv);
        }
        Channels {
            times: Values::Owned(Nd::line(times.to_vec())),
            amperes,
            volts,
        }
    };

    let at0 = At {
        state: "cycling".to_string(),
        condition: "c0".to_string(),
    };
    let at1 = At {
        state: "cycling".to_string(),
        condition: "c1".to_string(),
    };
    let at2 = At {
        state: "cycling".to_string(),
        condition: "c0_dup".to_string(),
    };
    let mut stored_channels = Dict::new();
    stored_channels.insert(at0.clone(), make_channels(&s0_rc));
    stored_channels.insert(at1.clone(), make_channels(&s1_rc));
    // Non-contiguous reuse of s0_rc exercises remaining_uses tracking.
    stored_channels.insert(at2.clone(), make_channels(&s0_rc));

    let mut held_channels = Dict::new();
    held_channels.insert(at0, make_held_channels(&times0, &data0));
    held_channels.insert(at1, make_held_channels(&times1, &data1));
    held_channels.insert(at2, make_held_channels(&times0, &data0));

    let pdk = super::descriptor("gf180mcuD");
    let limits = super::limits("gf180mcuD");
    let placed_fet = |name: &str, pol: Polarity, length_nm: i64| Placed {
        instances: Vec::new(),
        flat: name.to_string(),
        nets: Dict::new(),
        local_nets: Dict::new(),
        device: Device {
            name: name.to_string(),
            kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                polarity: pol.into(),
                device_class: "core".to_string(),
                finger_width_nm: 1000,
                length_nm,
                fingers: 1,
                multiplier: 1,
                ..Default::default()
            }))),
            ..Default::default()
        },
    };
    let devices = vec![
        placed_fet("M1", Polarity::NMOS, 280),
        placed_fet("M_LONG", Polarity::NMOS, 500),
        placed_fet("M2", Polarity::PMOS, 280),
    ];
    let empty_volts: Dict<At, ReadingVoltages> = Dict::new();
    let fetch = |_: usize| -> Result<Nd<f64>, Fault> { unreachable!("not fetched") };
    let plots = plots_of(&directory);
    let stored_readings = HotReadings {
        currents: Vec::new(),
        voltages: &empty_volts,
        channels: &stored_channels,
        fetch: &fetch,
        plots: &plots,
    };
    let none_plots = Plots::none();
    let held_readings = HotReadings {
        currents: Vec::new(),
        voltages: &empty_volts,
        channels: &held_channels,
        fetch: &fetch,
        plots: &none_plots,
    };
    let (got_devices, got_longer) = device_findings(
        &pdk,
        &limits,
        &devices,
        &stored_readings,
        &[],
        &HashSet::new(),
    )
    .expect("stored device_findings");
    let (want_devices, want_longer) = device_findings(
        &pdk,
        &limits,
        &devices,
        &held_readings,
        &[],
        &HashSet::new(),
    )
    .expect("held device_findings");
    assert_eq!(got_longer, 1);
    assert_eq!(got_longer, want_longer);
    assert_eq!(got_devices, want_devices);
    // Non-contiguous session reuse (s0, s1, s0) releases mappings on every
    // file transition: at most one file is ever mapped at once and none remain
    // once device_findings returns.
    assert_eq!(plots.peak_opened(), 1);
    assert_eq!(plots.opened_count(), 0);

    // Period validation failure (mismatched stored shape after opening the
    // file) still releases the cached mapping on error exit.
    let mut s0_bad_shape = (*s0_rc).clone();
    if let Some(shape) = s0_bad_shape.shape.as_option_mut() {
        shape.length += 1;
    }
    let s0_bad_shape_rc = std::rc::Rc::new(s0_bad_shape);
    let mut bad_shape_channels = Dict::new();
    bad_shape_channels.insert(
        At {
            state: "cycling".to_string(),
            condition: "bad_shape".to_string(),
        },
        make_channels(&s0_bad_shape_rc),
    );
    let bad_shape_readings = HotReadings {
        currents: Vec::new(),
        voltages: &empty_volts,
        channels: &bad_shape_channels,
        fetch: &fetch,
        plots: &plots,
    };
    assert!(matches!(
        device_findings(
            &pdk,
            &limits,
            &devices,
            &bad_shape_readings,
            &[],
            &HashSet::new(),
        ),
        Err(Fault::Raised(_))
    ));
    assert_eq!(plots.opened_count(), 0);
    assert_eq!(plots.peak_opened(), 1);

    // Competing error precedence (1): M1 fails terminal validation in period 1
    // while M2 fails terminal validation in period 0. Device order requires
    // M1's period-1 error (session s1) to win over M2's period-0 error (s0).
    let mut s0_bad_m2 = (*s0_rc).clone();
    s0_bad_m2.devices[1].terminals[0].first += 1.0;
    let mut s1_bad_m1 = (*s1_rc).clone();
    s1_bad_m1.devices[0].terminals[0].first += 1.0;
    let s0_bad_m2_rc = std::rc::Rc::new(s0_bad_m2);
    let s1_bad_m1_rc = std::rc::Rc::new(s1_bad_m1);
    let mut err_channels = Dict::new();
    err_channels.insert(
        At {
            state: "cycling".to_string(),
            condition: "c0".to_string(),
        },
        make_channels(&s0_bad_m2_rc),
    );
    err_channels.insert(
        At {
            state: "cycling".to_string(),
            condition: "c1".to_string(),
        },
        make_channels(&s1_bad_m1_rc),
    );
    let err_readings = HotReadings {
        currents: Vec::new(),
        voltages: &empty_volts,
        channels: &err_channels,
        fetch: &fetch,
        plots: &plots,
    };
    match device_findings(&pdk, &limits, &devices, &err_readings, &[], &HashSet::new()) {
        Err(Fault::Raised(raised)) => {
            assert!(
                raised.words.contains("session s1"),
                "expected M1's period-1 (s1) error, got: {}",
                raised.words
            );
        }
        other => panic!("expected Raised from M1 in s1, got: {other:?}"),
    }
    assert_eq!(plots.opened_count(), 0);

    // Competing error precedence (2): M1 has no drain_figure (Fault::Reported)
    // while M2 fails terminal validation in period 0 (Fault::Raised). Device
    // order requires M1's Fault::Reported to win over M2's Fault::Raised.
    let mut pdk_no_nmos_vds = pdk.clone();
    if let Some(signoff) = pdk_no_nmos_vds.signoff.as_option_mut()
        && let Some(voltages) = signoff.voltages.as_option_mut()
        && let Some(pdk_rust_proto::ledare::voltages::Answer::Limits(ref mut vlim)) =
            voltages.answer
    {
        for m in &mut vlim.mosfets {
            m.nmos = MessageField::none();
        }
    }
    let mut err2_channels = Dict::new();
    err2_channels.insert(
        At {
            state: "cycling".to_string(),
            condition: "c0".to_string(),
        },
        make_channels(&s0_bad_m2_rc),
    );
    let err2_readings = HotReadings {
        currents: Vec::new(),
        voltages: &empty_volts,
        channels: &err2_channels,
        fetch: &fetch,
        plots: &plots,
    };
    match device_findings(
        &pdk_no_nmos_vds,
        &limits,
        &devices,
        &err2_readings,
        &[],
        &HashSet::new(),
    ) {
        Err(Fault::Reported(words)) => {
            assert!(
                words.contains("no most V_DS"),
                "expected M1's missing drain_figure error, got: {words}"
            );
        }
        other => panic!("expected Fault::Reported from M1, got: {other:?}"),
    }
    assert_eq!(plots.opened_count(), 0);

    // Competing error precedence (3): multi-dimensional held arrays preserve
    // forward-before-reverse error precedence across periods (a forward error
    // in period 2 beats a reverse-only indexing error in period 1).
    let at_a = At {
        state: "cycling".to_string(),
        condition: "a".to_string(),
    };
    let at_b = At {
        state: "cycling".to_string(),
        condition: "b".to_string(),
    };
    // Period 1: reverse conducts (current = -1, vds = -2) on a 2D array where
    // row(0).float() fails only when reverse qualifies (forward has 0 matches).
    let p1 = Period {
        at: &at_a,
        times: Nd::of(vec![0.0, 1.0], vec![1, 2]),
        current: Nd::of(vec![-1.0, -1.0], vec![1, 2]),
        drain_v: Nd::of(vec![0.0, 0.0], vec![1, 2]),
        source_v: Nd::of(vec![2.0, 2.0], vec![1, 2]),
        reltol: TRANSIENT_RELTOL,
    };
    // Period 2: broadcasting shape mismatch hits forward pass first.
    let p2 = Period {
        at: &at_b,
        times: Nd::of(vec![0.0, 1.0], vec![2]),
        current: Nd::of(vec![1.0, 1.0], vec![2]),
        drain_v: Nd::of(vec![2.0, 2.0], vec![2]),
        source_v: Nd::of(vec![0.0, 0.0, 0.0], vec![3]),
        reltol: TRANSIENT_RELTOL,
    };
    let reads = [Read::Held(p1), Read::Held(p2)];
    let expected_fwd_err = frontier_of(&reads, 1.0, &none_plots).expect_err("forward err");
    let got_both_err = both_frontiers_of(&reads, &none_plots).expect_err("both err");
    assert_eq!(got_both_err, expected_fwd_err);

    let _ = std::fs::remove_dir_all(&directory);
}

#[cfg(feature = "memory_test")]
#[path = "hot_carriers_memory_tests.rs"]
mod memory;
