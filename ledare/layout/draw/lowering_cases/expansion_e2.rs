// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! First 36 lowering tests ported from
//! `ledare/layout/stick/expansion/lowered_test.py` (lines 765–1347, MR E2;
//! `proposals/done/layout_in_rust.md`, step 17).
//!
//! Each `run_*` function both runs the lowering and holds every assertion of
//! the corresponding Python test, so `expansion_e2_test` executes the exact
//! sequence that E2's parity gate held.

use std::collections::BTreeSet;

use buffa::MessageField;
use geometry::{Rect, Side};
use graph_rust_proto::ledare::routing::{node, within};
use lowering_rust_proto::ledare::lowering;
use placed_rust_proto::ledare::rows::object;

use crate::{LoweredFixture, PDKS, PlacedFixture, fixture_path, testdata_path};
use rows_cases::descriptor;

fn ok_lower(fixture: &str, pdk: &str, mirrored: bool) -> LoweredFixture {
    LoweredFixture::lower(fixture, pdk, mirrored).unwrap_or_else(|err| {
        panic!(
            "{fixture} ({pdk}) unexpectedly refused:\n{}",
            err.refusal.failure.said()
        )
    })
}

fn unlocated_words(refusal: &draw_lowering::LoweringRefusal) -> String {
    let failure = refusal
        .failure
        .as_ref()
        .expect("structured lowering failure");
    let result = lowering::Result {
        result: Some(lowering_cases::Given::Failure(Box::new(failure.clone()))),
        limits: refusal
            .limits
            .as_ref()
            .map_or_else(MessageField::none, |l| MessageField::some(l.clone())),
        ..Default::default()
    };
    failure_words::text(&lowering_cases::failure(&result))
}

fn end_name(end: Option<within::End>) -> &'static str {
    match end {
        Some(within::End::LEFT) => "left",
        Some(within::End::RIGHT) => "right",
        _ => "neither",
    }
}

pub fn run_facing_contacts_lower_on_their_shared_vias() {
    for pdk in PDKS {
        let f = ok_lower("contacts", pdk, false);
        let landings: Vec<&str> = f
            .graph
            .accesses
            .iter()
            .map(|a| a.landing.as_str())
            .collect();
        let unique: BTreeSet<&str> = landings.iter().copied().collect();
        assert!(
            unique.len() < landings.len(),
            "{pdk}: expected shared via among {landings:?}"
        );
    }
}

