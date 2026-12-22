// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The keep-off of a placed block's matched gates, from the rows' records
//! (placed.proto's `Rows.matched_groups` and `Rows.placed_channels`), on
//! hand-built requests (decisions/routing.md, "The lowering keeps other
//! nets' routing off a placed block's matched gates, ..."): the layout's
//! own gates recognised less the placed channels; a record's group held by
//! default and waived whole by its members' paths; its share before the
//! routing by MP.10's layers, in the layout's names, of what moves with
//! its gates; no budget for a group that falls short before the routing;
//! a placed block's gates held on every metal, as a leaf's; the pin's
//! double count; the same metal by
//! paths; overlaps with what is drawn before the routing, invariant and
//! movable; and the drawing's check of each held member against MP.10's
//! 1 % or its inherited union.
//!
//! The fixture: a layout of no MOSFETs of its own, whose row of cells
//! `cells` places XC, its box 0 to 4 um across and 0 to 3 um up, on
//! sky130A, over which the routing may stand on `m1` to `m5`, XC's fill
//! giving way to it. XC's group XC/M1+M2 asks for no unrelated
//! conductors and the same metal; M1's gate is 1 to 1.5 um across, M2's
//! 2.5 to 3 um, both 1 to 2 um up, each 500,000 nm², so that MP.10's 1 %
//! of each is 5,000 nm², 5 nm across a gate's height.

use lowered_rows::{Contact, Kind, Object, Role, Row as PlacedRow};
use placed::{MatchedGroup, MatchedMember, PlacedChannels};

use super::*;

const M1: Rect = Rect {
    x0: 1000,
    y0: 1000,
    x1: 1500,
    y1: 2000,
};
const M2: Rect = Rect {
    x0: 2500,
    y0: 1000,
    x1: 3000,
    y1: 2000,
};
const BOX: Rect = Rect {
    x0: 0,
    y0: 0,
    x1: 4000,
    y1: 3000,
};

/// XC's group's record: M1 and M2 at `channels`, their nets in the
/// layout's names (XC's drains its own, by their paths; its gate, source
/// and body joined to the layout's g, s and vss).
fn record_at(channels: [Rect; 2], nc: bool, eq: bool) -> MatchedGroup {
    let member = |m: &str, d: &str, c: Rect| MatchedMember {
        member: format!("XC/{m}"),
        nets: vec![d.into(), "g".into(), "s".into(), "vss".into()],
        instance: "XC".into(),
        row: "cells".into(),
        channels: vec![c],
    };
    MatchedGroup {
        group: "XC/M1+M2".into(),
        members: vec!["XC/M1".into(), "XC/M2".into()],
        no_unrelated_conductors: nc,
        equal_metal_coverage: eq,
        held: vec![
            member("M1", "XC/d1", channels[0]),
            member("M2", "XC/d2", channels[1]),
        ],
    }
}

fn record(nc: bool, eq: bool) -> MatchedGroup {
    record_at([M1, M2], nc, eq)
}

/// XC's fingers, each a channel, its gate's poly and its source's and
/// drain's diffusion, in the layout's names.
fn xc_shapes(channels: [Rect; 2]) -> Vec<Shape> {
    finger(channels[0], "XC/d1")
        .into_iter()
        .chain(finger(channels[1], "XC/d2"))
        .map(|s| {
            if s.net == "s" || s.net == "g" || s.net.starts_with("XC/") || s.net.is_empty() {
                s
            } else {
                Shape::new(&s.layer, s.rect, &format!("XC/{}", s.net))
            }
        })
        .collect()
}

/// The native rows of the fixture's row of cells: its row, with `pins` as
/// its contacts, and the records `groups` with XC's placed channels.
fn cell_rows(pins: &[Shape], groups: Vec<MatchedGroup>, channels: Vec<Rect>) -> Rows {
    let contacts = pins
        .iter()
        .enumerate()
        .map(|(k, p)| Contact {
            name: format!("cells.XC.p{k}"),
            shape: p.clone(),
            region: p.rect,
            kind: Kind::Terminal,
            up: None,
            matched: false,
            upright: false,
            no_cuts: Vec::new(),
            checked_site: None,
            continuable: None,
        })
        .collect();
    Rows {
        rows: vec![PlacedRow {
            name: "cells".into(),
            offset: 0,
            envelope: BOX,
            frame: String::new(),
            rail: None,
            contacts,
            clearance: 0,
            markers: Vec::new(),
        }],
        frames: Vec::new(),
        pins: Ordered::new(),
        objects: Ordered::new(),
        anchors: Ordered::new(),
        owners: Ordered::new(),
        edges: Ordered::new(),
        reaches: Vec::new(),
        stepped: Vec::new(),
        least: Vec::new(),
        beyond: Vec::new(),
        marker_bounds: Vec::new(),
        viewed: Ordered::default(),
        stated: Vec::new(),
        frame_gaps: Vec::new(),
        align: None,
        shapes: Vec::new(),
        matched_groups: groups,
        placed_channels: vec![PlacedChannels {
            instance: "XC".into(),
            row: "cells".into(),
            channels,
        }],
        fingers: Vec::new(),
    }
}

