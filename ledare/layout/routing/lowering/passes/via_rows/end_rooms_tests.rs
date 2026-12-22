// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The room of the pads that G13 draws at a via's cuts, against the pads
//! that its own reading asks there.

use super::*;
use crate::tests::{s, tech};

fn via(name: &str, bottom: &str, top: &str) -> Via {
    Via {
        name: name.into(),
        bottom: bottom.into(),
        top: top.into(),
        ..Default::default()
    }
}

/// A via1's shapes about its point at one cut on gf180mcuD, as the lowering
/// draws one at an m1 pin: its m2 pad and its cut.
fn one_via1() -> Vec<Shape> {
    vec![
        s("m1", -130, -190, 130, 190),
        s("m2", -190, -140, 190, 140),
        s("via1", -130, -130, 130, 130),
    ]
}

fn leaving(along: Way, forward: bool, width: i64) -> Leaving {
    Leaving {
        along,
        forward,
        width,
        far: Vec::new(),
        open: (false, false),
    }
}

/// A wire right from the via, 280 nm wide, to a via1 whose m2 pad is
/// `one_via1`'s, from which the routing turns off below or above
/// (`open`), by a wire at most 400 nm wide, which the walk of the routing
/// gives as its span about the line too.
fn to_a_via(open: (bool, bool)) -> Leaving {
    let mut far = vec![(-140, 140)];
    if open != (false, false) {
        far.push((-200, 200));
    }
    Leaving {
        far,
        open,
        ..leaving(Way::X, true, 280)
    }
}

#[test]
fn a_runs_end_takes_the_room_of_the_pad_that_g13_draws_there() {
    // On gf180mcuD an m2 run, 280 nm wide, leaves a via1 at one cut to the
    // right: G13 widens it to 310 and pads its end at the cut by via1's end
    // enclosure, 60 nm, either side of the line and past the cut along it,
    // 380 by 430 nm about the via's point; the room is that pad grown by the
    // 15 nm that G13 widens each edge of another net's line, 410 by 460 nm,
    // the via's pad, 380 by 280, within it.
    let tech = tech("gf180mcuD");
    let v = via("v", "m1", "m2");
    let room = end_room(&tech, &v, &one_via1(), "m2", &[leaving(Way::X, true, 280)]);
    assert_eq!(room, Ok(Some(s("m2", -205, -230, 205, 230))));
    // Up, the same turned.
    let room = end_room(&tech, &v, &one_via1(), "m2", &[leaving(Way::Y, true, 280)]);
    assert_eq!(room, Ok(Some(s("m2", -230, -205, 230, 205))));
}

#[test]
fn a_run_through_or_too_wide_takes_no_room() {
    // A run that goes on both sides ends at no cut, and one wider than
    // twice the cut, 520 nm, is no narrow line.
    let tech = tech("gf180mcuD");
    let v = via("v", "m1", "m2");
    let through = [leaving(Way::X, true, 280), leaving(Way::X, false, 280)];
    assert_eq!(end_room(&tech, &v, &one_via1(), "m2", &through), Ok(None));
    let wide = [leaving(Way::X, true, 600)];
    assert_eq!(end_room(&tech, &v, &one_via1(), "m2", &wide), Ok(None));
    // A pad of one cut that no wire leaves is no line.
    assert_eq!(end_room(&tech, &v, &one_via1(), "m2", &[]), Ok(None));
}

#[test]
fn the_far_cut_of_two_along_a_pad_takes_a_room_without_a_wire() {
    // A via2's two cuts along x on gf180mcuD, its m3 pad 800 by 380 nm and
    // no wire on m3: the pad is a line of its own past each cut, which
    // ends at the other, G13's pad 500 nm across it there, its room 15 nm
    // more on each side.
    let tech = tech("gf180mcuD");
    let v = via("v", "m2", "m3");
    let pads = vec![
        s("m2", -445, -140, 455, 140),
        s("m3", -395, -190, 405, 190),
        s("via2", -385, -130, -125, 130),
        s("via2", 135, -130, 395, 130),
    ];
    assert_eq!(
        end_room(&tech, &v, &pads, "m3", &[]),
        Ok(Some(s("m3", -460, -265, 470, 265)))
    );
}

