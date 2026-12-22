// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the program made of the old end_rooms_test.py's requests, each drawing
//! applied as `apply_lowering` applied it: those of pins alone, no rows
//! (lowering_cases' `end_rooms`), applied to a layout of no rows of the
//! bend's block, their shapes drawn before the routing first; and those on
//! segment_cases.py's specimens (rows_cases' `end_rooms`), applied to the
//! specimen. On gf180mcuD, whose descriptor names a via's metals for
//! DMF.5's end pads, each room keeps the drawn space from a wall, the
//! lowering reports it and draws none of it; where no room fits, its
//! Unproven names `no_end_pads`, which releases the rooms of its nets,
//! metals and vias; mirror images keep mirrored rooms; no connection takes
//! one cut for a room; a room keeps a stack of vias from crossing; every
//! pad that G13 proposes at the lowering's cuts, by G13's own reading
//! (`relaxed_fill::end_pad_candidates`), lies within its via's room, at
//! the lines as drawn and as G13 widens them; and a cell's edge that a
//! boundary sets, or the box that a later lowering reads, holds the rooms.
//! On sky130A, whose descriptor names none, nothing changes. Refusals and
//! Unproven in their whole words, as the Python said them.

use std::collections::BTreeSet;

use cell_rust_proto::ledare::Shape;
use geometry::Rect;
use lowering_cases::end_rooms::{
    BRANCHED_Y, ROOMY, TIGHT, branched, chained, collected, edge, no_end_pads, released, stacked,
    two_cuts, walled,
};
use lowering_cases::segments::tech;
use lowering_cases::{Given, drawn, first, refused, result_of};
use lowering_rust_proto::ledare::lowering;
use lowering_rust_proto::ledare::lowering::refused::Kind;
use relaxed_room::Metal;
use rows_cases::end_rooms::{alike, boxed, extent, images, unalike};
use rows_cases::{Placed, bare, rect_of};
use statements_rust_proto::ledare::two_cuts::Axis;
use tech::{LeastRows, Tech};

/// `request`, one of the lowering's cases of no rows on the bend's block on
/// `pdk`, lowered and its drawing applied to a layout of no rows of that
/// block, its shapes drawn before the routing first: what it drew.
fn applied(pdk: &str, request: lowering::Request) -> lowering::Result {
    let mut placed = bare(lowering_cases::no_rows::segment_block(pdk, "bend"), pdk);
    placed.draw_all(&request);
    let result = result_of(&first(request));
    placed.apply(&result);
    result
}

/// `request` lowered on its specimen and applied to it.
fn applied_to(placed: &mut Placed, request: lowering::Request) -> lowering::Result {
    let result = result_of(&first(request));
    placed.apply(&result);
    result
}

/// The words of the Unproven that `result` gave, as the Python's Unproven
/// said them (failure_words' `text`); another failure fails the test.
fn unproven(result: &lowering::Result) -> String {
    let Some(Given::Failure(failure)) = &result.result else {
        panic!("a failure: {result:?}");
    };
    let Some(lowering::__buffa::oneof::failure::Failure::Unproven(_)) = &failure.failure else {
        panic!("an Unproven: {failure:?}");
    };
    failure_words::text(&lowering_cases::failure(result))
}

/// The rooms that `result` kept, each with its via, in their order.
fn rooms(result: &lowering::Result) -> Vec<(String, Shape)> {
    drawn(result)
        .end_rooms
        .iter()
        .map(|o| {
            (
                o.owner.clone(),
                o.shape.as_option().cloned().expect("a room"),
            )
        })
        .collect()
}

/// The vias that kept rooms.
fn owners(result: &lowering::Result) -> BTreeSet<String> {
    rooms(result).into_iter().map(|(owner, _)| owner).collect()
}

/// The rooms of `via` (the test's `rooms_of`).
fn rooms_of(result: &lowering::Result, via: &str) -> Vec<Shape> {
    rooms(result)
        .into_iter()
        .filter(|(owner, _)| owner == via)
        .map(|(_, room)| room)
        .collect()
}

/// What `result` drew, each shape with its owner, in their order.
fn shapes(result: &lowering::Result) -> Vec<(String, Shape)> {
    drawn(result)
        .shapes
        .iter()
        .map(|o| {
            (
                o.owner.clone(),
                o.shape.as_option().cloned().expect("a shape"),
            )
        })
        .collect()
}

