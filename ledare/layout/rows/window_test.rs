// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A pin's landing window on real metal (the crate `placed`'s
//! `window::vertical_window`, native_ports.py's `vertical_window`), on
//! gf180mcuD: a nominal strap that reaches past the native metal of its net
//! binds only the part that the metal covers, the metal itself its support;
//! and no metal, or metal of another net or another layer, covers no
//! window, refused in its words.

use buffa::Message;
use geometry::Rect;
use pdk_rust_proto::ledare::Pdk;
use placed::window::{Error, vertical_window};
use spacing::Shape;
use tech::Tech;

/// gf180mcuD's rules, from the descriptor that the test is given.
fn tech() -> Tech {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let rules = Pdk::decode_from_slice(&std::fs::read(file).expect("the descriptor's bytes"))
        .expect("the descriptor decodes");
    Tech::new(rules).expect("the rules are read")
}

/// The native metal of link on m1, 2 um tall.
const NATIVE: Rect = Rect {
    x0: -300,
    y0: 0,
    x1: 300,
    y1: 2000,
};

/// The nominal strap, which reaches 1 um past the native metal at each end.
const NOMINAL: Rect = Rect {
    x0: -300,
    y0: -1000,
    x1: 300,
    y1: 3000,
};

#[test]
fn a_window_binds_the_strap_where_real_metal_covers_it() {
    let tech = tech();
    let strap = Shape {
        layer: "m1",
        rect: NOMINAL,
        net: "link",
    };
    let native = Shape {
        layer: "m1",
        rect: NATIVE,
        net: "link",
    };
    let (window, support) = vertical_window(&tech, "port", &strap, &[native]).expect("a window");
    assert_eq!(support, NATIVE);
    assert!(support.contains(&window), "{window:?} in {support:?}");
    assert_eq!((window.y0, window.y1), (0, 2000));
}

#[test]
fn no_metal_of_the_straps_net_and_layer_covers_no_window() {
    let tech = tech();
    let strap = Shape {
        layer: "m1",
        rect: NOMINAL,
        net: "link",
    };
    let wrong_net = Shape {
        layer: "m1",
        rect: NATIVE,
        net: "b0",
    };
    let wrong_layer = Shape {
        layer: "m2",
        rect: NATIVE,
        net: "link",
    };
    for shapes in [vec![], vec![wrong_net], vec![wrong_layer]] {
        assert_eq!(
            vertical_window(&tech, "port", &strap, &shapes),
            Err(Error::Uncovered(
                "port: no covered native landing window".to_string()
            )),
            "{shapes:?}"
        );
    }
}