/// The fixture's request on `pdk`: the row of cells `cells` placing XC,
/// its bound `row.cells` at XC's box, the records `groups`, the pins
/// `pins`, and XC's fingers and `extra` drawn before the routing.
fn placed_request(
    pdk: &str,
    groups: Vec<MatchedGroup>,
    pins: &[Shape],
    extra: &[Shape],
) -> Request {
    let mut req = request(&first(pdk));
    req.circuit.module = Module {
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ["g", "s", "vss", "x"].map(String::from).to_vec(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    req.graph = Graph::default();
    req.stated.clear();
    req.pins = Ordered::new();
    req.placed.frozen = false;
    let mut objects = Ordered::new();
    objects.insert(
        "row.cells".to_string(),
        Object {
            rect: BOX,
            layers: Vec::new(),
            spaces: Ordered::new(),
            row: "cells".into(),
            role: Some(Role::Bound),
            net: String::new(),
            no_layers: false,
            crosses: Vec::new(),
            net_spaces: Ordered::new(),
        },
    );
    req.objects = Some(objects);
    let channels: Vec<Rect> = groups
        .iter()
        .flat_map(|g| &g.held)
        .flat_map(|m| m.channels.clone())
        .collect();
    let channels = if channels.is_empty() {
        vec![M1, M2]
    } else {
        channels
    };
    req.placed.native_rows = Some(cell_rows(pins, groups, channels.clone()));
    let mut shapes = xc_shapes([channels[0], channels[1]]);
    shapes.extend(pins.iter().cloned());
    shapes.extend(extra.iter().cloned());
    req.placed.shapes = shapes;
    req
}

/// `kept_off` of the fixture's request: every shape drawn before the
/// routing moving with the row `cells`, but those that `others` gives to
/// another row, each at 0.
fn kept_placed(
    req: &Request,
    c: &mut Constraints<metric::Native>,
    footprints: &[Footprint],
    others: &[(Shape, &str)],
) -> Result<KeptOff, Error> {
    let (rows, rows_at) = moving_rows(req, others);
    kept_with(
        req,
        c,
        footprints,
        &req.placed.shapes,
        &rows,
        &Ordered::new(),
        &rows_at,
        None,
    )
}

/// Each of `req`'s shapes drawn before the routing by its row's variable:
/// `$row.cells`, or of `others` its own, each row at 0.
fn moving_rows(
    req: &Request,
    others: &[(Shape, &str)],
) -> (Ordered<Shape, String>, Ordered<String, i64>) {
    let mut rows = Ordered::new();
    let mut rows_at = Ordered::new();
    rows_at.insert("$row.cells".to_string(), 0);
    for s in &req.placed.shapes {
        let row = others
            .iter()
            .find(|(o, _)| o == s)
            .map_or("cells", |(_, r)| *r);
        rows.insert(s.clone(), format!("$row.{row}"));
        rows_at.insert(format!("$row.{row}"), 0);
    }
    (rows, rows_at)
}

/// A column of `net` on `layer`, 200 nm wide about `p.x`, across the gates'
/// band from 0.5 to 2.5 um up.
fn column(layer: &str, net: &str) -> Footprint {
    let mut f = footprint(
        "col",
        layer,
        [Expr::new("p.x", -100), Expr::new("p.x", 100)],
        [fixed(500), fixed(2500)],
    );
    f.net = net.into();
    f
}

/// A shape fixed at `rect`, as a footprint of `owner` on `layer` of `net`.
fn fixed_at(owner: &str, layer: &str, net: &str, rect: Rect) -> Footprint {
    let mut f = footprint(
        owner,
        layer,
        [fixed(rect.x0), fixed(rect.x1)],
        [fixed(rect.y0), fixed(rect.y1)],
    );
    f.net = net.into();
    f
}

/// Constraints on sky130A's 5 nm grid, with the rows where the request
/// places them, each pinned at 0, as a drawing's are.
fn pinned() -> Constraints<metric::Native> {
    Constraints::new(5, &[("$row.cells", 0), ("$row.upper", 0)], metric::Native)
}

/// Whether the keep-off's choices and the solve hold: no choice's every
/// option ruled out, and a point found.
fn holds_all(kept: &KeptOff, c: &mut Constraints<metric::Native>) -> bool {
    kept.ruled_out.is_none() && c.solve().is_ok()
}

fn waiver(members: &[&str]) -> Stated {
    Stated::AllowUnrelatedConductors(statements::AllowUnrelatedConductors {
        members: members.iter().map(|m| m.to_string()).collect(),
        why: "the parent's strap crosses".into(),
    })
}

fn same_metal(
    members: &[&str],
    coverage: Coverage,
) -> graph_rust_proto::ledare::routing::SameMetal {
    let text = members.join(", ");
    graph_rust_proto::ledare::routing::SameMetal {
        name: format!("same_metal({text})"),
        members: members.iter().map(|m| m.to_string()).collect(),
        coverage: coverage.into(),
        ..Default::default()
    }
}

#[test]
fn the_layouts_own_gates_are_recognised_less_the_placed_channels() {
    // The layout's own pair MA+MB, beside XC, and XC's M1, whose gate,
    // source and drain the layout joins to MA's g, s and a: by its nets
    // alone it is a finger of MA's.
    let mut req = placed_request("sky130A", vec![record(true, true)], &[], &[]);
    req.circuit.module = Module {
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices: vec![
                mosfet("MA", "a", "g", "s", "vss"),
                mosfet("MB", "b", "g", "s", "vss"),
            ],
            intents: vec![group(&["MA", "MB"], &[NC])],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let own = [
        Rect::new(5000, 1000, 5500, 2000),
        Rect::new(6500, 1000, 7000, 2000),
    ];
    let mut shapes: Vec<Shape> = finger(M1, "a")
        .into_iter()
        .chain(finger(M2, "XC/d2"))
        .collect();
    shapes.extend(finger(own[0], "a"));
    shapes.extend(finger(own[1], "b"));
    req.placed.shapes = shapes.clone();
    let mut c = pinned();
    let kept = kept_placed(&req, &mut c, &[], &[]).unwrap();
    let ma = kept.held.iter().find(|h| h.member == "MA").unwrap();
    // MA's own finger alone, not XC/M1's channel, which the rows recorded.
    assert_eq!(
        ma.gates.iter().map(|g| g.channel).collect::<Vec<_>>(),
        vec![own[0]]
    );
    assert_eq!(own_shapes(&req, &shapes).len(), shapes.len() - 2);
    // A layout that places no block has no placed channels: nothing is
    // left out.
    let mut leaf = req.clone();
    leaf.placed.native_rows = None;
    assert_eq!(own_shapes(&leaf, &shapes), shapes);
    // Of an own statement of the same metal, MA would have two fingers.
    let mut stated = req.clone();
    stated.circuit.module = Module {
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices: vec![
                mosfet("MA", "a", "g", "s", "vss"),
                mosfet("MB", "b", "g", "s", "vss"),
            ],
            intents: vec![group(&["MA", "MB"], &[EQ])],
            ..Default::default()
        }))),
        ..Default::default()
    };
    stated
        .graph
        .same_metals
        .push(same_metal(&["MA", "MB"], Coverage::NONE));
    let mut c = pinned();
    let kept = kept_placed(&stated, &mut c, &[], &[]).unwrap();
    assert_eq!(
        kept.gates
            .iter()
            .filter(|g| g.member == "MA")
            .map(|g| g.channel)
            .collect::<Vec<_>>(),
        vec![own[0]]
    );
}

