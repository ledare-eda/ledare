// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the frontier allocates of channels' periods that name their plots'
//! rows, counted by an allocator of the test's own: of one period and of
//! 24, each of 20,000 times at which the device conducts nothing, so that
//! no point qualifies, what it reads a batch at a time is the same for 24
//! periods as for one, but each plot's metadata, which it keeps open
//! (2026-12-03: 166,510 bytes at most of one period and 293,044 of 24, of
//! 640,000 bytes of a period's channel). A
//! test binary of its own (`hot_carriers_memory_test`), as the allocator
//! is the whole binary's; one thread, as it counts the harness's too.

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

#[test]
fn what_the_frontier_allocates_of_its_periods() {
    let rows = 20_000;
    // A period's channel: its time, current and two voltages.
    let waveforms = 4 * rows * 8;
    let mut found = Vec::new();
    for count in [1usize, 24] {
        let directory = scratch(&format!("hot_memory_{count}"));
        let ats: Vec<At> = (0..count)
            .map(|k| At {
                state: "cycling".to_string(),
                condition: format!("c{k}"),
            })
            .collect();
        let times: Vec<f64> = (0..rows).map(|t| t as f64 * 1e-12).collect();
        let none = vec![0.0; rows];
        let volts: Vec<f64> = (0..rows).map(|t| (t % 7) as f64).collect();
        let stored: Vec<Stored> = (0..count)
            .map(|k| stored_channel(&directory, &format!("s{k}"), &times, &none, &volts, &none))
            .collect();
        let plots = plots_of(&directory);
        let read: Vec<Read<'_>> = ats
            .iter()
            .zip(&stored)
            .map(|(at, s)| line_of(at, s))
            .collect();
        let (frontier, peak) = peak_of(|| {
            (
                frontier_of(&read, 1.0, &plots).expect("forward"),
                frontier_of(&read, -1.0, &plots).expect("reverse"),
            )
        });
        assert_eq!(frontier, (Vec::new(), Vec::new()));
        eprintln!(
            "{count} periods of {rows} times: {peak} bytes at most; {waveforms} bytes of a \
             period's channel"
        );
        found.push(peak);
        let _ = std::fs::remove_dir_all(&directory);
    }
    // What it reads of a period, a batch at a time, under a period's
    // channel; each period beyond the first adds its plot's metadata.
    assert!(found[0] < waveforms, "{} bytes of one period", found[0]);
    assert!(
        found[1] < found[0] + 23 * (waveforms / 20),
        "{} bytes of one period, {} of 24",
        found[0],
        found[1]
    );
}
