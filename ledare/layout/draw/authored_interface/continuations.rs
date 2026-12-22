// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The wires drawn on from a child's or a rail's strip
//! (`verify_drawn_continuations`), each held to the strip's own width where it
//! joins it and as far as it runs straight.

use std::collections::HashMap;

use draw_rows::Drawing;
use expansion_rust_proto::ledare::stick::Expanded;
use geometry::Rect;
use graph_rust_proto::ledare::routing::{Graph, Segment, node, segment::Direction};
use lowering_rust_proto::ledare::lowering::Drawn;
use physical_interface_rust_proto::ledare::Axis;
use placed_rust_proto::ledare::rows::{Rows, contact::Kind as ContactKind};

use super::context::EvalContext;
use super::rect_of;

/// Verifies every drawn continuation (`Pin.continues = true`) in `expanded`
/// against its offered strip and full-width join using the finalized placed
/// rows and the run's own drawn metal contributions (independent of via pads
/// or fills that may locally widen the net union).
pub fn verify_drawn_continuations(
    drawing: &Drawing,
    expanded: &Expanded,
    lowered_drawn: &Drawn,
) -> Result<(), String> {
    let Some(graph) = expanded.graph.as_option() else {
        return Ok(());
    };
    let has_request = graph.nodes.iter().any(|n| {
        matches!(
            &n.kind,
            Some(node::Kind::Pin(p)) if p.continues
        )
    });
    if !has_request {
        return Ok(());
    }
    let placed_res = drawing
        .rows
        .native
        .as_ref()
        .and_then(|native| native.placed())
        .transpose()
        .map_err(|e| format!("failed to decode finalized placed rows: {e}"))?
        .unwrap_or_default();
    let empty_rows = Rows::default();
    let rows = placed_res.rows.as_option().unwrap_or(&empty_rows);
    verify_drawn_continuations_inner(graph, lowered_drawn, rows)
}