#[test]
fn a_placed_group_is_held_by_default_and_waived_whole_by_its_members_paths() {
    let req = placed_request("sky130A", vec![record(true, false)], &[], &[]);
    let IntentGroups {
        groups,
        own,
        placed,
    } = intent_groups(&req);
    assert_eq!(
        groups,
        vec![(
            "no unrelated conductors over XC/M1+M2".to_string(),
            vec!["XC/M1".to_string(), "XC/M2".to_string()]
        )]
    );
    // Its members' own nets in the layout's names, as the record gives
    // them.
    assert_eq!(
        own.get("XC/M1"),
        Some(&BTreeSet::from(
            ["XC/d1", "g", "s", "vss"].map(String::from)
        ))
    );
    assert_eq!(placed.len(), 1);
    // A group that asks for no unrelated conductors only where its record
    // says so.
    let unasked = placed_request("sky130A", vec![record(false, true)], &[], &[]);
    assert!(intent_groups(&unasked).groups.is_empty());
    // Waived by its members' paths, whole, in any order.
    let mut waived = req.clone();
    waived.stated.push(waiver(&["XC/M2", "XC/M1"]));
    assert!(intent_groups(&waived).groups.is_empty());
    let mut c = pinned();
    let kept = kept_placed(&waived, &mut c, &[column("m3", "x")], &[]).unwrap();
    assert!(kept.held.is_empty() && kept.gates.is_empty());
}

#[test]
fn a_waiver_by_paths_that_isnt_a_whole_recorded_group_is_refused() {
    for (members, asks, words) in [
        (
            &["XC/M1"][..],
            true,
            "its devices aren't all the members of one matched group of a block that the rows \
             of cells place that asks for no unrelated conductors (those that do: XC/M1+M2)",
        ),
        (&["XC/M1", "XC/M2"][..], false, "(those that do: none)"),
        (
            &["XC/M1", "M2"][..],
            true,
            "names M2 by their names and XC/M1 by their paths",
        ),
    ] {
        let mut req = placed_request("sky130A", vec![record(asks, true)], &[], &[]);
        req.stated.push(waiver(members));
        let mut c = pinned();
        let text = refused_text(kept_placed(&req, &mut c, &[], &[]));
        assert!(text.contains(words), "{members:?}: {text}");
    }
}

