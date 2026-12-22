// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of when two canonical site regions are each other's images.

use super::*;

fn proto_rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn u_region(x0: i64, y0: i64, inverted: bool, split_crossbar: bool) -> physical_interface::Region {
    // Width 1000, height 500, thickness 100.
    let w = 1000;
    let h = 500;
    let t = 100;
    let bar_y0 = if inverted { y0 + h - t } else { y0 };
    let bar_y1 = bar_y0 + t;
    let mut rects = vec![(x0, y0, x0 + t, y0 + h), (x0 + w - t, y0, x0 + w, y0 + h)];
    if split_crossbar {
        rects.push((x0, bar_y0, x0 + 450, bar_y1));
        rects.push((x0 + 450, bar_y0, x0 + w, bar_y1));
    } else {
        rects.push((x0, bar_y0, x0 + w, bar_y1));
    }
    let mut acc = physical_interface::Region::empty();
    for (a, b, c, d) in rects {
        let piece = physical_interface::Region::from_bounds(a, b, c, d).expect("piece");
        acc = acc.union(&piece);
    }
    acc
}

fn l_missing_leg(x0: i64, y0: i64, inverted: bool) -> physical_interface::Region {
    // Same 1000×500 bounding box as `u_region`, missing the right vertical leg.
    let w = 1000;
    let h = 500;
    let t = 100;
    let bar_y0 = if inverted { y0 + h - t } else { y0 };
    let bar_y1 = bar_y0 + t;
    let left = physical_interface::Region::from_bounds(x0, y0, x0 + t, y0 + h).expect("left");
    let bar = physical_interface::Region::from_bounds(x0, bar_y0, x0 + w, bar_y1).expect("bar");
    left.union(&bar)
}

#[test]
fn exact_region_symmetry_accepts_split_crossbar_and_rejects_missing_leg() {
    // MirrorX about x = 0: left U at [-1500, -500] × [0, 500], right U at [500, 1500] × [0, 500].
    let w_left = proto_rect(-1500, 0, -500, 500);
    let w_right = proto_rect(500, 0, 1500, 500);
    let u_left = u_region(-1500, 0, true, false);
    let u_right_split = u_region(500, 0, true, true);
    let l_right_missing = l_missing_leg(500, 0, true);
    let mx = Mirror {
        centre: Some(0),
        level: true,
        kind: SymmetryKind::MirrorX,
    };
    assert!(images(
        &w_left,
        Some(&u_left),
        "m3",
        &w_right,
        Some(&u_right_split),
        "m3",
        mx,
    ));
    assert!(!images(
        &w_left,
        Some(&u_left),
        "m3",
        &w_right,
        Some(&l_right_missing),
        "m3",
        mx,
    ));

    // MirrorY: bottom upright U at [0, 1000] × [0, 500], top inverted U at [0, 1000] × [1200, 1700].
    let w_bot = proto_rect(0, 0, 1000, 500);
    let w_top = proto_rect(0, 1200, 1000, 1700);
    let u_bot = u_region(0, 0, false, false);
    let u_top_split = u_region(0, 1200, true, true);
    let u_top_unflipped = u_region(0, 1200, false, false);
    let l_top_missing = l_missing_leg(0, 1200, true);
    let my = Mirror {
        centre: None,
        level: false,
        kind: SymmetryKind::MirrorY,
    };
    assert!(images(
        &w_bot,
        Some(&u_bot),
        "m3",
        &w_top,
        Some(&u_top_split),
        "m3",
        my,
    ));
    assert!(!images(
        &w_bot,
        Some(&u_bot),
        "m3",
        &w_top,
        Some(&u_top_unflipped),
        "m3",
        my,
    ));
    assert!(!images(
        &w_bot,
        Some(&u_bot),
        "m3",
        &w_top,
        Some(&l_top_missing),
        "m3",
        my,
    ));

    // HalfTurn about x = 0: bottom-left upright U at [-1500, -500] × [0, 500],
    // top-right inverted U at [500, 1500] × [1200, 1700].
    let w_bl = proto_rect(-1500, 0, -500, 500);
    let w_tr = proto_rect(500, 1200, 1500, 1700);
    let u_bl = u_region(-1500, 0, false, false);
    let u_tr_split = u_region(500, 1200, true, true);
    let l_tr_missing = l_missing_leg(500, 1200, true);
    let ht = Mirror {
        centre: Some(0),
        level: false,
        kind: SymmetryKind::HalfTurn,
    };
    assert!(images(
        &w_bl,
        Some(&u_bl),
        "m3",
        &w_tr,
        Some(&u_tr_split),
        "m3",
        ht,
    ));
    assert!(!images(
        &w_bl,
        Some(&u_bl),
        "m3",
        &w_tr,
        Some(&l_tr_missing),
        "m3",
        ht,
    ));
}