#[test]
fn sky130a_asks_for_no_end_pad_and_takes_no_room() {
    let tech = tech("sky130A");
    let v = via("v", "m1", "m2");
    let pads = vec![s("m2", -165, -140, 165, 140), s("via1", -75, -75, 75, 75)];
    assert_eq!(
        end_room(&tech, &v, &pads, "m2", &[leaving(Way::X, true, 140)]),
        Ok(None)
    );
}

#[test]
fn the_room_holds_the_pad_over_the_metal_that_the_far_station_may_hold() {
    // The run of `a_runs_end_takes_the_room_...` to a via1 from which a
    // branch goes up: G13's far station, 630 nm right of the via's point,
    // may hold the branch, whose span up from the drawn run's lower edge,
    // -140 nm, it pads as far as twice the cut's width, 520 nm, and 60 nm
    // more; the room 15 nm more again. Below, the branch's own 400 nm
    // about the line, as it is drawn past its point, 60 and 15 nm more.
    // Without the branch, the far via's pad is no wider than the run.
    let tech = tech("gf180mcuD");
    let v = via("v", "m1", "m2");
    let up = end_room(&tech, &v, &one_via1(), "m2", &[to_a_via((false, true))]);
    assert_eq!(up, Ok(Some(s("m2", -205, -275, 205, 455))));
    let down = end_room(&tech, &v, &one_via1(), "m2", &[to_a_via((true, false))]);
    assert_eq!(down, Ok(Some(s("m2", -205, -455, 205, 275))));
    let alone = end_room(&tech, &v, &one_via1(), "m2", &[to_a_via((false, false))]);
    assert_eq!(alone, Ok(Some(s("m2", -205, -230, 205, 230))));
}

#[test]
fn every_pad_that_g13_asks_at_small_routing_lies_within_the_room() {
    // The run from `one_via1` right to a via1 at `d`, its cut at least the
    // cuts' space, 260 nm, from the near one's, drawn 280 nm wide past
    // its ends by half its width, as the lowering draws it, or 310 as G13
    // widens it; at the far via a branch below or above, `length` long and
    // `wide` wide, a wire on past it, or nothing more: every pad that G13's
    // reading asks at the near via's cut lies within the room that the
    // lowering keeps for its routing.
    let tech = tech("gf180mcuD");
    let v = via("v", "m1", "m2");
    let cut = Rect::new(-130, -130, 130, 130);
    let own = Rect::new(-190, -140, 190, 140);
    let rooms: Vec<(Option<bool>, Rect)> = [None, Some(false), Some(true)]
        .into_iter()
        .map(|branch| {
            let open = (branch == Some(false), branch == Some(true));
            let room = end_room(&tech, &v, &one_via1(), "m2", &[to_a_via(open)])
                .expect("the rules")
                .expect("a room");
            (branch, room.rect)
        })
        .collect();
    let mut asked = 0;
    for d in (520..=1500).step_by(10) {
        for run in [280, 310] {
            let half = run / 2;
            let wire = Rect::new(-half, -half, d + half, run - half);
            let far = Rect::new(d - 190, -140, d + 190, 140);
            let mut shapes: Vec<(Option<bool>, Vec<Rect>)> = vec![(None, vec![own, wire, far])];
            shapes.push((
                None,
                vec![own, wire, far, Rect::new(d, -half, d + 3000, run - half)],
            ));
            for wide in [280, 310, 400] {
                let w = wide / 2;
                for length in (0..=900).step_by(20) {
                    let up = Rect::new(d - w, -w, d + wide - w, length + wide - w);
                    let down = Rect::new(d - w, -length - w, d + wide - w, wide - w);
                    shapes.push((Some(true), vec![own, wire, far, up]));
                    shapes.push((Some(false), vec![own, wire, far, down]));
                }
            }
            for (branch, connected) in shapes {
                let room = rooms
                    .iter()
                    .find(|(b, _)| *b == branch)
                    .map(|(_, r)| *r)
                    .expect("a room");
                for found in end_pads::candidates_at_cut(&tech, "via1", &cut, "m2", &connected)
                    .expect("the rules")
                {
                    asked += 1;
                    let p = found.pad;
                    assert!(
                        room.x0 <= p.x0 && room.y0 <= p.y0 && p.x1 <= room.x1 && p.y1 <= room.y1,
                        "{p:?} past {room:?} at {d} nm, {connected:?}"
                    );
                }
            }
        }
    }
    assert!(asked > 0);
}