#[test]
fn the_share_before_the_routing_counts_mp10s_layers_of_other_nets_in_the_layouts_names() {
    // Over M1's gate: another net's m1 (1,000 nm²) and tap (1,000 nm²),
    // counted; its own gate's poly, its own drain's diffusion and the
    // channel's own diffusion, of no net, not.
    let extra = [
        Shape::new("m1", Rect::new(1000, 1000, 1010, 1100), "XC/x"),
        Shape::new("tap", Rect::new(1100, 1000, 1110, 1100), "vdd"),
        Shape::new("poly", Rect::new(1200, 1000, 1300, 1100), "g"),
        Shape::new("diff", Rect::new(1300, 1000, 1400, 1100), "XC/d1"),
        Shape::new("diff", Rect::new(1400, 1000, 1450, 1100), ""),
        // Over M2: M1's drain, unrelated to M2.
        Shape::new("m2", Rect::new(2500, 1000, 2510, 1100), "XC/d1"),
    ];
    let req = placed_request("sky130A", vec![record(true, false)], &[], &extra);
    let mut c = pinned();
    let kept = kept_placed(&req, &mut c, &[], &[]).unwrap();
    let fixed: Vec<(String, BigInt)> = kept
        .held
        .iter()
        .map(|h| (h.member.clone(), h.fixed.clone()))
        .collect();
    assert_eq!(
        fixed,
        vec![
            ("XC/M1".to_string(), BigInt::from(2000)),
            ("XC/M2".to_string(), BigInt::from(1000)),
        ]
    );
}

#[test]
fn a_placed_group_short_before_the_routing_gets_no_budget_for_any_member() {
    // A column on m3, over XC, fixed 5 nm into M1's gate from
    // its left: 5,000 nm², the whole of M1's 1 %. XC's own metal of
    // another net covers M2 by `m2_share` nm² before the routing.
    for (m2_share, legal) in [(0, true), (2000, true), (5000, true), (10_000, false)] {
        let extra = [Shape::new(
            "m1",
            Rect::new(2500, 1000, 2500 + m2_share / 1000, 2000),
            "XC/x",
        )];
        let extra: &[Shape] = if m2_share == 0 { &[] } else { &extra };
        let req = placed_request("sky130A", vec![record(true, false)], &[], extra);
        let mut c = pinned();
        between(&mut c, "p.x", 905, 905);
        let kept = kept_placed(&req, &mut c, &[column("m3", "x")], &[]).unwrap();
        // M2 over 1 % falls the group short: M1 may then take nothing.
        assert_eq!(holds_all(&kept, &mut c), legal, "M2's {m2_share} nm²");
        let ceilings: Vec<Ceiling> = kept.held.iter().map(|h| h.ceiling).collect();
        let short = m2_share > 5000;
        assert_eq!(
            ceilings,
            vec![
                if short {
                    Ceiling::Inherited
                } else {
                    Ceiling::OnePercent
                };
                2
            ]
        );
    }
}

#[test]
fn a_placed_blocks_gate_is_held_on_every_metal_as_a_leafs() {
    // A column fixed over M1's gate, on each metal, on both PDKs: the
    // routing may stand over XC on m1 to m5, whose fill gives way to it, so
    // the keep-off holds the gate there as a leaf's, on every layer
    // (decisions/routing.md, "The lowering keeps other nets' routing off a
    // placed block's matched gates, ..."). Of a via's two pads over it, on
    // m2 and m3, the first is a conflict, where the m3 pad alone was while
    // the block's fill held the routing off m2.
    for pdk in ["sky130A", "gf180mcuD"] {
        for layer in ["m1", "m2", "m3", "m4"] {
            let req = placed_request(pdk, vec![record(true, true)], &[], &[]);
            let mut c = pinned();
            between(&mut c, "p.x", 1250, 1250);
            let kept = kept_placed(&req, &mut c, &[column(layer, "x")], &[]).unwrap();
            assert!(!holds_all(&kept, &mut c), "{pdk} {layer}");
        }
    }
    let req = placed_request("sky130A", vec![record(true, true)], &[], &[]);
    let pad = Rect::new(1200, 1400, 1300, 1600);
    let mut c = pinned();
    let kept = kept_placed(
        &req,
        &mut c,
        &[
            fixed_at("via.v", "m2", "x", pad),
            fixed_at("via.v", "m3", "x", pad),
        ],
        &[],
    )
    .unwrap();
    let conflict = kept.ruled_out.expect("the pads over M1's gate");
    assert!(
        conflict
            .rows
            .iter()
            .any(|r| r.reason.contains("via.v (m2, x)")),
        "{:?}",
        conflict.rows
    );
}

