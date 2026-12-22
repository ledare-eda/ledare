// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Which metal may meet a neighbour's at the cell's edges, before finishing
//! relaxes it (`checked_abutment_policy`): the offers that reach an edge, and
//! the local wires that continue there and aren't exported.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use cell_rust_proto::ledare::Shape;
use circuit_rust_proto::ledare::port;
use draw_rows::Drawing;
use expansion_rust_proto::ledare::stick::{AuthoredInterface, Expanded, authored_access_leaf};
use geometry::{Rect, Side};
use graph_rust_proto::ledare::routing::{Graph, Segment, node};
use lowering_rust_proto::ledare::lowering::Drawn;
use physical_interface_rust_proto::ledare::Axis;
use placed_rust_proto::ledare::rows::Rows;
use relaxed_room::{CheckedAbutment, EligibleEnd};

use super::context::EvalContext;
use super::sites::{LeafIdentity, SiteAssembly};
use super::{edge_axis, parse_edge, rect_of};

fn port_edge_to_side(edge: port::Edge) -> Option<Side> {
    match edge {
        port::Edge::TOP => Some(Side::Top),
        port::Edge::BOTTOM => Some(Side::Bottom),
        port::Edge::LEFT => Some(Side::Left),
        port::Edge::RIGHT => Some(Side::Right),
        port::Edge::EDGE_UNSPECIFIED => None,
    }
}

fn along_side(rect: &Rect, side: Side) -> (i64, i64) {
    match side {
        Side::Top | Side::Bottom => (rect.x0, rect.x1),
        Side::Left | Side::Right => (rect.y0, rect.y1),
    }
}

/// Builds the pre-finishing [`CheckedAbutment`] policy for a layout with an
/// explicit `interface(...)`, binding:
/// 1. Each active `reaches(...)` and `continuable(...)` offer whose designated
///    strip reaches `pre_relax_bbox` on that side to its contributing shapes
///    before G13 relaxation runs.
/// 2. Each genuinely unexported local meeting wire (such as an unexported tap
///    rail continuing to the edge) whose segment and continuation origin
///    sources are not exported anywhere in `authored.ports` or `graph.exports`.
///
/// Offers that fail to resolve or do not reach `pre_relax_bbox` before
/// finishing are omitted so G13 additions cannot manufacture missing original
/// support and `finish`'s `abutment` check rejects unoffered edge metal.
pub fn checked_abutment_policy(
    drawing: &Drawing,
    expanded: &Expanded,
    lowered_drawn: &Drawn,
    pre_relax_bbox: Rect,
) -> CheckedAbutment {
    let Some(authored) = expanded.authored_interface.as_option() else {
        return CheckedAbutment::default();
    };
    if !authored.explicit_interface {
        return CheckedAbutment::default();
    }
    let empty_graph = Graph::default();
    let graph = expanded.graph.as_option().unwrap_or(&empty_graph);
    let placed_res = drawing
        .rows
        .native
        .as_ref()
        .and_then(|native| native.placed())
        .and_then(Result::ok)
        .unwrap_or_default();
    let empty_rows = Rows::default();
    let rows = placed_res.rows.as_option().unwrap_or(&empty_rows);
    checked_abutment_policy_with_shapes(
        authored,
        graph,
        lowered_drawn,
        rows,
        &drawing.cell.shapes,
        pre_relax_bbox,
    )
}

/// Pure core of [`checked_abutment_policy`] taking decoded protos directly
/// (also used by unit tests).
pub fn checked_abutment_policy_inner(
    authored: &AuthoredInterface,
    graph: &Graph,
    lowered_drawn: &Drawn,
    rows: &Rows,
    pre_relax_bbox: Rect,
) -> CheckedAbutment {
    checked_abutment_policy_with_shapes(authored, graph, lowered_drawn, rows, &[], pre_relax_bbox)
}

