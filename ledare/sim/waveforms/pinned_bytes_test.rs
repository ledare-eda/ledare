// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The bytes of two small files, a real plot's and a complex one's, held to
//! the copies in testdata/, so that a change of the writer's options or its
//! metadata, or an upgrade of arrow-rs, that moves them is seen before it
//! merges: once the solver's kernel writes these files, such a change reruns
//! every simulation of every block. Each file is one batch, so the batch
//! rule is held by write_test's boundaries, not here; and arrow-rs's version
//! is pinned by the lockfiles of @arrow_crates.
//!
//! Where it fails for a change that means to move the bytes, as a deliberate
//! upgrade of the crates in @arrow_crates: check that the reader still reads
//! the files that the old bytes wrote, or say in the change why it needn't,
//! and replace testdata/transient.arrow and testdata/ac.arrow with the files
//! that the failing run wrote to its undeclared outputs
//! (bazel-testlogs/ledare/sim/waveforms/pinned_bytes_test/test.outputs/),
//! in the same change.

use waveforms_write::{Plot, Vector, write_points};

/// A vector of `name`, its label, `kind` and `unit`.
fn vector(name: &str, kind: &str, unit: &str) -> Vector {
    Vector {
        name: name.to_string(),
        kind: kind.to_string(),
        unit: unit.to_string(),
    }
}

/// `plot`'s file of `points` points, each value a function of its column
/// and its point, a signed zero, an infinity and a NaN among them.
fn file(plot: &Plot, points: usize) -> Vec<u8> {
    let width = plot.width();
    let mut raw = Vec::new();
    for point in 0..points {
        for column in 0..width {
            let value = match (column + point) % 7 {
                0 => -0.0,
                3 => f64::INFINITY,
                5 => f64::NAN,
                k => (point as f64) * 1e-9 + (k as f64) / 3.0,
            };
            raw.extend_from_slice(&value.to_le_bytes());
        }
    }
    write_points(plot, points, &raw[..], Vec::new()).expect("written")
}

/// Compares `bytes` with the pinned `expected`, saving them as `name` in
/// the test's undeclared outputs where they differ.
fn held(name: &str, bytes: &[u8], expected: &[u8]) -> bool {
    if bytes == expected {
        return true;
    }
    if let Some(directory) = std::env::var_os("TEST_UNDECLARED_OUTPUTS_DIR") {
        let path = std::path::Path::new(&directory).join(name);
        std::fs::write(&path, bytes).expect("the new bytes saved");
        eprintln!("{name}: the new bytes are in {}", path.display());
    }
    false
}

#[test]
fn the_files_bytes_are_pinned() {
    let transient = Plot {
        name: "tran".to_string(),
        complex: false,
        vectors: vec![
            vector("time", "time", "s"),
            vector("v(DUT.out)", "voltage", "V"),
            vector("i(VDD)", "current", "A"),
            vector("v(DUT.out)", "voltage", "V"),
        ],
    };
    let ac = Plot {
        name: "ac".to_string(),
        complex: true,
        vectors: vec![
            vector("frequency", "frequency", "Hz"),
            vector("v(DUT.out)", "voltage", "V"),
        ],
    };
    let transient_held = held(
        "transient.arrow",
        &file(&transient, 21),
        include_bytes!("testdata/transient.arrow"),
    );
    let ac_held = held(
        "ac.arrow",
        &file(&ac, 5),
        include_bytes!("testdata/ac.arrow"),
    );
    assert!(
        transient_held && ac_held,
        "the files' bytes moved: see this test's comment for what to do"
    );
}