/// The way that `via`'s cuts stand in what `result` drew: "x" for a row of
/// cuts, "y" for a column, "one" for a single cut (the test's `cut_way`).
fn cut_way(result: &lowering::Result, via: &str) -> &'static str {
    let cuts: Vec<Rect> = shapes(result)
        .iter()
        .filter(|(owner, s)| owner == via && s.layer.starts_with("via"))
        .map(|(_, s)| rect_of(s))
        .collect();
    if cuts.len() == 1 {
        return "one";
    }
    if cuts
        .iter()
        .map(|r| (r.y0, r.y1))
        .collect::<BTreeSet<_>>()
        .len()
        == 1
    {
        return "x";
    }
    assert_eq!(
        cuts.iter()
            .map(|r| (r.x0, r.x1))
            .collect::<BTreeSet<_>>()
            .len(),
        1,
        "{cuts:?}"
    );
    "y"
}

/// The ways of `vias`' cuts.
fn ways(result: &lowering::Result, vias: &[&str]) -> Vec<&'static str> {
    vias.iter().map(|via| cut_way(result, via)).collect()
}

/// A shape as Python's `Shape` compares it: its layer, net, rectangle and
/// whether it is a relaxed strip, its source aside.
fn as_python(shape: &Shape) -> (String, String, Rect, bool) {
    (
        shape.layer.clone(),
        shape.net.clone(),
        rect_of(shape),
        shape.relaxed_strip,
    )
}

/// That each of `vias`, of its stack from `below` to `above`, drew two cuts
/// on its cut layer in what `result` drew, as each stack's via of these
/// cases takes two: `cut_way` reads the way of two or more.
fn two_cuts_each(tech: &Tech, result: &lowering::Result, vias: &[(&str, &str, &str)]) {
    let drawn = shapes(result);
    for &(via, below, above) in vias {
        let at = tech.cut_between(below, above).expect("a cut");
        let cut = &tech.pdk().layout.cuts[at].name;
        let cuts = drawn
            .iter()
            .filter(|(owner, s)| owner == via && s.layer == *cut)
            .count();
        assert_eq!(cuts, 2, "{via}'s cuts on {cut}");
    }
}

/// The stacked vias, each of its stack.
const STACKED: [(&str, &str, &str); 2] = [("vl", "m1", "m2"), ("vu", "m2", "m3")];

/// How many connections the lowering drew by one cut.
fn by_one_cut(result: &lowering::Result) -> i64 {
    drawn(result)
        .objective
        .as_option()
        .expect("its objective")
        .connections_by_one_cut
}

/// A shape as the reading of the end pads takes it: its layer, rectangle
/// and net.
type Line = (String, Rect, String);

fn line(shape: &Shape) -> Line {
    (shape.layer.clone(), rect_of(shape), shape.net.clone())
}

/// `lines`, each a line at its layer's least width on a metal above m1, as
/// G13's width pass reads its lines (relaxed_widths' `least_width_lines`),
/// widened to the relaxed width about its centre, as G13 widens it where it
/// has room; the others as they are (the test's `widen`).
fn widened(tech: &Tech, lines: &[Line]) -> Vec<Line> {
    let read: Vec<joined::Shape> = lines
        .iter()
        .map(|(layer, rect, net)| joined::Shape {
            layer: layer.clone(),
            rect: *rect,
            net: net.clone(),
            relaxed_strip: false,
        })
        .collect();
    let least_wide: BTreeSet<usize> = relaxed_widths::least_width_lines(tech, &read)
        .expect("the least-width lines")
        .into_iter()
        .collect();
    let first_metal = &tech.pdk().layout.metals[0];
    lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let (layer, r, net) = line;
            let relaxed = tech.relaxed_width(layer).expect("the relaxed width");
            let Some(relaxed) = relaxed.filter(|_| least_wide.contains(&i) && layer != first_metal)
            else {
                return line.clone();
            };
            let least = tech.width(layer).expect("the least width");
            let centered = |w: i64, h: i64| Rect::centered(r.cx(), r.cy(), w, h).expect("a line");
            if r.y1 - r.y0 == least {
                (layer.clone(), centered(r.x1 - r.x0, relaxed), net.clone())
            } else {
                (layer.clone(), centered(relaxed, r.y1 - r.y0), net.clone())
            }
        })
        .collect()
}

