// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Which component backs each site that the parent publishes.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use buffa::EnumValue;
use geometry::Rect;
use physical_interface::region::Region;
use physical_interface_rust_proto::ledare::{
    ForwardedCopy, InterfaceCheckEntry, InterfaceCheckEntryKind, InterfaceCheckStatus,
    InterfaceDiagnostic, InterfacePort, Site, SourceLocation,
};

use crate::layer_support::contributing_component_indices;
use crate::locations::{LocationLookup, opt_loc};
use crate::net_graph::{CompId, GraphNodeKind, NetGraph, PlacedSiteInfo};
use crate::rules::pi_rect_checked;

/// Resolves a published parent port site to the single external component that
/// supports every point of its advertised region on `site.layer`.
///
/// Rejects:
/// - unions or exports whose child-site origins belong to different external
///   components (lacking a genuine external join),
/// - exports whose advertised region spans multiple disconnected components,
/// - exports leaving an uncovered gap on `site.layer` (an external bridge on
///   another layer cannot fill a gap on `site.layer`).
pub(super) fn resolve_public_site_support(
    port: &InterfacePort,
    site: &Site,
    net_graph: &NetGraph,
    forwarded_copies: &[ForwardedCopy],
    locations: &LocationLookup<'_>,
) -> Result<(CompId, usize), Box<InterfaceCheckEntry>> {
    let site_label = if site.key.is_empty() {
        port.name.clone()
    } else {
        format!("{}:{}", port.name, site.key)
    };
    let site_decl_loc = locations.site_decl(&port.name, &site.key);
    let make_err = |msg: String, rule: &str, using_loc: Option<SourceLocation>| {
        let resolved_using = using_loc.or_else(|| site_decl_loc.clone());
        Box::new(InterfaceCheckEntry {
            key: format!("external_wiring:export:{}:{}", port.name, site.key),
            kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION),
            status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
            port: port.name.clone(),
            site_key: site.key.clone(),
            diagnostics: vec![InterfaceDiagnostic {
                message: msg,
                rule: rule.to_string(),
                declaring_location: opt_loc(site_decl_loc.clone()),
                using_location: opt_loc(resolved_using),
                ..Default::default()
            }],
            ..Default::default()
        })
    };

    let Some(proto_reg) = site.region.as_option() else {
        return Err(make_err(
            format!("published site `{site_label}` has no canonical region"),
            "export_support",
            None,
        ));
    };
    let Ok(site_reg) = Region::from_proto_normalized(proto_reg) else {
        return Err(make_err(
            format!("published site `{site_label}` has an invalid canonical region"),
            "export_support",
            None,
        ));
    };

    // Separate explicit direct-child `site.origins` from overlapping merged
    // `DrawingBindings.forwarded_copies` (e.g. a private subcell `pass_through`
    // combined in a union with a direct child site or parent bridge) so single-
    // component coverage is tested BEFORE diagnosing disconnected operands, and
    // incidental overlap with an unselected forwarded copy does not trigger a
    // false `export_union`.
    let mut explicit_origin_nodes: Vec<usize> = Vec::with_capacity(site.origins.len());
    let mut seen_explicit_nodes: HashSet<usize> = HashSet::new();
    let mut allowed_child_nodes: HashSet<usize> = HashSet::new();
    let mut explicit_origin_comps: BTreeMap<CompId, Vec<String>> = BTreeMap::new();
    let mut explicit_origin_instances: Vec<String> = Vec::new();

    for origin in &site.origins {
        let op_name = if origin.site_key.is_empty() {
            format!("{}.{}", origin.instance, origin.port)
        } else {
            format!("{}.{}:{}", origin.instance, origin.port, origin.site_key)
        };
        let inst_loc = locations.instance_use(&origin.instance);
        let Some(&site_idx) = net_graph.child_site_index.get(&(
            origin.instance.clone(),
            origin.port.clone(),
            origin.site_key.clone(),
        )) else {
            return Err(make_err(
                format!(
                    "published site `{site_label}` references child site operand `{op_name}` \
                     which is not present on net `{}`",
                    port.name
                ),
                "export_union",
                inst_loc,
            ));
        };
        let placed = &net_graph.placed_sites[site_idx];
        if placed.layer != site.layer {
            return Err(make_err(
                format!(
                    "published site `{site_label}` on `{}` references child site operand \
                     `{op_name}` on different layer `{}`",
                    site.layer, placed.layer
                ),
                "export_union",
                inst_loc,
            ));
        }
        let comp = net_graph.comp_of[placed.node_id];
        allowed_child_nodes.insert(placed.node_id);
        if seen_explicit_nodes.insert(placed.node_id) {
            explicit_origin_nodes.push(placed.node_id);
            explicit_origin_comps.entry(comp).or_default().push(op_name);
            if !explicit_origin_instances.contains(&origin.instance) {
                explicit_origin_instances.push(origin.instance.clone());
            }
        }
    }

    if explicit_origin_comps.len() > 1 {
        let groups: Vec<String> = explicit_origin_comps
            .iter()
            .map(|(cid, ops)| format!("component #{cid}: [{}]", ops.join(", ")))
            .collect();
        let first_use = explicit_origin_instances
            .iter()
            .find_map(|inst| locations.instance_use(inst));
        return Err(make_err(
            format!(
                "published site `{site_label}` on `{}` combines child site operands that lack a \
                 genuine external join ({})",
                site.layer,
                groups.join("; ")
            ),
            "export_union",
            first_use,
        ));
    }

    #[derive(Default)]
    struct ForwardedCompGroup {
        nodes: Vec<usize>,
        labels: Vec<String>,
        instances: Vec<String>,
        rects: Vec<Rect>,
    }
    let mut fwd_by_comp: BTreeMap<CompId, ForwardedCompGroup> = BTreeMap::new();
    for fc in forwarded_copies {
        if fc.parent_port != port.name || fc.layer != site.layer {
            continue;
        }
        if !fc.parent_site_key.is_empty() && fc.parent_site_key != site.key {
            continue;
        }
        let Some(fc_reg) = forwarded_copy_region(fc) else {
            continue;
        };
        if !fc_reg.overlaps_interior(&site_reg) {
            continue;
        }
        let Some(&site_idx) = net_graph.child_site_index.get(&(
            fc.instance.clone(),
            fc.child_port.clone(),
            fc.child_site_key.clone(),
        )) else {
            // Forwarded copy of a private subcell's own native metal (not a
            // placed checked child): rely on parent-drawn metal for coverage.
            continue;
        };
        let placed = &net_graph.placed_sites[site_idx];
        if placed.layer != site.layer {
            continue;
        }
        let clipped = fc_reg.intersect(&placed.region);
        if clipped.is_empty() {
            continue;
        }
        let comp = net_graph.comp_of[placed.node_id];
        let group = fwd_by_comp.entry(comp).or_default();
        if !group.nodes.contains(&placed.node_id) {
            group.nodes.push(placed.node_id);
            group.labels.push(placed.display_name());
            if !group.instances.contains(&placed.instance) {
                group.instances.push(placed.instance.clone());
            }
        }
        group.rects.extend(clipped.rects());
    }

    let support_with_fwd = |comp: CompId| -> Region {
        let base_support =
            net_graph.support_region_for_component(comp, &site.layer, &allowed_child_nodes);
        match fwd_by_comp.get(&comp) {
            Some(group) if !group.rects.is_empty() => {
                let mut combined_rects = base_support.rects();
                combined_rects.extend(group.rects.iter().copied());
                Region::from_rects(combined_rects).unwrap_or_else(|_| Region::empty())
            }
            _ => base_support,
        }
    };

    if !explicit_origin_nodes.is_empty() {
        let (&comp, explicit_ops) = explicit_origin_comps.iter().next().unwrap();
        let support = support_with_fwd(comp);
        if support.contains_region(&site_reg) {
            let rep_node = net_graph
                .representative_node_for_site(comp, &site.layer, &site_reg, &explicit_origin_nodes)
                .unwrap_or(explicit_origin_nodes[0]);
            return Ok((comp, rep_node));
        }

        let first_origin_use = explicit_origin_instances
            .iter()
            .find_map(|inst| locations.instance_use(inst));
        // If another forwarded-copy component contributes uncovered area inside
        // `site_reg`, report both the explicit operand(s) and the uncovered
        // forwarded operand(s) as `export_union`.
        let mut unbridged_groups: BTreeMap<CompId, Vec<String>> = BTreeMap::new();
        unbridged_groups.insert(comp, explicit_ops.clone());
        for (&other_cid, group) in &fwd_by_comp {
            if other_cid == comp {
                continue;
            }
            let other_reg = Region::from_rects(group.rects.iter().copied())
                .unwrap_or_else(|_| Region::empty())
                .intersect(&site_reg);
            if !other_reg.is_empty() && !support.contains_region(&other_reg) {
                unbridged_groups.insert(other_cid, group.labels.clone());
            }
        }
        if unbridged_groups.len() > 1 {
            let groups: Vec<String> = unbridged_groups
                .iter()
                .map(|(cid, ops)| format!("component #{cid}: [{}]", ops.join(", ")))
                .collect();
            return Err(make_err(
                format!(
                    "published site `{site_label}` on `{}` combines child site operands that lack \
                     a genuine external join ({})",
                    site.layer,
                    groups.join("; ")
                ),
                "export_union",
                first_origin_use,
            ));
        }

        let other_comps =
            overlapping_other_components(net_graph, comp, &site.layer, &site_reg, &support);
        if !other_comps.is_empty() {
            return Err(make_err(
                format!(
                    "published site `{site_label}` on `{}` spans disconnected external \
                     component(s) ({}) without a genuine external join",
                    site.layer,
                    other_comps.join(", ")
                ),
                "export_union",
                first_origin_use,
            ));
        }
        return Err(make_err(
            format!(
                "published site `{site_label}` on `{}` leaves an uncovered gap not backed by \
                 same-layer metal in component #{comp} (an external bridge on another layer \
                 cannot fill a gap on `{}`)",
                site.layer, site.layer
            ),
            "export_gap",
            first_origin_use,
        ));
    }

    // Collect every parent-conductor/finishing component overlapping `site_reg`
    // on `site.layer`.
    let mut parent_candidate_comps: BTreeSet<CompId> = BTreeSet::new();
    for (nid, node) in net_graph.nodes.iter().enumerate() {
        let cid = net_graph.comp_of[nid];
        if cid == usize::MAX {
            continue;
        }
        match &node.kind {
            GraphNodeKind::ParentWire { layer: l, rect, .. }
            | GraphNodeKind::ParentViaPad { layer: l, rect, .. }
            | GraphNodeKind::ParentTerminal { layer: l, rect, .. }
                if l == &site.layer && site_reg.overlaps_interior_rect(rect) =>
            {
                parent_candidate_comps.insert(cid);
            }
            _ => {}
        }
    }
    for fin in &net_graph.finishing_shapes {
        if fin.layer == site.layer
            && site_reg.overlaps_interior_rect(&fin.rect)
            && let Some(orig_idx) = fin.origin_shape_index
            && let Some(orig_nodes) = net_graph.shape_to_nodes.get(&orig_idx)
        {
            for &nid in orig_nodes {
                let cid = net_graph.comp_of[nid];
                if cid != usize::MAX {
                    parent_candidate_comps.insert(cid);
                }
            }
        }
    }

    if !fwd_by_comp.is_empty() {
        let mut all_candidates: BTreeSet<CompId> = fwd_by_comp.keys().copied().collect();
        all_candidates.extend(parent_candidate_comps.iter().copied());
        for &comp in &all_candidates {
            let support = support_with_fwd(comp);
            if support.contains_region(&site_reg) {
                let origin_nodes = fwd_by_comp
                    .get(&comp)
                    .map(|g| g.nodes.as_slice())
                    .unwrap_or(&[]);
                let rep_node = net_graph
                    .representative_node_for_site(comp, &site.layer, &site_reg, origin_nodes)
                    .or_else(|| origin_nodes.first().copied())
                    .unwrap_or(0);
                return Ok((comp, rep_node));
            }
        }

        // No single component covers `site_reg`: diagnose `export_union` vs
        // `export_gap` strictly from components contributing non-redundant area.
        let mut comp_cov: Vec<(CompId, Region)> = Vec::new();
        for &comp in &all_candidates {
            let cov = support_with_fwd(comp).intersect(&site_reg);
            if !cov.is_empty() {
                comp_cov.push((comp, cov));
            }
        }
        let total_supported = Region::from_rects(comp_cov.iter().flat_map(|(_, r)| r.rects()))
            .unwrap_or_else(|_| Region::empty());
        if let Some((sole_comp, _)) = comp_cov
            .iter()
            .find(|(cid, cov)| fwd_by_comp.contains_key(cid) && *cov == total_supported)
            .or_else(|| comp_cov.iter().find(|(_, cov)| *cov == total_supported))
        {
            let support = support_with_fwd(*sole_comp);
            let first_use = fwd_by_comp
                .get(sole_comp)
                .into_iter()
                .flat_map(|g| g.instances.iter())
                .find_map(|inst| locations.instance_use(inst));
            let other_comps = overlapping_other_components(
                net_graph,
                *sole_comp,
                &site.layer,
                &site_reg,
                &support,
            );
            if !other_comps.is_empty() {
                return Err(make_err(
                    format!(
                        "published site `{site_label}` on `{}` spans disconnected external \
                         component(s) ({}) without a genuine external join",
                        site.layer,
                        other_comps.join(", ")
                    ),
                    "export_union",
                    first_use,
                ));
            }
            return Err(make_err(
                format!(
                    "published site `{site_label}` on `{}` leaves an uncovered gap not backed by \
                     same-layer metal in component #{sole_comp} (an external bridge on another \
                     layer cannot fill a gap on `{}`)",
                    site.layer, site.layer
                ),
                "export_gap",
                first_use,
            ));
        }

        let cov_regions: Vec<Region> = comp_cov.iter().map(|(_, r)| r.clone()).collect();
        let kept = contributing_component_indices(&cov_regions);
        let mut groups: Vec<String> = Vec::with_capacity(kept.len());
        let mut first_use: Option<SourceLocation> = None;
        for idx in kept {
            let cid = comp_cov[idx].0;
            if let Some(g) = fwd_by_comp.get(&cid) {
                groups.push(format!("component #{cid}: [{}]", g.labels.join(", ")));
                if first_use.is_none() {
                    first_use = g
                        .instances
                        .iter()
                        .find_map(|inst| locations.instance_use(inst));
                }
            } else {
                groups.push(format!("component #{cid}: [parent_metal]"));
            }
        }
        return Err(make_err(
            format!(
                "published site `{site_label}` on `{}` combines child site operands that lack a \
                 genuine external join ({})",
                site.layer,
                groups.join("; ")
            ),
            "export_union",
            first_use,
        ));
    }

    // Parent-drawn site (no declared or forwarded child site origins).
    let empty_allowed: HashSet<usize> = HashSet::new();
    let mut parent_cov: Vec<(CompId, Region, Region)> = Vec::new();
    for &comp in &parent_candidate_comps {
        let support = net_graph.support_region_for_component(comp, &site.layer, &empty_allowed);
        if support.contains_region(&site_reg) {
            let rep_node = net_graph
                .representative_node_for_site(comp, &site.layer, &site_reg, &[])
                .unwrap_or(0);
            return Ok((comp, rep_node));
        }
        let cov = support.intersect(&site_reg);
        if !cov.is_empty() {
            parent_cov.push((comp, support, cov));
        }
    }

    let sole_parent_support = if parent_cov.is_empty() {
        None
    } else {
        let total_parent = Region::from_rects(parent_cov.iter().flat_map(|(_, _, c)| c.rects()))
            .unwrap_or_else(|_| Region::empty());
        if let Some((_, support, _)) = parent_cov.iter().find(|(_, _, c)| *c == total_parent) {
            Some(support)
        } else {
            let cov_regions: Vec<Region> = parent_cov.iter().map(|(_, _, c)| c.clone()).collect();
            let kept = contributing_component_indices(&cov_regions);
            let comp_list: Vec<String> = kept
                .into_iter()
                .map(|i| format!("#{}", parent_cov[i].0))
                .collect();
            return Err(make_err(
                format!(
                    "published site `{site_label}` on `{}` spans multiple disconnected parent \
                     components [{}] without an external join",
                    site.layer,
                    comp_list.join(", ")
                ),
                "export_support",
                None,
            ));
        }
    };

    // Check if unreferenced child sites overlap uncovered area of `site_reg`
    // (attempting to export or bridge child sites without a genuine parent wire
    // or declared origin).
    let unref_sites: Vec<&PlacedSiteInfo> = net_graph
        .placed_sites
        .iter()
        .filter(|ps| {
            if ps.layer != site.layer {
                return false;
            }
            let piece = ps.region.intersect(&site_reg);
            !piece.is_empty() && !sole_parent_support.is_some_and(|sup| sup.contains_region(&piece))
        })
        .collect();
    if !unref_sites.is_empty() {
        let names: Vec<String> = unref_sites.iter().map(|ps| ps.display_name()).collect();
        let using_loc = unref_sites
            .iter()
            .find_map(|ps| locations.instance_use(&ps.instance));
        return Err(make_err(
            format!(
                "published site `{site_label}` on `{}` is not wholly backed by one external \
                 component (overlaps unbridged child site(s) [{}])",
                site.layer,
                names.join(", ")
            ),
            "export_support",
            using_loc,
        ));
    }

    Err(make_err(
        format!(
            "published site `{site_label}` on `{}` is not wholly backed by a single external \
             parent component on `{}`",
            site.layer, site.layer
        ),
        "export_gap",
        None,
    ))
}

