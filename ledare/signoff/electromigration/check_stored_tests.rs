// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The check of activities' periods that name their plots' rows
//! (readings.proto's `Stored`), read where they are measured
//! (`StoredEntering`): each case measured of its periods held whole and of
//! the same periods named in plots written as the kernel writes them gives
//! the same report and the same problems, or the same refusal, a period
//! that two states share read once, of a results directory that holds
//! besides a session that no reader can read, which the check never opens;
//! and what the check allocates of a
//! period, counted by an allocator of the test's own, doesn't grow with the
//! periods that it measures (`memory_tests`, its own test binary).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use buffa::MessageField;
use readings_rust_proto::ledare::pool_readings::{
    Stored, StoredDevice, StoredShape, StoredTerminal,
};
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

/// `period`, a period held whole, written as a plot into `directory`'s
/// session `session` as the kernel writes one, a row before its start, a
/// row at its start and then a row for each of its times after it, and
/// named in it, as the readings action names it: its time column first,
/// then each device's terminals' columns in their order, the period from
/// its plot's third row, its first point each series' first value, which
/// the row at its start holds, and the plot's shape.
pub(crate) fn stored_of(
    directory: &Path,
    session: &str,
    times: &[f64],
    currents: &Dict<String, Dict<String, Vec<f64>>>,
) -> Stored {
    let mut columns: Vec<(String, Vec<f64>)> = vec![("time".to_string(), times.to_vec())];
    let mut devices = Vec::new();
    for (device, terminals) in currents.iter() {
        let mut named = Vec::new();
        for (terminal, values) in terminals.iter() {
            named.push(StoredTerminal {
                name: terminal.clone(),
                column: u32::try_from(columns.len()).expect("few columns"),
                signed: MessageField::none(),
                first: values[0],
                ..Default::default()
            });
            columns.push((format!("i(vv{device}_{terminal})"), values.clone()));
        }
        devices.push(StoredDevice {
            name: device.clone(),
            terminals: named,
            ..Default::default()
        });
    }
    let plot = Plot {
        name: "Transient Analysis".to_string(),
        complex: false,
        vectors: columns
            .iter()
            .map(|(name, _)| Vector {
                name: name.clone(),
                kind: "current".to_string(),
                unit: "A".to_string(),
            })
            .collect(),
    };
    // A row before the start, of other values, which the period leaves out;
    // then the start's, whose values are the first points; then the times
    // after it.
    let points = times.len() + 1;
    let mut raw = Vec::with_capacity(points * columns.len() * 8);
    for row in 0..points {
        for (c, (_, values)) in columns.iter().enumerate() {
            let value = match (row, c) {
                (0, 0) => times[0] - 1.0,
                (0, _) => 7.0,
                (row, _) => values[row - 1],
            };
            raw.extend_from_slice(&value.to_le_bytes());
        }
    }
    let bytes = write_points(&plot, points, &raw[..], Vec::new()).expect("written");
    let path = directory.join(session);
    std::fs::create_dir_all(&path).expect("the session's directory");
    std::fs::write(path.join("0_0.arrow"), bytes).expect("the plot");
    Stored {
        session: session.to_string(),
        plot: "0_0.arrow".to_string(),
        row: 2,
        start: times[0],
        devices,
        shape: MessageField::some(shape_at(&path.join("0_0.arrow"))),
        ..Default::default()
    }
}

/// The shape of the plot at `path`, as the readings action records it.
pub(crate) fn shape_at(path: &Path) -> StoredShape {
    // SAFETY: the test's own file, which nothing writes while it reads it;
    // the map is dropped before this returns.
    let plot = unsafe { waveforms_read::Waveforms::open(path) }.expect("the plot");
    signoff_readings::shape_of(&plot)
}

/// `states` with each period held whole named in a plot of its own in
/// `directory` (`stored_of`), the same period, by its values, one `Stored`
/// that the states share, as the readings that share a group's values do.
pub(crate) fn named(directory: &Path, states: &[(At, Measured)]) -> Vec<(At, Measured)> {
    let mut written: HashMap<Vec<u64>, Rc<Stored>> = HashMap::new();
    let mut found = Vec::with_capacity(states.len());
    for (at, measured) in states {
        let Measured::Cycled { times, currents } = measured else {
            found.push((at.clone(), measured.clone()));
            continue;
        };
        let mut key: Vec<u64> = times.iter().map(|t| t.to_bits()).collect();
        for (device, terminals) in currents.iter() {
            key.push(device.len() as u64);
            for (_, values) in terminals.iter() {
                key.extend(values.iter().map(|v| v.to_bits()));
            }
        }
        let session = format!("s{}", written.len());
        let stored = written
            .entry(key)
            .or_insert_with(|| Rc::new(stored_of(directory, &session, times, currents)))
            .clone();
        found.push((at.clone(), Measured::Stored(stored)));
    }
    found
}