/// `line` as G13's reading of the landings takes it.
fn metal(line: &Line) -> Metal<'_> {
    let (layer, rect, net) = line;
    Metal {
        layer,
        rect: *rect,
        net,
    }
}

/// The pads that G13 proposes at the cut `cut` among `lines`, by G13's own
/// reading (the old relaxed_rules.py's `end_pad_candidates_at_cut`, the crate
/// `relaxed_fill`'s `end_pad_candidates`): each its layer and rectangle.
fn proposed(tech: &Tech, cut: &Line, lines: &[Line]) -> Vec<(String, Rect)> {
    let metals: Vec<Metal<'_>> = lines.iter().map(metal).collect();
    relaxed_fill::end_pad_candidates(tech, metal(cut), &metals)
        .expect("the end pads' reading")
        .into_iter()
        .map(|(layer, _, pad)| (layer, pad))
        .collect()
}

/// How many pads G13 proposes at the cuts that `kept` drew, at its lines as
/// drawn and as G13 widens them, each asserted within a room of its via's
/// on its metal, but m1's, where no room is kept (the test's
/// `within_rooms`).
fn within_rooms(tech: &Tech, kept: &lowering::Result) -> usize {
    let drawn: Vec<(String, Line)> = shapes(kept)
        .iter()
        .map(|(owner, s)| (owner.clone(), line(s)))
        .collect();
    let first_metal = &tech.pdk().layout.metals[0];
    let mut count = 0;
    for widened in [false, true] {
        let drawn_lines: Vec<Line> = drawn.iter().map(|(_, l)| l.clone()).collect();
        let lines = if widened {
            self::widened(tech, &drawn_lines)
        } else {
            drawn_lines
        };
        for (owner, cut) in &drawn {
            if !tech.is_cut(&cut.0) {
                continue;
            }
            for (layer, pad) in proposed(tech, cut, &lines) {
                if layer == *first_metal {
                    continue;
                }
                count += 1;
                let held: Vec<Rect> = rooms_of(kept, owner)
                    .iter()
                    .filter(|r| r.layer == layer)
                    .map(rect_of)
                    .collect();
                assert!(
                    held.iter().any(|r| r.contains(&pad)),
                    "{owner}: {layer} {pad:?} within none of {held:?}"
                );
            }
        }
    }
    count
}

const GF: &str = "gf180mcuD";

/// Each room holds its via's pads on its metal and reaches past them, as
/// the pad that G13 would draw there; an m2 room keeps the drawn space
/// from the wall; and none is drawn.
#[test]
fn the_rooms_keep_the_drawn_space_and_are_drawn_by_none() {
    let tech = tech(GF);
    let case = walled(GF, ROOMY, vec![]);
    let kept = applied(GF, case.request);
    assert_eq!(owners(&kept), BTreeSet::from(["va".into(), "vb".into()]));
    let space = tech
        .drawn_space("m2", None, LeastRows::default())
        .expect("m2's drawn space");
    let drawn = shapes(&kept);
    for (owner, room) in rooms(&kept) {
        let at = rect_of(&room);
        let pads: Vec<Rect> = drawn
            .iter()
            .filter(|(o, s)| *o == owner && s.layer == room.layer)
            .map(|(_, s)| rect_of(s))
            .collect();
        assert!(pads.iter().all(|p| at.contains(p)), "{owner}: {pads:?}");
        assert!(!pads.contains(&at), "{owner}");
        if room.layer == "m2" {
            // How far apart they stand, the larger of their gaps, as G13's
            // room reads two shapes that stand apart (the test's `apart`).
            let apart = relaxed_room::apart(&at, &case.wall);
            assert!(
                apart >= u128::try_from(space).expect("a space"),
                "{owner}: {at:?}"
            );
        }
        assert!(
            !drawn.iter().any(|(_, s)| as_python(s) == as_python(&room)),
            "{owner}"
        );
    }
}

