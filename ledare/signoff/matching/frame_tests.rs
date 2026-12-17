// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use geometry::Within;
use matching_measures::Kind;

use super::*;

/// Every turn and mirror of a placement, moved off the origin.
fn placements() -> Vec<Transform> {
    let mut found = Vec::new();
    for mirror in [false, true] {
        for rotation in [0, 90, 180, 270] {
            found.push(Transform {
                x: 7_000,
                y: -3_000,
                rotation,
                mirror,
            });
        }
    }
    found
}

/// A rectangle of a frame's own, placed by its transform and taken back,
/// is itself, its sides and its axes too: the frame undoes the placement.
#[test]
fn a_frame_undoes_its_placement() {
    let own = Rect::new(100, 200, 400, 1_000);
    for transform in placements() {
        let frame = Frame::of(transform);
        assert_eq!(frame.rect(&transform.rect(&own)), Ok(own), "{transform:?}");
        assert_eq!(
            frame.turned(),
            matches!(transform.rotation, 90 | 270),
            "{transform:?}"
        );
        // A neighbour beside `own` on each side, placed, lies beside its
        // image on the side that the frame takes back to that side.
        for side in [Side::Left, Side::Right, Side::Bottom, Side::Top] {
            let beside = match side {
                Side::Left => Rect::new(0, 200, 100, 1_000),
                Side::Right => Rect::new(400, 200, 500, 1_000),
                Side::Bottom => Rect::new(100, 0, 400, 200),
                Side::Top => Rect::new(100, 1_000, 400, 1_200),
            };
            let (a, b) = (transform.rect(&own), transform.rect(&beside));
            let placed = if b.x1 == a.x0 {
                Side::Left
            } else if b.x0 == a.x1 {
                Side::Right
            } else if b.y1 == a.y0 {
                Side::Bottom
            } else {
                Side::Top
            };
            assert_eq!(frame.side(placed), side, "{transform:?} {side:?}");
        }
        let along = if frame.turned() { Axis::X } else { Axis::Y };
        assert_eq!(frame.axis(along), Axis::Y, "{transform:?}");
    }
}

/// A rectangle of the cell read past 64 bits in the frame's coordinates is
/// an overflow, not a wrapped rectangle.
#[test]
fn a_rectangle_past_64_bits_in_the_frame_overflows() {
    let frame = Frame::of(Transform {
        x: i64::MAX,
        y: 0,
        rotation: 0,
        mirror: false,
    });
    assert_eq!(frame.rect(&Rect::new(-10, 0, 0, 10)), Err(Overflow));
    assert_eq!(
        frame.rect(&Rect::new(i64::MAX - 10, 0, i64::MAX, 10)),
        Ok(Rect::new(-10, 0, 0, 10))
    );
}

fn finger(path: &str, device: &str, channel: Rect, wells: Vec<Edge>) -> Finger {
    Finger {
        path: path.to_string(),
        device: device.to_string(),
        channel,
        direction: Axis::Y,
        source: Some(Side::Left),
        diffusion: Rect::new(channel.x0 - 500, channel.y0, channel.x1 + 500, channel.y1),
        well: Within::In,
        region: Some(0),
        wells,
        dummy: false,
    }
}

fn plate(path: &str, device: &str, body: Rect) -> Unit {
    Unit {
        path: path.to_string(),
        device: device.to_string(),
        kind: Kind::Capacitor,
        body,
        direction: None,
        a_side: None,
        contacts: Vec::new(),
        well: Within::Out,
        region: None,
        over: Some(vec!["m5".to_string()]),
        dummy: false,
    }
}

fn shape(rect: Rect) -> Shape {
    Shape {
        rect,
        net: 0,
        scope: 1,
    }
}

