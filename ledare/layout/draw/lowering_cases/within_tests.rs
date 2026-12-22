// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the program made of within_test.py's requests (rows_cases'
//! `within`): the dogleg's spine held at a band's right end, its edge flush
//! with the band's where the grid reaches it; by its points within a band
//! narrower than its wire, as its turn, a junction, is by its point on
//! each PDK; and withins refused in the program's words.

use cell_rust_proto::ledare::Rect as RectMessage;
use lowering_cases::{drawn, first, result_of};
use lowering_rust_proto::ledare::lowering;
use lowering_rust_proto::ledare::lowering::refused::Kind;
use rows_cases::within::{
    by_points, flush_band, held_flush, middle, narrow_band, pointed_after, pointed_request,
    refused, spine,
};
use rows_cases::{owned, rect_of};

use super::refusal;

/// The spine's wire that `request` draws.
fn wire(request: lowering::Request) -> geometry::Rect {
    let result = result_of(&first(request));
    let wires = owned(drawn(&result), "link.spine");
    let [wire] = wires[..] else {
        panic!("one wire of the spine: {wires:?}");
    };
    rect_of(wire)
}

/// Halfway between R0 and R1, down to the grid, a band from R0's right edge
/// whose own ends 2 nm short of the next grid step. The spine's wire, its
/// least width an even number of grid steps about its point, which stands
/// on the grid, has its right edge on the grid: at the band's right end,
/// the greatest grid step at or left of the band's edge, flush but for
/// those 2 nm. Unheld, the graph's order takes the spine as far left as
/// R0's order lets it, short of the middle.
#[test]
fn a_spine_held_at_a_bands_right_end_stands_flush_with_it() {
    let (middle, _) = middle("gf180mcuD");
    let band = flush_band();
    assert_eq!(
        wire(spine("gf180mcuD", &[held_flush()], Some(band.clone()))).x1,
        middle
    );
    assert!(wire(spine("gf180mcuD", &[], Some(band))).x1 < middle);
}

/// A band 100 nm wide, narrower than the spine's m1 wire. Held by its
/// points, the spine's x stands within the band, and the graph's order
/// takes it as low as the band lets it, at its left edge: the wire about
/// it stands half its width past the edge. Unheld, the spine stands left
/// of the band.
#[test]
fn a_spine_held_by_its_points_stands_its_wire_past_a_narrower_band() {
    let band: RectMessage = narrow_band("gf180mcuD");
    let held = wire(spine(
        "gf180mcuD",
        &[by_points("link.spine")],
        Some(band.clone()),
    ));
    assert!(held.x1 - held.x0 > band.x1 - band.x0);
    assert_eq!((held.x0 + held.x1).div_euclid(2), band.x0);
    assert!(wire(spine("gf180mcuD", &[], Some(band.clone()))).x1 < band.x0);
}

/// The dogleg's turn after its leave, a junction, where its spine starts
/// up: held by its point within the narrow band, as the spine is above.
/// The junction's x is the spine's, the middle of its wire, at the band's
/// left edge; unheld, the spine stands left of the band; on each PDK.
#[test]
fn a_turn_held_by_its_point_stands_within_a_band_on_each_pdk() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let band = narrow_band(pdk);
        let held = wire(spine(
            pdk,
            &[by_points("link.after_leave")],
            Some(band.clone()),
        ));
        assert_eq!((held.x0 + held.x1).div_euclid(2), band.x0, "{pdk}");
        assert!(
            wire(spine(pdk, &[], Some(band.clone()))).x1 < band.x0,
            "{pdk}"
        );
    }
}

/// A turn of the dogleg's is a junction, whose shapes are the wires' ends
/// that meet there, so a within holds it by its point alone; a pin, by its
/// point too, is none of what a within holds; R9 is no object; and a
/// within needs a name. Each refusal names the within by its label, else
/// by its name.
#[test]
fn a_within_of_no_items_own_shape_or_of_no_object_is_refused() {
    let found: Vec<(&str, (Kind, String))> = refused()
        .into_iter()
        .map(|(within, what)| (what, refusal(spine("gf180mcuD", &[within], None))))
        .collect();
    let words = |text: &str| (Kind::REQUEST, text.to_string());
    assert_eq!(
        found,
        vec![
            (
                "a junction",
                words(
                    "c in R0: link.after_leave is a junction, which only a within by its points \
                     holds, as its shapes are those of the vias and the wires' ends that stand \
                     at it"
                )
            ),
            (
                "a pin",
                words(
                    "within c: a is no via, junction or segment of the graph, which a within by \
                     its points holds"
                )
            ),
            (
                "no object",
                words("within c: R9 is no object of the placement")
            ),
            (
                "no name",
                words(
                    "within '': withins need nonempty names, which their rows name as their \
                     source"
                )
            ),
        ]
    );
}

/// The program refuses a within by its points at an end or on layers in
/// the words that the way there does, at the within's label
/// (proofs/relations.rs's `withins_checked`), of a message whose within is
/// set by its points after the way there, which took it of the item's shapes
/// (the program's half of within_test.py's case; the way there's,
/// graph_messages.py's `_within_message`, which refuses before any request
/// reaches the program, is graph_messages_test.py's
/// `test_a_within_by_its_points_at_an_end_or_on_layers_is_refused_on_the_way_out`).
#[test]
fn a_within_by_its_points_at_an_end_or_on_layers_is_refused() {
    let found: Vec<(Kind, String)> = pointed_after()
        .iter()
        .map(|held| refusal(pointed_request(held)))
        .collect();
    let words = |text: &str| (Kind::REQUEST, text.to_string());
    assert_eq!(
        found,
        vec![
            words(
                "the spine: a within by its points takes no end, left, as a point flush with \
                 band's left edge would put half of link.spine past it"
            ),
            words(
                "within c: a within by its points takes no end, right, as a point flush with \
                 band's right edge would put half of link.spine past it"
            ),
            words(
                "within c: a within by its points names no layers, m1, as it holds no shape \
                 whose layer they would choose"
            ),
        ]
    );
}
