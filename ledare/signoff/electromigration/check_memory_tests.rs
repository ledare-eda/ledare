// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the check allocates of activities' periods, counted by an
//! allocator of the test's own while it measures the inverter cycling at
//! one condition and at 24, each period of 4,000 times, of periods held
//! whole and of the same periods named in their plots' rows: held, it
//! holds every period's currents and what enters each region of each; named,
//! a period's of a net at a time, what it allocates of their waveforms the
//! same for 24 periods as for one, but what it keeps of each period, the
//! plot's metadata and the period's reductions (2026-12-03: 5,062,131 bytes
//! at most of one period and 5,618,374 of 24, where held whole they took
//! 5,597,939 and 18,474,632, of 256,000 bytes of currents a period). A test
//! binary of its own
//! (`check_memory_test`), as the allocator is the whole binary's; one
//! thread, as it counts the harness's too.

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

/// The inverter's currents over `count` periods of `rows` times, each
/// period's other than the others', by its condition.
fn periods(count: usize, rows: usize) -> Vec<(At, Measured)> {
    let times: Vec<f64> = (0..rows).map(|k| k as f64 * 1e-12).collect();
    (0..count)
        .map(|k| {
            let into: Vec<f64> = (0..rows)
                .map(|t| (k + 1) as f64 * 1e-4 * ((t % 50) as f64 - 25.0) / 25.0)
                .collect();
            (at("cycling", &format!("c{k}")), cycle(&times, &into))
        })
        .collect()
}

#[test]
fn what_the_check_allocates_of_its_periods() {
    let inverter = fixture("inverter_gf180mcuD");
    let rows = 4000;
    // A period's currents: two devices' four terminals, 8 series of 4,000
    // doubles each.
    let waveforms = 8 * rows * 8;
    let mut found = Vec::new();
    for count in [1usize, 24] {
        let held_states = periods(count, rows);
        let directory = scratch(&format!("memory_{count}"));
        let named_states = named(&directory, &held_states);
        let (held_report, held) =
            peak_of(|| measured_of(&inverter, 125.0, held_states, &directory));
        let (named_report, named) =
            peak_of(|| measured_of(&inverter, 125.0, named_states, &directory));
        assert_eq!(named_report, held_report, "{count} periods");
        eprintln!(
            "{count} periods of {rows} times: named, {named} bytes at most; held, {held}; \
             {waveforms} bytes of currents a period"
        );
        found.push((named, held));
        let _ = std::fs::remove_dir_all(&directory);
    }
    let [(named_one, held_one), (named_many, held_many)] = found[..] else {
        unreachable!("two counts");
    };
    // Held, the check holds every period's currents at once.
    assert!(
        held_many > held_one + 23 * waveforms,
        "held periods: {held_one} bytes of one, {held_many} of 24"
    );
    // Named, what it allocates of their waveforms doesn't grow with them:
    // each period beyond the first adds its plot's metadata and its
    // reductions, about 24 KB of these, under a fifth of its currents.
    assert!(
        named_many < named_one + 23 * (waveforms / 5),
        "named periods: {named_one} bytes of one, {named_many} of 24"
    );
}