/// The reading along a frame keeps the frame's own devices and those that
/// meet its box, in its coordinates, ordered as a reading in them orders
/// them, each finger's n-wells' edges nearest first; it clips each
/// conductor that meets the box to it, keeping each layer, and leaves the
/// diffusion and the contacts out.
#[test]
fn a_reading_along_a_frame_keeps_what_meets_its_box_in_its_order() {
    // X1 is turned a quarter at (10 um, 0): its own x is the read cell's y.
    let transform = Transform {
        x: 10_000,
        y: 0,
        rotation: 90,
        mirror: false,
    };
    let frame = Frame::of(transform);
    let bbox = Rect::new(0, 0, 4_000, 2_000);
    let placed = |r: Rect| transform.rect(&r);
    let near = Edge {
        x0: 0,
        y0: 2_500,
        x1: 4_000,
        y1: 2_500,
    };
    let far = Edge {
        x0: -1_000,
        y0: -3_000,
        x1: 5_000,
        y1: -3_000,
    };
    let placed_edge = |e: Edge| {
        let r = placed(Rect::new(e.x0, e.y0, e.x1, e.y1));
        Edge {
            x0: r.x1,
            y0: r.y1,
            x1: r.x0,
            y1: r.y0,
        }
    };
    let measured = Measured::new(
        vec![
            // As the top's reading ordered them: M2 before M1.
            finger(
                "X1",
                "M2",
                placed(Rect::new(3_000, 0, 3_200, 1_000)),
                vec![placed_edge(far), placed_edge(near)],
            ),
            finger("X1", "M1", placed(Rect::new(0, 0, 200, 1_000)), Vec::new()),
            // A sibling's finger touching the box's corner, and one beyond.
            finger(
                "X2",
                "M1",
                placed(Rect::new(4_000, 2_000, 4_200, 3_000)),
                Vec::new(),
            ),
            finger(
                "X2",
                "M2",
                placed(Rect::new(4_001, 0, 4_200, 1_000)),
                Vec::new(),
            ),
        ],
        vec![
            plate("X3", "C1", placed(Rect::new(-1_000, 0, 0, 1_000))),
            plate("X3", "C2", placed(Rect::new(-2_000, 0, -1_001, 1_000))),
        ],
        vec![(
            "m2".to_string(),
            vec![
                shape(placed(Rect::new(-500, 500, 5_000, 700))),
                shape(placed(Rect::new(-500, 2_500, 5_000, 2_700))),
            ],
        )],
        vec![("poly".to_string(), Vec::new())],
        vec![(placed(Rect::new(0, 0, 10, 10)), 0)],
        vec![placed(Rect::new(0, 0, 10, 10))],
        vec!["n".to_string(), "X9".to_string()],
    );
    let found = framed(&measured, &frame, "X1", Some(bbox)).expect("in 64 bits");
    let names: Vec<(String, Rect)> = (found.fingers.iter())
        .map(|f| (f.name(), f.channel))
        .collect();
    assert_eq!(
        names,
        vec![
            ("X1/M1".to_string(), Rect::new(0, 0, 200, 1_000)),
            ("X1/M2".to_string(), Rect::new(3_000, 0, 3_200, 1_000)),
            ("X2/M1".to_string(), Rect::new(4_000, 2_000, 4_200, 3_000)),
        ]
    );
    let m2 = &found.fingers[1];
    // The finger's gate runs along the read cell's y, its own x, and its
    // source, on the read cell's left, is on its own top.
    assert_eq!(m2.direction, Axis::X);
    assert_eq!(m2.source, Some(Side::Top));
    assert_eq!(m2.wells, vec![near, far]);
    assert_eq!(m2.diffusion, Rect::new(3_000, -500, 3_200, 1_500));
    let plates: Vec<(String, Rect)> = (found.units.iter()).map(|u| (u.name(), u.body)).collect();
    assert_eq!(
        plates,
        vec![("X3/C1".to_string(), Rect::new(-1_000, 0, 0, 1_000))]
    );
    assert_eq!(found.metal.len(), 1);
    assert_eq!(found.metal[0].1, vec![shape(Rect::new(0, 500, 4_000, 700))]);
    assert_eq!(found.under, vec![("poly".to_string(), Vec::new())]);
    assert!(found.diffusion.is_empty() && found.contacts.is_empty());
    assert_eq!(found.names, measured.names);
    // A frame that draws nothing keeps its own devices alone.
    let alone = framed(&measured, &frame, "X3", None).expect("in 64 bits");
    assert_eq!(alone.fingers.len(), 0);
    assert_eq!(alone.units.len(), 2);
    assert!(alone.metal[0].1.is_empty());
}
