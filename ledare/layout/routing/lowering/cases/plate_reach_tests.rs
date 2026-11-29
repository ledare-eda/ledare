// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! plate_reach_test.py's tests (plate_reach.rs): the lowering holds a MIM
//! capacitor's bottom plate as its decks grow it, whatever the net, and a
//! cut on its plate cut's GDS layer its space from the top plate. The words
//! of two refusals, which the drawing gives, are held in
//! draw/lowering_cases/plate_reach_words_tests.rs.

use geometry::Rect;
use lowering_cases::plate_reach::{Case, build};
use lowering_cases::{drawn, failure};

/// The decks' reach of the case's bottom plate, past its top plate.
fn reach(case: &Case) -> i64 {
    case.tech
        .pdk()
        .layout
        .capacitors
        .iter()
        .find(|c| c.bottom == case.bottom)
        .expect("the bottom plate's rules")
        .plate_reach_nm
}

/// A shape's rectangle as the geometry holds it.
fn rect_of(shape: &cell_rust_proto::ledare::Shape) -> Rect {
    let r = shape.rect.as_option().cloned().unwrap_or_default();
    Rect::new(r.x0, r.y0, r.x1, r.y1)
}

/// The shapes on `layer` that the case's own cell holds once the lowering
/// is applied but the plates, which its units' cell holds: the routing's,
/// what the lowering drew, and on the bottom plate's layer the legs.
fn routed(case: &Case, layer: &str) -> Vec<Rect> {
    let mut found: Vec<Rect> = drawn(&case.result)
        .shapes
        .iter()
        .filter(|o| o.shape.layer == layer)
        .map(|o| rect_of(&o.shape))
        .filter(|r| !case.plates.contains(r))
        .collect();
    if layer == case.bottom {
        found.extend(case.legs.iter().copied());
    }
    found
}

/// The lacks of the case's refusal, each its first item, its layer, its
/// second item and its layer, in their order and as many as there are, of
/// an `Unproven`, or a panic naming what it gave instead.
fn lacks(case: &Case) -> Vec<(String, String, String, String)> {
    let failures::Failure::Unproven(unproven) = failure(&case.result) else {
        panic!("an unproven separation: {:?}", case.result);
    };
    unproven
        .lacks
        .iter()
        .map(|k| {
            (
                k.first.clone(),
                k.first_layer.clone(),
                k.second.clone(),
                k.second_layer.clone(),
            )
        })
        .collect()
}

/// `lacks` as the Python's refusal listed them, each its first item, its
/// layer, its second item and its layer.
fn listed(lacks: &[(&str, &str, &str, &str)]) -> Vec<(String, String, String, String)> {
    lacks
        .iter()
        .map(|&(a, b, c, d)| (a.into(), b.into(), c.into(), d.into()))
        .collect()
}

/// The existing geometry, the item of the shapes that no object holds.
const EXISTING: &str = "existing geometry";

/// The distance between two rectangles, 0 where they touch.
fn gap(a: &Rect, b: &Rect) -> f64 {
    let dx = (b.x0 - a.x1).max(a.x0 - b.x1).max(0);
    let dy = (b.y0 - a.y1).max(a.y0 - b.y1).max(0);
    (dx as f64).hypot(dy as f64)
}

/// The proof lacks the via's cut's space from the top plate (MIMTM.5) and
/// the stub's and the via's pad's from the plate as the decks grow it
/// (MIMTM.1), of each via and stub, in its order and as many as it lists,
/// as the Python's refusal listed them.
#[test]
fn a_via_on_a_gf180mcud_plate_is_refused() {
    let e = EXISTING;
    assert_eq!(
        lacks(&build("gf180mcuD", 0, false)),
        listed(&[
            ("v0", "via4", e, "capm"),
            ("v0", "via4", e, "capm"),
            ("v1", "via4", e, "capm"),
            ("v1", "via4", e, "capm"),
            ("stub0", "m4", e, "m4"),
            ("v0", "m4", e, "m4"),
            ("v0", "m4", e, "m4"),
            ("stub1", "m4", e, "m4"),
            ("v1", "m4", e, "m4"),
            ("v1", "m4", e, "m4"),
        ])
    );
}

/// Where the plate is all that the proof lacks, at a leg's foot within 1.2
/// um of it: each via's pads on m4 and the existing geometry's.
#[test]
fn the_plates_lack_is_worded() {
    let e = EXISTING;
    assert_eq!(
        lacks(&build("gf180mcuD", 1500, false)),
        listed(&[
            ("v0", "m4", e, "m4"),
            ("v0", "m4", e, "m4"),
            ("v0", "m4", e, "m4"),
            ("v0", "m4", e, "m4"),
            ("v1", "m4", e, "m4"),
            ("v1", "m4", e, "m4"),
            ("v1", "m4", e, "m4"),
            ("v1", "m4", e, "m4"),
        ])
    );
}