fn overlapping_other_components(
    net_graph: &NetGraph,
    comp: CompId,
    layer: &str,
    region: &Region,
    covered_support: &Region,
) -> Vec<String> {
    let mut found: BTreeSet<String> = BTreeSet::new();
    for (nid, node) in net_graph.nodes.iter().enumerate() {
        let cid = net_graph.comp_of[nid];
        if cid == comp || cid == usize::MAX {
            continue;
        }
        match &node.kind {
            GraphNodeKind::ChildSite {
                layer: l,
                region: sreg,
                ..
            } if l == layer => {
                let piece = sreg.intersect(region);
                if !piece.is_empty() && !covered_support.contains_region(&piece) {
                    found.insert(format!(
                        "{} (component #{})",
                        node.label, net_graph.comp_of[nid]
                    ));
                }
            }
            GraphNodeKind::ParentWire { layer: l, rect, .. }
            | GraphNodeKind::ParentViaPad { layer: l, rect, .. }
            | GraphNodeKind::ParentTerminal { layer: l, rect, .. }
                if l == layer =>
            {
                let piece = region.intersect_rect(rect);
                if !piece.is_empty() && !covered_support.contains_region(&piece) {
                    found.insert(format!(
                        "{} (component #{})",
                        node.label, net_graph.comp_of[nid]
                    ));
                }
            }
            _ => {}
        }
    }
    found.into_iter().collect()
}

fn forwarded_copy_region(fc: &ForwardedCopy) -> Option<Region> {
    if let Some(proto_reg) = fc.region.as_option()
        && let Ok(reg) = Region::from_proto_normalized(proto_reg)
        && !reg.is_empty()
    {
        return Some(reg);
    }
    let rect = pi_rect_checked(fc.rect.as_option())?;
    Region::from_rects([rect]).ok().filter(|r| !r.is_empty())
}

#[cfg(test)]
#[path = "public_sites_tests.rs"]
mod tests;
