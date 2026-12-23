// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Building one net's external wiring graph from the parent's drawing bindings
//! and the pins of its placed children.

use std::collections::{BTreeMap, HashMap, HashSet};

use cut_connections::Index as RectGridIndex;
use geometry::Rect;
use physical_interface::region::Region;
use physical_interface_rust_proto::ledare::AttachmentEvent;

use crate::context::WiringContext;
use crate::net_graph::{
    CompId, NetGraph, add_edge, compute_components, compute_components_excluding,
};
use crate::nodes::NetNodes;
use crate::rules::{WiringRules, rect_contacts_join_witness, same_layer_join_witness};
use crate::via_landings::{CompositeLandingSurface, LayerSurfaces, land_vias};

/// Builds the external wiring graph for a single net `net`:
/// - Parent non-excluded wires, terminals, via pads, and cuts (excluding
///   forwarded copies and finishing shapes).
/// - One node per placed checked child pin on `net` (no internal child edges).
/// - Parent-to-parent connectivity (same-layer touching + cut overlap).
/// - Attachment edges: layer-wise via landings, same-layer wire/terminal joins
///   (`>= min_width_nm`), and direct mating seams between pins of different
///   instances (`>= min_width_nm`).
pub(super) fn build_net_graph(net: &str, context: &WiringContext<'_>) -> NetGraph {
    let nodes = NetNodes::collect(net, context);
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nodes.all.len()];
    connect_parent_metal(&nodes, &context.rules, &mut adj);

    let mut joins = PinJoins {
        net,
        rules: &context.rules,
        nodes: &nodes,
        adj: &mut adj,
        attachments: Vec::new(),
    };
    let mut surfaces_by_layer: HashMap<&str, LayerSurfaces> = HashMap::new();
    for (layer, pin_indices) in &nodes.pins_by_layer {
        surfaces_by_layer.insert(layer, joins.join_layer(layer, pin_indices));
    }
    let mut attachments = joins.attachments;

    let landings = land_vias(net, context, &nodes, &surfaces_by_layer, &mut adj);
    attachments.extend(landings.attachments);
    let excluded = landings.rejected_nodes;

    // Strip all edges incident to rejected via stacks so only verified
    // connectivity participates in components and witness path reconstruction.
    for (u, neighbors) in adj.iter_mut().enumerate() {
        if excluded[u] {
            neighbors.clear();
        } else {
            neighbors.retain(|&v| !excluded[v]);
        }
    }

    // Canonicalize adjacency lists and compute deterministic verified components.
    for neighbors in &mut adj {
        neighbors.sort_unstable();
        neighbors.dedup();
    }
    let comp_of = compute_components_excluding(&adj, &excluded);
    sort_attachments(&mut attachments);

    NetGraph {
        nodes: nodes.all,
        adj,
        comp_of,
        placed_pins: nodes.placed_pins,
        child_pin_index: nodes.child_pin_index,
        shape_to_nodes: nodes.shape_to_nodes,
        finishing_shapes: context.finishing_on(net).to_vec(),
        attachments,
        landing_violations: landings.violations,
    }
}

/// Connects the parent's own metal: touching conductors on one layer, and each
/// cut with the conductors that it overlaps.
fn connect_parent_metal(nodes: &NetNodes, rules: &WiringRules, adj: &mut [Vec<usize>]) {
    // Connect parent-to-parent conductors on the same layer via touching /
    // overlapping rectangles (`Rect::touches`, excluding corner-only contact,
    // matching `geometry::regions` and finish).
    let mut cond_indices_by_layer = HashMap::new();
    for (layer, items) in &nodes.parent_conductors_by_layer {
        let rects: Vec<Rect> = items.iter().map(|&(_, r)| r).collect();
        let grid = RectGridIndex::new(&rects);
        for (i, &(u, ri)) in items.iter().enumerate() {
            for j in grid.near(&ri) {
                if j > i && ri.touches(&rects[j]) {
                    add_edge(adj, u, items[j].0);
                }
            }
        }
        cond_indices_by_layer.insert(layer.as_str(), (items, grid));
    }

    // Connect each parent cut to overlapping parent conductors on its
    // `below` and `above` layers (matching `cut_connections::Pieces`).
    for &(cut_nid, ref cut_layer, cut_rect) in &nodes.parent_cuts {
        let Some(spec) = rules.cut_spec(cut_layer) else {
            continue;
        };
        for layer in spec.below.iter().chain([&spec.above]) {
            if let Some((items, grid)) = cond_indices_by_layer.get(layer.as_str()) {
                for j in grid.near(&cut_rect) {
                    if items[j].1.overlaps(&cut_rect) {
                        add_edge(adj, cut_nid, items[j].0);
                    }
                }
            }
        }
    }
}

