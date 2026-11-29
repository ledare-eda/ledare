// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! native_access_test.py's `ContactCutsTest` and `CutChoicesTest` built in
//! Rust (contact_cuts_cases): each request run through the lowering's
//! program, as lowered.py's `result_of` ran it, what it drew applied to
//! its layout by the drawing's own `applied` (rows_cases' `Placed::apply`),
//! as `apply_lowering` applied it, and held to what the Python held: of
//! what the lowering drew, the via's cuts, and of the layout, the cuts
//! that it kept at one and why (`_cuts_kept`), the ways that its lowerings
//! took (`lowered_choices`), its cell's shapes and the mcons drawn under a
//! head; each refusal by its kind and whole words, the layout as it was.

use std::collections::{BTreeMap, BTreeSet};

use contact_cuts_cases::{
    Head, HeadOptions, Layout, PDKS, PIN_SHAPES, PinShape, Way, at_pin, head, mirrors, mode,
    pinned_by, room, single, two, two_gates, ways,
};
use geometry::Rect;
use lowering_cases::no_rows::{segment_block, top};
use lowering_cases::{drawn, first, refused, result_of};
use lowering_rust_proto::ledare::lowering;
use tech::Tech;

fn rect_of(shape: &cell_rust_proto::ledare::Shape) -> Rect {
    let r = shape.rect.as_option().expect("a rect");
    Rect::new(r.x0, r.y0, r.x1, r.y1)
}

/// `request` lowered and what it drew applied to `layout`
/// (`apply_lowering`): what the lowering gave.
fn lowered(layout: &mut Layout, request: &lowering::Request) -> lowering::Result {
    let result = result_of(&first(request.clone()));
    layout.placed.apply(&result);
    result
}

/// `request` lowered and refused, handed to the drawing's own
/// application, which leaves `layout` as it was: the refusal's kind and
/// words.
fn refusal(layout: &mut Layout, request: &lowering::Request) -> (lowering::refused::Kind, String) {
    let result = result_of(&first(request.clone()));
    layout.placed.apply_refused(&result);
    refused(&result)
}

/// The via1 cuts that `result` drew of each owner whose name starts with
/// `prefix`, by owner, each owner's from the left, as the Python sorted
/// them by owner and x0 (`_head`'s `cuts`).
fn cuts(result: &lowering::Result, via1: &str, prefix: &str) -> BTreeMap<String, Vec<Rect>> {
    let mut owned: Vec<(&str, Rect)> = drawn(result)
        .shapes
        .iter()
        .filter_map(|o| {
            let s = o.shape.as_option().expect("a shape");
            (s.layer == via1 && o.owner.starts_with(prefix)).then(|| (o.owner.as_str(), rect_of(s)))
        })
        .collect();
    owned.sort_by_key(|(owner, r)| (*owner, r.x0));
    let mut found: BTreeMap<String, Vec<Rect>> = BTreeMap::new();
    for (owner, r) in owned {
        found.entry(owner.into()).or_default().push(r);
    }
    found
}

/// The via's cuts that `result` drew at the pin, from the left and the
/// bottom (`_at_pin`'s `cuts`).
fn pin_cuts(result: &lowering::Result, via1: &str) -> Vec<Rect> {
    let mut found: Vec<Rect> = cuts(result, via1, "v").into_values().flatten().collect();
    found.sort_by_key(|r| (r.x0, r.y0));
    found
}

/// The track as drawn: the m2 that the lowering drew but its landings',
/// which it draws of every head's case, none failing the test, as `_head`
/// bounded it.
fn track(result: &lowering::Result) -> Rect {
    Rect::bounding(drawn(result).shapes.iter().filter_map(|o| {
        let s = o.shape.as_option().expect("a shape");
        (s.layer == "m2" && !o.owner.starts_with("landing")).then(|| rect_of(s))
    }))
    .expect("a track")
}

/// A head's case lowered and what it drew applied to its layout, as
/// `_head` lowered it: what the lowering gave, and the track.
fn lowered_head(case: &mut Head) -> (lowering::Result, Rect) {
    let result = lowered(&mut case.layout, &case.request);
    let track = track(&result);
    (result, track)
}

/// The layout's cuts kept at one, and why (`Layout._cuts_kept`).
fn kept(layout: &Layout) -> Vec<(String, String)> {
    layout.placed.drawing.own.cuts_kept.entries().to_vec()
}

