// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A bound on what opening a plot and reading one of its vectors allocates:
//! a plot of 33 vectors, a MiB each, in four batches, is opened, one of its
//! vectors read and copied into a buffer made before, while an allocator
//! counts the bytes allocated at once; their peak, beyond what was allocated
//! before, is a small part of one vector's bytes, so that no vector's values
//! are copied into memory of the heap's but into the buffer given. It shows
//! nothing of the map's pages that native code touches, which no allocator
//! sees. A test binary of its own, as the allocator is the whole binary's
//! (as ledare/sim/waveforms/memory_test.rs counts the writer's).

use std::alloc::{GlobalAlloc, Layout, System};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use measurement_plots::{Directories, Reference, copy_values};
use waveforms_read::Values;
use waveforms_write::{Plot, Vector, rows_per_batch, write_columns};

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

#[test]
fn reading_a_vector_allocates_a_small_part_of_one() {
    let vectors = 33;
    let points = 4 * rows_per_batch(vectors);
    let plot = Plot {
        name: "tran".to_string(),
        complex: false,
        vectors: (0..vectors)
            .map(|k| Vector {
                name: format!("v(n{k})"),
                kind: "voltage".to_string(),
                unit: "V".to_string(),
            })
            .collect(),
    };
    let base = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let results = base.join(format!("plots_memory_{}", std::process::id()));
    let session = results.join("s");
    std::fs::create_dir_all(&session).expect("a session");
    {
        let columns: Vec<Vec<f64>> = (0..vectors)
            .map(|k| {
                (0..points)
                    .map(|point| (k * points + point) as f64)
                    .collect()
            })
            .collect();
        let slices: Vec<&[f64]> = columns.iter().map(Vec::as_slice).collect();
        let file = std::fs::File::create(session.join("0_0.arrow")).expect("created");
        write_columns(&plot, &slices, file).expect("written");
        std::fs::write(session.join("session.binpb"), b"").expect("its session");
    }
    let vector_bytes = points * 8;
    let mut into = vec![0u8; vector_bytes];
    // SAFETY: the test's own directory, which nothing else writes.
    let plots =
        Arc::new(unsafe { Directories::new(vec![("ordinary".to_string(), results.clone())]) });

    let before = NOW.load(Ordering::SeqCst);
    PEAK.store(before, Ordering::SeqCst);
    let read = plots
        .plot(Reference {
            set: "ordinary".to_string(),
            session: "s".to_string(),
            file: "0_0.arrow".to_string(),
            points: points as u64,
        })
        .expect("named");
    let Values::Real(series) = read.vector(7).expect("read") else {
        panic!("a real plot's vector read as complex");
    };
    copy_values(&series, &mut into).expect("copied");
    let held = PEAK.load(Ordering::SeqCst) - before;

    let first = f64::from_ne_bytes(into[..8].try_into().expect("8 bytes"));
    assert_eq!(first, (7 * points) as f64, "the vector asked for");
    assert!(
        held < vector_bytes / 16,
        "reading one vector of {vector_bytes} bytes held {held} bytes at once"
    );
    drop(series);
    drop(read);
    let _ = std::fs::remove_dir_all(results);
}