/// A connected piece of parent wires and terminals on one layer.
struct WireTerminalPiece {
    nodes: Vec<(usize, Rect)>,
    region: Region,
}

/// Groups one layer's wire/terminal nodes into connected pieces.
fn wire_terminal_pieces(items: &[(usize, Rect)]) -> Vec<WireTerminalPiece> {
    let rects: Vec<Rect> = items.iter().map(|&(_, r)| r).collect();
    let groups = geometry::regions(&rects);
    let mut pieces = Vec::with_capacity(groups.len());
    for group in groups {
        let group_nodes: Vec<(usize, Rect)> = group.iter().map(|&k| items[k]).collect();
        let group_rects: Vec<Rect> = group.iter().map(|&k| items[k].1).collect();
        let reg = Region::from_rects(group_rects).unwrap_or_else(|_| Region::empty());
        if !reg.is_empty() {
            pieces.push(WireTerminalPiece {
                nodes: group_nodes,
                region: reg,
            });
        }
    }
    pieces
}

/// The same-layer attachments of a net's child pins, layer by layer.
struct PinJoins<'a> {
    net: &'a str,
    rules: &'a WiringRules,
    nodes: &'a NetNodes,
    adj: &'a mut [Vec<usize>],
    attachments: Vec<AttachmentEvent>,
}