/// Whether `outer` of `layer` encloses `cut`, a cut of `name`, by the
/// layer's enclosure of it, its sides along one axis and its ends along the
/// other, either way round (`_enclosed`).
fn enclosed(tech: &Tech, layer: &str, name: &str, cut: Rect, outer: Rect) -> bool {
    let e = tech.enclosure(layer, name).expect("an enclosure");
    [(e.sides, e.ends), (e.ends, e.sides)]
        .into_iter()
        .any(|(x, y)| outer.contains(&cut.grown(x, y).expect("grown")))
}

fn has_end_pads(tech: &Tech, via1: &str) -> bool {
    !tech
        .end_pad_layers(via1)
        .expect("via1's end pads")
        .is_empty()
}

fn centres_x(cuts: &[Rect]) -> BTreeSet<i64> {
    cuts.iter().map(Rect::cx).collect()
}

fn centres_y(cuts: &[Rect]) -> BTreeSet<i64> {
    cuts.iter().map(Rect::cy).collect()
}

/// A head with room for two cuts under a track along it holds two; the
/// rows' mcons under it stay as drawn; where the PDK asks for end pads at
/// the cut, the cuts stand along y; else each is via1's size, within the
/// head and the track by their enclosures, a space apart.
#[test]
fn a_head_with_room_for_two_under_a_track_along_it_holds_two() {
    for pdk in PDKS {
        let tech = Tech::new(lowering_cases::request_testing::descriptor(pdk)).expect("rules");
        let mut case = head(pdk, room(&tech, 2), &[0], &HeadOptions::default());
        let (result, track) = lowered_head(&mut case);
        let found = cuts(&result, &case.via1.name, "landing");
        assert_eq!(found.len(), 1, "{pdk}: one landing");
        let cuts = found.into_values().next().expect("its cuts");
        assert_eq!(cuts.len(), 2, "{pdk}");
        let mcons: Vec<Rect> = (case.layout.placed.drawing.cell.shapes.iter())
            .filter(|s| s.layer == "mcon")
            .map(rect_of)
            .collect();
        assert_eq!(mcons, case.native_cuts, "{pdk}");
        let via1 = &case.via1;
        if has_end_pads(&tech, &via1.name) {
            assert_eq!(centres_x(&cuts).len(), 1, "{pdk}: {cuts:?}");
            continue;
        }
        for &cut in &cuts {
            assert_eq!((cut.width(), cut.height()), (via1.size, via1.size), "{pdk}");
            for (layer, outer) in [("m1", case.head), ("m2", track)] {
                assert!(
                    enclosed(&tech, layer, &via1.name, cut, outer),
                    "{pdk}: {layer}, {cut:?} in {outer:?}"
                );
            }
        }
        let mut sorted = cuts.clone();
        sorted.sort_by_key(|r| r.x0);
        assert!(
            sorted[1].x0 - sorted[0].x1 >= via1.space,
            "{pdk}: {sorted:?}"
        );
    }
}

/// A head a grid step short of two cuts: two about the access, along x,
/// or along y where the PDK asks for end pads at the cut; on a net that
/// keeps single cuts, the one.
#[test]
fn a_head_a_grid_step_short_of_two_holds_two_past_it() {
    for pdk in PDKS {
        let tech = Tech::new(lowering_cases::request_testing::descriptor(pdk)).expect("rules");
        for single_cuts in [false, true] {
            let at = (pdk, single_cuts);
            let options = HeadOptions {
                single: single_cuts,
                ..Default::default()
            };
            let mut case = head(pdk, room(&tech, 2) - tech.grid(), &[0], &options);
            let (result, _) = lowered_head(&mut case);
            let found = cuts(&result, &case.via1.name, "landing");
            assert_eq!(found.len(), 1, "{at:?}: one landing");
            let cuts = found.into_values().next().expect("its cuts");
            assert_eq!(cuts.len(), if single_cuts { 1 } else { 2 }, "{at:?}");
            let bounds = Rect::bounding(cuts.iter().copied()).expect("a cut");
            assert_eq!(bounds.cx(), 0, "{at:?}");
            let across = if has_end_pads(&tech, &case.via1.name) {
                bounds.width()
            } else {
                bounds.height()
            };
            assert_eq!(across, case.via1.size, "{at:?}");
        }
    }
}