#[test]
fn a_pin_counts_twice_over_a_held_gate() {
    // XC's pin on m3, of a net unrelated to M1, covers 5,000 nm² of M1's
    // gate, its 1 %: the share before the routing. A pad of the pin's net
    // on it covers the same, a crossing that the keep-off counts as well,
    // though the union is still 1 %, which MP.10 passes: conservative.
    let pin = Shape::new("m3", Rect::new(995, 500, 1005, 2500), "XC/p");
    let req = placed_request(
        "sky130A",
        vec![record(true, false)],
        std::slice::from_ref(&pin),
        &[],
    );
    let mut c = pinned();
    let pad = fixed_at("pad", "m3", "XC/p", pin.rect);
    let kept = kept_placed(&req, &mut c, &[pad], &[]).unwrap();
    assert_eq!(kept.held[0].fixed, BigInt::from(5000));
    assert!(!holds_all(&kept, &mut c));
    // Where the drawing would stand it, the union is the pin's alone.
    let drawn = [("pad".to_string(), pin.clone())];
    check_held(&kept.held, &drawn, &req.placed.shapes).unwrap();
}

#[test]
fn moves_tell_an_invariant_overlap_from_a_movable_one() {
    let gate_at = moving_gate("XC/M1", &M1, Some("$row.cells"), None, &Ordered::new());
    let shape = Shape::new("m1", M1, "x");
    let mut rows = Ordered::new();
    let mut tops = Ordered::new();
    let none = Ordered::new();
    fn moves<'m>(
        rows: &'m Ordered<Shape, String>,
        tops: &'m Ordered<Shape, String>,
        frames: &'m Ordered<Shape, String>,
    ) -> Moves<'m> {
        Moves { rows, tops, frames }
    }
    // Fixed: movable, against a gate that moves with its row.
    assert!(!moves(&rows, &tops, &none).invariant(&shape, &gate_at));
    rows.insert(shape.clone(), "$row.cells".to_string());
    assert!(moves(&rows, &tops, &none).invariant(&shape, &gate_at));
    // A guard ring's piece, whose top stands by the next row.
    tops.insert(shape.clone(), "$row.upper".to_string());
    assert!(!moves(&rows, &tops, &none).invariant(&shape, &gate_at));
    let mut other = Ordered::new();
    other.insert(shape.clone(), "$row.upper".to_string());
    assert!(!moves(&other, &none, &none).invariant(&shape, &gate_at));
    // Both fixed: invariant.
    let fixed_gate = moving_gate("M1", &M1, None, None, &Ordered::new());
    assert!(moves(&none, &none, &none).invariant(&shape, &fixed_gate));
}

#[test]
fn only_overlaps_that_move_with_the_gates_count_before_the_routing() {
    // Another net's m1 over 2,000 nm² of M1's gate, in the row `cells`,
    // counted; the same in another row, which the solve may move off.
    let over = Shape::new("m1", Rect::new(1000, 1000, 1002, 2000), "x");
    for (row, fixed) in [("cells", 2000), ("upper", 0)] {
        let req = placed_request(
            "sky130A",
            vec![record(true, true)],
            &[],
            std::slice::from_ref(&over),
        );
        let mut c = pinned();
        let kept = kept_placed(&req, &mut c, &[], &[(over.clone(), row)]).unwrap();
        assert_eq!(kept.held[0].fixed, BigInt::from(fixed), "{row}");
    }
}

#[test]
fn same_metal_by_paths_holds_a_recorded_groups_gates_whole() {
    // Its gates are the record's, for a column over them on m3.
    let mut req = placed_request("sky130A", vec![record(false, true)], &[], &[]);
    req.graph
        .same_metals
        .push(same_metal(&["XC/M1", "XC/M2"], Coverage::NONE));
    let mut c = pinned();
    between(&mut c, "p.x", 1250, 1250);
    let kept = kept_placed(&req, &mut c, &[column("m3", "x")], &[]).unwrap();
    assert_eq!(
        kept.gates.iter().map(|g| g.channel).collect::<Vec<_>>(),
        vec![M1, M2]
    );
    // A conflict over them names the row of cells' bound and the
    // statement, which a client places, and where the gate stands.
    let conflict = kept.ruled_out.expect("the column over M1's gate");
    let named: BTreeSet<&str> = conflict
        .rows
        .iter()
        .flat_map(|r| &r.names)
        .map(String::as_str)
        .collect();
    assert!(named.contains("row.cells") && named.contains("same_metal(XC/M1, XC/M2)"));
    assert!(conflict.rows.iter().any(|r| {
        r.reason
            .contains("XC/M1's gate at x = 1 to 1.5 um, in XC of row.cells")
    }));
    // Refused: a group that doesn't ask for the same metal, part of one,
    // and paths with names.
    for (members, asks, words) in [
        (
            &["XC/M1", "XC/M2"][..],
            false,
            "doesn't ask for the same metal",
        ),
        (
            &["XC/M1", "XC/M3"][..],
            true,
            "XC/M3 is not a MOSFET of a block",
        ),
        (
            &["XC/M1", "M2"][..],
            true,
            "by their names and XC/M1 by their paths",
        ),
    ] {
        let mut req = placed_request("sky130A", vec![record(true, asks)], &[], &[]);
        req.graph
            .same_metals
            .push(same_metal(members, Coverage::NONE));
        let mut c = pinned();
        let text = refused_text(kept_placed(&req, &mut c, &[], &[]));
        assert!(text.contains(words), "{members:?}: {text}");
    }
}