impl PinJoins<'_> {
    /// Same-layer parent wire/terminal attachments (continuous shared
    /// cross-section >= min_width_nm; strictly excludes via pads, forwarded
    /// copies, and finishing additions) and direct mating seams between pins
    /// of DIFFERENT child instances. Returns the metal of the layer that vias
    /// may land on besides a single pin.
    fn join_layer(&mut self, layer: &str, pin_indices: &[usize]) -> LayerSurfaces {
        // Parent wire/terminal union regions (excluding via pads, forwarded
        // copies, and finishing shapes) for both same-layer wire attachment
        // and checking whether a non-qualifying via is already supported on
        // parent wire/terminal metal.
        let items: &[(usize, Rect)] = self
            .nodes
            .wire_terminal_by_layer
            .get(layer)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let wire_pieces = wire_terminal_pieces(items);
        let wires =
            Region::from_rects(items.iter().map(|&(_, r)| r)).unwrap_or_else(|_| Region::empty());

        let wire_pin_adj = self.attach_pins_to_wires(layer, pin_indices, &wire_pieces);
        self.join_mating_pins(layer, pin_indices);
        LayerSurfaces {
            wires,
            wire_pin: self.wire_pin_surfaces(pin_indices, &wire_pieces, &wire_pin_adj),
        }
    }

    /// Attaches each pin to the wire pieces that it joins. Returns the joins
    /// as edges between the wire pieces, numbered first, and the pins after
    /// them.
    fn attach_pins_to_wires(
        &mut self,
        layer: &str,
        pin_indices: &[usize],
        wire_pieces: &[WireTerminalPiece],
    ) -> Vec<Vec<usize>> {
        let min_w = self.rules.min_width_nm(layer);
        let w_count = wire_pieces.len();
        let mut wire_pin_adj: Vec<Vec<usize>> = vec![Vec::new(); w_count + pin_indices.len()];
        for (local_s, &s_idx) in pin_indices.iter().enumerate() {
            let pin = &self.nodes.placed_pins[s_idx];
            for (w_idx, piece) in wire_pieces.iter().enumerate() {
                if let Some(witness) = same_layer_join_witness(&piece.region, &pin.region, min_w) {
                    let mut attached = false;
                    for &(wire_nid, wire_rect) in &piece.nodes {
                        if rect_contacts_join_witness(wire_rect, witness) {
                            add_edge(self.adj, pin.node_id, wire_nid);
                            attached = true;
                        }
                    }
                    if !attached && let Some(&(rep_wire_node, _)) = piece.nodes.first() {
                        add_edge(self.adj, pin.node_id, rep_wire_node);
                    }
                    let w_rect = witness.to_proto_rect();
                    self.attachments
                        .push(pin.attachment(self.net, Some(w_rect), 0));
                    add_edge(&mut wire_pin_adj, w_idx, w_count + local_s);
                }
            }
        }
        wire_pin_adj
    }

    /// Direct mating seams between pins of DIFFERENT child instances on the
    /// same net and layer.
    fn join_mating_pins(&mut self, layer: &str, pin_indices: &[usize]) {
        let min_w = self.rules.min_width_nm(layer);
        for (a, &idx_a) in pin_indices.iter().enumerate() {
            let pin_a = &self.nodes.placed_pins[idx_a];
            for &idx_b in &pin_indices[a + 1..] {
                let pin_b = &self.nodes.placed_pins[idx_b];
                if pin_a.instance == pin_b.instance {
                    continue;
                }
                if let Some(witness) = same_layer_join_witness(&pin_a.region, &pin_b.region, min_w)
                {
                    add_edge(self.adj, pin_a.node_id, pin_b.node_id);
                    let w_rect = witness.to_proto_rect();
                    for pin in [pin_a, pin_b] {
                        self.attachments
                            .push(pin.attachment(self.net, Some(w_rect.clone()), 0));
                    }
                }
            }
        }
    }

    /// Composite wire+pin surfaces formed by genuine wire-to-pin joins
    /// (requires at least one wire piece and at least one child pin).
    fn wire_pin_surfaces(
        &self,
        pin_indices: &[usize],
        wire_pieces: &[WireTerminalPiece],
        wire_pin_adj: &[Vec<usize>],
    ) -> Vec<CompositeLandingSurface> {
        #[derive(Default)]
        struct JoinedPieces {
            has_wire: bool,
            pin_indices: HashSet<usize>,
            rects: Vec<Rect>,
        }
        let ws_comp = compute_components(wire_pin_adj);
        let mut ws_groups: BTreeMap<CompId, JoinedPieces> = BTreeMap::new();
        for (w_idx, piece) in wire_pieces.iter().enumerate() {
            let group = ws_groups.entry(ws_comp[w_idx]).or_default();
            group.has_wire = true;
            group.rects.extend(piece.region.rects());
        }
        for (local_s, &s_idx) in pin_indices.iter().enumerate() {
            let group = ws_groups
                .entry(ws_comp[wire_pieces.len() + local_s])
                .or_default();
            group.pin_indices.insert(s_idx);
            group
                .rects
                .extend(self.nodes.placed_pins[s_idx].region.rects());
        }
        let mut surfaces: Vec<CompositeLandingSurface> = Vec::new();
        for group in ws_groups.into_values() {
            if group.has_wire
                && !group.pin_indices.is_empty()
                && let Ok(region) = Region::from_rects(group.rects)
                && !region.is_empty()
            {
                surfaces.push(CompositeLandingSurface {
                    region,
                    pin_indices: group.pin_indices,
                });
            }
        }
        surfaces
    }
}

/// Sorts attachments deterministically.
fn sort_attachments(attachments: &mut [AttachmentEvent]) {
    attachments.sort_by(|a, b| {
        (
            a.instance.as_str(),
            a.port.as_str(),
            a.pin_key.as_str(),
            a.layer.as_str(),
            a.cut_count,
            a.rect.as_option().map(|r| (r.x0, r.y0, r.x1, r.y1)),
        )
            .cmp(&(
                b.instance.as_str(),
                b.port.as_str(),
                b.pin_key.as_str(),
                b.layer.as_str(),
                b.cut_count,
                b.rect.as_option().map(|r| (r.x0, r.y0, r.x1, r.y1)),
            ))
    });
}

#[cfg(test)]
#[path = "graph_builder_tests.rs"]
mod tests;