/// The wall stands where the pads fit below it and no room does: the
/// lowering says what would release the room, as the relaxed space's words
/// name allow_min_space; with the rooms released it draws.
#[test]
fn where_no_room_fits_the_conflict_names_no_end_pads() {
    let tight = result_of(&first(walled(GF, TIGHT, vec![]).request));
    assert_eq!(
        unproven(&tight),
        "va (m2, link) and wall (m2, b0) lack a proven separation of 0.31 um, by Ledare's \
        relaxed space, which allow_min_space(...) would let stand at the least; no order can keep \
        them apart: every relation contradicts the differences:\n  wall below va on m2: these 4 \
        can't all hold, as they add up to 0 >= 1.35 um:\n    order completed: wall below va: \
        wall below va on m2, 0.31 um apart on m2 by Ledare's relaxed space, which \
        allow_min_space(...) would let stand at the least: $pad.va.m2.y0 >= 1.21 um\n    va: its \
        m2 by its cuts: va.y >= $pad.va.m2.y0 + 0.14 um\n    va at a: a.y >= va.y\n    a: native \
        m1 pin window upper y: a.y <= 0 um\n  va below wall on m2: these 4 can't all hold, as \
        they add up to 0 >= 0.04 um:\n    order completed: va below wall: va below wall on m2, \
        keeping the room of va's end pad on m2, which no_end_pads('link', layers='m2', at='va', \
        why=...) would release, 0.31 um apart on m2 by Ledare's relaxed space, which \
        allow_min_space(...) would let stand at the least: $room.va.m2.y1 <= 0.19 um\n    a: native \
        m1 pin window lower y: a.y >= 0 um\n    va at a: va.y >= a.y\n    va: its end pads' room \
        on m2 by its cuts: $room.va.m2.y1 >= va.y + 0.23 um\n  va left of wall on m2: these 4 \
        can't all hold, as they add up to 0 >= 3.5 um:\n    order completed: va left of wall: va \
        left of wall on m2, 0.31 um apart on m2 by Ledare's relaxed space, which \
        allow_min_space(...) would let stand at the least: $pad.va.m2.x1 <= -3.31 um\n    a: native \
        m1 pin window lower x: a.x >= 0 um\n    va at a: va.x >= a.x\n    va: its m2 by its \
        cuts: $pad.va.m2.x1 >= va.x + 0.19 um\n  wall left of va on m2: these 4 can't all hold, \
        as they add up to 0 >= 0.9 um:\n    order completed: wall left of va: wall left of va on \
        m2, 0.31 um apart on m2 by Ledare's relaxed space, which allow_min_space(...) would let \
        stand at the least: $pad.va.m2.x0 >= 0.71 um\n    va: its m2 by its cuts: va.x >= \
        $pad.va.m2.x0 + 0.19 um\n    va at a: a.x >= va.x\n    a: native m1 pin window upper x: \
        a.x <= 0 um\nChange the constraints above, or the routing. No detour was chosen."
    );
    let released = applied(GF, walled(GF, TIGHT, vec![released()]).request);
    assert_eq!(rooms(&released), []);
}

/// `no_end_pads` releases the rooms of its nets and metals: every net's,
/// m3's alone, and another net's, none of link's.
#[test]
fn no_end_pads_releases_the_rooms_of_its_nets_and_metals() {
    let kept = applied(GF, walled(GF, ROOMY, vec![]).request);
    let released = applied(GF, walled(GF, ROOMY, vec![released()]).request);
    assert_eq!(rooms(&released), []);
    let m3 = applied(
        GF,
        walled(GF, ROOMY, vec![no_end_pads(&[], &["m3"], &[], "its m3")]).request,
    );
    let off_m3: Vec<(String, Shape)> = rooms(&kept)
        .into_iter()
        .filter(|(_, room)| room.layer != "m3")
        .collect();
    assert_eq!(rooms(&m3), off_m3);
    let other = applied(
        GF,
        walled(
            GF,
            ROOMY,
            vec![no_end_pads(&["b0"], &[], &[], "another net")],
        )
        .request,
    );
    assert_eq!(rooms(&other), rooms(&kept));
}

/// Named by the routing's name, the upper via keeps no room on any metal,
/// the lower its own; a name of the routing's that isn't a via is refused.
#[test]
fn no_end_pads_at_a_via_releases_its_rooms_alone() {
    let at_vb = no_end_pads(&["link"], &[], &["vb"], "the test's via");
    let drawn = applied(GF, walled(GF, ROOMY, vec![at_vb]).request);
    assert_eq!(owners(&drawn), BTreeSet::from(["va".into()]));
    let at_a = walled(
        GF,
        ROOMY,
        vec![no_end_pads(&["link"], &[], &["a"], "a pin")],
    );
    assert_eq!(
        refused(&result_of(&first(at_a.request))),
        (
            Kind::REQUEST,
            "segment_bend_fc79c266e919: no_end_pads(nets=\"link\", at=\"a\", why='a pin'): a is a \
        pin of the routing, not a via"
                .to_string()
        )
    );
}

