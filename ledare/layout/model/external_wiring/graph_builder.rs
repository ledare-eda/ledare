// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Building one net's external wiring graph from the parent's drawing bindings
//! and the sites of its placed children.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use buffa::{EnumValue, MessageField};
use cut_connections::Index as RectGridIndex;
use geometry::Rect;
use physical_interface::region::Region;
use physical_interface_rust_proto::ledare::{
    AttachmentEvent, ContributionKind, DrawingBindings, InterfaceCheckEntry,
    InterfaceCheckEntryKind, InterfaceCheckStatus, InterfaceDiagnostic, LayerOwnership,
    PrivateSite,
};

use crate::PlacedChildInput;
use crate::layer_support::ComponentLayerSupport;
use crate::locations::{LocationLookup, opt_loc, strip_scope_prefix};
use crate::net_graph::{
    CompId, FinishingShapeInfo, GraphNode, GraphNodeKind, NetGraph, PlacedSiteInfo, add_edge,
    compute_components, compute_components_excluding,
};
use crate::rules::{
    WiringRules, pi_rect_checked, rect_contacts_join_witness, rect_enclosed_in_region,
    same_layer_join_witness,
};
use crate::via_landings::{
    CompositeLandingSurface, ViaGroup, attach_composite_via_landing, bounding_box_of,
    qualifying_composite_site_indices, to_pi_rect,
};