/// 0.44 um: the stub runs on from within the decks' plate, which grows it,
/// so that the pad 1.2 um past the foot is under 1.2 um from it: no order
/// keeps it from the stub, whose lack of its unit the proof refuses.
#[test]
fn a_leg_that_ends_within_the_reach_is_refused() {
    assert_eq!(
        lacks(&build("gf180mcuD", 440, true)),
        listed(&[
            ("stub0", "m4", "unit0", "m4"),
            ("stub0", "m4", "unit0", "m4"),
            ("stub1", "m4", "unit1", "m4"),
            ("stub1", "m4", "unit1", "m4"),
        ])
    );
}

/// 0.46 um: the stub runs on from where the decks' plate ends, and the
/// order completion keeps the vias' pads 1.2 um from it.
#[test]
fn a_leg_to_the_reach_is_steered_clear() {
    let case = build("gf180mcuD", 460, true);
    let edge = case.tops.iter().map(|t| t.y0).min().expect("a top plate") - reach(&case);
    let cuts = routed(&case, &case.cut);
    assert_eq!(cuts.len(), 4, "{cuts:?}");
    let pads: Vec<Rect> = routed(&case, &case.bottom)
        .into_iter()
        .filter(|s| s.width() > case.wire && cuts.iter().any(|c| s.overlaps(c)))
        .collect();
    assert_eq!(pads.len(), 2, "{pads:?}");
    for pad in &pads {
        assert!(edge - pad.y1 >= 1200, "{pad:?}");
    }
}

/// 0.46 um, held: the room that the lowering keeps for the end pad that G13
/// draws at each via's cut on the plate's layer stands the capacitor's
/// space from the decks' plate too, whatever its net.
#[test]
fn the_end_pads_rooms_are_steered_clear_too() {
    let case = build("gf180mcuD", 460, true);
    let edge = case.tops.iter().map(|t| t.y0).min().expect("a top plate") - reach(&case);
    let rooms: Vec<Rect> = drawn(&case.result)
        .end_rooms
        .iter()
        .filter(|r| r.shape.layer == case.bottom)
        .map(|r| rect_of(&r.shape))
        .collect();
    assert_eq!(rooms.len(), 2, "{:?}", drawn(&case.result).end_rooms);
    for room in &rooms {
        assert!(edge - room.y1 >= 1200, "{room:?}");
    }
}

/// A leg as the CDAC draws one, its via the plate's space and more below
/// the plate: drawn where it lands.
#[test]
fn a_long_leg_is_accepted() {
    let case = build("gf180mcuD", 3000, false);
    assert_eq!(routed(&case, &case.cut).len(), 4);
}

/// sky130A states no reach: the via lands on the plate, the order
/// completion keeping its cuts 0.4 um from the top plate, the capacitor's
/// contact space. Where no object holds the plate, nothing can steer the
/// via, which the proof then refuses.
#[test]
fn a_via_on_a_sky130a_plate_keeps_the_top_plates_space() {
    let case = build("sky130A", 0, true);
    let cuts = routed(&case, &case.cut);
    assert_eq!(cuts.len(), 4, "{cuts:?}");
    for cut in &cuts {
        for top in &case.tops {
            assert!(gap(cut, top) >= 400.0, "{cut:?} and {top:?}");
        }
    }
    let e = EXISTING;
    assert_eq!(
        lacks(&build("sky130A", 0, false)),
        listed(&[
            ("v0", "via3", e, "capm"),
            ("v0", "via3", e, "capm"),
            ("v1", "via3", e, "capm"),
            ("v1", "via3", e, "capm"),
        ])
    );
}

/// Every routed shape of a bottom plate's layer, but a stub that runs on
/// from a leg's foot, stands the capacitor's space from the drawn plate,
/// which encloses the top plate by the rules' enclosure, so outside the
/// plate's reach: of the one PDK whose capacitor states a reach, its space
/// and enclosure past the reach, and its space past the reach's corner.
#[test]
fn routed_metal_stands_out_of_the_reach() {
    let mut checked = 0;
    for pdk in ["gf180mcuD", "sky130A"] {
        // The case draws, as the Python's `build` raised where it didn't.
        let case = build(pdk, 3000, false);
        let _ = drawn(&case.result);
        let tech = case.tech;
        for rules in &tech.pdk().layout.capacitors {
            if rules.plate_reach_nm == 0 {
                continue;
            }
            let enclosure = tech
                .enclosure(&rules.bottom, &rules.plate)
                .expect("the plate's enclosure")
                .sides;
            let beyond = rules.plate_reach_nm - enclosure;
            assert!(rules.space_nm + enclosure > rules.plate_reach_nm, "{pdk}");
            // The reach's corner, nearest the plate's.
            assert!(
                rules.space_nm as f64 > beyond as f64 * std::f64::consts::SQRT_2,
                "{pdk}"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 1);
}
