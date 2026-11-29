// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The source taps' check on `turned_checks`' cells as its layout action
//! drew them, on gf180mcuD, read as the sign-off program reads them
//! (`signoff_cells::Cells`): M5, whose source is off its body, measures to
//! its nearest tap, the turned matched pair's, XM's, at its row's top, the
//! tap where XM's placement puts it; as far from it as the fixture stands
//! M5, further than a tap row stacked beside its row would stand, 390 nm: a
//! finding, which its BUILD declines.

use buffa::Message;
use cell_rust_proto::ledare::{Geometry, Library, cell};
use geometry::{Rect, Transform};
use signoff_cells::{Cells, Source};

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

/// The taps of the cell that the top places as `instance`, its own, where
/// the placement stands them.
fn taps(library: &Library, instance: &str) -> Vec<Rect> {
    let top = geometry_of(library, &library.top);
    let placement = top
        .placements
        .iter()
        .find(|p| p.name == instance)
        .unwrap_or_else(|| panic!("no instance {instance}"));
    let placed = Transform {
        x: placement.x,
        y: placement.y,
        rotation: placement.rotation,
        mirror: placement.mirror,
    };
    geometry_of(library, &placement.cell)
        .shapes
        .iter()
        .filter(|s| s.layer == "tap")
        .map(|s| {
            placed
                .checked_rect(&rect(s.rect.as_option()))
                .expect("within 64 bits")
        })
        .collect()
}

#[test]
fn m5s_nearest_tap_is_the_turned_childs() {
    let cells_bytes = bytes("CELLS");
    let library = Library::decode_from_slice(&cells_bytes).expect("the cells");
    let cells = Cells::read(cells_bytes, bytes("CIRCUIT"), &bytes("DESCRIPTOR"))
        .unwrap_or_else(|e| panic!("{e:?}"));
    let found: Vec<Source> = cells
        .sources()
        .unwrap_or_else(|e| panic!("{e:?}"))
        .into_iter()
        .filter(|s| s.device == "M5")
        .collect();
    assert!(!found.is_empty());
    // The worst, the first of the worst, as the Python's `max` kept it.
    let mut worst = &found[0];
    for source in &found[1..] {
        if source.ratio() > worst.ratio() {
            worst = source;
        }
    }
    // The tap of XM, turned 90: the child's tap row, across its top, stands
    // upright at its left after the turn, above M5's row.
    let tap = worst.tap.expect("a tap");
    assert!(taps(&library, "XM").contains(&tap), "{tap:?}");
    assert_eq!(worst.side, "top");
    // As far from it as the fixture stands M5, further than a tap row
    // stacked beside its row would stand: a finding, which its BUILD
    // declines.
    assert_eq!(worst.least, 390);
    assert!(worst.ratio() > 1.0, "{}", worst.ratio());
}
