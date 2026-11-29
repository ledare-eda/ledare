// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The butted taps' rows, ends and findings on fingers and taps made up for
//! them, and the work that a long row and many ends cost.
//! butted_taps_fixtures_test holds the rest, on cells that the layout draws.

use circuit_rust_proto::ledare::{Device, Module, Netlist};
use signoff_rust_proto::ledare::ButtedTapRules;

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

/// A finger of `device` along y, its gate at `x`, its diffusion's run
/// beside it.
fn finger(device: &str, x: i64) -> Finger {
    Finger {
        path: String::new(),
        device: device.to_owned(),
        direction: "y".to_owned(),
        channel: rect(x, 0, x + 100, 1000),
        diffusion: rect(x - 300, 0, x + 400, 1000),
    }
}

fn mosfet(name: &str, d: &str, s: &str, b: &str) -> Device {
    Device {
        name: name.to_owned(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_owned(),
            s: s.to_owned(),
            b: b.to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn package(devices: Vec<Device>) -> Package {
    Package {
        top: "top".to_owned(),
        modules: vec![Module {
            name: "top".to_owned(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                devices,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn rule() -> ButtedTaps {
    ButtedTaps {
        answer: Some(Answer::Limits(Box::new(ButtedTapRules {
            rule: "LU.8".to_owned(),
            ..Default::default()
        }))),
        source: "manual".to_owned(),
        ..Default::default()
    }
}

/// A row of a dummy, M1, M2 and M3 left to right: M1's source and M3's on
/// their bodies' nets, M2's not, M3's source and drain one net; a tap on
/// vss butts the row's left end, none its right.
fn row() -> (Vec<Finger>, Package, Vec<(String, Rect)>) {
    let fingers = vec![
        finger("M2", 2000),
        finger("dummy1", 0),
        finger("M1", 1000),
        finger("M3", 3000),
    ];
    let circuit = package(vec![
        mosfet("M1", "d", "vss", "vss"),
        mosfet("M2", "d", "s", "vss"),
        mosfet("M3", "vss", "vss", "vss"),
    ]);
    let taps = vec![
        ("vss".to_owned(), rect(-800, 0, -300, 1000)),
        ("vdd".to_owned(), rect(3400, 0, 3900, 1000)),
    ];
    (fingers, circuit, taps)
}

#[test]
fn a_rows_ends_past_its_dummies() {
    let (fingers, circuit, taps) = row();
    let found = ends(&fingers, &circuit, &taps).unwrap();
    // The left end's device past the dummy is M1, butted by vss's tap at
    // the dummy's run; the right end's, M3, has its source and drain on one
    // net, and isn't held.
    assert_eq!(
        found,
        [End {
            device: "M1".to_owned(),
            net: "vss".to_owned(),
            diffusion: rect(-300, 0, 400, 1000),
            side: "left",
            butted: true,
        }]
    );
    assert_eq!(held(&fingers, &circuit, &taps), Ok(1));
    assert_eq!(findings(&fingers, &circuit, &taps, &rule()), Ok(vec![]));
}

#[test]
fn an_unbutted_end_in_its_words() {
    let fingers = vec![finger("M1", 0)];
    let circuit = package(vec![mosfet("M1", "d", "vss", "vss")]);
    let found = findings(&fingers, &circuit, &[], &rule()).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].item, "M1");
    assert_eq!(
        found[0].context,
        "its source on vss, its body's net, stands at its row's left and right ends, where the \
         rows can butt a tap, and none butts it there; LU.8 asks for a butted tap wherever \
         possible"
    );
    assert_eq!(found[0].source, "manual");
    // Unbutted at both ends, at its first's point alone, its left.
    assert_eq!((found[0].x_um, found[0].y_um), (Some(-0.3), Some(0.5)));
    // Of its device, and of no net.
    assert_eq!(found[0].devices, ["M1"]);
    assert!(found[0].nets.is_empty());
    assert_eq!(
        findings(&fingers, &circuit, &[], &ButtedTaps::default()),
        Ok(vec![])
    );
    let gone = Package {
        top: "gone".to_owned(),
        ..Default::default()
    };
    assert_eq!(
        ends(&fingers, &gone, &[]),
        Err(Error::Missing("gone".to_owned()))
    );
}

/// A finding's point is the middle of its unbutted run's outer edge, where
/// a butted tap would stand: of a left end its run's left edge, of a right
/// end its right, of a bottom or top end, of a row along x, its bottom or
/// top edge.
#[test]
fn a_finding_is_at_its_ends_outer_edge() {
    let fingers = vec![finger("M1", 0)];
    let circuit = package(vec![mosfet("M1", "d", "vss", "vss")]);
    let at = |taps: &[(String, Rect)], fingers: &[Finger]| {
        let found = findings(fingers, &circuit, taps, &rule()).unwrap();
        assert_eq!(found.len(), 1);
        (found[0].x_um, found[0].y_um)
    };
    // The run is (-300, 0) to (400, 1000).
    let left = ("vss".to_owned(), rect(-800, 0, -300, 1000));
    let right = ("vss".to_owned(), rect(400, 0, 900, 1000));
    assert_eq!(at(&[left], &fingers), (Some(0.4), Some(0.5)));
    assert_eq!(at(&[right], &fingers), (Some(-0.3), Some(0.5)));
    let mut along_x = finger("M1", 0);
    along_x.direction = "x".to_owned();
    let below = ("vss".to_owned(), rect(-300, -500, 400, 0));
    assert_eq!(at(&[], &[along_x.clone()]), (Some(0.05), Some(0.0)));
    assert_eq!(at(&[below], &[along_x]), (Some(0.05), Some(1.0)));
    let end = |diffusion: Rect, side: &'static str| End {
        device: "M1".to_owned(),
        net: "vss".to_owned(),
        diffusion,
        side,
        butted: false,
    };
    // An odd sum of edges halves exactly.
    assert_eq!(point(&end(rect(1, 3, 6, 8), "left")), (0.001, 0.0055));
    assert_eq!(point(&end(rect(1, 3, 6, 8), "top")), (0.0035, 0.008));
}

/// Fingers along x and those of a placed block's, which aren't the
/// block's own: a row along x's ends are its bottom and top.
#[test]
fn rows_along_x_and_a_placed_blocks_fingers() {
    let mut along_x = finger("M1", 0);
    along_x.direction = "x".to_owned();
    let mut placed = finger("M1", 5000);
    placed.path = "X1".to_owned();
    let circuit = package(vec![mosfet("M1", "d", "vss", "vss")]);
    let found = ends(&[along_x, placed], &circuit, &[]).unwrap();
    let sides: Vec<&str> = found.iter().map(|e| e.side).collect();
    assert_eq!(sides, ["bottom", "top"]);
}

/// A row of 10,000 fingers, each overlapping the last: each is read once,
/// where the Python took the most of its row so far for each, the row's
/// length squared over two.
#[test]
fn a_long_row_reads_each_finger_once() {
    let n = 10_000;
    let fingers: Vec<Finger> = (0..n).map(|i| finger(&format!("M{i}"), i * 200)).collect();
    let own: Vec<&Finger> = fingers.iter().collect();
    COUNT.with(|c| c.set(0));
    let found = rows(&own);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1.len(), n as usize);
    let read = COUNT.with(std::cell::Cell::get);
    assert!(read <= n as usize, "read {read}");
}

/// A thousand rows, each its own, apart across, and a thousand taps on
/// one net, each beside its own row, all on one edge: each end searches
/// its edge's taps once, where the Python held each end to every tap.
#[test]
fn many_ends_read_their_own_taps() {
    let n = 1000;
    let fingers: Vec<Finger> = (0..n)
        .map(|i| {
            let mut f = finger(&format!("M{i}"), 0);
            f.channel.y0 = i * 2000;
            f.channel.y1 = i * 2000 + 1000;
            f.diffusion.y0 = i * 2000;
            f.diffusion.y1 = i * 2000 + 1000;
            f
        })
        .collect();
    let circuit = package(
        (0..n)
            .map(|i| mosfet(&format!("M{i}"), "d", "vss", "vss"))
            .collect(),
    );
    let taps: Vec<(String, Rect)> = (0..n)
        .map(|i| {
            (
                "vss".to_owned(),
                rect(-800, i * 2000, -300, i * 2000 + 1000),
            )
        })
        .collect();
    COUNT.with(|c| c.set(0));
    let found = ends(&fingers, &circuit, &taps).unwrap();
    let read = COUNT.with(std::cell::Cell::get);
    assert_eq!(found.len(), 2 * n as usize);
    assert_eq!(found.iter().filter(|e| e.butted).count(), n as usize);
    // The rows' fingers, and a search of a thousand taps for each left end,
    // eleven steps at most, where the Python's scan read two million.
    assert!(read <= n as usize + n as usize * 11, "read {read}");
}
