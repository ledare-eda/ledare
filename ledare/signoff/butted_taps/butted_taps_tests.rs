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

/// A row of a dummy, M1, M2 and M3 left to right sharing a continuous
/// diffusion run: M1's source and M3's on their bodies' nets, M2's not,
/// M3's source and drain one net; a tap on vss butts the row's left end,
/// none its right.
fn row() -> (Vec<Finger>, Package, Vec<(String, Rect)>) {
    let run = rect(-300, 0, 3400, 1000);
    let in_row = |device: &str, x: i64| Finger {
        diffusion: run,
        ..finger(device, x)
    };
    let fingers = vec![
        in_row("M2", 2000),
        in_row("dummy1", 0),
        in_row("M1", 1000),
        in_row("M3", 3000),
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
    let run = rect(-300, 0, 3400, 1000);
    for recorded in [&[][..], &[run][..]] {
        let found = ends(&fingers, &circuit, &taps, recorded).unwrap();
        // The left end's device past the dummy is M1, butted by vss's tap at
        // its diffusion run; the right end's, M3, has its source and drain on
        // one net, and isn't held.
        assert_eq!(
            found,
            [End {
                device: "M1".to_owned(),
                net: "vss".to_owned(),
                diffusion: run,
                side: "left",
                butted: true,
            }]
        );
        assert_eq!(held(&fingers, &circuit, &taps, recorded), Ok(1));
        assert_eq!(
            findings(&fingers, &circuit, &taps, recorded, &rule()),
            Ok(vec![])
        );
    }
}

#[test]
fn an_unbutted_end_in_its_words() {
    let fingers = vec![finger("M1", 0)];
    let circuit = package(vec![mosfet("M1", "d", "vss", "vss")]);
    let found = findings(&fingers, &circuit, &[], &[], &rule()).unwrap();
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
        findings(&fingers, &circuit, &[], &[], &ButtedTaps::default()),
        Ok(vec![])
    );
    let gone = Package {
        top: "gone".to_owned(),
        ..Default::default()
    };
    assert_eq!(
        ends(&fingers, &gone, &[], &[]),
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
        let found = findings(fingers, &circuit, taps, &[], &rule()).unwrap();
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
    let found = ends(&[along_x, placed], &circuit, &[], &[]).unwrap();
    let sides: Vec<&str> = found.iter().map(|e| e.side).collect();
    assert_eq!(sides, ["bottom", "top"]);
}

/// Regression test: a tall bridging row in another frame must not chain a
/// butted PMOS row with an NMOS dummy row 10 um below it, and `ends` must
/// judge the device on its own diffusion rather than `order[0]`'s.
#[test]
fn a_bridge_in_another_frame_does_not_chain_rows() {
    let m_pmos = Finger {
        path: String::new(),
        device: "M_pmos".to_owned(),
        direction: "y".to_owned(),
        channel: rect(100_000, 10_000, 100_500, 15_000),
        diffusion: rect(99_500, 10_000, 101_000, 15_000),
    };
    let m_bridge = Finger {
        path: String::new(),
        device: "M_bridge".to_owned(),
        direction: "y".to_owned(),
        channel: rect(0, 2_000, 500, 12_000),
        diffusion: rect(-500, 2_000, 1_000, 12_000),
    };
    let dummy = Finger {
        path: String::new(),
        device: "dummy".to_owned(),
        direction: "y".to_owned(),
        channel: rect(101_000, 0, 101_500, 4_000),
        diffusion: rect(100_500, 0, 102_000, 4_000),
    };
    let fingers = vec![m_pmos.clone(), m_bridge.clone(), dummy.clone()];
    let circuit = package(vec![
        mosfet("M_pmos", "d", "vdd", "vdd"),
        mosfet("M_bridge", "x", "y", "vss"),
    ]);
    let right_tap = ("vdd".to_owned(), rect(101_000, 10_000, 101_500, 15_000));
    let left_tap = ("vdd".to_owned(), rect(99_000, 10_000, 99_500, 15_000));
    let recorded_rows = [m_pmos.diffusion, m_bridge.diffusion, dummy.diffusion];

    for recorded in [&recorded_rows[..], &[][..]] {
        let found = ends(
            &fingers,
            &circuit,
            std::slice::from_ref(&right_tap),
            recorded,
        )
        .unwrap();
        assert_eq!(
            found,
            [
                End {
                    device: "M_pmos".to_owned(),
                    net: "vdd".to_owned(),
                    diffusion: m_pmos.diffusion,
                    side: "left",
                    butted: false,
                },
                End {
                    device: "M_pmos".to_owned(),
                    net: "vdd".to_owned(),
                    diffusion: m_pmos.diffusion,
                    side: "right",
                    butted: true,
                },
            ]
        );
        let both = [left_tap.clone(), right_tap.clone()];
        assert_eq!(
            findings(&fingers, &circuit, &both, recorded, &rule()),
            Ok(vec![])
        );
    }

    // Even if a dummy with a separate diffusion stood in the same recorded
    // box past M_pmos, `ends` reads M_pmos's own diffusion, not `order[0]`'s.
    let enclosing = [rect(99_500, 0, 102_000, 15_000)];
    let found = ends(&fingers, &circuit, &[left_tap, right_tap], &enclosing).unwrap();
    assert_eq!(
        found,
        [
            End {
                device: "M_pmos".to_owned(),
                net: "vdd".to_owned(),
                diffusion: m_pmos.diffusion,
                side: "left",
                butted: true,
            },
            End {
                device: "M_pmos".to_owned(),
                net: "vdd".to_owned(),
                diffusion: m_pmos.diffusion,
                side: "right",
                butted: true,
            },
        ]
    );
}

/// Two frames side by side at the same y: each frame's row is judged at both
/// of its outer ends, including the interior ends facing the frame gap, while
/// an axis diffusion break inside a recorded row is not treated as an outer
/// end. Also checks stepped-width unrecorded rows stay one row.
#[test]
fn interior_row_ends_in_frames_side_by_side_are_not_swallowed() {
    let circuit = package(vec![
        mosfet("M1", "d1", "vss", "vss"),
        mosfet("M2", "d2", "vss", "vss"),
        mosfet("M3", "d3", "vss", "vss"),
        mosfet("M4", "d4", "vss", "vss"),
    ]);
    // With recorded rows, each frame's mirrored row has a diffusion break at
    // its axis (M1 and M2 do not touch in diffusion; M3 and M4 do not touch),
    // yet each stays one row while the two frames stay separate.
    let split = vec![
        finger("M1", 0),
        finger("M2", 1_000),
        finger("M3", 10_000),
        finger("M4", 11_000),
    ];
    let recorded = [rect(-300, 0, 1_400, 1_000), rect(9_700, 0, 11_400, 1_000)];
    let outer_taps = vec![
        ("vss".to_owned(), rect(-800, 0, -300, 1_000)),
        ("vss".to_owned(), rect(11_400, 0, 11_900, 1_000)),
    ];
    let found = ends(&split, &circuit, &outer_taps, &recorded).unwrap();
    assert_eq!(
        found,
        [
            End {
                device: "M1".to_owned(),
                net: "vss".to_owned(),
                diffusion: rect(-300, 0, 400, 1_000),
                side: "left",
                butted: true,
            },
            End {
                device: "M2".to_owned(),
                net: "vss".to_owned(),
                diffusion: rect(700, 0, 1_400, 1_000),
                side: "right",
                butted: false,
            },
            End {
                device: "M3".to_owned(),
                net: "vss".to_owned(),
                diffusion: rect(9_700, 0, 10_400, 1_000),
                side: "left",
                butted: false,
            },
            End {
                device: "M4".to_owned(),
                net: "vss".to_owned(),
                diffusion: rect(10_700, 0, 11_400, 1_000),
                side: "right",
                butted: true,
            },
        ]
    );
    let short = findings(&split, &circuit, &outer_taps, &recorded, &rule()).unwrap();
    let items: Vec<&str> = short.iter().map(|f| f.item.as_str()).collect();
    assert_eq!(items, ["M2", "M3"]);

    // Without recorded rows, two frames with continuous diffusion each still
    // stay separate and report the interior ends M2 (right) and M3 (left).
    let shared_left = rect(-300, 0, 1_400, 1_000);
    let shared_right = rect(9_700, 0, 11_400, 1_000);
    let continuous = vec![
        Finger {
            diffusion: shared_left,
            ..finger("M1", 0)
        },
        Finger {
            diffusion: shared_left,
            ..finger("M2", 1_000)
        },
        Finger {
            diffusion: shared_right,
            ..finger("M3", 10_000)
        },
        Finger {
            diffusion: shared_right,
            ..finger("M4", 11_000)
        },
    ];
    let short = findings(&continuous, &circuit, &outer_taps, &[], &rule()).unwrap();
    let items: Vec<&str> = short.iter().map(|f| f.item.as_str()).collect();
    assert_eq!(items, ["M2", "M3"]);

    // Unrecorded fingers of stepped widths touching along a shared edge stay
    // one row.
    let stepped = vec![
        Finger {
            path: String::new(),
            device: "M1".to_owned(),
            direction: "y".to_owned(),
            channel: rect(100, 0, 200, 1_000),
            diffusion: rect(0, 0, 500, 1_000),
        },
        Finger {
            path: String::new(),
            device: "M2".to_owned(),
            direction: "y".to_owned(),
            channel: rect(600, 0, 700, 2_000),
            diffusion: rect(500, 0, 1_000, 2_000),
        },
    ];
    let stepped_ends = ends(&stepped, &circuit, &[], &[]).unwrap();
    let pairs: Vec<(&str, &str)> = stepped_ends
        .iter()
        .map(|e| (e.device.as_str(), e.side))
        .collect();
    assert_eq!(pairs, [("M1", "left"), ("M2", "right")]);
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
    let found = rows(&own, &[]);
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
    let found = ends(&fingers, &circuit, &taps, &[]).unwrap();
    let read = COUNT.with(std::cell::Cell::get);
    assert_eq!(found.len(), 2 * n as usize);
    assert_eq!(found.iter().filter(|e| e.butted).count(), n as usize);
    // The rows' fingers, and a search of a thousand taps for each left end,
    // eleven steps at most, where the Python's scan read two million.
    assert!(read <= n as usize + n as usize * 11, "read {read}");
}