pub fn run_contacts_too_near_for_a_via_each_on_one_track_reach_unless_excepted() {
    // The tail's one drain stands next to the pair's middle source, too
    // near across for a via each and not aligned for one that both share,
    // where the lowering found the two vias' separation unproven. Where M1
    // and M2 are a matched group, whose enclosures a statement waives so
    // that they stand as placed without it, the pair's source is excepted
    // and the expansion refuses the two at both joins, as before; where
    // they are no group, the pair's source, the upper join, keeps its via,
    // as neither is the wire's first or last stop, the pair's other sources
    // standing either side, and the tail's drain reaches it
    // (decisions/routing.md, "Two
    // rows' contacts, or two rows' gate straps, that face each other on one
    // wire share one via, ...").
    use statements::{NoMatchedEnclosures, Stated};
    for (pdk, figures) in [
        (
            "gf180mcuD",
            "510 nm apart across, and two vias need 520 nm, as their via1 cuts are 260 nm with \
             260 nm between them; and one via that both share needs their windows to overlap \
             across by 230 nm",
        ),
        (
            "sky130A",
            "390 nm apart across, and two vias need 400 nm, as their pads on m1 are at least \
             260 nm across with 140 nm between them; and one via that both share needs their \
             windows to overlap across by 140 nm",
        ),
    ] {
        let desc = descriptor(pdk);
        let grouped = crate::block_grouped(desc.clone(), false, &[], &[&["M1", "M2"]]);
        let waived = [Stated::NoMatchedEnclosures(NoMatchedEnclosures {
            devices: vec!["M1".into(), "M2".into()],
            why: "a test's".into(),
        })];
        let placed = PlacedFixture::place_stated(
            "shared_too_near",
            pdk,
            &desc,
            &grouped,
            Vec::new(),
            fixture_path("shared_too_near"),
            &waived,
        );
        let ran = placed.expand_raw();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&ran.stdout),
            String::from_utf8_lossy(&ran.stderr)
        );
        assert!(
            !ran.status.success(),
            "{pdk}: shared_too_near of a matched group must be refused"
        );
        let message = format!(
            "one of `pair`'s contacts of \"tail\" and one of `tail`'s contacts of \"tail\", \
             which the wire of \"tail\" on `t_tail` takes, stand too near across for a via each \
             and not aligned for one via that both share: their vias can stand at most \
             {figures}, the width of its escapes on m1, and they don't overlap: put each row's \
             contacts on a track of its own, and join the two tracks' wires of \"tail\" by the \
             net's column"
        );
        assert_eq!(said.matches(&message).count(), 2, "{pdk}:\n{said}");
        for at in ["shared_too_near.stk:15:46", "shared_too_near.stk:15:70"] {
            assert!(said.contains(at), "{pdk}: {at} in\n{said}");
        }
        // No group: one turn, of the tail's drain, and the joint drawn.
        let f = ok_lower("shared_too_near", pdk, false);
        let turns: Vec<&str> = f
            .graph
            .nodes
            .iter()
            .filter_map(|n| match &n.kind {
                Some(node::Kind::Junction(j)) if j.joint => Some(j.name.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(turns.len(), 1, "{pdk}: {turns:?}");
        assert!(
            turns[0].starts_with("t_tail.tail/tail.tail.sd."),
            "{pdk}: {turns:?}"
        );
        assert!(f.expanded.apart.is_empty(), "{pdk}: {:?}", f.expanded.apart);
    }
}

pub fn run_a_shared_track_lowers_between_its_rows() {
    for pdk in PDKS {
        let f = ok_lower("contacts", pdk, false);
        let points = f.points();
        let vias: Vec<i64> = points
            .iter()
            .filter(|(name, _)| name.starts_with("t_tail.tail/") && name.ends_with(".via"))
            .map(|(_, &(_, y))| y)
            .collect();
        let unique_y: BTreeSet<i64> = vias.iter().copied().collect();
        assert_eq!(unique_y.len(), 1, "{pdk}: vias y = {vias:?}");
        let objects = f.objects();
        let pair = cell_tree::rect(objects["row.pair"].rect.as_option());
        let tail = cell_tree::rect(objects["row.tail"].rect.as_option());
        assert!(tail.y1 < vias[0], "{pdk}: {} >= {}", tail.y1, vias[0]);
        assert!(vias[0] < pair.y0, "{pdk}: {} >= {}", vias[0], pair.y0);
        let escapes: Vec<Rect> = f
            .drawn
            .shapes
            .iter()
            .filter_map(|owned| {
                let s = owned.shape.as_option()?;
                (owned.owner.starts_with("t_tail.tail/")
                    && owned.owner.ends_with(".escape")
                    && s.layer == "m1")
                    .then(|| cell_tree::rect(s.rect.as_option()))
            })
            .collect();
        assert!(
            escapes.iter().any(|r| r.y1 > pair.y0),
            "{pdk}: no escape above pair.y0 in {escapes:?}"
        );
        assert!(
            escapes.iter().any(|r| r.y0 < tail.y1),
            "{pdk}: no escape below tail.y1 in {escapes:?}"
        );
    }
}

pub fn run_a_column_on_the_axis_over_an_asymmetric_row_contradicts_the_mirror() {
    // The pair's tail contacts stay off the wire: the tail's drain stands
    // too near the pair's middle source for a via each, which the expansion
    // refuses where M1 and M2 are a matched group and else joins by a reach
    // (`shared_too_near`).
    for (pdk, sum_um, min_um) in [("gf180mcuD", "1.02", "0.51"), ("sky130A", "0.78", "0.39")] {
        let err = LoweredFixture::lower("shared_too_near_mirrored", pdk, true)
            .err()
            .unwrap_or_else(|| panic!("shared_too_near_mirrored ({pdk}) must be refused"));
        let draw_inputs::Failure::Refused(words) = &err.refusal.failure else {
            panic!(
                "{pdk}: expected Failure::Refused, got {:?}",
                err.refusal.failure
            );
        };
        let lowering_refusal = err
            .refusal
            .lowering
            .as_deref()
            .unwrap_or_else(|| panic!("{pdk}: missing structured lowering refusal"));
        let failure = lowering_refusal
            .failure
            .as_ref()
            .unwrap_or_else(|| panic!("{pdk}: missing structured lowering failure"));
        let Some(lowering::failure::Failure::Conflict(conflict)) = &failure.failure else {
            panic!("{pdk}: expected Conflict, got {failure:?}");
        };
        assert!(
            conflict.conflict.as_option().is_some(),
            "{pdk}: expected a concrete conflict, got {conflict:?}"
        );
        let want_unlocated = format!(
            "\
contradictory geometry constraints: these 3 can't all hold, as they add up to 0 >= {sum_um} um, each taken as many times as its number:
  2 x tail.tail.sd.1: native m1 pin window lower x: tail.tail.sd.1.x >= {min_um} um
  2 x t_tail.tail/tail.tail.sd.1.escape: up alignment: c@t_tail.x = tail.tail.sd.1.x
  1 x mirror_x(nets = {{\"outn\": \"outp\", \"inp\": \"inn\"}}, columns = {{c: c}}): mirror_x c@t_tail, its own image, about pair.outn.sd.2, pair.outp.sd.3 (x): 2 c@t_tail.x = 0 um"
        );
        let want_located = format!(
            "\
contradictory geometry constraints: these 3 can't all hold, as they add up to 0 >= {sum_um} um, each taken as many times as its number:
  2 x tail.tail.sd.1 (shared_too_near_mirrored.stk:16:47): native m1 pin window lower x: tail.tail.sd.1.x >= {min_um} um
  2 x t_tail.tail/tail.tail.sd.1.escape (shared_too_near_mirrored.stk:16:47): up alignment: c@t_tail.x = tail.tail.sd.1.x
  1 x mirror_x(nets = {{\"outn\": \"outp\", \"inp\": \"inn\"}}, columns = {{c: c}}): mirror_x c@t_tail (shared_too_near_mirrored.stk:16:47), its own image, about pair.outn.sd.2 (shared_too_near_mirrored.stk:14:46), pair.outp.sd.3 (shared_too_near_mirrored.stk:15:46) (x): 2 c@t_tail.x = 0 um
Where the diagram writes them:
shared_too_near_mirrored.stk:16:47: tail.tail.sd.1: one of `tail`'s contacts of \"tail\"
                t_tail := track(wire(\"tail\", [contacts(tail, \"tail\"), c])),
                                              ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near_mirrored.stk:16:47: t_tail.tail/tail.tail.sd.1.escape: the escape from one of `tail`'s contacts of \"tail\" to the wire of \"tail\" on `t_tail`
                t_tail := track(wire(\"tail\", [contacts(tail, \"tail\"), c])),
                                              ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near_mirrored.stk:16:47: c@t_tail: the via of the wire of \"tail\" on `t_tail` over the middle one of `tail`'s contacts of \"tail\", which `c` rises from
                t_tail := track(wire(\"tail\", [contacts(tail, \"tail\"), c])),
                                              ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near_mirrored.stk:14:46: pair.outn.sd.2: one of `pair`'s contacts of \"outn\"
                t_outn := track(wire(\"outn\", contacts(pair, \"outn\"))),
                                             ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near_mirrored.stk:15:46: pair.outp.sd.3: one of `pair`'s contacts of \"outp\"
                t_outp := track(wire(\"outp\", contacts(pair, \"outp\"), layer = \"m3\")),
                                             ^^^^^^^^^^^^^^^^^^^^^^
shared_too_near_mirrored.stk:21:17: mirror_x(nets = {{\"outn\": \"outp\", \"inp\": \"inn\"}}, columns = {{c: c}}): the correspondence of a mirror_x
                mirror_x(nets = {{\"outn\": \"outp\", \"inp\": \"inn\"}}, columns = {{c: c}}),
                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^"
        );
        assert_eq!(unlocated_words(lowering_refusal), want_unlocated, "{pdk}");
        assert_eq!(words, &want_located, "{pdk}");
    }
}

pub fn run_facing_gate_straps_lower_on_their_shared_via() {
    for pdk in PDKS {
        let f = ok_lower("gates_facing", pdk, false);
        let landings: BTreeSet<&str> = f
            .graph
            .accesses
            .iter()
            .map(|a| a.landing.as_str())
            .collect();
        assert_eq!(landings.len(), 1, "{pdk}: {landings:?}");
        let via = *landings.iter().next().expect("one via");
        assert_eq!(via, "t_bias.bias/upper.bias.gate.0.via");
        assert_eq!(f.graph.accesses.len(), 2);
        assert!(f.points().contains_key(via));
    }
}

pub fn run_facing_gate_straps_lower_on_one_via_that_is_its_own_image() {
    for pdk in PDKS {
        let f = ok_lower("gates_facing_mirrored", pdk, false);
        let landings: BTreeSet<&str> = f
            .graph
            .accesses
            .iter()
            .map(|a| a.landing.as_str())
            .collect();
        assert_eq!(landings.len(), 1);
        let via = *landings.iter().next().expect("one via");
        assert_eq!(f.graph.correspondences.len(), 1);
        let mirror = &f.graph.correspondences[0];
        assert!(
            mirror
                .pairs
                .iter()
                .any(|p| p.first == via && p.second == via),
            "{pdk}: ({via}, {via}) not in {:?}",
            mirror.pairs
        );
        assert_eq!(f.points()[via].0, 0);
    }
}

pub fn run_a_capacitors_terminal_a_lowers_on_its_metal_or_landed_on() {
    for (pdk, on_run) in [("gf180mcuD", true), ("sky130A", false)] {
        let f = ok_lower("capacitor", pdk, false);
        let landed = f.graph.nodes.iter().any(
            |n| matches!(&n.kind, Some(node::Kind::Via(v)) if v.at.as_deref() == Some("cc.C1.a")),
        );
        assert_eq!(!landed, on_run, "{pdk}: nodes = {:?}", f.graph.nodes);
    }
}

pub fn run_a_resistors_terminal_lowers_landed_on() {
    let f = ok_lower("terminals", "gf180mcuD", false);
    let via = f
        .graph
        .nodes
        .iter()
        .find_map(|n| match &n.kind {
            Some(node::Kind::Via(v)) if v.at.as_deref() == Some("chain.R1.a") => Some(v),
            _ => None,
        })
        .expect("resistor landing via at chain.R1.a");
    assert_eq!((via.bottom.as_str(), via.top.as_str()), ("m1", "m2"));
    let terminal = f
        .rows
        .rows
        .as_option()
        .and_then(|r| r.pins.iter().find(|p| p.name == "chain.R1.a"))
        .and_then(|p| p.shape.as_option())
        .map(|s| cell_tree::rect(s.rect.as_option()))
        .expect("chain.R1.a row pin");
    let owned = |layer: &str| -> Vec<Rect> {
        f.drawn
            .shapes
            .iter()
            .filter_map(|o| {
                let s = o.shape.as_option()?;
                (o.owner == via.name && s.layer == layer && s.net == "outp")
                    .then(|| cell_tree::rect(s.rect.as_option()))
            })
            .collect()
    };
    let cuts = owned("via1");
    let m1_pads = owned("m1");
    let m2_pads = owned("m2");
    assert!(!cuts.is_empty(), "resistor landing missing via1 cuts");
    assert_eq!(m1_pads.len(), 1, "expected 1 m1 landing pad: {m1_pads:?}");
    assert_eq!(m2_pads.len(), 1, "expected 1 m2 landing pad: {m2_pads:?}");
    assert!(
        terminal.contains(&m1_pads[0]),
        "m1 pad {} outside resistor terminal {terminal}",
        m1_pads[0]
    );
    for cut in &cuts {
        assert!(
            terminal.contains(cut),
            "via1 cut {cut} outside resistor terminal {terminal}"
        );
        assert!(
            m2_pads[0].contains(cut),
            "via1 cut {cut} outside m2 pad {}",
            m2_pads[0]
        );
    }
    let in_cell = |layer: &str, rect: Rect| {
        f.drawing.cell.shapes.iter().any(|s| {
            s.layer == layer && s.net == "outp" && cell_tree::rect(s.rect.as_option()) == rect
        })
    };
    assert!(in_cell("m1", m1_pads[0]), "m1 landing pad missing in cell");
    assert!(in_cell("m2", m2_pads[0]), "m2 landing pad missing in cell");
    for cut in &cuts {
        assert!(in_cell("via1", *cut), "via1 cut {cut} missing in cell");
    }
}

pub fn run_columns_lower_through_their_joins_to_the_edges() {
    for pdk in PDKS {
        let f = ok_lower("columns", pdk, false);
        assert!(f.graph.exports.iter().any(|e| e.run));
    }
}

pub fn run_a_wire_to_an_edge_lowers_with_its_pin_there() {
    let f = ok_lower("layer_change", "gf180mcuD", false);
    assert!(
        f.graph
            .exports
            .iter()
            .any(|e| e.segment == "t_outp.outp.change/outp_col-right")
    );
    let box_ = f.bbox();
    let pins = f.pin_rects();
    assert_eq!(
        pinning::unreached(&pins, &box_, &[("outp", "right"), ("outp", "top")]),
        Vec::<String>::new()
    );
    let m4_pins: Vec<Rect> = f
        .drawing
        .cell
        .pins
        .iter()
        .filter(|p| p.net == "outp" && p.layer == "m4")
        .map(|p| cell_tree::rect(p.rect.as_option()))
        .collect();
    let [right_pin] = m4_pins.as_slice() else {
        panic!("expected one m4 outp pin at right edge, got {m4_pins:?}");
    };
    assert_eq!(right_pin.reach(Side::Right), box_.reach(Side::Right));
    let m3_pins: Vec<Rect> = f
        .drawing
        .cell
        .pins
        .iter()
        .filter(|p| p.net == "outp" && p.layer == "m3")
        .map(|p| cell_tree::rect(p.rect.as_option()))
        .collect();
    let [top_pin] = m3_pins.as_slice() else {
        panic!("expected one m3 outp pin at top edge, got {m3_pins:?}");
    };
    assert_eq!(top_pin.reach(Side::Top), box_.reach(Side::Top));
}

type NetEdge = (&'static str, &'static str, Side);

const EDGES: &[(&str, &[NetEdge])] = &[
    (
        "edges_both",
        &[("outn", "top", Side::Top), ("outp", "bottom", Side::Bottom)],
    ),
    (
        "edges_both_mirror_x",
        &[
            ("outn", "bottom", Side::Bottom),
            ("outp", "bottom", Side::Bottom),
        ],
    ),
    (
        "edges_sides",
        &[("inp", "left", Side::Left), ("inn", "right", Side::Right)],
    ),
    (
        "edges_sides_mirror_x",
        &[("inp", "left", Side::Left), ("inn", "right", Side::Right)],
    ),
];

pub fn run_pins_reach_their_edges_with_and_without_a_mirror() {
    for &(fixture, edges) in EDGES {
        let edge_pairs: Vec<(&str, &str)> = edges.iter().map(|&(n, e, _)| (n, e)).collect();
        for pdk in PDKS {
            let f = ok_lower(fixture, pdk, true);
            let box_ = f.bbox();
            let pins = f.pin_rects();
            assert_eq!(
                pinning::unreached(&pins, &box_, &edge_pairs),
                Vec::<String>::new(),
                "{fixture} ({pdk})"
            );
            for &(net, edge, side) in edges {
                let matching: Vec<Rect> = pins
                    .iter()
                    .filter(|(n, _)| *n == net)
                    .map(|(_, r)| *r)
                    .collect();
                assert_eq!(matching.len(), 1, "{fixture} ({pdk}) net {net}");
                assert_eq!(
                    matching[0].reach(side),
                    box_.reach(side),
                    "{fixture} ({pdk}) net {net} edge {edge}"
                );
            }
        }
    }
}

pub fn run_only_a_pins_own_metal_reaches_past_the_rest() {
    for &(fixture, _) in EDGES {
        for pdk in PDKS {
            let f = ok_lower(fixture, pdk, true);
            let pins = &f.drawing.cell.pins;
            let pin_metal = |s: &cell_rust_proto::ledare::Shape| {
                let sr = cell_tree::rect(s.rect.as_option());
                pins.iter().any(|p| {
                    p.net == s.net
                        && p.layer == s.layer
                        && cell_tree::rect(p.rect.as_option()).contains(&sr)
                })
            };
            // Reference region independent of arbitrary routed shapes: the
            // placed rows' own bounding box (`rows_box`), plus — in
            // `edges_sides*`, where `t_in` sits above `pair` — each routed
            // `t_in.*.via` pad's own rectangle, on its own net and layer (with
            // `via1` cuts allowed inside their own net's `m1` pad), anchored
            // into `rows_box`. No other non-pin shape may extend past
            // `rows_box`.
            let rows_box = f.rows_bbox();
            let allowed_pads: Vec<(&str, &str, Rect)> = if fixture.starts_with("edges_sides") {
                let at = f.points();
                let pads: Vec<(&str, &str, Rect)> = f
                    .drawn
                    .shapes
                    .iter()
                    .filter_map(|owned| {
                        let s = owned.shape.as_option()?;
                        if !(owned.owner.starts_with("t_in.")
                            && owned.owner.ends_with(".via")
                            && matches!(s.layer.as_str(), "m1" | "m2"))
                        {
                            return None;
                        }
                        let r = cell_tree::rect(s.rect.as_option());
                        let (x, y) = at[owned.owner.as_str()];
                        assert!(
                            r.x0 >= rows_box.x0 && r.x1 <= rows_box.x1,
                            "{fixture} ({pdk}): t_in via pad {r} past rows horizontally {rows_box}"
                        );
                        assert!(
                            r.y0 < rows_box.y1,
                            "{fixture} ({pdk}): t_in via pad {r} detached above rows {rows_box}"
                        );
                        assert_eq!(
                            r.x1 - x,
                            x - r.x0,
                            "{fixture} ({pdk}): t_in via pad {r} not centred on x={x}"
                        );
                        assert_eq!(
                            r.y1 - y,
                            y - r.y0,
                            "{fixture} ({pdk}): t_in via pad {r} not centred on y={y}"
                        );
                        Some((s.layer.as_str(), s.net.as_str(), r))
                    })
                    .collect();
                assert!(
                    !pads.is_empty(),
                    "{fixture} ({pdk}): expected t_in via pads"
                );
                pads
            } else {
                Vec::new()
            };
            let covered_by_rows_and_pads = |s: &cell_rust_proto::ledare::Shape| {
                let sr = cell_tree::rect(s.rect.as_option());
                if rows_box.contains(&sr) {
                    return true;
                }
                let matching_layer = |pad_layer: &str| {
                    pad_layer == s.layer || (s.layer == "via1" && pad_layer == "m1")
                };
                let covers = std::iter::once(rows_box).chain(
                    allowed_pads
                        .iter()
                        .filter(|&&(layer, net, _)| net == s.net && matching_layer(layer))
                        .map(|&(_, _, r)| r),
                );
                let Ok(covered) =
                    geometry::covered(&sr, covers.map(Ok::<Rect, std::convert::Infallible>));
                covered
            };
            let beyond: Vec<_> = f
                .drawing
                .cell
                .shapes
                .iter()
                .filter(|s| !covered_by_rows_and_pads(s))
                .collect();
            assert!(
                beyond.iter().all(|s| pin_metal(s)),
                "{fixture} ({pdk}): non-pin metal beyond rows {rows_box} and pads {allowed_pads:?}: {beyond:?}"
            );
        }
    }
}

pub fn run_pins_reach_the_edges_under_a_mirror_y_and_a_half_turn() {
    struct ImagedCase {
        fixture: &'static str,
        plain: &'static str,
        mirrored: bool,
        edges: &'static [(&'static str, &'static [(&'static str, Side)])],
    }
    let cases: &[ImagedCase] = &[
        ImagedCase {
            fixture: "edges_mirror_y",
            plain: "edges_mirror_y_plain",
            mirrored: false,
            edges: &[("vss", &[("top", Side::Top), ("bottom", Side::Bottom)])],
        },
        ImagedCase {
            fixture: "edges_half_turn",
            plain: "half_turn",
            mirrored: true,
            edges: &[
                ("outn", &[("top", Side::Top), ("bottom", Side::Bottom)]),
                ("outp", &[("top", Side::Top), ("bottom", Side::Bottom)]),
            ],
        },
    ];
    for case in cases {
        for pdk in PDKS {
            let f = ok_lower(case.fixture, pdk, case.mirrored);
            let box_ = f.bbox();
            let pins = f.pin_rects();
            for &(net, sides) in case.edges {
                let net_pins: Vec<Rect> = pins
                    .iter()
                    .filter(|(n, _)| *n == net)
                    .map(|(_, r)| *r)
                    .collect();
                assert!(
                    !net_pins.is_empty(),
                    "{} ({pdk}) {net}: expected at least one pin",
                    case.fixture,
                );
                for &(edge, side) in sides {
                    assert_eq!(
                        pinning::unreached(&pins, &box_, &[(net, edge)]),
                        Vec::<String>::new(),
                        "{} ({pdk}) {net} {edge}",
                        case.fixture,
                    );
                    assert!(
                        net_pins.iter().any(|r| r.reach(side) == box_.reach(side)),
                        "{} ({pdk}) {net} {edge}: no pin reaches {} in {net_pins:?}",
                        case.fixture,
                        box_.reach(side),
                    );
                }
            }
            let twin = ok_lower(case.plain, pdk, case.mirrored);
            assert_eq!(
                box_,
                twin.bbox(),
                "{} vs {} ({pdk})",
                case.fixture,
                case.plain
            );
        }
    }
}

pub fn run_a_column_lowers_landed_between_two_contacts() {
    for pdk in PDKS {
        let f = ok_lower("landings", pdk, false);
        let landing = f
            .graph
            .nodes
            .iter()
            .find_map(|n| match &n.kind {
                Some(node::Kind::Via(v)) if v.name == "tail_col@t_tail" => Some(v),
                _ => None,
            })
            .expect("tail_col@t_tail via");
        let on = landing.on.as_option().expect("landing.on set");
        assert_ne!(on.first, on.second);
    }
}

pub fn run_a_column_over_contacts_lowers_on_the_middle_or_between_two() {
    let f = ok_lower("over", "gf180mcuD", false);
    let via_named = |name: &str| {
        f.graph
            .nodes
            .iter()
            .find_map(|n| match &n.kind {
                Some(node::Kind::Via(v)) if v.name == name => Some(v),
                _ => None,
            })
            .unwrap_or_else(|| panic!("via {name} not found"))
    };
    assert_eq!(via_named("odd@t_tail").bottom, "m1");
    assert!(via_named("even@t_outn").on.as_option().is_some());
}

pub fn run_a_column_over_a_sets_outer_part_rises_from_its_outermost_contact() {
    for pdk in PDKS {
        let f = ok_lower("part_over_outer", pdk, true);
        let vias: Vec<_> = f
            .graph
            .nodes
            .iter()
            .filter_map(|n| match &n.kind {
                Some(node::Kind::Via(v)) => Some(v),
                _ => None,
            })
            .collect();
        let rises: Vec<_> = vias.iter().filter(|v| v.name == "trunk@t_tail").collect();
        assert_eq!(rises.len(), 1);
        assert_eq!(
            (rises[0].bottom.as_str(), rises[0].top.as_str()),
            ("m1", "m3")
        );
        let others: Vec<&str> = vias
            .iter()
            .filter(|v| v.name.starts_with("t_tail.tail/"))
            .map(|v| v.name.as_str())
            .collect();
        assert_eq!(others.len(), 1, "{pdk}: others = {others:?}");
        let at = f.points();
        assert!(at["trunk@t_tail"].0 < at[others[0]].0);
    }
}

pub fn run_a_left_of_against_a_part_lowers_beside_its_contacts_supports() {
    for pdk in PDKS {
        let f = ok_lower("part_left_of_supports", pdk, true);
        let objects = f.objects();
        let stated: Vec<_> = f
            .graph
            .orders
            .iter()
            .filter(|o| {
                o.items.len() >= 2
                    && objects
                        .get(o.items[1].as_str())
                        .is_some_and(|obj| obj.role.as_known() == Some(object::Role::SUPPORT))
            })
            .collect();
        let mut got: Vec<(&str, Vec<&str>)> = stated
            .iter()
            .map(|o| {
                (
                    o.items[0].as_str(),
                    o.layers.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        got.sort();
        assert_eq!(
            got,
            vec![
                ("outn_col/t_out-top", Vec::<&str>::new()),
                ("outp_col/t_out-top", Vec::<&str>::new()),
            ]
        );
        for order in stated {
            let [piece, support] = order.items.as_slice() else {
                panic!(
                    "{pdk} {}: expected exactly 2 items, got {:?}",
                    order.name, order.items
                );
            };
            let right = f
                .drawn
                .shapes
                .iter()
                .filter(|owned| owned.owner == piece.as_str())
                .map(|owned| {
                    cell_tree::rect(owned.shape.as_option().expect("shape").rect.as_option()).x1
                })
                .max()
                .expect("piece shapes");
            let support_x0 = cell_tree::rect(objects[support.as_str()].rect.as_option()).x0;
            assert!(
                right <= support_x0,
                "{pdk} {}: right {right} > support.x0 {support_x0}",
                order.name
            );
        }
    }
}

pub fn run_a_rails_contacts_landings_and_metal_beyond_its_ends_lower() {
    for pdk in PDKS {
        let f = ok_lower("rails", pdk, false);
        assert!(f.graph.segments.iter().any(|s| s.continues));
    }
}

pub fn run_a_rails_gate_straps_lower_strapped_to_it() {
    for pdk in PDKS {
        let f = ok_lower("rail_gates", pdk, false);
        let at = f.points();
        let straps: Vec<_> = f
            .graph
            .segments
            .iter()
            .filter(|s| s.name.ends_with(".strap"))
            .collect();
        assert_eq!(straps.len(), 2);
        for strap in straps {
            assert_eq!(strap.layer, "m1");
            assert_eq!(at[strap.start.as_str()].0, at[strap.end.as_str()].0);
            assert!(at[strap.start.as_str()].1 < at[strap.end.as_str()].1);
        }
    }
}

pub fn run_straps_between_rows_a_diode_and_beside_a_rail_lower() {
    for pdk in PDKS {
        let _ = ok_lower("straps", pdk, false);
    }
}

fn assert_flush(fixture: &str, landings: &[(&str, &str, &str)]) {
    let expected: BTreeSet<(&str, &str, &str)> = landings.iter().copied().collect();
    for pdk in PDKS {
        let f = ok_lower(fixture, pdk, false);
        let got: BTreeSet<(&str, &str, &str)> = f
            .graph
            .withins
            .iter()
            .map(|w| {
                (
                    w.item.as_str(),
                    w.object.as_str(),
                    end_name(w.end.as_known()),
                )
            })
            .collect();
        assert_eq!(got, expected, "{fixture} ({pdk})");
        let grid = f.inputs.tech.grid();
        let objects = f.objects();
        for &(via, rail, end) in landings {
            let pads: Vec<Rect> = f
                .drawn
                .shapes
                .iter()
                .filter_map(|owned| {
                    let s = owned.shape.as_option()?;
                    (owned.owner == via && s.layer == "m1")
                        .then(|| cell_tree::rect(s.rect.as_option()))
                })
                .collect();
            assert_eq!(pads.len(), 1, "{fixture} ({pdk}) {via}: {pads:?}");
            let pad = pads[0];
            let edge = cell_tree::rect(objects[rail].rect.as_option());
            let inside = if end == "left" {
                pad.x0 - edge.x0
            } else {
                edge.x1 - pad.x1
            };
            assert!(
                0 <= inside && inside < grid,
                "{fixture} ({pdk}) {via}: inside={inside}, grid={grid}, pad={pad}, edge={edge}"
            );
        }
    }
}

pub fn run_straps_land_at_their_rails_ends() {
    assert_flush(
        "rail_landings",
        &[
            (
                "strap.vss.vss_left-ground/ground",
                "native.ground.rail",
                "left",
            ),
            (
                "strap.vss.ground-vss_right/ground",
                "native.ground.rail",
                "right",
            ),
            ("strap.vdd.top-vdd_right/top", "native.top.rail", "right"),
        ],
    );
}

pub fn run_a_strap_after_empty_brackets_lands_on_its_rails_right_end() {
    assert_flush(
        "rail_landing_brackets",
        &[(
            "strap.vss.ground-vss_right/ground",
            "native.ground.rail",
            "right",
        )],
    );
}

pub fn run_passive_terminals_joined_by_straps_lower() {
    let _ = ok_lower("passive_straps", "gf180mcuD", false);
}

pub fn run_a_column_over_a_contact_that_shares_a_via_rises_from_it() {
    for pdk in PDKS {
        let f = ok_lower("over_shared", pdk, false);
        let rises = f
            .graph
            .nodes
            .iter()
            .find_map(|n| match &n.kind {
                Some(node::Kind::Via(v)) if v.name == "c@t_tail" => Some(v),
                _ => None,
            })
            .expect("c@t_tail via");
        assert_eq!((rises.bottom.as_str(), rises.top.as_str()), ("m1", "m3"));
    }
}

pub fn run_a_pin_between_two_landings_and_a_rails_own_pin_lower() {
    for pdk in PDKS {
        let f = ok_lower("pin_landings", pdk, false);
        let mut exports: Vec<(&str, Vec<&str>)> = f
            .graph
            .exports
            .iter()
            .map(|e| {
                (
                    e.segment.as_str(),
                    e.parts.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        exports.sort();
        assert_eq!(
            exports,
            vec![
                (
                    "t_vdd.vdd/load.vdd.sd.3-load.vdd.sd.4",
                    vec!["t_vdd.vdd/load.vdd.sd.4-load.vdd.sd.5"],
                ),
                ("top.pin", vec![]),
            ]
        );
        let pins: Vec<_> = f
            .drawn
            .pins
            .iter()
            .filter(|p| p.net == "vdd")
            .map(|p| p.shape.as_option().expect("pin shape"))
            .collect();
        assert_eq!(pins.len(), 2, "{pdk}: pins = {pins:?}");
        let points = f.points();
        let vias = [
            points["t_vdd.vdd/load.vdd.sd.3.via"].0,
            points["t_vdd.vdd/load.vdd.sd.4.via"].0,
            points["t_vdd.vdd/load.vdd.sd.5.via"].0,
        ];
        let wire: Vec<_> = pins.iter().filter(|p| p.layer == "m2").collect();
        assert_eq!(wire.len(), 1, "{pdk}: m2 pins = {wire:?}");
        let wire_rect = cell_tree::rect(wire[0].rect.as_option());
        assert!(wire_rect.x0 <= *vias.iter().min().expect("min"));
        assert!(wire_rect.x1 >= *vias.iter().max().expect("max"));
    }
}

pub fn run_a_substrate_tie_lowers_as_the_substrates_taps_outside_the_well() {
    for pdk in PDKS {
        let f = ok_lower("substrate_tie", pdk, false);
        let exports: Vec<&str> = f.graph.exports.iter().map(|e| e.segment.as_str()).collect();
        assert_eq!(exports, vec!["tie.pin"]);
        let shapes = &f.drawing.cell.shapes;
        let taps: Vec<Rect> = shapes
            .iter()
            .filter(|s| s.layer == "tap" && s.net == "vss")
            .map(|s| cell_tree::rect(s.rect.as_option()))
            .collect();
        assert!(!taps.is_empty(), "{pdk}: no vss taps");
        let wells: Vec<Rect> = shapes
            .iter()
            .filter(|s| s.layer == "nwell")
            .map(|s| cell_tree::rect(s.rect.as_option()))
            .collect();
        let implants: Vec<Rect> = shapes
            .iter()
            .filter(|s| s.layer == "pplus")
            .map(|s| cell_tree::rect(s.rect.as_option()))
            .collect();
        for tap in taps {
            assert!(!wells.iter().any(|w| tap.overlaps(w)), "{pdk}: {tap}");
            assert!(implants.iter().any(|i| i.contains(&tap)), "{pdk}: {tap}");
        }
    }
}

pub fn run_a_column_across_frames_lowers_in_the_order_stated() {
    for pdk in PDKS {
        let f = ok_lower("frames_ordered", pdk, false);
        let link = f
            .graph
            .segments
            .iter()
            .find(|s| s.name == "link/ground-roof")
            .expect("link/ground-roof");
        assert_eq!(
            (link.start.as_str(), link.end.as_str()),
            ("link_ground", "link_roof")
        );
    }
}

pub fn run_a_frame_that_doesnt_exist_stands_nowhere() {
    for pdk in PDKS {
        let f = ok_lower("frames_per_variant", pdk, false);
        let objects = f.objects();
        let pair = cell_tree::rect(objects["row.pair"].rect.as_option());
        let tail_key = if pdk == "gf180mcuD" {
            "row.low"
        } else {
            "row.tail"
        };
        let tail = cell_tree::rect(objects[tail_key].rect.as_option());
        let load = cell_tree::rect(objects["row.load"].rect.as_option());
        if pdk == "gf180mcuD" {
            assert!(tail.y1 <= pair.y0);
            assert!(tail.x0 < pair.x1);
            assert!(pair.x0 < tail.x1);
            assert!(load.x0 - pair.x1.max(tail.x1) >= 1000);
        } else {
            assert!(pair.x1 <= tail.x0);
            assert!(load.x0 - tail.x1 >= 1000);
        }
    }
}

pub fn run_two_columns_that_overlap_in_height_lower_in_their_order() {
    for pdk in PDKS {
        let f = ok_lower("order_columns", pdk, false);
        let labels: BTreeSet<&str> = f.graph.orders.iter().map(|o| o.label.as_str()).collect();
        assert!(labels.contains("left_of(outn_col, outp_col)"));
        let at = f.points();
        assert!(at["outn_col@t_out"].0 < at["outp_col@t_out"].0);
    }
}

pub fn run_columns_beside_the_bands_lower_beyond_their_ends() {
    for pdk in PDKS {
        let f = ok_lower("order_ends", pdk, false);
        let labels: BTreeSet<&str> = f.graph.orders.iter().map(|o| o.label.as_str()).collect();
        assert!(labels.contains("left_of(vss_left, pair)"));
        assert!(labels.contains("left_of(pair, vss_right)"));
        assert!(!labels.iter().any(|l| l.contains("ground")));
        let at = f.points();
        assert!(at["vss_left.top"].0 < at["vss_col@t_vss"].0);
        assert!(at["vss_col@t_vss"].0 < at["vss_right.top"].0);
    }
}

pub fn run_a_column_lowers_within_its_bands_ends_by_its_centre_line() {
    for pdk in PDKS {
        let f = ok_lower("column_within", pdk, false);
        let held: BTreeSet<(&str, &str)> = f
            .graph
            .withins
            .iter()
            .map(|w| (w.item.split('/').next().unwrap_or(""), w.object.as_str()))
            .collect();
        let expected: BTreeSet<(&str, &str)> = [
            ("outn_col", "row.pair"),
            ("outn_col", "row.ground"),
            ("bias_col", "row.pair"),
            ("bias_col", "row.tail"),
        ]
        .into_iter()
        .collect();
        assert_eq!(held, expected);
        assert!(f.graph.withins.iter().all(|w| w.points));
        let objects = f.objects();
        let pair = cell_tree::rect(objects["row.pair"].rect.as_option());
        let tail = cell_tree::rect(objects["row.tail"].rect.as_option());
        let at = f.points();
        let outn = at["outn_col.bottom"].0;
        assert!(pair.x0 <= outn && outn < tail.x0);
        let bias = at["bias_col.top"].0;
        assert!(tail.x0 <= bias && bias <= tail.x1);
        let half = 2500;
        assert!(bias - half < tail.x0 || tail.x1 < bias + half);
    }
}

pub fn run_a_column_of_no_run_lowers_held_by_its_junctions_point() {
    for pdk in PDKS {
        let f = ok_lower("junction_within", pdk, false);
        let junction = "bias_col@strap.bias.tail.gate-bias_col";
        let got: BTreeSet<(&str, &str, bool)> = f
            .graph
            .withins
            .iter()
            .map(|w| (w.item.as_str(), w.object.as_str(), w.points))
            .collect();
        assert_eq!(got, [(junction, "row.tail", true)].into_iter().collect());
        let tail = cell_tree::rect(f.objects()["row.tail"].rect.as_option());
        let x = f.points()[junction].0;
        assert!(tail.x0 <= x && x <= tail.x1);
    }
}

pub fn run_two_tracks_whose_wires_pass_lower_in_their_order() {
    for pdk in PDKS {
        let f = ok_lower("order_tracks", pdk, false);
        let labels: BTreeSet<&str> = f.graph.orders.iter().map(|o| o.label.as_str()).collect();
        for want in ["above(t_n, t_x)", "above(t_n, t_p)", "above(t_x, t_p)"] {
            assert!(labels.contains(want), "{pdk}: missing {want} in {labels:?}");
        }
        let at = f.points();
        assert!(at["n1@t_n"].1 > at["p2@t_x"].1);
        assert!(at["p2@t_x"].1 > at["p1@t_p"].1);
    }
}

pub fn run_tracks_whose_wires_dont_pass_lower_in_their_written_order() {
    for pdk in PDKS {
        let f = ok_lower("order_unpassing", pdk, false);
        let labels: BTreeSet<&str> = f.graph.orders.iter().map(|o| o.label.as_str()).collect();
        assert!(labels.contains("above(t_p, t_n)"));
        let at = f.points();
        assert!(at["p1@t_p"].1 > at["n1@t_n"].1);
    }
}

pub fn run_a_rows_own_tracks_lower_within_the_bands_beyond_their_row() {
    for pdk in PDKS {
        let f = ok_lower("order_row_track", pdk, false);
        let labels: BTreeSet<&str> = f.graph.orders.iter().map(|o| o.label.as_str()).collect();
        for want in [
            "above(top, t_load)",
            "above(t_pair, ground)",
            "above(t_load, t_pair)",
        ] {
            assert!(labels.contains(want), "{pdk}: missing {want} in {labels:?}");
        }
        assert!(!labels.contains("above(t_load, load)"));
        assert!(!labels.contains("above(pair, t_pair)"));
        let at = f.points();
        assert!(at["vdd_col@strap.vdd.top-vdd_col"].1 > at["out_col@t_load"].1);
        assert!(at["out_col@t_load"].1 > at["tail_col@t_pair"].1);
    }
}

pub fn run_a_rows_own_track_lowers_above_the_band_beyond_its_row() {
    for pdk in PDKS {
        let f = ok_lower("order_row_track_far", pdk, false);
        let labels: BTreeSet<&str> = f.graph.orders.iter().map(|o| o.label.as_str()).collect();
        for want in ["above(top, t)", "above(t, lower)"] {
            assert!(labels.contains(want), "{pdk}: missing {want} in {labels:?}");
        }
        let lower_y1 = cell_tree::rect(f.objects()["row.lower"].rect.as_option()).y1;
        assert!(f.points()["c1@t"].1 > lower_y1);
    }
}

/// `testdata/gates_offset.stk` placed on gf180mcuD, its spacers MSA and
/// MSB `a` and `b` nm long, which stand its two gate straps of "g" half
/// their difference apart across; "g" resistance-critical where
/// `critical`, so that the rows enclose MG0's and MG1's cuts as a matched
/// device's (`gates_block`).
fn gates_offset(a: i64, b: i64, critical: bool) -> PlacedFixture {
    gates_placed("gates_offset", &[("MSA", a), ("MSB", b)], critical)
}

/// `testdata/<name>.stk` placed on gf180mcuD, of `gates_block` with
/// `spacers`, its nets resistance-critical where `critical`.
fn gates_placed(name: &str, spacers: &[(&str, i64)], critical: bool) -> PlacedFixture {
    gates_placed_on("gf180mcuD", name, spacers, critical)
}

/// `gates_placed` on `pdk`.
fn gates_placed_on(
    pdk: &str,
    name: &str,
    spacers: &[(&str, i64)],
    critical: bool,
) -> PlacedFixture {
    let desc = rows_cases::descriptor(pdk);
    let package = crate::gates_block(desc.clone(), spacers, critical);
    PlacedFixture::place_with(name, pdk, &desc, &package, Vec::new(), testdata_path(name))
}

/// What a stick_expand run said, its output and its errors.
fn said_by(ran: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    )
}

pub fn run_gate_straps_placed_to_overlap_too_little_are_refused_at_both_joins() {
    // Spacers of 500 and 680 nm stand the two straps' windows, each one
    // escape wide, 90 nm apart across, overlapping by 140 nm: one via can't
    // stand on both, which the lowering found contradictory where any
    // overlap took them as facing, and two can't stand that near.
    let placed = gates_offset(500, 680, false);
    let ran = placed.expand_raw();
    let said = said_by(&ran);
    assert!(!ran.status.success(), "{said}");
    let message = "one of `upper`'s gate straps of \"g\" and one of `lower`'s gate straps of \
                   \"g\", which the wire of \"g\" on `t` takes, stand too near across for a via \
                   each and not aligned for one via that both share: their vias can stand at \
                   most 90 nm apart across, and two vias need 520 nm, as their via1 cuts are 260 \
                   nm with 260 nm between them; and one via that both share needs their windows \
                   to overlap across by 230 nm, the width of its escapes on m1, and they overlap \
                   by 140 nm: put each row's gate straps on a track of its own, and join the two \
                   tracks' wires of \"g\" by the net's column";
    assert_eq!(said.matches(message).count(), 2, "{said}");
    for at in ["gates_offset.stk:19:38", "gates_offset.stk:19:56"] {
        assert!(said.contains(at), "{at} in\n{said}");
    }
}

pub fn run_gate_straps_apart_whose_matched_pads_the_lowering_cant_keep_apart_are_said() {
    // Spacers of 500 and 2000 nm stand the two straps 750 nm apart across,
    // under a wire on m3, past the 730 nm that two matched vias' pads on
    // the escapes' m1 need: the expansion gives each a via, a stack up to
    // m3. Their m2 pads, a matched device's too, 500 nm across with m2's
    // space of 280 nm, need 780 nm, which the expansion doesn't reckon, and
    // the lowering fails to prove them apart and says the two joins after
    // its own words.
    let spacers = [("MSA", 500), ("MSB", 2000)];
    let placed = gates_placed("gates_offset_m3", &spacers, true);
    let expanded = placed.expand();
    let failed = LoweredFixture::lower_expanded(placed, "gates_offset_m3.stk", expanded, true)
        .err()
        .expect("matched stacks 750 nm apart must be refused");
    let draw_inputs::Failure::Refused(words) = &failed.refusal.failure else {
        panic!(
            "expected Failure::Refused, got {:?}",
            failed.refusal.failure
        );
    };
    let head = "t.g/upper.g.gate.1.via (gates_offset_m3.stk:18:38) (m2, g) and \
                t.g/lower.g.gate.1.via (gates_offset_m3.stk:18:56) (m2, g) lack a proven \
                separation, as shapes of one net that the routing doesn't join on m2; no order \
                can keep them apart: every relation contradicts the differences:\n";
    assert!(words.starts_with(head), "{words}");
    let note = "\nOne of `upper`'s gate straps of \"g\" and one of `lower`'s gate straps of \
                \"g\", which the wire of \"g\" on `t` takes, stand too near across for a via \
                each, as the lowering can't keep their vias and escapes apart, and not aligned \
                for one via that both share: their vias can stand at most 750 nm apart across, \
                and one via that both share needs their windows to overlap across by 230 nm, \
                the width of its escapes on m1, and they don't overlap: put each row's gate \
                straps on a track of its own, and join the two tracks' wires of \"g\" by the \
                net's column.\nWhere the diagram writes them:\n";
    assert_eq!(words.matches(note).count(), 1, "{words}");
    // The same straps of devices that aren't matched, whose least pads the
    // lowering keeps 750 nm apart: a via each, drawn.
    let placed = gates_placed("gates_offset_m3", &spacers, false);
    let expanded = placed.expand();
    let lowered = LoweredFixture::lower_expanded(placed, "gates_offset_m3.stk", expanded, true)
        .unwrap_or_else(|e| panic!("refused:\n{}", e.refusal.failure.said()));
    let landings: BTreeSet<&str> = lowered
        .graph
        .accesses
        .iter()
        .map(|a| a.landing.as_str())
        .collect();
    assert_eq!(landings.len(), 2, "{landings:?}");
}

pub fn run_each_wire_whose_apart_joins_a_lowering_cant_keep_apart_is_said() {
    // gates_offset_m3.stk's matched gate straps 750 nm apart, on "g" and on
    // "h" in two frames: the failure leads with "g"'s pair and lists "h"'s
    // after it, whose separation the proof marks (`Lack.unseparated`), so
    // that each wire's two joins are said once, in the expansion's order.
    let placed = gates_placed(
        "gates_offset_twice",
        &[("MSA", 500), ("MSB", 2000), ("MSC", 500), ("MSD", 2000)],
        true,
    );
    let expanded = placed.expand();
    let failed = LoweredFixture::lower_expanded(placed, "gates_offset_twice.stk", expanded, true)
        .err()
        .expect("two wires' matched stacks 750 nm apart must be refused");
    let draw_inputs::Failure::Refused(words) = &failed.refusal.failure else {
        panic!(
            "expected Failure::Refused, got {:?}",
            failed.refusal.failure
        );
    };
    let head = "t.g/upper.g.gate.1.via (gates_offset_twice.stk:19:38) (m2, g) and \
                t.g/lower.g.gate.1.via (gates_offset_twice.stk:19:56) (m2, g) lack a proven \
                separation, as shapes of one net that the routing doesn't join on m2; no order \
                can keep them apart: every relation contradicts the differences:\n";
    assert!(words.starts_with(head), "{words}");
    let listed = "\n  t_h.h/upper_h.h.gate.1.via (gates_offset_twice.stk:31:40) (m2) and \
                  t_h.h/lower_h.h.gate.1.via (gates_offset_twice.stk:31:60) (m2)\n";
    assert!(words.contains(listed), "{words}");
    let note = |upper: &str, lower: &str, net: &str, track: &str| {
        format!(
            "One of `{upper}`'s gate straps of \"{net}\" and one of `{lower}`'s gate straps of \
             \"{net}\", which the wire of \"{net}\" on `{track}` takes, stand too near across \
             for a via each, as the lowering can't keep their vias and escapes apart, and not \
             aligned for one via that both share: their vias can stand at most 750 nm apart \
             across, and one via that both share needs their windows to overlap across by 230 \
             nm, the width of its escapes on m1, and they don't overlap: put each row's gate \
             straps on a track of its own, and join the two tracks' wires of \"{net}\" by the \
             net's column."
        )
    };
    let notes = format!(
        "\n{}\n{}\nWhere the diagram writes them:\n",
        note("upper", "lower", "g", "t"),
        note("upper_h", "lower_h", "h", "t_h")
    );
    assert_eq!(words.matches(&notes).count(), 1, "{words}");
    for (upper, lower, net, track) in [
        ("upper", "lower", "g", "t"),
        ("upper_h", "lower_h", "h", "t_h"),
    ] {
        assert_eq!(
            words.matches(&note(upper, lower, net, track)).count(),
            1,
            "{words}"
        );
    }
}

/// gates_offset.stk on a PDK, its straps marked as `marks` and `stated`
/// make them, `marked` of the upper and the lower as placed, two vias
/// needing `need`, the figure and why, and each sample of how far apart
/// its straps stand.
struct Case<'a> {
    pdk: &'a str,
    name: &'a str,
    marks: crate::Marks<'a>,
    stated: Vec<statements::Stated>,
    marked: (bool, bool),
    need: (i64, String),
    samples: Vec<(i64, Sample)>,
}

/// What gates_offset.stk's sample does, by the figures of what two vias
/// need that the test writes, and by what the lowering did before the
/// expansion counted a matched device's pad (measured over every 10 nm).
#[derive(Clone, Copy)]
enum Sample {
    /// The expansion refuses it at both joins.
    Refused,
    /// The expansion gives each join a via, and the lowering draws them.
    Drawn,
    /// The expansion gives each join a via; the lowering refuses it, on
    /// what no figure of the vias gives: the first via's pad and the other
    /// shape face each other across a gap under m1's space that nothing
    /// fills (gf180mcuD's unmatched straps 520 nm apart: the upper via's
    /// pad and the lower row's strap metal).
    Expanded(&'static str, &'static str),
}

/// Each sample from `from` to `to` nm, every 10 nm, doing `sample`.
fn every(from: i64, to: i64, sample: Sample) -> Vec<(i64, Sample)> {
    (from..=to)
        .step_by(10)
        .map(|offset| (offset, sample))
        .collect()
}

pub fn run_gate_straps_are_refused_by_what_their_own_vias_pads_need() {
    use crate::Marks;
    use Sample::{Drawn, Expanded, Refused};
    use statements::{NoMatchedEnclosures, Stated};
    // What two vias need, from the descriptors' figures, under a wire on
    // m2: the larger of the via1 cuts' size and space, and half of each
    // via's least pad on m1 and m1's space. A via's least pad is a matched
    // device's, the cut and the figure of m1 around it on every side, where
    // its own strap's contact is marked and the PDK gives that figure.
    // gf180mcuD: via1 260 nm with 260 nm between, the least pad 260 nm, a
    // matched one 260 + 2 x 120 = 500 nm, m1's space 230 nm. sky130A: the
    // least pad 150 + 2 x 55 = 260 nm, m1's space 140 nm, and a figure of
    // li around mcon alone, below m1.
    let matched = "a matched device's first via's, at least 500 nm across, 120 nm of m1 around \
                   its via1 cut on every side";
    let both = (
        730,
        format!("their pads on m1 are each {matched}, with 230 nm between them"),
    );
    let upper = (
        610,
        format!(
            "the upper join's pad on m1 is {matched}, and the lower join's at least 260 nm \
             across, with 230 nm between them"
        ),
    );
    let lower = (
        610,
        format!(
            "the upper join's pad on m1 is at least 260 nm across, and the lower join's \
             {matched}, with 230 nm between them"
        ),
    );
    let cuts = (
        520,
        "their via1 cuts are 260 nm with 260 nm between them".to_string(),
    );
    let sky = (
        400,
        "their pads on m1 are at least 260 nm across with 140 nm between them".to_string(),
    );
    let all = ["MG0", "MG1", "MG2", "MH0", "MH1"];
    // What the lowering refuses past the figures, by its first two shapes.
    let upper_via = "t.g/upper.g.gate.1.via";
    let lower_via = "t.g/lower.g.gate.1.via";
    let upper_pad = Expanded(upper_via, "metal.lower.g");
    // Two matched groups, MG1 (upper) with MH0 and MG0 (lower) with MH1,
    // which a statement of matched devices' least enclosures names whole.
    let groups: &[&[&str]] = &[&["MG1", "MH0"], &["MG0", "MH1"]];
    let waived = |devices: &[&str]| {
        vec![Stated::NoMatchedEnclosures(NoMatchedEnclosures {
            devices: devices.iter().map(|d| d.to_string()).collect(),
            why: "a test's".into(),
        })]
    };
    // Each case: its PDK, its marks and statements, which of the upper and
    // the lower strap's contacts are marked as placed, what two vias need,
    // and its samples, by how far apart the two straps stand.
    let mut cases = vec![
        Case {
            pdk: "gf180mcuD",
            name: "both marked",
            marks: Marks::Critical(&all),
            stated: vec![],
            marked: (true, true),
            need: both.clone(),
            samples: [
                every(510, 720, Refused),
                vec![(730, Drawn), (740, Drawn), (1000, Drawn)],
            ]
            .concat(),
        },
        Case {
            pdk: "gf180mcuD",
            name: "the upper alone marked",
            marks: Marks::Critical(&["MG1"]),
            stated: vec![],
            marked: (true, false),
            need: upper.clone(),
            samples: [
                every(510, 600, Refused),
                every(610, 640, upper_pad),
                vec![(650, Drawn), (660, Drawn)],
            ]
            .concat(),
        },
        Case {
            pdk: "gf180mcuD",
            name: "the lower alone marked",
            marks: Marks::Critical(&["MG0"]),
            stated: vec![],
            marked: (false, true),
            need: lower.clone(),
            samples: [every(510, 600, Refused), vec![(610, Drawn), (620, Drawn)]].concat(),
        },
        Case {
            pdk: "gf180mcuD",
            name: "neither marked",
            marks: Marks::None,
            stated: vec![],
            marked: (false, false),
            need: cuts.clone(),
            samples: vec![(510, Refused), (520, upper_pad), (530, Drawn), (540, Drawn)],
        },
        Case {
            pdk: "gf180mcuD",
            name: "both of matched groups",
            marks: Marks::Groups(groups),
            stated: vec![],
            marked: (true, true),
            need: both.clone(),
            samples: [every(520, 720, Refused), vec![(730, Drawn)]].concat(),
        },
        Case {
            pdk: "gf180mcuD",
            name: "the lower's group waived",
            marks: Marks::Groups(groups),
            stated: waived(&["MG0", "MH1"]),
            marked: (true, false),
            need: upper.clone(),
            samples: [
                every(520, 600, Refused),
                every(610, 640, upper_pad),
                vec![(650, Drawn)],
            ]
            .concat(),
        },
        Case {
            pdk: "gf180mcuD",
            name: "the upper's group waived",
            marks: Marks::Groups(groups),
            stated: waived(&["MG1", "MH0"]),
            marked: (false, true),
            need: lower.clone(),
            samples: [every(520, 600, Refused), vec![(610, Drawn)]].concat(),
        },
        Case {
            pdk: "gf180mcuD",
            name: "every group waived",
            marks: Marks::Groups(groups),
            stated: waived(&[]),
            marked: (false, false),
            need: cuts.clone(),
            samples: vec![(510, Refused), (520, upper_pad), (530, Drawn)],
        },
    ];
    for (name, marks, stated, marked, refused) in [
        (
            "both marked",
            Marks::Critical(&all),
            vec![],
            (true, true),
            None,
        ),
        (
            "the upper alone marked",
            Marks::Critical(&["MG1"]),
            vec![],
            (true, false),
            Some("native.upper.g.gate.1"),
        ),
        (
            "the lower alone marked",
            Marks::Critical(&["MG0"]),
            vec![],
            (false, true),
            Some("metal.upper.g"),
        ),
        ("neither marked", Marks::None, vec![], (false, false), None),
        (
            "the lower's group waived",
            Marks::Groups(groups),
            waived(&["MG0", "MH1"]),
            (true, false),
            Some("metal.upper.g"),
        ),
        (
            "every group waived",
            Marks::Groups(groups),
            waived(&[]),
            (false, false),
            None,
        ),
    ] {
        // sky130A's one marked strap's vias draw from 420 nm: at 400 and
        // 410 nm the lower via's pad faces the upper row's strap metal,
        // which no figure of the vias gives.
        let samples = match refused {
            None => vec![(390, Refused), (400, Drawn), (410, Drawn), (720, Drawn)],
            Some(other) => [
                vec![(390, Refused)],
                every(400, 410, Expanded(lower_via, other)),
                vec![(420, Drawn), (720, Drawn)],
            ]
            .concat(),
        };
        cases.push(Case {
            pdk: "sky130A",
            name,
            marks,
            stated,
            marked,
            need: sky.clone(),
            samples,
        });
    }
    for Case {
        pdk,
        name,
        marks,
        stated,
        marked,
        need: (need, why),
        samples,
    } in &cases
    {
        for (offset, sample) in samples {
            let what = format!("{pdk}, {name}, {offset} nm apart");
            let desc = rows_cases::descriptor(pdk);
            let spacers = [("MSA", 500), ("MSB", 500 + 2 * offset)];
            let package = crate::gates_block_marked(desc.clone(), &spacers, marks);
            let placed = PlacedFixture::place_stated(
                "gates_offset",
                pdk,
                &desc,
                &package,
                Vec::new(),
                testdata_path("gates_offset"),
                stated,
            );
            // The two straps as placed: one escape wide, `offset` apart,
            // marked as the case says.
            let strap = |name: &str| {
                let rows = placed.rows.rows.as_option().expect("the rows");
                let contact = (rows.rows.iter())
                    .flat_map(|r| &r.contacts)
                    .find(|c| c.name == name)
                    .unwrap_or_else(|| panic!("{what}: no {name}"));
                let rect =
                    cell_tree::rect(contact.shape.as_option().expect("a shape").rect.as_option());
                (rect, contact.matched)
            };
            let (u, u_marked) = strap("upper.g.gate.1");
            let (l, l_marked) = strap("lower.g.gate.1");
            assert_eq!((u_marked, l_marked), *marked, "{what}");
            assert_eq!((l.x0 - u.x0, l.x1 - u.x1), (*offset, *offset), "{what}");
            let ran = placed.expand_raw();
            let said = said_by(&ran);
            match sample {
                Refused => {
                    assert!(!ran.status.success(), "{what}: {said}");
                    let message = format!(
                        "one of `upper`'s gate straps of \"g\" and one of `lower`'s gate \
                         straps of \"g\", which the wire of \"g\" on `t` takes, stand too near \
                         across for a via each and not aligned for one via that both share: \
                         their vias can stand at most {offset} nm apart across, and two vias \
                         need {need} nm, as {why}; and one via that both share needs their \
                         windows to overlap across by {escape} nm, the width of its escapes on \
                         m1, and they don't overlap: put each row's gate straps on a track of \
                         its own, and join the two tracks' wires of \"g\" by the net's column",
                        escape = u.x1 - u.x0,
                    );
                    assert_eq!(said.matches(&message).count(), 2, "{what}: {said}");
                    for at in ["gates_offset.stk:19:38", "gates_offset.stk:19:56"] {
                        assert!(said.contains(at), "{what}: {at} in\n{said}");
                    }
                }
                Drawn | Expanded(..) => {
                    assert!(ran.status.success(), "{what}: {said}");
                    let expanded = placed.expand();
                    assert_eq!(expanded.apart.len(), 1, "{what}");
                    let lowered =
                        LoweredFixture::lower_expanded(placed, "gates_offset.stk", expanded, true);
                    match (sample, lowered) {
                        (Drawn, Ok(lowered)) => {
                            let landings: BTreeSet<&str> = lowered
                                .graph
                                .accesses
                                .iter()
                                .map(|a| a.landing.as_str())
                                .collect();
                            assert_eq!(landings.len(), 2, "{what}: {landings:?}");
                        }
                        (Expanded(via, other), Err(e)) => {
                            let words = e.refusal.failure.said();
                            let head = words.lines().next().unwrap_or_default();
                            assert!(
                                head.starts_with(&format!("{via} (")),
                                "{what}: the lowering's first shape is {via}:\n{words}"
                            );
                            for part in [
                                format!("(m1, g) and {other} ("),
                                "which the proof takes as one conductor, face each other"
                                    .to_string(),
                                "and nothing fills the gap".to_string(),
                            ] {
                                assert!(head.contains(&part), "{what}: {part:?} in\n{words}");
                            }
                        }
                        (Drawn, Err(e)) => panic!("{what}: refused:\n{}", e.refusal.failure.said()),
                        (_, Ok(_)) => panic!("{what}: drawn, which the lowering refused before"),
                        (Refused, _) => unreachable!(),
                    }
                }
            }
        }
    }
}

pub fn run_a_wire_that_shares_one_via_and_takes_another_gets_no_word_of_a_track_each() {
    // MG1 over MG0, which share MG1's via, and MG2 1820 nm left of MG0 in
    // its row, with a via of its own: MG1's via serves both rows, so it
    // and MG2's both serve the lower row, and no record says a track for
    // each row of them.
    let spacers = [("MSA", 280), ("MSH", 500), ("MSJ", 280)];
    let refused = |name: &str| -> String {
        let placed = gates_placed(name, &spacers, false);
        let expanded = placed.expand();
        assert!(expanded.apart.is_empty(), "{name}: {:?}", expanded.apart);
        let failed = LoweredFixture::lower_expanded(placed, &format!("{name}.stk"), expanded, true)
            .err()
            .unwrap_or_else(|| panic!("{name}: the two vias' arrays must be refused"));
        let draw_inputs::Failure::Refused(words) = &failed.refusal.failure else {
            panic!(
                "expected Failure::Refused, got {:?}",
                failed.refusal.failure
            );
        };
        words.clone()
    };
    // "g" 2000 nm wide: the two vias' arrays, which the lowering can't
    // keep apart on via2, under the m3 wire; it says its own words alone.
    let lack = "lack a proven separation of 0.36 um, as cuts of an array, as shapes of one net \
                that the routing doesn't join on via2;";
    let words = refused("gates_shared_and_apart_wide");
    assert!(
        words.starts_with("t.g/upper.g.gate.1.via (")
            && words.contains(") (via2, g) and t.g/lower.g.gate.1.via (")
            && words.contains(lack),
        "{words}"
    );
    assert!(!words.contains("on a track of its own"), "{words}");
    // A track for each row, joined by a column, leaves the lower row's two
    // vias as near on its track, where they fail alike: the remedy of two
    // rows' joins isn't theirs.
    let words = refused("gates_shared_and_apart_split");
    assert!(
        words.starts_with("tn.g/lower.g.gate.1.via (")
            && words.contains(") (via2, g) and tn.g/lower.g.gate.2.via (")
            && words.contains(lack),
        "{words}"
    );
    // At the net's own width, single cuts: the same three joins draw, MG0
    // on MG1's via and MG2 on its own.
    let placed = gates_placed("gates_shared_and_apart", &spacers, false);
    let expanded = placed.expand();
    assert!(expanded.apart.is_empty(), "{:?}", expanded.apart);
    let lowered =
        LoweredFixture::lower_expanded(placed, "gates_shared_and_apart.stk", expanded, true)
            .unwrap_or_else(|e| panic!("refused:\n{}", e.refusal.failure.said()));
    let landings: Vec<&str> = lowered
        .graph
        .accesses
        .iter()
        .map(|a| a.landing.as_str())
        .collect();
    assert_eq!(
        landings,
        [
            "t.g/upper.g.gate.1.via",
            "t.g/lower.g.gate.1.via",
            "t.g/upper.g.gate.1.via",
        ],
        "MG1's via, MG2's, and MG1's again for MG0"
    );
}

pub fn run_a_shared_vias_two_cuts_that_a_track_each_parts_get_no_word_either() {
    // sky130A: MG1, which asks two cuts side by side, over MG0, which shares
    // its via, and MG2 1840 nm beside MG0 with a via of its own, under one
    // m5 wire. The shared via carries MG1's two cuts beside MG2's via, which
    // the lowering refuses. No record says a track for each row of them, as
    // of any pair one of whose vias a third join shares: the expansion
    // doesn't know whether that parts the two.
    let spacers = [("MSA", 280), ("MSH", 1000), ("MSJ", 780)];
    let placed = gates_placed_on("sky130A", "gates_shared_two_cuts", &spacers, false);
    let expanded = placed.expand();
    assert!(expanded.apart.is_empty(), "{:?}", expanded.apart);
    let failed =
        LoweredFixture::lower_expanded(placed, "gates_shared_two_cuts.stk", expanded, true)
            .err()
            .expect("the shared via's two cuts beside the other via must be refused");
    let draw_inputs::Failure::Refused(words) = &failed.refusal.failure else {
        panic!(
            "expected Failure::Refused, got {:?}",
            failed.refusal.failure
        );
    };
    assert!(
        words.contains("t.g/upper.g.gate.1.via (") && words.contains("t.g/lower.g.gate.1.via ("),
        "{words}"
    );
    assert!(!words.contains("on a track of its own"), "{words}");
    // Here a track for each row does part them, both on m5 as before,
    // joined by an m4 column: MG1's two cuts stand on its own track, and
    // the lower row's two vias, single cuts, draw side by side. In
    // gates_shared_and_apart_split.stk it doesn't.
    let placed = gates_placed_on("sky130A", "gates_shared_two_cuts_split", &spacers, false);
    let expanded = placed.expand();
    assert!(expanded.apart.is_empty(), "{:?}", expanded.apart);
    let lowered =
        LoweredFixture::lower_expanded(placed, "gates_shared_two_cuts_split.stk", expanded, true)
            .unwrap_or_else(|e| panic!("refused:\n{}", e.refusal.failure.said()));
    let landings: Vec<&str> = lowered
        .graph
        .accesses
        .iter()
        .map(|a| a.landing.as_str())
        .collect();
    assert_eq!(
        landings,
        [
            "tp.g/upper.g.gate.1.via",
            "tn.g/lower.g.gate.1.via",
            "tn.g/lower.g.gate.2.via",
        ]
    );
}