/// sky130A keeps no room, and draws as with the rooms released.
#[test]
fn sky130a_keeps_no_room_and_draws_as_before() {
    let pdk = "sky130A";
    let kept = applied(pdk, walled(pdk, TIGHT, vec![]).request);
    let released = applied(pdk, walled(pdk, TIGHT, vec![released()]).request);
    assert_eq!(rooms(&kept), []);
    assert_eq!(drawn(&kept).points, drawn(&released).points);
    assert_eq!(shapes(&kept), shapes(&released));
}

/// Two vias mirrored about x = 0, on pads of m1 either side, each the end
/// of an m2 run toward the axis: their rooms mirror each other. The
/// connections by one cut are as many as with the rooms released: those of
/// the two vias on their pads, which no second cut's pad fits. Each image
/// named, but released on unalike metals: refused, as G13 would spread the
/// release of vp's m2 pads to vq's. Alike, each image by a statement of its
/// own: drawn, with vj's room kept alone.
#[test]
fn images_keep_mirrored_rooms_and_no_second_cut_is_lost() {
    let (mut case, request) = images(vec![]);
    let kept = applied_to(&mut case.placed, request);
    let [p] = &rooms_of(&kept, "vp")[..] else {
        panic!("one room of vp");
    };
    let [q] = &rooms_of(&kept, "vq")[..] else {
        panic!("one room of vq");
    };
    assert_eq!(p.layer, q.layer);
    let (p, q) = (rect_of(p), rect_of(q));
    assert_eq!((p.x0, p.y0, p.x1, p.y1), (-q.x1, q.y0, -q.x0, q.y1));
    let (mut case, request) = images(vec![released()]);
    let released = applied_to(&mut case.placed, request);
    assert_eq!(by_one_cut(&kept), by_one_cut(&released));
    let (_, request) = images(unalike());
    assert_eq!(
        refused(&result_of(&first(request))),
        (
            Kind::REQUEST,
            "segment_bend_fc79c266e919: no_end_pads releases the rooms of the end pads of mirror \
        images on unalike metals: vp on m2 by no_end_pads(layers=\"m2\", at=\"vp\", why='the m2 \
        of vp'); vq on none: state their releases alike, as G13 pads mirror images alike or not \
        at all"
                .to_string()
        )
    );
    let (mut case, request) = images(alike());
    let alike = applied_to(&mut case.placed, request);
    let vj: Vec<(String, Shape)> = rooms(&kept)
        .into_iter()
        .filter(|(owner, _)| owner == "vj")
        .collect();
    assert_eq!(rooms(&alike), vj);
}

/// G13's candidates at each cut that the lowering drew, at the run as drawn
/// and as G13's width pass widens it to the relaxed width: each pad on a
/// metal above m1 within a room of its via's on its metal.
#[test]
fn every_pad_that_g13_proposes_lies_within_the_room() {
    let kept = applied(GF, walled(GF, ROOMY, vec![]).request);
    assert!(within_rooms(&tech(GF), &kept) > 0);
}