/// Collects the complete set of exported conductor sources (rails, forwarded
/// child/private-subcell sites, and exported terminal sources), exported
/// routing segments, and exported straight-run owners across both
/// `authored.ports` and `graph.exports`.
fn collect_exported_conductors(
    authored: &AuthoredInterface,
    ctx: &EvalContext<'_>,
) -> (BTreeSet<String>, BTreeSet<String>, BTreeSet<String>) {
    let mut exported_sources: BTreeSet<String> = BTreeSet::new();
    let mut exported_segments: BTreeSet<String> = BTreeSet::new();

    for ap in &authored.ports {
        for asite in &ap.sites {
            for leaf in &asite.leaves {
                match &leaf.kind {
                    Some(authored_access_leaf::Kind::Segments(segs)) => {
                        exported_segments.extend(ctx.expand_authored_segments(segs));
                    }
                    Some(authored_access_leaf::Kind::Rail(rail)) => {
                        if let Some(row) = ctx.row_by_name.get(rail.row.as_str())
                            && let Some(rc) = row.rail.as_option()
                            && !rc.name.is_empty()
                        {
                            exported_sources.insert(rc.name.clone());
                        }
                        exported_segments
                            .extend(ctx.expand_segment_names(&rail.extra_segments, false));
                    }
                    Some(authored_access_leaf::Kind::ChildSite(cs)) if !cs.contact.is_empty() => {
                        exported_sources.insert(cs.contact.clone());
                    }
                    Some(authored_access_leaf::Kind::PinNode(node_name))
                        if !node_name.is_empty() =>
                    {
                        let src = ctx.pin_source_of(node_name);
                        let resolved = if src.is_empty() {
                            node_name.as_str()
                        } else {
                            src
                        };
                        exported_sources.insert(resolved.to_string());
                    }
                    Some(
                        authored_access_leaf::Kind::ChildSite(_)
                        | authored_access_leaf::Kind::PinNode(_),
                    )
                    | None => {}
                }
            }
        }
    }

    for exp in &ctx.graph.exports {
        if let Some(node::Kind::Pin(p)) = ctx
            .nodes
            .get(exp.segment.as_str())
            .and_then(|n| n.kind.as_ref())
        {
            if !p.source.is_empty() {
                exported_sources.insert(p.source.clone());
            }
        } else if exp.run {
            if let Some(members) = ctx.run_segments_of.get(exp.segment.as_str()) {
                exported_segments.extend(members.iter().map(|s| (*s).to_string()));
            } else if !exp.segment.is_empty() {
                exported_segments.insert(exp.segment.clone());
            }
        } else if !exp.segment.is_empty() {
            exported_segments.insert(exp.segment.clone());
        }
        for part in &exp.parts {
            if let Some(node::Kind::Pin(p)) =
                ctx.nodes.get(part.as_str()).and_then(|n| n.kind.as_ref())
            {
                if !p.source.is_empty() {
                    exported_sources.insert(p.source.clone());
                }
            } else if !part.is_empty() {
                exported_segments.insert(part.clone());
            }
        }
    }

    let mut exported_runs: BTreeSet<String> = BTreeSet::new();
    for seg in &exported_segments {
        if let Some(&owner) = ctx.run_owner_of.get(seg.as_str()) {
            exported_runs.insert(owner.to_string());
        }
    }
    (exported_sources, exported_segments, exported_runs)
}