#[test]
fn same_metal_none_refuses_an_invariant_overlap_at_once_and_leaves_a_movable_one_to_the_drawing() {
    // XC's own m1 over M1's gate, which moves with it: "none" measures the
    // finished cell's whole coverage, so no routing can keep it off.
    let over = Shape::new("m1", Rect::new(1000, 1000, 1100, 1100), "XC/d1");
    let stated = |req: &mut Request| {
        req.graph
            .same_metals
            .push(same_metal(&["XC/M1", "XC/M2"], Coverage::NONE));
    };
    let mut req = placed_request(
        "sky130A",
        vec![record(false, true)],
        &[],
        std::slice::from_ref(&over),
    );
    stated(&mut req);
    // A conflict at once, a row that no solve holds, which names the
    // statement and the row of cells' bound, which a client places
    // (diagram.py's `located`), and says where the shape and the gate
    // stand.
    let mut c = pinned();
    let kept = kept_placed(&req, &mut c, &[], &[]).unwrap();
    assert!(kept.ruled_out.is_none());
    let conflict = solve_conflict(&mut c);
    let row = conflict
        .rows
        .iter()
        .find(|r| r.reason.contains("a shape (m1, XC/d1) at"))
        .unwrap_or_else(|| panic!("{conflict:?}"));
    assert!(
        row.reason
            .contains("XC/M1's gate at x = 1 to 1.5 um, in XC of row.cells wherever"),
        "{}",
        row.reason
    );
    assert_eq!(row.names, ["row.cells", "same_metal(XC/M1, XC/M2)"]);
    // In another row, it may stand clear where the rows finally stand.
    let mut c = pinned();
    let kept = kept_placed(&req, &mut c, &[], &[(over.clone(), "upper")]).unwrap();
    // A widened gap moved it off: the drawing passes.
    let moved = Shape::new("m1", Rect::new(1000, 2100, 1100, 2200), "XC/d1");
    let mut after: Vec<Shape> = req.placed.shapes.clone();
    after.retain(|s| *s != over);
    after.push(moved.clone());
    check_kept_off(&kept.gates, &[], &after).unwrap();
    // Where the rows stand it over the gate, the drawing refuses it, as
    // one that a move brings over the gate.
    let text = refused_text(check_kept_off(&kept.gates, &[], &req.placed.shapes));
    assert!(
        text.contains("it doesn't move with the gate's row and frame"),
        "{text}"
    );
}

/// The conflict that `c`'s solve finds, which can't hold.
fn solve_conflict(c: &mut Constraints<metric::Native>) -> Conflict {
    match c.solve() {
        Err(Error::Constraint {
            conflict: Some(conflict),
            ..
        }) => *conflict,
        other => panic!("a conflict: {other:?}"),
    }
}

#[test]
fn an_equal_statements_conflict_by_paths_names_the_row_of_cells_and_the_statement() {
    // XC's own m1 over 10 % of M1's gate and none of M2's, and no routing:
    // the shares can't come within 1 %, and every row of the conflict names
    // the statement and the row of cells' bound, which a client places.
    let over = Shape::new("m1", Rect::new(1000, 1000, 1050, 2000), "XC/d1");
    let mut req = placed_request(
        "sky130A",
        vec![record(false, true)],
        &[],
        std::slice::from_ref(&over),
    );
    req.graph
        .same_metals
        .push(same_metal(&["XC/M1", "XC/M2"], Coverage::EQUAL));
    let mut c = pinned();
    kept_placed(&req, &mut c, &[], &[]).unwrap();
    let conflict = solve_conflict(&mut c);
    assert!(
        conflict
            .rows
            .iter()
            .any(|r| r.reason.contains("wherever the routing stands")),
        "{conflict:?}"
    );
    for row in &conflict.rows {
        assert!(
            row.names.iter().any(|n| n == "row.cells")
                && row.names.iter().any(|n| n == "same_metal(XC/M1, XC/M2)"),
            "{row:?}"
        );
    }
    // The places and the shares that a crossing takes name them too: XC's
    // own m3 over half of M2's gate, and a column on m3 that its bounds
    // hold over M1's alone, which covers at most 40 % of it.
    let half = Shape::new("m3", Rect::new(2500, 1000, 2750, 2000), "XC/d2");
    let mut req = placed_request(
        "sky130A",
        vec![record(false, true)],
        &[],
        std::slice::from_ref(&half),
    );
    req.graph
        .same_metals
        .push(same_metal(&["XC/M1", "XC/M2"], Coverage::EQUAL));
    let mut c = pinned();
    between(&mut c, "p.x", 1150, 1600);
    kept_placed(&req, &mut c, &[column("m3", "x")], &[]).unwrap();
    let conflict = solve_conflict(&mut c);
    assert!(
        conflict
            .rows
            .iter()
            .any(|r| r.names.iter().any(|n| n == "col")),
        "{conflict:?}"
    );
    for row in conflict
        .rows
        .iter()
        .filter(|r| r.reason.starts_with("same_metal("))
    {
        assert!(
            row.names.iter().any(|n| n == "row.cells")
                && row.names.iter().any(|n| n == "same_metal(XC/M1, XC/M2)"),
            "{row:?}"
        );
    }
}