/// Builds the external wiring graph for a single net `net`:
/// - Parent non-excluded wires, terminals, via pads, and cuts (excluding
///   forwarded copies and finishing shapes).
/// - One node per placed checked child site on `net` (no internal child edges).
/// - Parent-to-parent connectivity (same-layer touching + cut overlap).
/// - Attachment edges: layer-wise via landings, same-layer wire/terminal joins
///   (`>= min_width_nm`), and direct mating seams between sites of different
///   instances (`>= min_width_nm`).
#[allow(clippy::too_many_arguments)]
pub(super) fn build_net_graph(
    net: &str,
    rules: &WiringRules,
    drawing_bindings: &DrawingBindings,
    excluded_finishing_shapes: &HashSet<u32>,
    pure_forwarded_copy_shapes: &HashSet<u32>,
    ownership_by_shape: &HashMap<u32, Vec<&LayerOwnership>>,
    finishing_shapes: &[FinishingShapeInfo],
    children_by_inst: &BTreeMap<&str, PlacedChildInput<'_>>,
    inst_connections: &HashMap<(&str, &str), &str>,
    locations: &LocationLookup<'_>,
) -> NetGraph {
    let mut nodes: Vec<GraphNode> = Vec::new();
    let mut shape_to_nodes: HashMap<u32, Vec<usize>> = HashMap::new();
    let mut via_groups: BTreeMap<(String, String), ViaGroup> = BTreeMap::new();

    // Parent conductor nodes indexed by layer for parent-to-parent connectivity.
    let mut parent_conductors_by_layer: BTreeMap<String, Vec<(usize, Rect)>> = BTreeMap::new();
    // Parent wire/terminal nodes ONLY (excluding via pads!) for same-layer site joins.
    let mut wire_terminal_by_layer: BTreeMap<String, Vec<(usize, Rect)>> = BTreeMap::new();
    // Parent cuts for parent-to-parent cut connectivity.
    let mut parent_cuts: Vec<(usize, String, Rect)> = Vec::new();

    let mut seen_contrib_shapes: HashSet<u32> = HashSet::new();

    // 1. Collect pre-union parent contributions from `run_contributions`,
    //    excluding forwarded copies and finishing additions.
    for rc in &drawing_bindings.run_contributions {
        if rc.net != net || excluded_finishing_shapes.contains(&rc.shape_index) {
            continue;
        }
        let kind = rc
            .kind
            .as_known()
            .unwrap_or(ContributionKind::CONTRIBUTION_KIND_UNSPECIFIED);
        if matches!(
            kind,
            ContributionKind::CONTRIBUTION_FORWARDED_COPY
                | ContributionKind::CONTRIBUTION_RELAXED_STRIP
                | ContributionKind::CONTRIBUTION_END_PAD
                | ContributionKind::CONTRIBUTION_NOTCH_FILL
        ) {
            continue;
        }
        let Some(rect) = pi_rect_checked(rc.rect.as_option()) else {
            continue;
        };
        seen_contrib_shapes.insert(rc.shape_index);
        match kind {
            ContributionKind::CONTRIBUTION_VIA_CUT => {
                if !rules.is_cut(&rc.layer) {
                    continue;
                }
                let via_key =
                    resolve_via_key(rc.shape_index, &rc.scope, true, false, ownership_by_shape);
                let via_name = via_key.1.clone();
                let nid = nodes.len();
                nodes.push(GraphNode {
                    label: format!("via_cut:{via_name}:{}", rc.layer),
                    kind: GraphNodeKind::ParentCut,
                });
                shape_to_nodes.entry(rc.shape_index).or_default().push(nid);
                parent_cuts.push((nid, rc.layer.clone(), rect));
                let vg = via_groups.entry(via_key).or_default();
                vg.cuts.push((nid, rc.layer.clone(), rect));
            }
            ContributionKind::CONTRIBUTION_VIA_PAD => {
                if !rules.is_conductor(&rc.layer) {
                    continue;
                }
                let via_key =
                    resolve_via_key(rc.shape_index, &rc.scope, false, true, ownership_by_shape);
                let via_name = via_key.1.clone();
                let nid = nodes.len();
                nodes.push(GraphNode {
                    label: format!("via_pad:{via_name}:{}", rc.layer),
                    kind: GraphNodeKind::ParentViaPad {
                        layer: rc.layer.clone(),
                        rect,
                    },
                });
                shape_to_nodes.entry(rc.shape_index).or_default().push(nid);
                parent_conductors_by_layer
                    .entry(rc.layer.clone())
                    .or_default()
                    .push((nid, rect));
                let vg = via_groups.entry(via_key).or_default();
                vg.pads_by_layer
                    .entry(rc.layer.clone())
                    .or_default()
                    .push((nid, rect));
            }
            ContributionKind::CONTRIBUTION_WIRE
            | ContributionKind::CONTRIBUTION_KIND_UNSPECIFIED => {
                if !rules.is_conductor(&rc.layer) {
                    continue;
                }
                let run_tag = if !rc.run_id.is_empty() {
                    rc.run_id.as_str()
                } else {
                    rc.contribution_id.as_str()
                };
                let nid = nodes.len();
                nodes.push(GraphNode {
                    label: format!("wire:{run_tag}:{}", rc.layer),
                    kind: GraphNodeKind::ParentWire {
                        layer: rc.layer.clone(),
                        rect,
                    },
                });
                shape_to_nodes.entry(rc.shape_index).or_default().push(nid);
                parent_conductors_by_layer
                    .entry(rc.layer.clone())
                    .or_default()
                    .push((nid, rect));
                wire_terminal_by_layer
                    .entry(rc.layer.clone())
                    .or_default()
                    .push((nid, rect));
            }
            ContributionKind::CONTRIBUTION_TERMINAL => {
                let nid = nodes.len();
                nodes.push(GraphNode {
                    label: format!("terminal:{}:{}", rc.run_id, rc.layer),
                    kind: GraphNodeKind::ParentTerminal {
                        layer: rc.layer.clone(),
                        rect,
                    },
                });
                shape_to_nodes.entry(rc.shape_index).or_default().push(nid);
                parent_conductors_by_layer
                    .entry(rc.layer.clone())
                    .or_default()
                    .push((nid, rect));
                wire_terminal_by_layer
                    .entry(rc.layer.clone())
                    .or_default()
                    .push((nid, rect));
            }
            _ => {}
        }
    }

    // 2. Include any non-excluded `LayerOwnership` shapes not already covered by
    //    `run_contributions` (defensive for synthetic test bindings).
    for lo in &drawing_bindings.layer_ownership {
        if lo.net != net
            || excluded_finishing_shapes.contains(&lo.shape_index)
            || pure_forwarded_copy_shapes.contains(&lo.shape_index)
            || seen_contrib_shapes.contains(&lo.shape_index)
        {
            continue;
        }
        let Some(rect) = pi_rect_checked(lo.rect.as_option()) else {
            continue;
        };
        seen_contrib_shapes.insert(lo.shape_index);
        if lo.is_via_cut && rules.is_cut(&lo.layer) {
            let via_name = if !lo.via_name.is_empty() {
                lo.via_name.clone()
            } else {
                format!("cut:{}", lo.shape_index)
            };
            let via_key = (lo.scope.clone(), via_name.clone());
            let nid = nodes.len();
            nodes.push(GraphNode {
                label: format!("via_cut:{via_name}:{}", lo.layer),
                kind: GraphNodeKind::ParentCut,
            });
            shape_to_nodes.entry(lo.shape_index).or_default().push(nid);
            parent_cuts.push((nid, lo.layer.clone(), rect));
            let vg = via_groups.entry(via_key).or_default();
            vg.cuts.push((nid, lo.layer.clone(), rect));
        } else if lo.is_via_pad && rules.is_conductor(&lo.layer) {
            let via_name = if !lo.via_name.is_empty() {
                lo.via_name.clone()
            } else {
                format!("pad:{}", lo.shape_index)
            };
            let via_key = (lo.scope.clone(), via_name.clone());
            let nid = nodes.len();
            nodes.push(GraphNode {
                label: format!("via_pad:{via_name}:{}", lo.layer),
                kind: GraphNodeKind::ParentViaPad {
                    layer: lo.layer.clone(),
                    rect,
                },
            });
            shape_to_nodes.entry(lo.shape_index).or_default().push(nid);
            parent_conductors_by_layer
                .entry(lo.layer.clone())
                .or_default()
                .push((nid, rect));
            let vg = via_groups.entry(via_key).or_default();
            vg.pads_by_layer
                .entry(lo.layer.clone())
                .or_default()
                .push((nid, rect));
        } else if !lo.is_via_cut && !lo.is_via_pad && rules.is_conductor(&lo.layer) {
            let nid = nodes.len();
            nodes.push(GraphNode {
                label: format!("wire:{}:{}", lo.owner_id, lo.layer),
                kind: GraphNodeKind::ParentWire {
                    layer: lo.layer.clone(),
                    rect,
                },
            });
            shape_to_nodes.entry(lo.shape_index).or_default().push(nid);
            parent_conductors_by_layer
                .entry(lo.layer.clone())
                .or_default()
                .push((nid, rect));
            wire_terminal_by_layer
                .entry(lo.layer.clone())
                .or_default()
                .push((nid, rect));
        }
    }

    // 3. Ensure every physical parent `TerminalPiece` on `net` has a node.
    for tp in &drawing_bindings.terminal_pieces {
        if tp.net != net || excluded_finishing_shapes.contains(&tp.shape_index) {
            continue;
        }
        if shape_to_nodes.contains_key(&tp.shape_index) {
            continue;
        }
        let Some(rect) = pi_rect_checked(tp.rect.as_option()) else {
            continue;
        };
        let nid = nodes.len();
        let ep_label = if tp.endpoints.is_empty() {
            format!("{}.{}", tp.owner, tp.terminal)
        } else {
            tp.endpoints.join(",")
        };
        nodes.push(GraphNode {
            label: format!("terminal:{ep_label}:{}", tp.layer),
            kind: GraphNodeKind::ParentTerminal {
                layer: tp.layer.clone(),
                rect,
            },
        });
        shape_to_nodes.entry(tp.shape_index).or_default().push(nid);
        parent_conductors_by_layer
            .entry(tp.layer.clone())
            .or_default()
            .push((nid, rect));
        wire_terminal_by_layer
            .entry(tp.layer.clone())
            .or_default()
            .push((nid, rect));
    }

    // 4. Create one node per placed checked child `(instance, port, site_key)`
    //    connected to `net` (including optional sites; never adding internal
    //    edges between different sites or pins of the child).
    let mut placed_sites: Vec<PlacedSiteInfo> = Vec::new();
    let mut child_site_index: HashMap<(String, String, String), usize> = HashMap::new();
    let mut sites_by_layer: BTreeMap<String, Vec<usize>> = BTreeMap::new();

    for (&inst_name, child) in children_by_inst {
        for cport in &child.interface.ports {
            if inst_connections.get(&(inst_name, cport.name.as_str())) != Some(&net) {
                continue;
            }
            for site in &cport.sites {
                let Some(proto_reg) = site.region.as_option() else {
                    continue;
                };
                let Ok(local_reg) = Region::from_proto_normalized(proto_reg) else {
                    continue;
                };
                let Ok(transformed_reg) = local_reg.transform(&child.transform) else {
                    continue;
                };
                if transformed_reg.is_empty() {
                    continue;
                }
                let nid = nodes.len();
                let label = if site.key.is_empty() {
                    format!("site:{inst_name}.{}@{}", cport.name, site.layer)
                } else {
                    format!(
                        "site:{inst_name}.{}:{}@{}",
                        cport.name, site.key, site.layer
                    )
                };
                nodes.push(GraphNode {
                    label,
                    kind: GraphNodeKind::ChildSite {
                        layer: site.layer.clone(),
                        region: transformed_reg.clone(),
                    },
                });
                let site_idx = placed_sites.len();
                placed_sites.push(PlacedSiteInfo {
                    node_id: nid,
                    instance: inst_name.to_string(),
                    port: cport.name.clone(),
                    site_key: site.key.clone(),
                    layer: site.layer.clone(),
                    region: transformed_reg,
                });
                child_site_index.insert(
                    (inst_name.to_string(), cport.name.clone(), site.key.clone()),
                    site_idx,
                );
                sites_by_layer
                    .entry(site.layer.clone())
                    .or_default()
                    .push(site_idx);
            }
        }
    }

    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];

    // 5. Connect parent-to-parent conductors on the same layer via touching /
    //    overlapping rectangles (`Rect::touches`, excluding corner-only contact,
    //    matching `geometry::regions` and finish).
    let mut cond_indices_by_layer: HashMap<String, (Vec<(usize, Rect)>, RectGridIndex)> =
        HashMap::new();
    for (layer, items) in &parent_conductors_by_layer {
        let rects: Vec<Rect> = items.iter().map(|&(_, r)| r).collect();
        let grid = RectGridIndex::new(&rects);
        for (i, &(u, ri)) in items.iter().enumerate() {
            for j in grid.near(&ri) {
                if j > i && ri.touches(&rects[j]) {
                    add_edge(&mut adj, u, items[j].0);
                }
            }
        }
        cond_indices_by_layer.insert(layer.clone(), (items.clone(), grid));
    }

    // 6. Connect each parent cut to overlapping parent conductors on its
    //    `below` and `above` layers (matching `cut_connections::Pieces`).
    for &(cut_nid, ref cut_layer, cut_rect) in &parent_cuts {
        let Some(spec) = rules.cut_spec(cut_layer) else {
            continue;
        };
        for low_layer in &spec.below {
            if let Some((items, grid)) = cond_indices_by_layer.get(low_layer) {
                for j in grid.near(&cut_rect) {
                    if items[j].1.overlaps(&cut_rect) {
                        add_edge(&mut adj, cut_nid, items[j].0);
                    }
                }
            }
        }
        if let Some((items, grid)) = cond_indices_by_layer.get(&spec.above) {
            for j in grid.near(&cut_rect) {
                if items[j].1.overlaps(&cut_rect) {
                    add_edge(&mut adj, cut_nid, items[j].0);
                }
            }
        }
    }

    // Precompute parent wire/terminal union regions per layer (excluding via
    // pads, forwarded copies, and finishing shapes) for both same-layer wire
    // attachment and checking whether a non-qualifying via is already supported
    // on parent wire/terminal metal.
    struct WireTerminalPiece {
        nodes: Vec<(usize, Rect)>,
        region: Region,
    }
    let mut wire_terminal_pieces_by_layer: BTreeMap<String, Vec<WireTerminalPiece>> =
        BTreeMap::new();
    let mut wire_terminal_union_by_layer: HashMap<String, Region> = HashMap::new();
    for (layer, items) in &wire_terminal_by_layer {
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
        let full_union = Region::from_rects(rects).unwrap_or_else(|_| Region::empty());
        wire_terminal_pieces_by_layer.insert(layer.clone(), pieces);
        wire_terminal_union_by_layer.insert(layer.clone(), full_union);
    }

    let mut attachments: Vec<AttachmentEvent> = Vec::new();
    let mut landing_violations: Vec<InterfaceCheckEntry> = Vec::new();

    // Connected same-layer wire+site surfaces formed by genuine same-layer
    // wire-to-site joins (strictly excluding via pads, forwarded copies,
    // finishing shapes, and unbridged same-instance site pairs). Verified
    // composite private-subcell surfaces are evaluated in the second pass from
    // baseline external connectivity (including cross-layer verified bridges)
    // while excluding all deferred vias so no unverified via can bootstrap its
    // own support.
    let mut wire_site_surfaces_by_layer: HashMap<String, Vec<CompositeLandingSurface>> =
        HashMap::new();

    // 7. Attachment check (a): Same-layer parent wire/terminal attachments
    //    (continuous shared cross-section >= min_width_nm; strictly excludes
    //    via pads, forwarded copies, and finishing additions) and direct mating
    //    seams between sites of DIFFERENT child instances.
    for (layer, site_indices) in &sites_by_layer {
        let min_w = rules.min_width_nm(layer);
        let wire_pieces: &[WireTerminalPiece] = wire_terminal_pieces_by_layer
            .get(layer)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let w_count = wire_pieces.len();
        let s_count = site_indices.len();
        let mut wire_site_adj: Vec<Vec<usize>> = vec![Vec::new(); w_count + s_count];

        for (local_s, &s_idx) in site_indices.iter().enumerate() {
            let site = &placed_sites[s_idx];
            for (w_idx, piece) in wire_pieces.iter().enumerate() {
                if let Some(witness) = same_layer_join_witness(&piece.region, &site.region, min_w) {
                    let mut attached = false;
                    for &(wire_nid, wire_rect) in &piece.nodes {
                        if rect_contacts_join_witness(wire_rect, witness) {
                            add_edge(&mut adj, site.node_id, wire_nid);
                            attached = true;
                        }
                    }
                    if !attached && let Some(&(rep_wire_node, _)) = piece.nodes.first() {
                        add_edge(&mut adj, site.node_id, rep_wire_node);
                    }
                    attachments.push(AttachmentEvent {
                        instance: site.instance.clone(),
                        port: site.port.clone(),
                        site_key: site.site_key.clone(),
                        layer: layer.clone(),
                        rect: MessageField::some(witness.to_proto_rect()),
                        cut_count: 0,
                        parent_net: net.to_string(),
                        ..Default::default()
                    });
                    add_edge(&mut wire_site_adj, w_idx, w_count + local_s);
                }
            }
        }

        // Direct mating seams between sites of DIFFERENT child instances on
        // the same net and layer.
        for a in 0..s_count {
            let site_a = &placed_sites[site_indices[a]];
            for b in (a + 1)..s_count {
                let site_b = &placed_sites[site_indices[b]];
                if site_a.instance == site_b.instance {
                    continue;
                }
                if let Some(witness) =
                    same_layer_join_witness(&site_a.region, &site_b.region, min_w)
                {
                    add_edge(&mut adj, site_a.node_id, site_b.node_id);
                    let w_rect = witness.to_proto_rect();
                    attachments.push(AttachmentEvent {
                        instance: site_a.instance.clone(),
                        port: site_a.port.clone(),
                        site_key: site_a.site_key.clone(),
                        layer: layer.clone(),
                        rect: MessageField::some(w_rect.clone()),
                        cut_count: 0,
                        parent_net: net.to_string(),
                        ..Default::default()
                    });
                    attachments.push(AttachmentEvent {
                        instance: site_b.instance.clone(),
                        port: site_b.port.clone(),
                        site_key: site_b.site_key.clone(),
                        layer: layer.clone(),
                        rect: MessageField::some(w_rect),
                        cut_count: 0,
                        parent_net: net.to_string(),
                        ..Default::default()
                    });
                }
            }
        }

        // Composite wire+site surfaces formed by genuine wire-to-site joins
        // (requires at least one wire piece and at least one child site).
        let mut surfaces: Vec<CompositeLandingSurface> = Vec::new();
        let ws_comp = compute_components(&wire_site_adj);
        let mut ws_groups: BTreeMap<CompId, (bool, HashSet<usize>, Vec<Rect>)> = BTreeMap::new();
        for (w_idx, piece) in wire_pieces.iter().enumerate() {
            let entry = ws_groups.entry(ws_comp[w_idx]).or_default();
            entry.0 = true;
            entry.2.extend(piece.region.rects().iter().copied());
        }
        for (local_s, &s_idx) in site_indices.iter().enumerate() {
            let entry = ws_groups.entry(ws_comp[w_count + local_s]).or_default();
            entry.1.insert(s_idx);
            entry
                .2
                .extend(placed_sites[s_idx].region.rects().iter().copied());
        }
        for (_, (has_wire, comp_sites, rects)) in ws_groups {
            if has_wire
                && !comp_sites.is_empty()
                && let Ok(region) = Region::from_rects(rects)
                && !region.is_empty()
            {
                surfaces.push(CompositeLandingSurface {
                    region,
                    site_indices: comp_sites,
                });
            }
        }

        if !surfaces.is_empty() {
            wire_site_surfaces_by_layer.insert(layer.clone(), surfaces);
        }
    }

    // 8. Attachment check (b): Layer-wise parent via landings on child sites.
    //
    //    Evaluated in two stratified passes so verified private-subcell
    //    surfaces can witness genuine cross-layer bridges (e.g., two child M1
    //    sites joined through independent M1->M2 vias and an M2 strap inside a
    //    private subcell) without ever letting an unverified via bootstrap its
    //    own support:
    //    - First pass: admit ordinary single-site landings, wire+site composite
    //      landings, pure parent-wire landings, and intermediate pass-through
    //      layers of multi-layer stacks. Defer any other via layer overlapping
    //      child sites without adding cut-to-site edges yet.
    //    - Second pass: compute baseline external components while excluding
    //      every pad and cut of all still-deferred via stacks, admit each
    //      `PrivateSite` on `(net, layer)` wholly backed by non-excluded parent
    //      wire/terminal pieces and child sites in one baseline component, and
    //      evaluate deferred vias against those verified surfaces (repeating
    //      only while strictly more nested private landings qualify).
    struct DeferredViaLayer<'a> {
        scope: &'a str,
        via_name: &'a str,
        vg: &'a ViaGroup,
        layer: String,
        overlapped_site_indices: Vec<usize>,
        cuts_on_layer: Vec<(usize, &'a str, Rect)>,
        pads_on_layer: &'a [(usize, Rect)],
    }
    let mut deferred_vias: Vec<DeferredViaLayer<'_>> = Vec::new();
    let mut via_attachments: Vec<((&str, &str), AttachmentEvent)> = Vec::new();

    for ((scope, via_name), vg) in &via_groups {
        // Gather every conductor layer participating in this via stack (any
        // endpoint layer of its cuts, plus any layer carrying its via pads).
        let mut layers: BTreeSet<String> = BTreeSet::new();
        for (_, cut_layer, _) in &vg.cuts {
            if let Some(spec) = rules.cut_spec(cut_layer) {
                for b in &spec.below {
                    layers.insert(b.clone());
                }
                if !spec.above.is_empty() {
                    layers.insert(spec.above.clone());
                }
            }
        }
        for pad_layer in vg.pads_by_layer.keys() {
            layers.insert(pad_layer.clone());
        }

        for layer in layers {
            let Some(site_indices) = sites_by_layer.get(&layer) else {
                continue;
            };
            let cuts_on_layer: Vec<(usize, &str, Rect)> = vg
                .cuts
                .iter()
                .filter(|(_, cl, _)| {
                    rules
                        .cut_spec(cl)
                        .is_some_and(|sp| sp.touches_layer(&layer))
                })
                .map(|(nid, cl, r)| (*nid, cl.as_str(), *r))
                .collect();
            let pads_on_layer: &[(usize, Rect)] = vg
                .pads_by_layer
                .get(&layer)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            if cuts_on_layer.is_empty() && pads_on_layer.is_empty() {
                continue;
            }

            // A qualifying single-site via landing on `(layer, site)` requires:
            // - at least one actual cut touching `layer`,
            // - every required `ViaPad` of this via on `layer` contained in `site.region`,
            // - every participating cut enclosed (sides/ends) within `site.region`.
            let mut qualifying_sites: Vec<usize> = Vec::new();
            if !cuts_on_layer.is_empty() {
                for &s_idx in site_indices {
                    let site = &placed_sites[s_idx];
                    let pads_ok = pads_on_layer
                        .iter()
                        .all(|&(_, pad)| site.region.contains_rect(&pad));
                    if !pads_ok {
                        continue;
                    }
                    let cuts_ok = cuts_on_layer.iter().all(|&(_, cut_layer, cut_rect)| {
                        let (sides, ends) = rules.cut_enclosure(&layer, cut_layer);
                        rect_enclosed_in_region(&site.region, &cut_rect, sides, ends)
                    });
                    if cuts_ok {
                        qualifying_sites.push(s_idx);
                    }
                }
            }

            if !qualifying_sites.is_empty() {
                let landing_bbox = bounding_box_of(
                    cuts_on_layer
                        .iter()
                        .map(|&(_, _, r)| r)
                        .chain(pads_on_layer.iter().map(|&(_, r)| r)),
                );
                for &s_idx in &qualifying_sites {
                    let site = &placed_sites[s_idx];
                    for &(cut_nid, _, _) in &cuts_on_layer {
                        add_edge(&mut adj, site.node_id, cut_nid);
                    }
                    via_attachments.push((
                        (scope.as_str(), via_name.as_str()),
                        AttachmentEvent {
                            instance: site.instance.clone(),
                            port: site.port.clone(),
                            site_key: site.site_key.clone(),
                            layer: layer.clone(),
                            rect: landing_bbox.map(to_pi_rect).into(),
                            cut_count: cuts_on_layer.len() as u32,
                            parent_net: net.to_string(),
                            ..Default::default()
                        },
                    ));
                }
                continue;
            }

            let overlapped_site_indices: Vec<usize> = site_indices
                .iter()
                .copied()
                .filter(|&s_idx| {
                    let site = &placed_sites[s_idx];
                    pads_on_layer
                        .iter()
                        .any(|&(_, pad)| site.region.overlaps_interior_rect(&pad))
                        || cuts_on_layer
                            .iter()
                            .any(|&(_, _, cut)| site.region.overlaps_interior_rect(&cut))
                })
                .collect();

            if overlapped_site_indices.is_empty() {
                continue;
            }

            let qualified_wire_site_indices =
                wire_site_surfaces_by_layer
                    .get(&layer)
                    .and_then(|surfaces| {
                        qualifying_composite_site_indices(
                            &layer,
                            rules,
                            surfaces,
                            &cuts_on_layer,
                            pads_on_layer,
                        )
                    });
            if let Some(allowed_sites) = qualified_wire_site_indices {
                let target_sites: Vec<usize> = overlapped_site_indices
                    .iter()
                    .copied()
                    .filter(|s_idx| allowed_sites.contains(s_idx))
                    .collect();
                let mut local_attachments = Vec::new();
                attach_composite_via_landing(
                    net,
                    &layer,
                    &target_sites,
                    &cuts_on_layer,
                    pads_on_layer,
                    &placed_sites,
                    &mut adj,
                    &mut local_attachments,
                );
                for ev in local_attachments {
                    via_attachments.push(((scope.as_str(), via_name.as_str()), ev));
                }
                continue;
            }

            let supported_by_parent_wire =
                wire_terminal_union_by_layer
                    .get(&layer)
                    .is_some_and(|wire_reg| {
                        !cuts_on_layer.is_empty()
                            && pads_on_layer
                                .iter()
                                .all(|&(_, pad)| wire_reg.contains_rect(&pad))
                            && cuts_on_layer.iter().all(|&(_, cut_layer, cut_rect)| {
                                let (sides, ends) = rules.cut_enclosure(&layer, cut_layer);
                                rect_enclosed_in_region(wire_reg, &cut_rect, sides, ends)
                            })
                    });
            if supported_by_parent_wire {
                continue;
            }

            let has_cut_below = cuts_on_layer
                .iter()
                .any(|&(_, cl, _)| rules.cut_spec(cl).is_some_and(|sp| sp.is_above(&layer)));
            let has_cut_above = cuts_on_layer
                .iter()
                .any(|&(_, cl, _)| rules.cut_spec(cl).is_some_and(|sp| sp.is_below(&layer)));
            let intermediate_stack_layer = if has_cut_below && has_cut_above {
                let pad_union = Region::from_rects(pads_on_layer.iter().map(|&(_, r)| r))
                    .unwrap_or_else(|_| Region::empty());
                cuts_on_layer.iter().all(|&(_, cut_layer, cut_rect)| {
                    let (sides, ends) = rules.cut_enclosure(&layer, cut_layer);
                    rect_enclosed_in_region(&pad_union, &cut_rect, sides, ends)
                })
            } else {
                false
            };
            if intermediate_stack_layer {
                continue;
            }

            deferred_vias.push(DeferredViaLayer {
                scope: scope.as_str(),
                via_name: via_name.as_str(),
                vg,
                layer,
                overlapped_site_indices,
                cuts_on_layer,
                pads_on_layer,
            });
        }
    }

    // Second pass: evaluate deferred vias against verified private-subcell
    // surfaces backed by baseline external components (excluding all
    // still-deferred vias' own pads and cuts).
    let mut failed_via_excluded: Option<Vec<bool>> = None;
    let mut failed_via_keys: HashSet<(&str, &str)> = HashSet::new();
    if !deferred_vias.is_empty() {
        let has_private_sites = !drawing_bindings.private_sites.is_empty();
        if has_private_sites {
            loop {
                let mut excluded = vec![false; nodes.len()];
                for d in &deferred_vias {
                    d.vg.mark_nodes_excluded(&mut excluded);
                }
                let baseline_comp_of = compute_components_excluding(&adj, &excluded);

                let deferred_layers: BTreeSet<String> =
                    deferred_vias.iter().map(|d| d.layer.clone()).collect();
                let mut verified_private_surfaces: HashMap<String, Vec<CompositeLandingSurface>> =
                    HashMap::new();

                for layer in &deferred_layers {
                    let Some(site_indices) = sites_by_layer.get(layer.as_str()) else {
                        continue;
                    };
                    let private_on_layer: Vec<&PrivateSite> = drawing_bindings
                        .private_sites
                        .iter()
                        .filter(|ps| ps.layer == *layer)
                        .collect();
                    if private_on_layer.is_empty() {
                        continue;
                    }

                    let mut parent_shapes: Vec<(CompId, String, Rect)> = Vec::new();
                    if let Some(items) = wire_terminal_by_layer.get(layer.as_str()) {
                        for &(nid, rect) in items {
                            let cid = baseline_comp_of[nid];
                            if cid != usize::MAX {
                                parent_shapes.push((cid, nodes[nid].label.clone(), rect));
                            }
                        }
                    }
                    let mut child_sites: Vec<(CompId, usize, String, String, Region)> = Vec::new();
                    for &s_idx in site_indices {
                        let site = &placed_sites[s_idx];
                        let cid = baseline_comp_of[site.node_id];
                        if cid != usize::MAX {
                            child_sites.push((
                                cid,
                                s_idx,
                                site.instance.clone(),
                                site.display_name(),
                                site.region.clone(),
                            ));
                        }
                    }
                    let Some(layer_support) =
                        ComponentLayerSupport::from_parts(parent_shapes, Vec::new(), child_sites)
                    else {
                        continue;
                    };

                    let mut surfaces: Vec<CompositeLandingSurface> = Vec::new();
                    for ps in private_on_layer {
                        let Some(proto_reg) = ps.region.as_option() else {
                            continue;
                        };
                        let Ok(ps_reg) = Region::from_proto_normalized(proto_reg) else {
                            continue;
                        };
                        if ps_reg.is_empty() {
                            continue;
                        }
                        if let Some(cid) = layer_support.covering_component(&ps_reg, false) {
                            surfaces.push(CompositeLandingSurface {
                                region: ps_reg,
                                site_indices: layer_support.child_sites_for_comp(cid),
                            });
                        }
                    }
                    if !surfaces.is_empty() {
                        verified_private_surfaces.insert(layer.clone(), surfaces);
                    }
                }

                let mut newly_verified = false;
                let mut still_deferred: Vec<DeferredViaLayer<'_>> =
                    Vec::with_capacity(deferred_vias.len());
                for d in deferred_vias {
                    let qualified_sites =
                        verified_private_surfaces
                            .get(d.layer.as_str())
                            .and_then(|surfaces| {
                                qualifying_composite_site_indices(
                                    &d.layer,
                                    rules,
                                    surfaces,
                                    &d.cuts_on_layer,
                                    d.pads_on_layer,
                                )
                            });
                    if let Some(allowed_sites) = qualified_sites {
                        let target_sites: Vec<usize> = d
                            .overlapped_site_indices
                            .iter()
                            .copied()
                            .filter(|s_idx| allowed_sites.contains(s_idx))
                            .collect();
                        let mut local_attachments = Vec::new();
                        attach_composite_via_landing(
                            net,
                            &d.layer,
                            &target_sites,
                            &d.cuts_on_layer,
                            d.pads_on_layer,
                            &placed_sites,
                            &mut adj,
                            &mut local_attachments,
                        );
                        for ev in local_attachments {
                            via_attachments.push(((d.scope, d.via_name), ev));
                        }
                        newly_verified = true;
                    } else {
                        still_deferred.push(d);
                    }
                }
                deferred_vias = still_deferred;
                if !newly_verified || deferred_vias.is_empty() {
                    break;
                }
            }
        }

        // Record failed via stacks so their cuts and pads stay excluded from
        // the verified connectivity graph used by policy coverage,
        // `can_leave_open`, internal-net checks, private-site support, and
        // witness path reconstruction.
        if !deferred_vias.is_empty() {
            let mut excluded = vec![false; nodes.len()];
            for d in &deferred_vias {
                d.vg.mark_nodes_excluded(&mut excluded);
                failed_via_keys.insert((d.scope, d.via_name));
            }
            failed_via_excluded = Some(excluded);
        }

        // Report failed requested landings even when another route supplies the
        // feed, using normalized local names to resolve nested private scopes.
        for d in deferred_vias {
            let overlapped_sites: Vec<&PlacedSiteInfo> = d
                .overlapped_site_indices
                .iter()
                .map(|&s_idx| &placed_sites[s_idx])
                .collect();
            let site_names: Vec<String> =
                overlapped_sites.iter().map(|s| s.display_name()).collect();
            let local_via_name = strip_scope_prefix(d.scope, d.via_name);
            let key_scope = if d.scope.is_empty() {
                local_via_name.to_string()
            } else {
                format!("{}/{local_via_name}", d.scope)
            };
            let detail = if d.cuts_on_layer.is_empty() {
                format!(
                    "parent via pad `{key_scope}` on `{}` (net `{net}`) overlaps \
                     child site(s) [{}] without an actual cut; a via pad cannot attach \
                     as a same-layer wire",
                    d.layer,
                    site_names.join(", ")
                )
            } else if overlapped_sites.len() > 1 {
                format!(
                    "parent via `{key_scope}` on `{}` (net `{net}`) straddles \
                     multiple child sites [{}] instead of landing wholly inside one site",
                    d.layer,
                    site_names.join(", ")
                )
            } else {
                format!(
                    "parent via `{key_scope}` on `{}` (net `{net}`) overlaps child \
                     site `{}` but its required pads or cut enclosures do not lie wholly \
                     within that site's exact region",
                    d.layer, site_names[0]
                )
            };
            let declaring_loc = locations
                .instance_use(&overlapped_sites[0].instance)
                .or_else(|| locations.interface_loc());
            let using_loc = locations
                .via_use(d.scope, d.via_name)
                .or_else(|| declaring_loc.clone());
            landing_violations.push(InterfaceCheckEntry {
                key: format!("external_wiring:via_landing:{net}:{}:{key_scope}", d.layer),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE),
                status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
                occurrence_path: overlapped_sites[0].instance.clone(),
                port: overlapped_sites[0].port.clone(),
                site_key: overlapped_sites[0].site_key.clone(),
                diagnostics: vec![InterfaceDiagnostic {
                    message: detail,
                    rule: "via_landing".to_string(),
                    declaring_location: opt_loc(declaring_loc),
                    using_location: opt_loc(using_loc),
                    ..Default::default()
                }],
                ..Default::default()
            });
        }
    }

    for (via_key, ev) in via_attachments {
        if !failed_via_keys.contains(&via_key) {
            attachments.push(ev);
        }
    }

    // Strip all edges incident to rejected via stacks so only verified
    // connectivity participates in components and witness path reconstruction.
    if let Some(ref excluded) = failed_via_excluded {
        for (u, neighbors) in adj.iter_mut().enumerate() {
            if excluded[u] {
                neighbors.clear();
            } else {
                neighbors.retain(|&v| !excluded[v]);
            }
        }
    }

    // Canonicalize adjacency lists and compute deterministic verified components.
    for neighbors in &mut adj {
        neighbors.sort_unstable();
        neighbors.dedup();
    }
    let comp_of = match failed_via_excluded {
        Some(ref excluded) => compute_components_excluding(&adj, excluded),
        None => compute_components(&adj),
    };

    // Sort attachments deterministically.
    attachments.sort_by(|a, b| {
        (
            a.instance.as_str(),
            a.port.as_str(),
            a.site_key.as_str(),
            a.layer.as_str(),
            a.cut_count,
            a.rect.as_option().map(|r| (r.x0, r.y0, r.x1, r.y1)),
        )
            .cmp(&(
                b.instance.as_str(),
                b.port.as_str(),
                b.site_key.as_str(),
                b.layer.as_str(),
                b.cut_count,
                b.rect.as_option().map(|r| (r.x0, r.y0, r.x1, r.y1)),
            ))
    });

    NetGraph {
        nodes,
        adj,
        comp_of,
        placed_sites,
        child_site_index,
        shape_to_nodes,
        finishing_shapes: finishing_shapes.to_vec(),
        attachments,
        landing_violations,
    }
}

fn resolve_via_key(
    shape_index: u32,
    scope: &str,
    want_cut: bool,
    want_pad: bool,
    ownership_by_shape: &HashMap<u32, Vec<&LayerOwnership>>,
) -> (String, String) {
    if let Some(entries) = ownership_by_shape.get(&shape_index)
        && let Some(lo) = entries
            .iter()
            .find(|lo| (want_cut && lo.is_via_cut) || (want_pad && lo.is_via_pad))
            .or_else(|| entries.first())
    {
        let name = if !lo.via_name.is_empty() {
            lo.via_name.clone()
        } else if !lo.owner_id.is_empty() {
            lo.owner_id.clone()
        } else {
            format!("shape:{shape_index}")
        };
        return (lo.scope.clone(), name);
    }
    (scope.to_string(), format!("shape:{shape_index}"))
}

#[cfg(test)]
#[path = "graph_builder_tests.rs"]
mod tests;