/// Maps every continued routing segment (via either `Pin.continues = true`
/// collinear tracing or legacy `Segment.continues = true` chains) to the set
/// of origin `Pin.source` names it continues.
fn trace_continued_segment_sources(ctx: &EvalContext<'_>) -> BTreeMap<String, BTreeSet<String>> {
    let mut continued: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let aliases = straight_runs::node_aliases(&ctx.graph.nodes);
    let mut pin_source_layer: HashMap<&str, &str> = HashMap::new();
    let mut pin_requests: Vec<(&str, &str)> = Vec::new();
    for n in &ctx.graph.nodes {
        if let Some(node::Kind::Pin(p)) = &n.kind {
            if p.continues {
                pin_requests.push((p.name.as_str(), p.source.as_str()));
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

    for (pin_name, source_name) in pin_requests {
        let pin_root = straight_runs::alias_of(&aliases, pin_name);
        let pin_layer = pin_source_layer.get(pin_name).copied();
        for seg in &ctx.graph.segments {
            if let Some(expected_layer) = pin_layer
                && seg.layer != expected_layer
            {
                continue;
            }
            let Some((dir, _)) =
                straight_runs::depart_from(seg, pin_root, |n| straight_runs::alias_of(&aliases, n))
            else {
                continue;
            };
            continued
                .entry(seg.name.clone())
                .or_default()
                .insert(source_name.to_string());
            if let Ok(trace) = straight_runs::trace_collinear_continuation(
                &ctx.graph.segments,
                seg,
                dir,
                pin_root,
                &seg.layer,
                |n| ctx.nodes.get(n).copied(),
                |n| straight_runs::alias_of(&aliases, n),
                |n| pin_source_layer.get(n).copied() == Some(seg.layer.as_str()),
            ) {
                for seg_name in trace.segments {
                    continued
                        .entry(seg_name)
                        .or_default()
                        .insert(source_name.to_string());
                }
            }
        }
    }

    // Legacy `Segment.continues = true` chains starting from `Pin` nodes.
    let legacy_segs: Vec<&Segment> = ctx.graph.segments.iter().filter(|s| s.continues).collect();
    let mut end_sources: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for &seg in &legacy_segs {
        if let Some(node::Kind::Pin(p)) = ctx
            .nodes
            .get(seg.start.as_str())
            .and_then(|n| n.kind.as_ref())
        {
            continued
                .entry(seg.name.clone())
                .or_default()
                .insert(p.source.clone());
            end_sources
                .entry(seg.end.as_str())
                .or_default()
                .insert(p.source.clone());
        }
    }
    let mut changed = true;
    while changed {
        changed = false;
        for &seg in &legacy_segs {
            let Some(incoming) = end_sources.get(seg.start.as_str()).cloned() else {
                continue;
            };
            for src in incoming {
                if continued
                    .entry(seg.name.clone())
                    .or_default()
                    .insert(src.clone())
                {
                    end_sources.entry(seg.end.as_str()).or_default().insert(src);
                    changed = true;
                }
            }
        }
    }

    continued
}

fn checked_abutment_policy_with_shapes(
    authored: &AuthoredInterface,
    graph: &Graph,
    lowered_drawn: &Drawn,
    rows: &Rows,
    own_pre_relax_shapes: &[Shape],
    pre_relax_bbox: Rect,
) -> CheckedAbutment {
    let ctx = EvalContext::new(graph, lowered_drawn, rows);
    let mut assemblies_by_port: BTreeMap<String, Vec<SiteAssembly>> = BTreeMap::new();
    for ap in &authored.ports {
        let mut sites = Vec::new();
        for asite in &ap.sites {
            if let Ok(assembly) = ctx.assemble_site(&ap.name, asite) {
                sites.push(assembly);
            }
        }
        assemblies_by_port.insert(ap.name.clone(), sites);
    }

    let side_idx = |side: Side| match side {
        Side::Top => 0,
        Side::Bottom => 1,
        Side::Left => 2,
        Side::Right => 3,
    };
    let mut by_side: [Vec<EligibleEnd>; 4] = Default::default();

    let mut register_offer =
        |port: &str, assembly: &SiteAssembly, axis: Axis, strip: Rect, edges: &[port::Edge]| {
            if strip.x0 >= strip.x1 || strip.y0 >= strip.y1 {
                return;
            }
            let layer = &assembly.site.layer;
            for &edge in edges {
                let Some(side) = port_edge_to_side(edge) else {
                    continue;
                };
                if edge_axis(edge) != axis {
                    continue;
                }
                if strip.reach(side) != pre_relax_bbox.reach(side) {
                    continue;
                }
                let (strip_lo, strip_hi) = along_side(&strip, side);
                let mut contributors = vec![strip];
                let mut forwarded_instances: Vec<String> = Vec::new();
                let push_if_in_span = |contributors: &mut Vec<Rect>, r: Rect| -> bool {
                    let (lo, hi) = along_side(&r, side);
                    if strip_lo <= lo && hi <= strip_hi {
                        if !contributors.contains(&r) {
                            contributors.push(r);
                        }
                        true
                    } else {
                        false
                    }
                };
                for c in &assembly.contribs {
                    let mut contrib_in_span = false;
                    for &r in &c.rects {
                        if push_if_in_span(&mut contributors, r) {
                            contrib_in_span = true;
                        }
                    }
                    // For forwarded child/subcell sites (e.g. a wrapper forwarding a
                    // child's partial `edge_part(col, "top")`), record the placed
                    // instance so finishing can recover the full backing conductor run
                    // within the offered strip's transverse span without widening the
                    // public access site geometry.
                    if contrib_in_span
                        && let LeafIdentity::ChildSite { instance, .. } = &c.identity
                        && !instance.is_empty()
                        && !forwarded_instances.contains(instance)
                    {
                        forwarded_instances.push(instance.clone());
                    }
                    // For routed segment leaves (e.g. `edge_part(col, "top")`),
                    // segments belonging to the SAME straight run (`Drawn.runs`)
                    // within the strip's transverse span are part of the same
                    // continuous conductor (avoiding false margin failures on the
                    // immediately adjacent collinear segment behind a join).
                    let seg_names: Vec<&str> = match &c.identity {
                        LeafIdentity::Segments {
                            expanded_segments, ..
                        } => expanded_segments.iter().map(String::as_str).collect(),
                        LeafIdentity::Rail { extra_segments, .. } => {
                            extra_segments.iter().map(String::as_str).collect()
                        }
                        _ => Vec::new(),
                    };
                    for seg_name in seg_names {
                        if let Ok((seg_layer, seg_net, seg_rects)) =
                            ctx.segment_shapes(seg_name, true, Some(port))
                            && seg_layer == *layer
                            && (seg_net.is_empty() || seg_net == port)
                        {
                            for r in seg_rects {
                                push_if_in_span(&mut contributors, r);
                            }
                        }
                    }
                }
                by_side[side_idx(side)].push(EligibleEnd {
                    layer: layer.clone(),
                    net: port.to_string(),
                    strip,
                    contributors,
                    forwarded_instances,
                });
            }
        };

    for ac in &authored.continuables {
        let Some(assembly) = assemblies_by_port
            .get(&ac.port)
            .and_then(|sites| sites.iter().find(|a| a.site.key == ac.site_key))
        else {
            continue;
        };
        let to_edges: Vec<port::Edge> = if ac.to_edge.is_empty() {
            Vec::new()
        } else if let Ok(e) = parse_edge(&ac.to_edge) {
            vec![e]
        } else {
            continue;
        };
        let Ok((axis, seed_rect)) = ctx.resolve_offer_seed(
            "`continuable`",
            &ac.port,
            &ac.site_key,
            ac.along.as_option(),
            assembly,
            &to_edges,
            pre_relax_bbox,
        ) else {
            continue;
        };
        let Some(strip) = assembly.region.maximal_strip(axis, &seed_rect) else {
            continue;
        };
        let promised = match axis {
            Axis::AXIS_HORIZONTAL if to_edges.is_empty() => {
                vec![port::Edge::LEFT, port::Edge::RIGHT]
            }
            Axis::AXIS_VERTICAL if to_edges.is_empty() => {
                vec![port::Edge::BOTTOM, port::Edge::TOP]
            }
            Axis::AXIS_HORIZONTAL | Axis::AXIS_VERTICAL => to_edges,
            Axis::AXIS_UNSPECIFIED => continue,
        };
        register_offer(&ac.port, assembly, axis, strip, &promised);
    }

    for ar in &authored.reaches {
        let Some(assembly) = assemblies_by_port
            .get(&ar.port)
            .and_then(|sites| sites.iter().find(|a| a.site.key == ar.site_key))
        else {
            continue;
        };
        let mut to_edges = Vec::with_capacity(ar.to_edges.len());
        let mut ok = !ar.to_edges.is_empty();
        for word in &ar.to_edges {
            if let Ok(e) = parse_edge(word) {
                if !to_edges.contains(&e) {
                    to_edges.push(e);
                }
            } else {
                ok = false;
                break;
            }
        }
        if !ok {
            continue;
        }
        let Ok((axis, seed_rect)) = ctx.resolve_offer_seed(
            "`reaches`",
            &ar.port,
            &ar.site_key,
            ar.along.as_option(),
            assembly,
            &to_edges,
            pre_relax_bbox,
        ) else {
            continue;
        };
        let Some(strip) = assembly.region.maximal_strip(axis, &seed_rect) else {
            continue;
        };
        register_offer(&ar.port, assembly, axis, strip, &to_edges);
    }

    // Preserve the local exception for genuinely unexported local meeting wires
    // (e.g. unexported tap rails continuing to the edge), strictly excluding
    // every segment, straight run, and continuation origin exported in either
    // `authored.ports` (including forwarded child/private-subcell sites, rails,
    // and pin nodes) or `graph.exports`.
    let (exported_sources, exported_segments, exported_runs) =
        collect_exported_conductors(authored, &ctx);
    let continued_sources = trace_continued_segment_sources(&ctx);
    let local_candidates: Vec<(String, Rect, String)> = if !own_pre_relax_shapes.is_empty() {
        own_pre_relax_shapes
            .iter()
            .filter(|s| !s.relaxed_strip)
            .filter_map(|s| {
                rect_of(s.rect.as_option()).map(|r| (s.layer.clone(), r, s.net.clone()))
            })
            .collect()
    } else {
        let mut shapes = Vec::new();
        for owned in &lowered_drawn.shapes {
            if let Some(s) = owned.shape.as_option()
                && let Some(r) = rect_of(s.rect.as_option())
            {
                shapes.push((s.layer.clone(), r, s.net.clone()));
            }
        }
        for row in &rows.rows {
            if let Some(rail) = row.rail.as_option()
                && let Some(s) = rail.shape.as_option()
                && let Some(r) = rect_of(s.rect.as_option())
            {
                shapes.push((s.layer.clone(), r, s.net.clone()));
            }
            for c in &row.contacts {
                if let Some(s) = c.shape.as_option()
                    && let Some(r) = rect_of(s.rect.as_option())
                {
                    shapes.push((s.layer.clone(), r, s.net.clone()));
                }
            }
        }
        shapes
    };
    for to_edge in &lowered_drawn.to_edges {
        let Some(sources) = continued_sources.get(to_edge.segment.as_str()) else {
            continue;
        };
        if exported_segments.contains(to_edge.segment.as_str()) {
            continue;
        }
        if ctx
            .run_owner_of
            .get(to_edge.segment.as_str())
            .is_some_and(|owner| exported_runs.contains(*owner))
        {
            continue;
        }
        if sources.iter().any(|src| exported_sources.contains(src)) {
            continue;
        }
        let Some(side) = to_edge.side.as_known().and_then(port_edge_to_side) else {
            continue;
        };
        let Some(shape) = to_edge.shape.as_option() else {
            continue;
        };
        let Some(wire_rect) = rect_of(shape.rect.as_option()) else {
            continue;
        };
        if wire_rect.reach(side) != pre_relax_bbox.reach(side) {
            continue;
        }
        let mut end = EligibleEnd {
            layer: shape.layer.clone(),
            net: shape.net.clone(),
            strip: wire_rect,
            contributors: vec![wire_rect],
            forwarded_instances: Vec::new(),
        };
        end.collect_in_span_contributors(
            side,
            local_candidates
                .iter()
                .filter(|(layer, _, net)| *layer == shape.layer && *net == shape.net)
                .map(|(_, r, _)| *r),
        );
        by_side[side_idx(side)].push(end);
    }

    let sides = [Side::Top, Side::Bottom, Side::Left, Side::Right]
        .into_iter()
        .zip(by_side)
        .collect();
    CheckedAbutment { sides }
}
