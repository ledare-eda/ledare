// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The length along a pin piece at which it holds a parent's pad.

use super::*;
use crate::request_testing;

#[test]
fn a_pin_pieces_length_is_its_pads_along_it_where_it_holds_the_pad_across() {
    // The pad on a pin's layer of one cut from the conductor next above, as
    // a parent lands on the pin. gf180mcuD's m2 at its least width, 280 nm,
    // holds a via2's pad, 380 by 280 nm, across along the pin, so needs its
    // 380 nm along; at 380 nm wide, either way round, so needs 280. sky130A's
    // m2 at its least, 140 nm, holds no via2's pad, 280 by 370, nor its m3
    // at 300 nm a via3's, 320 by 380, which the inverter's 330 nm pin
    // columns hold. A top metal has nothing above it.
    let gf = Tech::new(request_testing::descriptor("gf180mcuD")).expect("its rules");
    let sky = Tech::new(request_testing::descriptor("sky130A")).expect("its rules");
    let found =
        |tech: &Tech, layer: &str, wide: i128| pin_length(tech, layer, wide).expect("its pad");
    let held = |length: i128, cut: &str, above: &str| Some((length, cut.into(), above.into()));
    assert_eq!(found(&gf, "m2", 280), held(380, "via2", "m3"));
    assert_eq!(found(&gf, "m2", 380), held(280, "via2", "m3"));
    assert_eq!(found(&sky, "m2", 140), None);
    assert_eq!(found(&sky, "m3", 300), None);
    assert_eq!(found(&sky, "m3", 330), held(380, "via3", "m4"));
    assert_eq!(found(&sky, "m5", 10_000), None);
}