/// `fixture` measured at a junction of `temperature_c` at `states`, of the
/// plots in `directory`.
pub(crate) fn measured_of(
    fixture: &Fixture,
    temperature_c: f64,
    states: Vec<(At, Measured)>,
    directory: &Path,
) -> Result<(ElectromigrationReport, Vec<String>), Failure> {
    let readings = PoolReadings::default();
    // SAFETY: the test's own directory, which nothing else writes while it
    // reads it.
    let plots = unsafe {
        Plots::new(
            vec![("ordinary".to_string(), directory.to_path_buf())],
            Vec::new(),
        )
    };
    let check = Check {
        tree: &fixture.tree,
        package: &fixture.package,
        pdk: &fixture.pdk,
        tech: &fixture.tech,
        readings: &readings,
        plots: &plots,
        target: "//t",
        limits: None,
    };
    measure(&check, temperature_c, &states.into_iter().collect())
}

/// `states` measured of `fixture` held whole and named in plots alike, the
/// plots' results directory holding beside their sessions one that no
/// reader can read, of a session that wasn't held to its read-back: the
/// check opens the plots that its readings name and no other.
fn alike(name: &str, fixture: &str, states: Vec<(At, Measured)>) {
    use std::os::unix::fs::PermissionsExt;
    let fixture = super::fixture(fixture);
    let directory = scratch(name);
    let named = named(&directory, &states);
    let unread = directory.join("unread");
    std::fs::create_dir_all(&unread).expect("a session's directory");
    for file in ["session.binpb", "0_0.arrow"] {
        std::fs::write(unread.join(file), b"not a session").expect("a file");
    }
    let mode = |mode: u32| std::fs::Permissions::from_mode(mode);
    std::fs::set_permissions(&unread, mode(0o000)).expect("unreadable");
    let held = measured_of(&fixture, 125.0, states.clone(), &directory);
    let found = measured_of(&fixture, 125.0, named, &directory);
    std::fs::set_permissions(&unread, mode(0o700)).expect("readable again");
    assert_eq!(found, held, "{name}");
    let _ = std::fs::remove_dir_all(&directory);
}

/// The inverter cycling at three conditions, two of one period, which they
/// share, and a DC state: its report and its problems, held or named.
#[test]
fn a_periods_named_rows_measure_as_the_period_held() {
    let times: Vec<f64> = (0..7).map(|k| k as f64 * 1e-10).collect();
    let into = |scale: f64| -> Vec<f64> {
        (0..7)
            .map(|k| scale * 1e-3 * (k as f64 - 3.0) / 3.0)
            .collect()
    };
    alike(
        "inverter",
        "inverter_gf180mcuD",
        vec![
            (at("on", TT), through_inverter(0.1e-3)),
            (at("cycling", TT), cycle(&times, &into(1.0))),
            (at("cycling", "tt, passives ll"), cycle(&times, &into(1.0))),
            (
                at("cycling", "ff, 125 °C, vdd 3.3 V"),
                cycle(&times, &into(2.5)),
            ),
            (at("quiet", TT), cycle(&times[..1], &[0.0])),
        ],
    );
}

/// A piece without a pin, at a DC state and over a period, of a passive
/// that draws less than 1 pA, which the floor leaves out; and an imbalance
/// beyond it, a problem: each the same, held or named.
#[test]
fn a_piece_without_a_pin_measures_as_the_period_held() {
    let times: Vec<f64> = (0..3).map(|k| k as f64 * 5e-10).collect();
    alike(
        "plates",
        "capacitors_gf180mcuD",
        vec![
            (at("on", TT), through_plates(1.2e-12, 4e-13)),
            (
                at("cycling", TT),
                through_plates_over(&times, &[1.2e-12; 3], &[4e-13; 3]),
            ),
            (
                at("leaking", TT),
                through_plates_over(&times, &[5e-6; 3], &[1e-6; 3]),
            ),
        ],
    );
}

/// What a period's currents are refused of, held or named: a current that
/// isn't finite, at a time of the period, the first of the first device
/// that the check reads.
#[test]
fn a_named_periods_refusals_are_the_held_ones() {
    let times = [0.0, 1e-9, 2e-9];
    let mut bad = cycle(&times, &[0.0, 1e-4, 0.0]);
    if let Measured::Cycled { currents, .. } = &mut bad {
        let mn = currents.get_mut(&"MN".to_string()).expect("MN");
        *mn.get_mut(&"d".to_string()).expect("d") = vec![0.0, f64::NAN, f64::INFINITY];
    }
    alike(
        "refused",
        "inverter_gf180mcuD",
        vec![(at("cycling", TT), bad)],
    );
}

