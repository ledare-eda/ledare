// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A lowering's decision built again field by field from its values
//! (request_checks.py's `rebuilt`), so that a field that the rebuild leaves
//! out fails its equality with the decision that the lowering returned:
//! shared by the routing's request cases (`requests`) and Stick's
//! (stick_requests.rs).

use buffa::MessageField;
use lowering_rust_proto::ledare::lowering;

/// Rebuilds `Clusters` explicitly field by field (`request_checks.py`'s
/// `clusters_again`).
fn rebuilt_clusters(c: &lowering::Clusters) -> lowering::Clusters {
    lowering::Clusters {
        pairs: c
            .pairs
            .iter()
            .map(|p| lowering::ClusterPair {
                layer: p.layer.clone(),
                vias: p.vias.clone(),
                ..Default::default()
            })
            .collect(),
        gaps: c
            .gaps
            .iter()
            .map(|g| lowering::LayerGap {
                layer: g.layer.clone(),
                space: g.space,
                past: g.past,
                ..Default::default()
            })
            .collect(),
        tight: c
            .tight
            .iter()
            .map(|t| lowering::ViaLayer {
                via: t.via.clone(),
                layer: t.layer.clone(),
                ..Default::default()
            })
            .collect(),
        before: c
            .before
            .iter()
            .map(|b| lowering::HeldBefore {
                via: b.via.clone(),
                layer: b.layer.clone(),
                holders: b.holders.clone(),
                crowded: b.crowded,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// Rebuilds `Discovery` explicitly field by field (`request_checks.py`'s
/// `rebuilt`).
fn rebuilt_discovery(d: &lowering::Discovery) -> lowering::Discovery {
    lowering::Discovery {
        groups: d
            .groups
            .iter()
            .map(|g| lowering::Group {
                vias: g.vias.clone(),
                ..Default::default()
            })
            .collect(),
        passes: d
            .passes
            .iter()
            .map(|p| lowering::Found {
                clusters: p.clusters.as_option().map_or_else(MessageField::none, |c| {
                    MessageField::some(rebuilt_clusters(c))
                }),
                candidates: p
                    .candidates
                    .as_option()
                    .map_or_else(MessageField::none, |cand| MessageField::some(cand.clone())),
                pass: p.pass,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// Rebuilds `Decision` explicitly field by field (`request_checks.py`'s
/// `rebuilt`) so a field omitted by the rebuild fails equality against the
/// returned decision.
pub fn rebuilt_decision(d: &lowering::Decision) -> lowering::Decision {
    lowering::Decision {
        chosen: d
            .chosen
            .iter()
            .map(|c| lowering::Chosen {
                choice: c.choice.clone(),
                option: c.option,
                ..Default::default()
            })
            .collect(),
        row_offsets: d
            .row_offsets
            .iter()
            .map(|o| lowering::RowOffset {
                row: o.row.clone(),
                offset: o.offset,
                ..Default::default()
            })
            .collect(),
        frame_offsets: d
            .frame_offsets
            .iter()
            .map(|o| lowering::FrameOffset {
                frame: o.frame.clone(),
                offset: o.offset,
                ..Default::default()
            })
            .collect(),
        gaps: d.gaps.clone(),
        orders: d.orders.clone(),
        apart: d.apart.clone(),
        clusters: d.clusters.as_option().map_or_else(MessageField::none, |c| {
            MessageField::some(rebuilt_clusters(c))
        }),
        crossings: d.crossings.clone(),
        choices: d.choices.clone(),
        targets: d
            .targets
            .iter()
            .map(|t| lowering::Target {
                via: t.via.clone(),
                cuts: t.cuts.clone(),
                ..Default::default()
            })
            .collect(),
        stated: d.stated.clone(),
        discovery: d
            .discovery
            .as_option()
            .map_or_else(MessageField::none, |found| {
                MessageField::some(rebuilt_discovery(found))
            }),
        work: d
            .work
            .as_option()
            .map_or_else(MessageField::none, |w| MessageField::some(w.clone())),
        levels: d
            .levels
            .as_option()
            .map_or_else(MessageField::none, |l| MessageField::some(l.clone())),
        bounds: d
            .bounds
            .as_option()
            .map_or_else(MessageField::none, |b| MessageField::some(b.clone())),
        sides: d.sides.clone(),
        point: d
            .point
            .iter()
            .map(|p| lowering::Coordinate {
                variable: p.variable.clone(),
                value: p.value,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}