#[test]
fn a_leafs_own_group_counts_what_stands_over_its_gates_where_the_rows_stand() {
    // A leaf, no block placed: M1's gate from 0 to 0.5 um, in the row r,
    // under fixed m1 of x over its top 5 nm, 0.5 %, which no row owns. An
    // m2 column of x, 200 nm wide, whose x the solve takes as low as it can
    // past 0.3 um, right of M1's gate: its 1 % less the m1's leaves 2.5 nm,
    // none on the 5 nm grid, so it stands at 0.5 um, as before a placed
    // block's gates reached the keep-off; counted only where it moved with
    // the gate, the solve would stand it at 0.495, 1.495 % with the m1,
    // which the drawing's check refuses.
    let channels = [Rect::new(0, 0, 500, 1000), Rect::new(3000, 0, 3500, 1000)];
    let top = Shape::new("m1", Rect::new(0, 995, 500, 1000), "x");
    let shapes: Vec<Shape> = finger(channels[0], "d1")
        .into_iter()
        .chain(finger(channels[1], "d2"))
        .collect();
    let mut rows = Ordered::new();
    for s in &shapes {
        rows.insert(s.clone(), "$row.r".to_string());
    }
    let mut all = shapes.clone();
    all.push(top.clone());
    let mut rows_at = Ordered::new();
    rows_at.insert("$row.r".to_string(), 0);
    let column = footprint(
        "col",
        "m2",
        [Expr::new("p.x", 0), Expr::new("p.x", 200)],
        [fixed(-500), fixed(1500)],
    );
    let req = pair_request(NC, None);
    let mut c = Constraints::new(5, &[("$row.r", 0)], metric::Native);
    between(&mut c, "p.x", 300, 2000);
    c.ties.push("p.x".into());
    let kept = kept_with(
        &req,
        &mut c,
        std::slice::from_ref(&column),
        &all,
        &rows,
        &Ordered::new(),
        &rows_at,
        None,
    )
    .unwrap();
    let x = solved(&mut c)["p.x"];
    assert_eq!(x, 500);
    let m1 = kept.held.iter().find(|h| h.member == "M1").unwrap();
    assert_eq!(m1.fixed, BigInt::from(2500));
    let at = |x: i64| {
        (
            "col".to_string(),
            Shape::new("m2", Rect::new(x, -500, x + 200, 1500), "x"),
        )
    };
    check_held(&kept.held, &[at(500)], &all).unwrap();
    assert!(refused_text(check_held(&kept.held, &[at(495)], &all)).contains("past MP.10's 1 %"));
    // A statement of equal coverage counts such metal as fixed too: m1 of
    // x over M1's top 20 nm, 2 %, M2 under none, which no routing brings
    // within 1 %; counted only where it moved with the gate, the solve
    // would hold them equal at none, and the drawing refuse them.
    let mut covered = shapes.clone();
    covered.push(Shape::new("m1", Rect::new(0, 980, 500, 1000), "x"));
    let equal = equal_request(Coverage::EQUAL);
    let mut c = Constraints::new(5, &[("$row.r", 0)], metric::Native);
    let kept = kept_with(
        &equal,
        &mut c,
        &[],
        &covered,
        &rows,
        &Ordered::new(),
        &rows_at,
        None,
    )
    .unwrap();
    assert!(kept.ruled_out.is_none());
    assert!(c.solve().is_err());
}

#[test]
fn equal_coverage_by_paths_counts_the_childs_own_metal_as_fixed() {
    // XC's own m1 over 10 % of M1's gate and none of M2's: shares that no
    // routing can bring within 1 %, where it moves with the gates; in
    // another row, the solve may move it off, and the drawing measures it.
    let over = Shape::new("m1", Rect::new(1000, 1000, 1050, 2000), "XC/d1");
    for (row, equal) in [("cells", false), ("upper", true)] {
        let mut req = placed_request(
            "sky130A",
            vec![record(false, true)],
            &[],
            std::slice::from_ref(&over),
        );
        req.graph
            .same_metals
            .push(same_metal(&["XC/M1", "XC/M2"], Coverage::EQUAL));
        let mut c = pinned();
        let kept = kept_placed(&req, &mut c, &[], &[(over.clone(), row)]).unwrap();
        assert_eq!(holds_all(&kept, &mut c), equal, "{row}");
    }
}