/// Two via1s 630 nm apart on m1 pins, joined on m2, and a branch up from
/// the second: G13's far station, past the first via's cut, holds the
/// branch, whose span its pad covers, 0.34 um up; the first via's room
/// holds it. Below a wall of another net 0.54 um up, which held the room
/// before it did, the lowering says so.
#[test]
fn a_branch_at_the_far_station_stands_within_the_room() {
    let kept = applied(GF, branched(GF, None));
    assert!(within_rooms(&tech(GF), &kept) > 0);
    let [room] = &rooms_of(&kept, "vp")[..] else {
        panic!("one room of vp");
    };
    assert!(rect_of(room).y1 - BRANCHED_Y >= 340, "{room:?}");
    let walled = result_of(&first(branched(GF, Some(540))));
    assert_eq!(
        unproven(&walled),
        "vp (m2, link) and wall (m2, b0) lack a proven separation of 0.31 um, by Ledare's \
        relaxed space, which allow_min_space(...) would let stand at the least; no order can keep \
        them apart: every relation contradicts the differences:\n  wall below vp on m2: these 4 \
        can't all hold, as they add up to 0 >= 1.39 um:\n    order completed: wall below vp: \
        wall below vp on m2, 0.31 um apart on m2 by Ledare's relaxed space, which \
        allow_min_space(...) would let stand at the least: $pad.vp.m2.y0 >= 21.25 um\n    vp: its \
        m2 by its cuts: vp.y >= $pad.vp.m2.y0 + 0.14 um\n    vp at p: p.y >= vp.y\n    p: native \
        m1 pin window upper y: p.y <= 20 um\n  vp below wall on m2: these 4 can't all hold, as \
        they add up to 0 >= 0.225 um:\n    order completed: vp below wall: vp below wall on m2, \
        keeping the room of vp's end pad on m2, which no_end_pads('link', layers='m2', at='vp', \
        why=...) would release, 0.31 um apart on m2 by Ledare's relaxed space, which \
        allow_min_space(...) would let stand at the least: $room.vp.m2.y1 <= 20.23 um\n    p: \
        native m1 pin window lower y: p.y >= 20 um\n    vp at p: vp.y >= p.y\n    vp: its end \
        pads' room on m2 by its cuts: $room.vp.m2.y1 >= vp.y + 0.455 um\n  vp left of wall on \
        m2: these 4 can't all hold, as they add up to 0 >= 3.44 um:\n    order completed: vp \
        left of wall: vp left of wall on m2, 0.31 um apart on m2 by Ledare's relaxed space, \
        which allow_min_space(...) would let stand at the least: $pad.vp.m2.x1 <= -3.31 um\n    p: \
        native m1 pin window lower x: p.x >= -0.06 um\n    vp at p: vp.x >= p.x\n    vp: its m2 \
        by its cuts: $pad.vp.m2.x1 >= vp.x + 0.19 um\n  wall left of vp on m2: these 4 can't all \
        hold, as they add up to 0 >= 0.54 um:\n    order completed: wall left of vp: wall left \
        of vp on m2, 0.31 um apart on m2 by Ledare's relaxed space, which allow_min_space(...) \
        would let stand at the least: $pad.vp.m2.x0 >= 0.41 um\n    vp: its m2 by its cuts: vp.x \
        >= $pad.vp.m2.x0 + 0.19 um\n    vp at p: p.x >= vp.x\n    p: native m1 pin window upper \
        x: p.x <= 0.06 um\nChange the constraints above, or the routing. No detour was \
        chosen."
    );
}

/// An m1-m2 via and an m2-m3 via at one junction, two cuts along y, the m3
/// wire up to the top edge and an m1 wire to the right edge: the m3 line
/// ends at the upper via's lower cut, whose room there reaches across it,
/// along x, past its pads, and the right edge stands at it, so that G13's
/// pad stays inside the cell's box. The edge holds each room but what it
/// keeps for another net's line that G13 widens toward the pad, which
/// nothing past the edge is: G13's pad, past the via's pads.
#[test]
fn an_edge_that_a_boundary_sets_holds_the_rooms() {
    let tech = tech(GF);
    let drawn = applied(GF, edge(GF));
    let rooms = rooms_of(&drawn, "v2");
    assert!(!rooms.is_empty());
    let all = shapes(&drawn);
    let cell = Rect::bounding(all.iter().map(|(_, s)| rect_of(s))).expect("shapes");
    let mut reach = cell.x0;
    for room in &rooms {
        let by = tech
            .end_room_growth(&room.layer)
            .expect("the room's growth");
        let r = rect_of(room);
        let pad = Rect::new(r.x0 + by, r.y0 + by, r.x1 - by, r.y1 - by);
        assert!(cell.contains(&pad), "{pad:?} {cell:?}");
        reach = reach.max(pad.x1);
    }
    assert_eq!(cell.x1, reach);
    let pads = all
        .iter()
        .filter(|(owner, s)| owner == "v2" && s.layer == "m3")
        .map(|(_, s)| rect_of(s).x1)
        .max()
        .expect("v2's m3 pads");
    assert!(cell.x1 > pads);
}