/// Pure core of [`verify_drawn_continuations`] taking decoded protos directly
/// (also used by unit tests).
pub fn verify_drawn_continuations_inner<'a>(
    graph: &'a Graph,
    lowered_drawn: &'a Drawn,
    rows: &'a Rows,
) -> Result<(), String> {
    let ctx = EvalContext::new(graph, lowered_drawn, rows);
    let aliases = straight_runs::node_aliases(&graph.nodes);
    let mut requests: Vec<(&str, &str)> = Vec::new();
    let mut pin_source_layer: HashMap<&str, &str> = HashMap::new();
    for n in &graph.nodes {
        if let Some(node::Kind::Pin(p)) = &n.kind {
            if p.continues {
                requests.push((p.name.as_str(), p.source.as_str()));
            }
            if let Some((_, c)) = ctx.contacts.get(p.source.as_str())
                && let Some(shape) = c.shape.as_option()
            {
                pin_source_layer.insert(p.name.as_str(), shape.layer.as_str());
            } else if let Some(shape) = ctx.pins_by_name.get(p.source.as_str()) {
                pin_source_layer.insert(p.name.as_str(), shape.layer.as_str());
            }
        }
    }
    if requests.is_empty() {
        return Ok(());
    }

    let run_wire_rects = |seg_name: &str, layer: &str| -> Result<(&'a str, Vec<Rect>), String> {
        let owner = ctx.run_owner_of.get(seg_name).copied().unwrap_or("");
        let rects: Vec<Rect> = lowered_drawn
            .shapes
            .iter()
            .filter(|owned| {
                if owner.is_empty() {
                    owned.owner == seg_name
                } else {
                    owned.owner == owner
                }
            })
            .filter_map(|owned| owned.shape.as_option())
            .filter(|shape| shape.layer == layer)
            .filter_map(|shape| rect_of(shape.rect.as_option()))
            .collect();
        if rects.is_empty() {
            let shown_owner = if owner.is_empty() { seg_name } else { owner };
            return Err(format!(
                "drawn continuation check: segment `{seg_name}` (run `{shown_owner}`) has no \
                 drawn wire shape on layer {layer:?}"
            ));
        }
        Ok((owner, rects))
    };

    for (pin_name, source_name) in requests {
        let Some((_, contact)) = ctx.contacts.get(source_name).copied() else {
            return Err(format!(
                "drawn continuation check: requesting pin `{pin_name}` references unknown placed \
                 contact `{source_name}`"
            ));
        };
        let shape = contact.shape.as_option().ok_or_else(|| {
            format!(
                "drawn continuation check: contact `{source_name}` for pin `{pin_name}` has no \
                 shape"
            )
        })?;
        let layer = shape.layer.as_str();
        let (strip, axis) = if contact.checked_site {
            let strip = rect_of(contact.site_designated_rect.as_option()).ok_or_else(|| {
                format!(
                    "drawn continuation check: checked contact `{source_name}` for pin \
                     `{pin_name}` has no designated strip"
                )
            })?;
            let axis = contact
                .site_designated_orientation
                .as_known()
                .unwrap_or(Axis::AXIS_UNSPECIFIED);
            (strip, axis)
        } else if contact.kind.as_known() == Some(ContactKind::RAIL)
            || rows
                .rows
                .iter()
                .any(|r| r.rail.as_option().is_some_and(|c| c.name == source_name))
        {
            let strip = rect_of(shape.rect.as_option()).ok_or_else(|| {
                format!(
                    "drawn continuation check: rail contact `{source_name}` for pin `{pin_name}` \
                     has no rectangle"
                )
            })?;
            let axis = if contact.upright {
                Axis::AXIS_VERTICAL
            } else {
                Axis::AXIS_HORIZONTAL
            };
            (strip, axis)
        } else {
            return Err(format!(
                "drawn continuation check: contact `{source_name}` for pin `{pin_name}` does not \
                 offer a continuable strip"
            ));
        };

        // Find the single outward segment leaving `pin_name` on `layer` using
        // canonical via/junction aliasing matching lowering.
        let pin_root = straight_runs::alias_of(&aliases, pin_name);
        let mut outward: Vec<(&Segment, Direction)> = Vec::new();
        for seg in &graph.segments {
            if seg.layer != layer {
                continue;
            }
            if let Some((dir, _)) =
                straight_runs::depart_from(seg, pin_root, |n| straight_runs::alias_of(&aliases, n))
            {
                outward.push((seg, dir));
            }
        }
        let [(first_seg, dir)] = outward.as_slice() else {
            return Err(format!(
                "drawn continuation check: requesting pin `{pin_name}` on `{source_name}` \
                 expected 1 outward segment on layer {layer:?}, found {}",
                outward.len()
            ));
        };
        let dir = *dir;

        // Check full-width join of the first run against the requested end face.
        let (first_owner, first_rects) = run_wire_rects(&first_seg.name, layer)?;
        let first_box = Rect::bounding(first_rects.iter().copied()).ok_or_else(|| {
            format!(
                "drawn continuation check: empty wire bounds for run `{first_owner}` on layer \
                 {layer:?}"
            )
        })?;
        let joins_end = match dir {
            Direction::RIGHT => first_box.x0 <= strip.x1 && first_box.x1 >= strip.x1,
            Direction::LEFT => first_box.x1 >= strip.x0 && first_box.x0 <= strip.x0,
            Direction::UP => first_box.y0 <= strip.y1 && first_box.y1 >= strip.y1,
            Direction::DOWN => first_box.y1 >= strip.y0 && first_box.y0 <= strip.y0,
            Direction::DIRECTION_UNSPECIFIED => false,
        };
        if !joins_end {
            let shown_owner = if first_owner.is_empty() {
                first_seg.name.as_str()
            } else {
                first_owner
            };
            return Err(format!(
                "drawn continuation check: pin `{pin_name}` on `{source_name}` (layer {layer:?}): \
                 drawn run `{shown_owner}` ({}, {})-({}, {}) nm does not form a full-width join \
                 at the {dir:?} end of strip ({}, {})-({}, {}) nm",
                first_box.x0,
                first_box.y0,
                first_box.x1,
                first_box.y1,
                strip.x0,
                strip.y0,
                strip.x1,
                strip.y1
            ));
        }

        // Trace the full constrained straight path from `pin_name` along `dir`
        // through canonical via/junction aliases matching lowering.
        let trace = straight_runs::trace_collinear_continuation(
            &graph.segments,
            first_seg,
            dir,
            pin_root,
            layer,
            |n| ctx.nodes.get(n).copied(),
            |n| straight_runs::alias_of(&aliases, n),
            |n| pin_source_layer.get(n).copied() == Some(layer),
        )
        .map_err(|err| match err {
            straight_runs::TraceError::Competing { at, segments } => format!(
                "drawn continuation check: pin `{pin_name}` on `{source_name}` meets competing \
                 collinear segments ({}) at `{at}`",
                segments.join(", ")
            ),
            straight_runs::TraceError::Cycle { segment } => format!(
                "drawn continuation check: pin `{pin_name}` on `{source_name}` cycles onto \
                 `{segment}`"
            ),
        })?;

        // Verify every constrained piece's own drawn run rectangles match the
        // strip's exact transverse edges on `layer`, independently of pads.
        for seg_name in &trace.segments {
            let (owner, rects) = run_wire_rects(seg_name, layer)?;
            let shown_owner = if owner.is_empty() {
                seg_name.as_str()
            } else {
                owner
            };
            for r in rects {
                let aligned = match axis {
                    Axis::AXIS_HORIZONTAL => r.y0 == strip.y0 && r.y1 == strip.y1,
                    Axis::AXIS_VERTICAL => r.x0 == strip.x0 && r.x1 == strip.x1,
                    Axis::AXIS_UNSPECIFIED => false,
                };
                if !aligned {
                    return Err(format!(
                        "drawn continuation check: pin `{pin_name}` on `{source_name}` (layer \
                         {layer:?}): constrained segment `{seg_name}` (run `{shown_owner}`) drew \
                         ({}, {})-({}, {}) nm, which does not match strip ({}, {})-({}, {}) nm",
                        r.x0, r.y0, r.x1, r.y1, strip.x0, strip.y0, strip.x1, strip.y1
                    ));
                }
            }
        }
    }
    Ok(())
}
