// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the readings action allocates of its periods, counted by an
//! allocator of the test's own while it reads the mirror's pools, its
//! activity's transient and its channels' 40,000 times long, 6 MB a plot,
//! at one condition and at the 25 of its use: it names each period's rows
//! and copies none, so that what it allocates is far under one plot's
//! values and grows with the conditions only by what it keeps of each
//! entry (2026-12-03: 63,625 bytes at most at one condition and 107,284 at
//! 25, of 6,080,000 bytes of a plot's values). A test binary of its own (`pool_readings_memory_test`), as the
//! allocator is the whole binary's; one thread, as it counts the harness's
//! too.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

/// The system's allocator, counting the bytes allocated now and at most.
struct Counting;

static NOW: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every call is the system allocator's, with the counts beside it.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { System.alloc(layout) };
        if !pointer.is_null() {
            let now = NOW.fetch_add(layout.size(), Ordering::SeqCst) + layout.size();
            PEAK.fetch_max(now, Ordering::SeqCst);
        }
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) };
        NOW.fetch_sub(layout.size(), Ordering::SeqCst);
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// What `f` gives, and the bytes that it held at most beyond those held
/// before it.
fn peak_of<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let before = NOW.load(Ordering::SeqCst);
    PEAK.store(before, Ordering::SeqCst);
    let found = f();
    (found, PEAK.load(Ordering::SeqCst) - before)
}

/// The mirror's metered transient, as `transient` writes it, at `rows`
/// times from 0 to 20 ns, each value distinct.
fn transient_of(rows: usize) -> Vec<u8> {
    let times: Vec<(f64, f64)> = (0..rows)
        .map(|i| (2e-8 * i as f64 / (rows - 1) as f64, 0.0))
        .collect();
    let mut vectors: Vec<(String, Vec<(f64, f64)>)> = vec![("time".to_string(), times)];
    for k in 0..2 {
        for (t, terminal) in ["b", "d", "g", "s"].iter().enumerate() {
            let at = |scale: f64| -> Vec<(f64, f64)> {
                (0..rows)
                    .map(|i| {
                        (
                            scale * (100 * k + 10 * t) as f64 + scale * i as f64 / rows as f64,
                            0.0,
                        )
                    })
                    .collect()
            };
            vectors.push((format!("i(vvmetered{k}_{terminal})"), at(1e-6)));
            vectors.push((format!("v(metered{k}_{terminal})"), at(1e-2)));
        }
        vectors.push((
            format!("i(@mmetered{k}[id])"),
            (0..rows)
                .map(|i| (-1e-6 * i as f64 / rows as f64, 0.0))
                .collect(),
        ));
    }
    let named: Vec<(&str, Vec<(f64, f64)>)> = vectors
        .iter()
        .map(|(n, v)| (n.as_str(), v.clone()))
        .collect();
    raw("Transient Analysis", &named, false)
}

/// `pool_of`'s plan of `catalog`'s stored entries, `identity`'s, its
/// results in `directory`, each activity's transient of `rows` times,
/// written where `write`.
fn plan_of(
    catalog: &Pooled,
    identity: &str,
    directory: &std::path::Path,
    rows: usize,
    write: bool,
) -> Preparation {
    let mut invocations = Vec::new();
    for (k, id) in catalog.ids().into_iter().enumerate() {
        let entry = catalog.own(k);
        let digest = format!("s{k}");
        let (plot, prefix, state) = match &entry.measure {
            crate::layout_pool::Measure::Terminals(_) => (
                operating_point(&[("v(n0_d)", 1.0)]),
                "operating point",
                MessageField::some(workflow(&state())),
            ),
            _ => (Vec::new(), "transient", MessageField::none()),
        };
        if write {
            let plot = if prefix == "transient" {
                transient_of(rows)
            } else {
                plot
            };
            write_result(directory, &digest, &[("0_0.raw", plot)]);
        }
        invocations.push(PreparedInvocation {
            id,
            state,
            complete: true,
            sessions: vec![PreparedSession {
                digest,
                commands: vec!["analysis".to_string()],
                plot_prefixes: vec![prefix.to_string()],
                ..Default::default()
            }],
            stages: 1,
            ..Default::default()
        });
    }
    Preparation {
        identity: identity.to_string(),
        invocations,
        ..Default::default()
    }
}

/// Every check's readings of the mirror's pools of `given`, of `hooks`,
/// their transients of `rows` times in `scratch`, written there where
/// `write`; and the bytes held at most while the action read them.
fn read(
    given: &Given,
    hooks: &Fixed,
    scratch: &Scratch,
    rows: usize,
    write: bool,
) -> (usize, usize) {
    let tech = given.tech().expect("the limits");
    let checks: Vec<String> = READERS.iter().map(|(name, _)| name.to_string()).collect();
    let directory = scratch.0.join("results");
    let channel_directory = scratch.0.join("channel_results");
    let children = BTreeMap::new();
    let (found, peak) = peak_of(|| {
        written(
            given,
            Some(hooks as &dyn signoff_measure::hooks::HooksSource),
            &tech,
            &checks,
            |catalog| Pool {
                planned: plan_of(&catalog, "pool", &directory, rows, write),
                // SAFETY: the test's own directories, which nothing else writes while it reads them.
                results: unsafe { Results::new(vec![directory.clone()], Vec::new(), &[]) },
                cells: &given.cells,
                identity: "pool".to_string(),
                catalog,
            },
            |catalog| -> ChannelPool<'_> {
                let planned = plan_of(&catalog, "channels", &channel_directory, rows, write);
                let channel_directory = channel_directory.clone();
                Some(Box::new(move || {
                    Ok(Pool {
                        planned,
                        // SAFETY: as above.
                        results: unsafe { Results::new(vec![channel_directory], Vec::new(), &[]) },
                        cells: &given.cells,
                        identity: "channels".to_string(),
                        catalog,
                    })
                }))
            },
            &children,
        )
        .expect("the readings")
        .iter()
        .map(|w| w.encode().len())
        .sum::<usize>()
    });
    (found, peak)
}

#[test]
fn what_the_readings_action_allocates_of_its_periods() {
    let rows = 40_000;
    // A plot's values: 19 vectors of 40,000 doubles.
    let plot = 19 * rows * 8;
    let hooks = Fixed::of(&["rest"], &["cycling"]);
    let mut found = Vec::new();
    for (conditions, given) in [(1, given(Some(1))), (25, given(None))] {
        let scratch = Scratch::new(&format!("memory_{conditions}"));
        // Written first, then read again, counted.
        read(&given, &hooks, &scratch, rows, true);
        let (bytes, peak) = read(&given, &hooks, &scratch, rows, false);
        eprintln!(
            "{conditions} conditions, transients of {rows} times: {peak} bytes at most, \
             {bytes} bytes of readings; {plot} bytes of a plot's values"
        );
        found.push(peak);
    }
    // Far under one plot's values, of one condition or of 25, of which
    // five stored entries' periods are read.
    for peak in &found {
        assert!(*peak < plot / 4, "{peak} bytes held, of plots of {plot}");
    }
}