/// Released, as the lowering drew every stack before the room held it,
/// vl's two cuts stand along y and vu's along x: their m2 pads cross, and
/// G13 can pad the ends of neither line. Kept, they stand along one axis,
/// with no connection more by one cut.
#[test]
fn the_room_keeps_a_stack_from_crossing() {
    let cross = no_end_pads(&["link"], &["m2"], &["vl"], "the cross");
    let tech = tech(GF);
    let released = applied(GF, stacked(GF, vec![cross]));
    two_cuts_each(&tech, &released, &STACKED);
    assert_eq!(ways(&released, &["vl", "vu"]), ["y", "x"]);
    let kept = applied(GF, stacked(GF, vec![]));
    two_cuts_each(&tech, &kept, &STACKED);
    assert!(
        [["x", "x"], ["y", "y"]].contains(&[cut_way(&kept, "vl"), cut_way(&kept, "vu")]),
        "{:?}",
        ways(&kept, &["vl", "vu"])
    );
    assert_eq!(by_one_cut(&kept), by_one_cut(&released));
}

/// vu, a landing, keeps no room on its track's metal, so a statement of
/// vu's alone leaves vl's room holding the stack; one of the net on m2
/// releases it, as one of vl's does; on m3 the rooms stay, and the stack
/// with them.
#[test]
fn no_end_pads_releases_it_at_every_via_that_keeps_a_room() {
    let tech = tech(GF);
    let at_vu = applied(
        GF,
        stacked(
            GF,
            vec![no_end_pads(&["link"], &["m2"], &["vu"], "the landing")],
        ),
    );
    two_cuts_each(&tech, &at_vu, &STACKED);
    assert_eq!(cut_way(&at_vu, "vl"), cut_way(&at_vu, "vu"));
    let whole = applied(
        GF,
        stacked(GF, vec![no_end_pads(&["link"], &["m2"], &[], "the net")]),
    );
    two_cuts_each(&tech, &whole, &STACKED);
    assert_eq!(ways(&whole, &["vl", "vu"]), ["y", "x"]);
    let m3 = applied(
        GF,
        stacked(GF, vec![no_end_pads(&["link"], &["m3"], &[], "its m3")]),
    );
    two_cuts_each(&tech, &m3, &STACKED);
    assert_eq!(cut_way(&m3, "vl"), cut_way(&m3, "vu"));
}

/// Two statements that cross the stack are refused, naming the release
/// that would let them stand; released, they cross.
#[test]
fn a_cross_that_statements_give_names_the_release() {
    let crossed = || vec![two_cuts(&["vl"], Axis::Y), two_cuts(&["vu"], Axis::X)];
    assert_eq!(
        refused(&result_of(&first(stacked(GF, crossed())))),
        (Kind::GEOMETRY, "vl, vu: vl and vu, stacked at one point, take their cuts along one axis on m2, as two \
        along x and two along y would cross there, where G13 pads the ends of neither line, \
        keeping the rooms of their end pads, which no_end_pads('link', layers='m2', at='vl', \
        why=...) would release".to_string())
    );
    let mut stated = crossed();
    stated.push(no_end_pads(&["link"], &["m2"], &["vl"], "the cross"));
    let released = applied(GF, stacked(GF, stated));
    two_cuts_each(&tech(GF), &released, &STACKED);
    assert_eq!(ways(&released, &["vl", "vu"]), ["y", "x"]);
}

/// sky130A keeps no room, and draws the stack as with the rooms released.
#[test]
fn sky130a_keeps_no_room_and_draws_the_stack_as_before() {
    let pdk = "sky130A";
    let kept = applied(pdk, stacked(pdk, vec![]));
    let released = applied(pdk, stacked(pdk, vec![released()]));
    let tech = tech(pdk);
    two_cuts_each(&tech, &kept, &STACKED);
    two_cuts_each(&tech, &released, &STACKED);
    assert_eq!(rooms(&kept), []);
    assert_eq!(drawn(&kept).points, drawn(&released).points);
    assert_eq!(shapes(&kept), shapes(&released));
}

