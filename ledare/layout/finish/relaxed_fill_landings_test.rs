// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Standalone test of `relaxed_fill::landings` and `relaxed_fill::Drawn`
//! (moved from `ledare/layout/hierarchy_test.py`'s `DrawnLandingsTest`,
//! `docs/proposals/done/layout_in_rust.md` step 17): at a `via1` cut on `gf180mcuD`
//! where `X1`'s `m1` line runs along `y` and the cell's own `m1` line runs
//! along `x`, verifies exact `(axis, layer, line, pad, scope)` membership for
//! directed (`end_pads`) and undirected (`enclosures`-style) ownership,
//! including the mixed case where both drawings contribute `m1` along `x` and
//! `X1` must own the landing.

use buffa::Message;
use geometry::Rect;
use pdk_rust_proto::ledare::Pdk;
use relaxed_fill::{Drawn, Reading, landings};
use relaxed_room::Metal;
use tech::Tech;

fn gf180_tech() -> Tech {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("GF180MCUD rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("read gf180mcuD descriptor");
    let pdk = Pdk::decode_from_slice(&bytes).expect("decode gf180mcuD descriptor");
    Tech::new(pdk).expect("gf180mcuD tech")
}

fn drawn_of(pieces: &[(&str, &str, Rect)]) -> Drawn {
    let mut drawn = Drawn::new();
    for &(layer, path, rect) in pieces {
        drawn.push(layer, "p", path.to_string(), rect);
    }
    drawn
}

#[test]
fn a_line_at_a_cut_is_the_drawing_that_draws_it() {
    let tech = gf180_tech();
    let cut_rect = Rect::new(-130, -130, 130, 130);
    let theirs_rect = Rect::new(-140, -1000, 140, 190);
    let ours_rect = Rect::new(-130, -140, 1000, 140);
    let cut = Metal {
        layer: "via1",
        rect: cut_rect,
        net: "p",
    };
    let shapes = [
        cut,
        Metal {
            layer: "m1",
            rect: theirs_rect,
            net: "p",
        },
        Metal {
            layer: "m1",
            rect: ours_rect,
            net: "p",
        },
    ];

    // Real end-pad geometry computed by `end_pads` on `gf180mcuD` for the
    // two orthogonal narrow m1 lines meeting `cut`.
    let x_line = Rect::new(-130, -140, 630, 140);
    let x_pad = Rect::new(-190, -200, 190, 200);
    let y_line = Rect::new(-140, -630, 140, 130);
    let y_pad = Rect::new(-200, -190, 200, 190);

    let found = |drawn: &Drawn,
                 directed: bool|
     -> Vec<(&'static str, String, Rect, Rect, String)> {
        let mut entries: Vec<_> = landings(&tech, Reading::EndPads, drawn, directed, cut, &shapes)
            .expect("landings")
            .into_iter()
            .map(|(layer, line, pad, scope)| {
                let axis = if line.spans().1 > line.spans().0 {
                    "y"
                } else {
                    "x"
                };
                (axis, layer, line, pad, scope)
            })
            .collect();
        entries.sort_by_key(|(axis, _, _, _, _)| *axis);
        entries
    };
    let expected = |x_scope: &str, y_scope: &str| {
        vec![
            ("x", "m1".to_string(), x_line, x_pad, x_scope.to_string()),
            ("y", "m1".to_string(), y_line, y_pad, y_scope.to_string()),
        ]
    };

    // Directed: each line belongs to the drawing at its far station.
    // Undirected: both drawings' m1 meet the cut, so X1 owns both landings.
    let both = drawn_of(&[("m1", "X1", theirs_rect), ("m1", "", ours_rect)]);
    assert_eq!(found(&both, true), expected("", "X1"));
    assert_eq!(found(&both, false), expected("X1", "X1"));

    // Mixed: both X1 and the cell contribute metal along x, so X1 must own
    // the x landing even when directed.
    let mixed = drawn_of(&[
        ("m1", "X1", theirs_rect),
        ("m1", "X1", ours_rect),
        ("m1", "", ours_rect),
    ]);
    assert_eq!(found(&mixed, true), expected("X1", "X1"));

    // Cell's metal on m2 alone leaves both m1 landings owned by X1.
    let on_m2 = drawn_of(&[("m1", "X1", theirs_rect), ("m2", "", ours_rect)]);
    assert_eq!(found(&on_m2, false), expected("X1", "X1"));

    // With no metal known, each landing keeps its empty scope.
    assert_eq!(found(&Drawn::new(), true), expected("", ""));
}