/// Two accesses on one head under one track fill it each to its side of
/// the line halfway between them, less half the space, whichever the graph
/// names first; another via1 drawn on the head before keeps the space from
/// their cuts.
#[test]
fn two_gates_accesses_on_one_head_share_it_by_no_order() {
    for pdk in PDKS {
        let [mut forward, mut reversed] = two_gates(pdk);
        let (name, space) = (forward.via1.name.clone(), forward.via1.space);
        let half = (forward.layout.tech().snap_up(space / 2)).expect("half the space");
        let (result, _) = lowered_head(&mut forward);
        let found = cuts(&result, &name, "landing");
        let (left, right) = (&found["landing0"], &found["landing1"]);
        assert!(left.len().min(right.len()) >= 2, "{pdk}: {found:?}");
        assert!(
            left.iter().map(|c| c.x1).max() <= Some(-half),
            "{pdk}: {left:?}"
        );
        assert!(
            right.iter().map(|c| c.x0).min() >= Some(half),
            "{pdk}: {right:?}"
        );
        let other = forward.other.expect("the other via1");
        for cut in left.iter().chain(right) {
            // Apart from the other via1 by the cuts' space, along x or
            // along y, as the lowering keeps cuts apart.
            let apart = (other.x0 - cut.x1)
                .max(cut.x0 - other.x1)
                .max(other.y0 - cut.y1)
                .max(cut.y0 - other.y1);
            assert!(apart >= space, "{pdk}: {cut:?} by {other:?}");
        }
        let (back, _) = lowered_head(&mut reversed);
        assert_eq!(cuts(&back, &name, "landing"), found, "{pdk}");
    }
}

/// A via's cuts stand along the pin that it stands on, the one way whose
/// pads its window holds; in the heuristic mode so too, but at the upright
/// pin where the PDK asks for no end pads, which keeps one cut along the m2
/// wire's axis.
#[test]
fn a_vias_cuts_stand_along_the_pin_that_it_stands_on() {
    for pdk in PDKS {
        for shape in [PinShape::Upright, PinShape::Level] {
            for heuristic in [false, true] {
                let at = (pdk, shape, heuristic);
                let (mut layout, request) =
                    at_pin(pdk, shape, vec![mode(heuristic)]).expect("stated");
                let via1 = contact_cuts_cases::via1(layout.tech()).name;
                let ends = has_end_pads(layout.tech(), &via1);
                let result = lowered(&mut layout, &request);
                let cuts = pin_cuts(&result, &via1);
                if heuristic && shape == PinShape::Upright && !ends {
                    assert_eq!(cuts.len(), 1, "{at:?}");
                    assert!(kept(&layout).iter().any(|(v, _)| v == "v"), "{at:?}");
                    continue;
                }
                assert!(cuts.len() >= 2, "{at:?}: {cuts:?}");
                let (line, axis) = match shape {
                    PinShape::Upright => (centres_x(&cuts), "y"),
                    _ => (centres_y(&cuts), "x"),
                };
                assert_eq!(line.len(), 1, "{at:?}: {cuts:?}");
                assert_eq!(kept(&layout), vec![], "{at:?}");
                // Its cuts chosen where its one cut's shapes held one.
                let axis = if axis == "y" { Way::Y } else { Way::X };
                let way = ways(&layout).into_iter().find(|(v, _)| v == "v");
                assert_eq!(way.map_or(axis, |(_, w)| w), axis, "{at:?}");
            }
        }
    }
}

/// Two cuts stated along the pin stand so; stated across it, whose window
/// their pads don't fit, the lowering refuses them, saying so.
#[test]
fn a_stated_axis_is_drawn_or_refused() {
    for pdk in PDKS {
        let (mut layout, request) =
            at_pin(pdk, PinShape::Upright, vec![two("v", false)]).expect("stated");
        let via1 = contact_cuts_cases::via1(layout.tech()).name;
        let cuts = pin_cuts(&lowered(&mut layout, &request), &via1);
        assert!(cuts.len() >= 2, "{pdk}: {cuts:?}");
        assert_eq!(centres_x(&cuts).len(), 1, "{pdk}: {cuts:?}");
        let (mut layout, request) =
            at_pin(pdk, PinShape::Upright, vec![two("v", true)]).expect("stated");
        assert_eq!(
            refusal(&mut layout, &request),
            (
                lowering::refused::Kind::GEOMETRY,
                "v: native metal rules out every room for its cuts: pin's native pin window holds \
                 no pad of x"
                    .to_string()
            ),
            "{pdk}"
        );
    }
}

/// The name of the block that `request` is of, as `Netlist.build` names
/// it.
fn block(request: &lowering::Request) -> String {
    request.circuit.as_option().expect("a circuit").name.clone()
}

