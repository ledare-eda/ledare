// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The writer holds no more than two batches: the batch that it reads and
//! the batch that it writes. Plots of six and of twelve batches' points, 48
//! and 96 MiB of values, are written from a reader that makes its points as
//! they are asked for, to a writer that keeps nothing, while an allocator
//! counts the bytes allocated at once; their peak, beyond what was allocated
//! before, is two batches and what the columns need, and the same for both
//! plots. A test binary of its own, as the allocator is the whole binary's.

use std::alloc::{GlobalAlloc, Layout, System};
use std::io::{Read, Sink};
use std::sync::atomic::{AtomicUsize, Ordering};

use waveforms_write::{BATCH_BYTES, Plot, Vector, rows_per_batch, write_points};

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

/// Points made as they are read: every value its byte's position, so that
/// nothing holds the plot.
struct Made {
    left: usize,
}

impl Read for Made {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let count = buf.len().min(self.left);
        for (at, byte) in buf[..count].iter_mut().enumerate() {
            *byte = (at % 251) as u8;
        }
        self.left -= count;
        Ok(count)
    }
}

/// The bytes held at most, beyond those held before, while the writer
/// writes a plot of `batches` batches of `columns` columns.
fn held(columns: usize, batches: usize) -> usize {
    let plot = Plot {
        name: "Transient Analysis".to_string(),
        complex: false,
        vectors: (0..columns)
            .map(|k| Vector {
                name: format!("v(n{k})"),
                kind: "voltage".to_string(),
                unit: "V".to_string(),
            })
            .collect(),
    };
    let points = batches * rows_per_batch(columns);
    let before = NOW.load(Ordering::SeqCst);
    PEAK.store(before, Ordering::SeqCst);
    let made = Made {
        left: points * columns * 8,
    };
    let _: Sink = write_points(&plot, points, made, std::io::sink()).expect("written");
    PEAK.load(Ordering::SeqCst) - before
}

#[test]
fn the_writer_holds_two_batches() {
    // 1,024 columns, batches of 1,024 rows. Beyond two batches, it holds
    // what grows with the columns, not the points: each column's schema,
    // array and message record, about 1.4 KiB of a column; and the
    // footer's record of each batch, 24 bytes.
    let six = held(1024, 6);
    let twelve = held(1024, 12);
    for held in [six, twelve] {
        assert!(
            held >= 2 * BATCH_BYTES,
            "held {held} bytes, less than two batches"
        );
        assert!(
            held <= 2 * BATCH_BYTES + 2048 * 1024,
            "held {held} bytes, more than two batches of {BATCH_BYTES} and 2 KiB a column"
        );
    }
    assert!(
        twelve.abs_diff(six) <= 64 << 10,
        "six batches held {six} bytes and twelve {twelve}: what it holds grows with the plot"
    );
}