#[test]
fn the_drawing_holds_an_unchanged_shortfall_and_refuses_a_worsened_one() {
    // XC's own metal over 2 % of M1's gate, none of M2's: the group falls
    // short before the routing, and the parent may add nothing.
    let short = Shape::new("m1", Rect::new(1000, 1000, 1010, 2000), "XC/x");
    let req = placed_request("sky130A", vec![record(true, false)], &[], &[short]);
    let mut c = pinned();
    let kept = kept_placed(&req, &mut c, &[], &[]).unwrap();
    // Unchanged, 2 % and 0 %: passes, where MP.10's absolute 1 % would
    // refuse M1.
    check_held(&kept.held, &[], &req.placed.shapes).unwrap();
    // A fill of another net over 100 nm² of M2: M2 grows, refused.
    let fill = (
        "fill".to_string(),
        Shape::new("m3", Rect::new(2500, 1000, 2600, 1001), "x"),
    );
    let text = refused_text(check_held(
        &kept.held,
        std::slice::from_ref(&fill),
        &req.placed.shapes,
    ));
    assert!(
        text.contains("no unrelated conductors over XC/M1+M2: other nets' conductors cover")
            && text.contains("XC/M2's")
            && text.contains("its block's own drawing covers"),
        "{text}"
    );
    // Of M1, metal already counted adds nothing: still passes.
    let over = (
        "pad".to_string(),
        Shape::new("m3", Rect::new(1000, 1000, 1010, 2000), "x"),
    );
    check_held(&kept.held, std::slice::from_ref(&over), &req.placed.shapes).unwrap();
}

#[test]
fn the_drawing_holds_a_passing_group_to_one_percent_with_what_moved_over_it() {
    // A group that passes before the routing: a shape of another row, which
    // the solve doesn't count, over 6,000 nm² of M1 where the rows stand,
    // past its 1 %.
    let over = Shape::new("m1", Rect::new(1000, 1000, 1006, 2000), "x");
    let req = placed_request(
        "sky130A",
        vec![record(true, false)],
        &[],
        std::slice::from_ref(&over),
    );
    let mut c = pinned();
    let kept = kept_placed(&req, &mut c, &[], &[(over.clone(), "upper")]).unwrap();
    assert_eq!(kept.held[0].fixed, BigInt::zero());
    let text = refused_text(check_held(&kept.held, &[], &req.placed.shapes));
    assert!(text.contains("past MP.10's 1 %"), "{text}");
    // At 5,000 nm², exactly 1 %: passes.
    let at = Shape::new("m1", Rect::new(1000, 1000, 1005, 2000), "x");
    let mut shapes = req.placed.shapes.clone();
    shapes.retain(|s| *s != over);
    shapes.push(at);
    check_held(&kept.held, &[], &shapes).unwrap();
}

#[test]
fn an_own_member_in_parallel_is_kept_off_by_the_rows_fingers() {
    // The layout's own MA and MB, in parallel on a, g and s, beside XC: by
    // their nets neither's gate is told from the other's, and by the fingers
    // that the rows drew each is held, where the row that drew it stands and
    // moves; a dummy's, of no name, is neither's.
    let mut req = placed_request("sky130A", vec![record(true, true)], &[], &[]);
    req.circuit.module = Module {
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices: vec![
                mosfet("MA", "a", "g", "s", "vss"),
                mosfet("MB", "a", "g", "s", "vss"),
            ],
            intents: vec![group(&["MA", "MB"], &[NC, EQ])],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let own = [
        Rect::new(5000, 1000, 5500, 2000),
        Rect::new(6500, 1000, 7000, 2000),
        Rect::new(8000, 1000, 8500, 2000),
    ];
    for r in own {
        req.placed.shapes.extend(finger(r, "a"));
    }
    req.graph
        .same_metals
        .push(same_metal(&["MA", "MB"], Coverage::NONE));
    let Err(Error::Refused(words)) = kept_placed(&req, &mut pinned(), &[], &[]) else {
        panic!("neither's gate is known");
    };
    assert_eq!(
        words,
        "same_metal same_metal(MA, MB): MA has 0 of its 1 fingers; MB has 0 of its 1 fingers \
         drawn before the routing, whose gates it would keep its metal off"
    );
    let rows = req.placed.native_rows.as_mut().expect("native rows");
    rows.fingers = [(own[0], "MB"), (own[1], "MA"), (own[2], "")]
        .map(|(r, device)| (r, device.to_string()))
        .to_vec();
    let upper: Vec<(Shape, &str)> = (req.placed.shapes.iter())
        .filter(|s| s.rect.x0 >= 4700)
        .map(|s| (s.clone(), "upper"))
        .collect();
    let kept = kept_placed(&req, &mut pinned(), &[], &upper).unwrap();
    // The statement's gates and the held members', each on its own finger,
    // of the row that drew it.
    let gates: Vec<(&str, Rect, &str)> = (kept.gates.iter())
        .map(|g| (g.member.as_str(), g.channel, g.at.y0.variable.as_str()))
        .collect();
    assert_eq!(
        gates,
        [("MA", own[1], "$row.upper"), ("MB", own[0], "$row.upper")]
    );
    let held: Vec<(&str, Vec<Rect>)> = (kept.held.iter())
        .filter(|h| h.group.ends_with("MA+MB"))
        .map(|h| {
            (
                h.member.as_str(),
                h.gates.iter().map(|g| g.channel).collect(),
            )
        })
        .collect();
    assert_eq!(held, [("MA", vec![own[1]]), ("MB", vec![own[0]])]);
}