/// A statement of a name of the routing's that is no via whose cuts the
/// solve chooses, a wire or a pin, is refused by the lowering; two cuts and
/// single cuts of one via, by the statements' check.
#[test]
fn a_statement_of_a_via_that_chooses_nothing_is_refused() {
    for pdk in PDKS {
        for (named, word) in [("v-far", "wire"), ("far", "pin")] {
            let (mut layout, request) =
                at_pin(pdk, PinShape::Upright, vec![two(named, false)]).expect("stated");
            let block = block(&request);
            assert_eq!(
                refusal(&mut layout, &request),
                (
                    lowering::refused::Kind::REQUEST,
                    format!(
                        "{block}: two_cuts(at=\"{named}\", along='y'): {named} is a {word} of the \
                         routing, not a via"
                    )
                ),
                "{pdk}, {named}"
            );
        }
        let refused = at_pin(
            pdk,
            PinShape::Upright,
            vec![two("v", false), single(&["v"], "a test")],
        )
        .err();
        let block = top(segment_block(pdk, "bend")).name;
        assert_eq!(
            refused,
            Some(format!(
                "{block}: two_cuts(at=\"v\", along='y'): v already named, by single_cuts(\"link\", \
                 at=\"v\", why='a test')"
            )),
            "{pdk}"
        );
    }
}

/// A shape as a Python `Shape`'s equality takes it.
fn equal(shape: &cell_rust_proto::ledare::Shape) -> (String, Rect, String, bool) {
    (
        shape.layer.clone(),
        rect_of(shape),
        shape.net.clone(),
        shape.relaxed_strip,
    )
}

/// Pinned equals derived: each via's way as the solve chose it, stated,
/// draws the same cell.
#[test]
fn the_stated_ways_draw_what_the_solve_chose() {
    for pdk in PDKS {
        for shape in PIN_SHAPES {
            let at = (pdk, shape);
            let (mut derived, request) = at_pin(pdk, shape, Vec::new()).expect("nothing stated");
            lowered(&mut derived, &request);
            let (mut pinned, request) = at_pin(pdk, shape, pinned_by(&derived)).expect("stated");
            lowered(&mut pinned, &request);
            // Sorted stably by layer, rectangle and net, as `_shape_key`
            // sorts, and then compared whole, as a Python `Shape` equals.
            let cell = |layout: &Layout| {
                let mut shapes: Vec<_> = (layout.placed.drawing.cell.shapes.iter())
                    .map(equal)
                    .collect();
                shapes.sort_by(|a, b| {
                    let key = |s: &(String, Rect, String, bool)| {
                        (s.0.clone(), s.1.x0, s.1.y0, s.1.x1, s.1.y1, s.2.clone())
                    };
                    key(a).cmp(&key(b))
                });
                shapes
            };
            assert_eq!(cell(&pinned), cell(&derived), "{at:?}");
        }
    }
}

/// On a pin as wide as one cut's pad either way, a second cut's pad fits
/// neither way: the via keeps one cut, which the layout reports, with why.
#[test]
fn a_via_that_fits_neither_way_keeps_one_cut() {
    for pdk in PDKS {
        let (mut layout, request) =
            at_pin(pdk, PinShape::Square, Vec::new()).expect("nothing stated");
        let via1 = contact_cuts_cases::via1(layout.tech()).name;
        let cuts = pin_cuts(&lowered(&mut layout, &request), &via1);
        assert_eq!(cuts.len(), 1, "{pdk}: {cuts:?}");
        assert_eq!(
            kept(&layout),
            vec![(
                "v".to_string(),
                "the solve finds no room for a second cut".to_string()
            )],
            "{pdk}"
        );
        assert_eq!(
            ways(&layout),
            vec![("v".to_string(), Way::ONE_CUT)],
            "{pdk}"
        );
    }
}

/// Two accesses on one head, at each other's images about the native
/// pins' middle, paired by the correspondence or not: their cuts are
/// mirror images.
#[test]
fn mirror_images_take_mirrored_cuts() {
    for pdk in PDKS {
        for (k, mut case) in mirrors(pdk).into_iter().enumerate() {
            let (result, _) = lowered_head(&mut case);
            let found = cuts(&result, &case.via1.name, "landing");
            let (left, right) = (&found["landing0"], &found["landing1"]);
            assert!(left.len() >= 2, "{pdk}, {k}: {left:?}");
            let mut images: Vec<_> = left.iter().map(|c| (-c.x1, c.y0, -c.x0, c.y1)).collect();
            let mut theirs: Vec<_> = right.iter().map(|c| (c.x0, c.y0, c.x1, c.y1)).collect();
            images.sort();
            theirs.sort();
            assert_eq!(images, theirs, "{pdk}, {k}");
        }
    }
}