/// v3 lands on v2's track, which lands on v1's: v2 and v3 stand at the
/// pin, as v1 does, and v2 keeps its room on m3, so the solve crosses them
/// no more than v1 and v2, and statements that cross them on m3 are refused
/// until v2's room there is released.
#[test]
fn a_chain_of_landings_stands_at_its_first_vias_point() {
    let chain = [("v1", "m1", "m2"), ("v2", "m2", "m3"), ("v3", "m3", "m4")];
    let kept = applied(GF, chained(GF, vec![]));
    two_cuts_each(&tech(GF), &kept, &chain);
    for (lower, upper) in [("v1", "v2"), ("v2", "v3")] {
        let found = BTreeSet::from([cut_way(&kept, lower), cut_way(&kept, upper)]);
        assert_ne!(found, BTreeSet::from(["x", "y"]), "{lower} {upper}");
    }
    let crossed = || {
        vec![
            two_cuts(&["v1"], Axis::Y),
            two_cuts(&["v2"], Axis::Y),
            two_cuts(&["v3"], Axis::X),
        ]
    };
    assert_eq!(
        refused(&result_of(&first(chained(GF, crossed())))),
        (Kind::GEOMETRY, "v2, v3: v2 and v3, stacked at one point, take their cuts along one axis on m3, as two \
        along x and two along y would cross there, where G13 pads the ends of neither line, \
        keeping the rooms of their end pads, which no_end_pads('link', layers='m3', at='v2', \
        why=...) would release".to_string())
    );
    let mut stated = crossed();
    stated.push(no_end_pads(&["link"], &["m3"], &["v2"], "the cross"));
    let released = applied(GF, chained(GF, stated));
    two_cuts_each(&tech(GF), &released, &chain);
    assert_eq!(ways(&released, &["v1", "v2", "v3"]), ["y", "y", "x"]);
}

/// vl lands on a track of two vias, wherever between them the solve stands
/// it, and vu on vl's track alone: vu stands at vl's point, which is vl's
/// own, and vl keeps its room on m3, so the two are held as a stack at one
/// point is.
#[test]
fn a_stack_on_a_landing_between_contacts_is_held() {
    let landed = [("vl", "m2", "m3"), ("vu", "m3", "m4")];
    let kept = applied(GF, collected(GF, vec![]));
    two_cuts_each(&tech(GF), &kept, &landed);
    let found = BTreeSet::from([cut_way(&kept, "vl"), cut_way(&kept, "vu")]);
    assert_ne!(found, BTreeSet::from(["x", "y"]));
    let crossed = || vec![two_cuts(&["vl"], Axis::Y), two_cuts(&["vu"], Axis::X)];
    assert_eq!(
        refused(&result_of(&first(collected(GF, crossed())))),
        (Kind::GEOMETRY, "vl, vu: vl and vu, stacked at one point, take their cuts along one axis on m3, as two \
        along x and two along y would cross there, where G13 pads the ends of neither line, \
        keeping the rooms of their end pads, which no_end_pads('link', layers='m3', at='vl', \
        why=...) would release".to_string())
    );
    let mut stated = crossed();
    stated.push(no_end_pads(&["link"], &["m3"], &["vl"], "the cross"));
    let released = applied(GF, collected(GF, stated));
    two_cuts_each(&tech(GF), &released, &landed);
    assert_eq!(ways(&released, &["vl", "vu"]), ["y", "x"]);
}

/// Two m1 pads of link above everything that the bend's rows draw, each
/// with an m1-m2 via on it, joined on m2 by a run along x, and no
/// boundary: the run's ends' pads reach above and below the vias' pads,
/// past the box of what is drawn, and the box that a later lowering reads,
/// and G13 too, holds them.
#[test]
fn the_cells_box_holds_the_rooms_where_no_boundary_reaches() {
    let tech = tech(GF);
    let (mut case, request) = boxed();
    let drawn = applied_to(&mut case.placed, request);
    assert_eq!(owners(&drawn), BTreeSet::from(["vp".into(), "vq".into()]));
    let lines = widened(
        &tech,
        &shapes(&drawn)
            .iter()
            .map(|(_, s)| line(s))
            .collect::<Vec<_>>(),
    );
    let first_metal = &tech.pdk().layout.metals[0];
    let pads: Vec<Rect> = shapes(&drawn)
        .iter()
        .filter(|(_, s)| tech.is_cut(&s.layer))
        .flat_map(|(_, cut)| proposed(&tech, &line(cut), &lines))
        .filter(|(layer, _)| layer != first_metal)
        .map(|(_, pad)| pad)
        .collect();
    assert!(!pads.is_empty());
    let cell = case.placed.bbox();
    assert!(!pads.iter().all(|p| cell.contains(p)));
    let held = extent(&case.placed);
    let held = Rect::new(held.x0, held.y0, held.x1, held.y1);
    for pad in &pads {
        assert!(held.contains(pad), "{pad:?} {held:?}");
    }
}