/// `StoredEntering::amperes_flat`: quiet-only region, quiet-inlet Arrow read
/// error preservation, `places[k] == None` with finite `parts > 0` and with
/// `parts == 0.0` (`0.0 * part / 0.0 -> NaN`), `times()` error precedence on
/// mismatched series length, and bit-for-bit parity with `regions() + by_region_flat`.
#[test]
fn stored_entering_amperes_flat_edge_cases_and_parity() {
    use em_network::Amount;

    let dir = scratch("amperes-flat");
    let times = vec![0.0, 1e-9, 2e-9];
    let mut currents: Dict<String, Dict<String, Vec<f64>>> = Dict::new();
    let mut d1 = Dict::new();
    d1.insert("a".to_string(), vec![1e-3, -2e-3, 3e-3]);
    d1.insert("b".to_string(), vec![0.5e-3, 0.25e-3, -0.75e-3]);
    currents.insert("D1".to_string(), d1);
    let stored = Rc::new(stored_of(&dir, "s0", &times, &currents));
    // SAFETY: test's private directory, unmodified while read.
    let plots = unsafe { Plots::new(vec![("ordinary".to_string(), dir.clone())], Vec::new()) };

    let mk_inlet = |device: &str, terminal: &str, region: i64, part: f64, parts: f64| Inlet {
        device: device.to_string(),
        terminal: terminal.to_string(),
        region,
        part: Amount::Float(part),
        parts: Amount::Float(parts),
    };
    let mk_inlets = |inlets: Vec<Inlet>| Inlets {
        inlets,
        kinds: Vec::new(),
        passives: Vec::new(),
        drawn: Vec::new(),
        faces: Vec::new(),
        entries: Vec::new(),
        held: Vec::new(),
    };
    let at_act = at("act", TT);

    // 1. Mixed regions: region 10 = two non-quiet inlets, region 11 = quiet-only,
    //    region 12 = absent terminal (`places = None`, finite `parts > 0`),
    //    region 13 = absent terminal with `parts == 0.0` (`NaN` propagation).
    let inlets = mk_inlets(vec![
        mk_inlet("D1", "a", 10, 1.0, 2.0),
        mk_inlet("D1", "b", 10, 3.0, 4.0),
        mk_inlet("D1", "a", 11, 1.0, 1.0), // quiet-only region
        mk_inlet("MISSING", "x", 12, 1.0, 2.0),
        mk_inlet("MISSING", "y", 13, 1.0, 0.0),
    ]);
    let entering = StoredEntering {
        at: &at_act,
        stored: stored.clone(),
        plots: &plots,
        inlets: &inlets,
        places: vec![Some((0, 0)), Some((0, 1)), Some((0, 0)), None, None],
        quiet: vec![false, false, true, false, false],
        entered: vec![10, 12, 13],
        points: times.len(),
    };
    let regs = [10, 11, 12, 13];
    let (flat_times, flat) = entering.amperes_flat(&regs).expect("amperes_flat");
    let rows = entering.regions(&regs).expect("regions");
    let ref_times = entering.times().expect("times");
    let ref_flat =
        measuring::by_region_flat(&regs, times.len(), |idx, _| rows.amperes[idx].as_deref())
            .expect("by_region_flat");
    assert_eq!(flat_times, ref_times);
    assert_eq!(
        flat.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        ref_flat.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        "amperes_flat must match regions() + by_region_flat bit-for-bit"
    );
    // Quiet-only region 11 and finite absent-terminal region 12 are zero;
    // `parts == 0.0` absent-terminal region 13 is all NaN.
    assert_eq!(&flat[3..6], &[0.0, 0.0, 0.0]);
    assert_eq!(&flat[6..9], &[0.0, 0.0, 0.0]);
    assert!(flat[9..12].iter().all(|v| v.is_nan()), "{:?}", &flat[9..12]);

    // 2. Quiet-inlet Arrow read error MUST be preserved identically to `regions()`!
    let mut bad_quiet_stored = (*stored).clone();
    bad_quiet_stored.devices[0].terminals[0].column = 999; // invalid Arrow column index
    let bad_quiet_stored = Rc::new(bad_quiet_stored);
    let quiet_only_inlets = mk_inlets(vec![mk_inlet("D1", "a", 11, 1.0, 1.0)]);
    let bad_quiet = StoredEntering {
        at: &at_act,
        stored: bad_quiet_stored,
        plots: &plots,
        inlets: &quiet_only_inlets,
        places: vec![Some((0, 0))],
        quiet: vec![true],
        entered: Vec::new(),
        points: times.len(),
    };
    let err_flat = bad_quiet
        .amperes_flat(&[11])
        .expect_err("quiet-inlet Arrow read error must propagate");
    let err_reg = bad_quiet
        .regions(&[11])
        .expect_err("regions() must fail identically");
    assert_eq!(err_flat, err_reg);

    // 3. `current.len() != width` fallback preserves exact
    //    `regions() -> times() -> by_region_flat` broadcast error behavior.
    let single_inlet = mk_inlets(vec![mk_inlet("D1", "a", 10, 1.0, 1.0)]);
    let mismatched_width = StoredEntering {
        at: &at_act,
        stored: stored.clone(),
        plots: &plots,
        inlets: &single_inlet,
        places: vec![Some((0, 0))],
        quiet: vec![false],
        entered: vec![10],
        // Declare `points = 5` while Arrow series has length 3.
        points: 5,
    };
    let err_mismatch = mismatched_width
        .amperes_flat(&[10])
        .expect_err("mismatched width must fail via fallback");
    assert!(
        matches!(&err_mismatch, Built::Value(msg) if msg.contains("(3,)") && msg.contains("(5,)")),
        "{err_mismatch:?}"
    );
    let rows_m = mismatched_width.regions(&[10]).expect("regions");
    let _ = mismatched_width.times().expect("times");
    let ref_err_m = measuring::by_region_flat(&[10], 5, |idx, _| rows_m.amperes[idx].as_deref())
        .expect_err("ref broadcast error");
    assert_eq!(err_mismatch, ref_err_m);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn region_groups_of_groups_only_identical_valid_ordered_signatures() {
    let inlet = |device: &str,
                 terminal: &str,
                 region: i64,
                 part: em_network::Amount,
                 parts: em_network::Amount| {
        em_network::entering::Inlet {
            device: device.to_string(),
            terminal: terminal.to_string(),
            region,
            part,
            parts,
        }
    };
    let f = em_network::Amount::Float;
    let i = em_network::Amount::Int;
    let inlets = em_network::entering::Inlets {
        inlets: vec![
            // Regions 1 and 2: identical single-inlet signature (int 1/4 == float 1.0/4.0).
            inlet("M1", "d", 1, i(1), i(4)),
            inlet("M1", "d", 2, f(1.0), f(4.0)),
            // Region 3: different share -> not grouped with 1, 2.
            inlet("M1", "d", 3, i(2), i(4)),
            // Regions 4 and 5: identical two-inlet ordered signature.
            inlet("M1", "d", 4, i(1), i(2)),
            inlet("M2", "s", 4, i(1), i(2)),
            inlet("M1", "d", 5, i(1), i(2)),
            inlet("M2", "s", 5, i(1), i(2)),
            // Region 6: same two inlets in reversed order -> not grouped with 4, 5.
            inlet("M2", "s", 6, i(1), i(2)),
            inlet("M1", "d", 6, i(1), i(2)),
            // Regions 7 and 8: -0.0 vs +0.0 part bits stay distinct.
            inlet("C0", "a", 7, f(0.0), f(1.0)),
            inlet("C0", "a", 8, f(-0.0), f(1.0)),
            // Regions 9 and 10: zero `parts` poisons both -> ungrouped.
            inlet("C1", "a", 9, f(1.0), f(0.0)),
            inlet("C1", "a", 10, f(1.0), f(0.0)),
            // Regions 11 and 12: second inlet overflows `part / parts` -> poisons whole region.
            inlet("C2", "a", 11, f(1.0), f(2.0)),
            inlet("C2", "b", 11, f(f64::MAX), f(1e-300)),
            inlet("C2", "a", 12, f(1.0), f(2.0)),
            inlet("C2", "b", 12, f(f64::MAX), f(1e-300)),
        ],
        ..Default::default()
    };
    let groups = region_groups_of(&inlets);
    assert_eq!(groups.group_of(1), groups.group_of(2));
    assert!(groups.group_of(1).is_some());
    assert_eq!(groups.group_of(3), None);
    assert_eq!(groups.group_of(4), groups.group_of(5));
    assert!(groups.group_of(4).is_some());
    assert_ne!(groups.group_of(1), groups.group_of(4));
    assert_eq!(groups.group_of(6), None);
    assert_eq!(groups.group_of(7), None);
    assert_eq!(groups.group_of(8), None);
    assert_eq!(groups.group_of(9), None);
    assert_eq!(groups.group_of(10), None);
    assert_eq!(groups.group_of(11), None);
    assert_eq!(groups.group_of(12), None);
}

#[cfg(feature = "memory_test")]
#[path = "check_memory_tests.rs"]
mod memory;
