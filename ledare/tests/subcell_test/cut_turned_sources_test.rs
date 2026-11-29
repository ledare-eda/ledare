// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The source taps' check on `cut_turned`'s cells as its layout action drew
//! them, on each PDK, read as the sign-off program reads them
//! (`signoff_cells::Cells`): each subcell's rows and taps in its frame, the
//! nearest tap where its placement puts it: M2's, in `first`, at its row's
//! left as the turn stands it, and M3's, in the upright `second`, at its
//! row's bottom, each the tap row that its scope records, measured alike,
//! as the two are drawn alike.

use buffa::Message;
use cell_rust_proto::ledare::{Geometry, Library, cell};
use geometry::{Rect, Transform};
use signoff_cells::{Cells, Source};

const PDKS: [(&str, &str); 2] = [("gf180mcuD", "GF180MCUD"), ("sky130A", "SKY130A")];

fn bytes(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("{variable}"));
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(file).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn rect(r: Option<&cell_rust_proto::ledare::Rect>) -> Rect {
    let r = r.cloned().unwrap_or_default();
    Rect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
    }
}

/// The geometry of the cell of `library` named `name`.
fn geometry_of(library: &Library, name: &str) -> Geometry {
    let found = library
        .cells
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no cell {name}"));
    match &found.body {
        Some(cell::Body::Geometry(geometry)) => (**geometry).clone(),
        other => panic!("{name}: {other:?}"),
    }
}

#[test]
fn the_source_taps_read_each_subcells_taps_where_it_stands() {
    for (pdk, key) in PDKS {
        let cells_bytes = bytes(&format!("CELLS_{key}"));
        let library = Library::decode_from_slice(&cells_bytes).expect("the cells");
        let cells = Cells::read(
            cells_bytes,
            bytes(&format!("CIRCUIT_{key}")),
            &bytes(&format!("DESCRIPTOR_{key}")),
        )
        .unwrap_or_else(|e| panic!("{pdk}: {e:?}"));
        let found = cells.sources().unwrap_or_else(|e| panic!("{pdk}: {e:?}"));
        let mut devices: Vec<&str> = found.iter().map(|s| s.device.as_str()).collect();
        devices.sort_unstable();
        devices.dedup();
        assert_eq!(devices, ["M2", "M3"], "{pdk}");
        let of = |device: &str| -> &Source {
            let of: Vec<&Source> = found.iter().filter(|s| s.device == device).collect();
            assert_eq!(of.len(), 1, "{pdk} {device}");
            of[0]
        };
        let geometry = geometry_of(&library, &library.top);
        for (device, path, side) in [("M2", "first", "left"), ("M3", "second", "bottom")] {
            let scope = geometry
                .subcells
                .iter()
                .find(|s| s.path == path)
                .unwrap_or_else(|| panic!("{pdk}: no scope {path}"));
            assert_eq!(scope.tap_rows.len(), 1, "{pdk} {path}");
            let placed = Transform {
                x: scope.x,
                y: scope.y,
                rotation: scope.rotation,
                mirror: scope.mirror,
            };
            let tap = placed
                .checked_rect(&rect(scope.tap_rows[0].tap.as_option()))
                .expect("within 64 bits");
            let source = of(device);
            assert_eq!(source.tap, Some(tap), "{pdk} {device}");
            assert_eq!(source.side, side, "{pdk} {device}");
        }
        // Drawn alike, the turned one and the upright one measure alike,
        // each in its frame.
        let (m2, m3) = (of("M2"), of("M3"));
        assert_eq!((m2.distance, m2.least), (m3.distance, m3.least), "{pdk}");
    }
}
