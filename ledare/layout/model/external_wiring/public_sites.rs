// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Which component backs each site that the parent publishes.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use geometry::Rect;
use physical_interface::region::Region;
use physical_interface_rust_proto::ledare::{
    ForwardedCopy, InterfaceCheckEntry, InterfaceCheckEntryKind, InterfaceCheckStatus,
    InterfacePort, Site, SiteOrigin, SourceLocation,
};

use crate::entries::{diagnostic, entry};
use crate::layer_support::{component_group, contributing_component_indices};
use crate::locations::LocationLookup;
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
    let public = PublicSite::read(port, site, net_graph, locations)?;

    // Separate explicit direct-child `site.origins` from overlapping merged
    // `DrawingBindings.forwarded_copies` (e.g. a private subcell `pass_through`
    // combined in a union with a direct child site or parent bridge) so single-
    // component coverage is tested BEFORE diagnosing disconnected operands, and
    // incidental overlap with an unselected forwarded copy does not trigger a
    // false `export_union`.
    let origins = public.explicit_origins()?;
    let forwarded = public.forwarded_sites(forwarded_copies);
    if let Some(origins) = origins {
        return public.resolve_from_origins(&origins, &forwarded);
    }
    let parent_comps = public.parent_components();
    if forwarded.is_empty() {
        public.resolve_from_parent_metal(&parent_comps)
    } else {
        public.resolve_from_forwarded(&forwarded, &parent_comps)
    }
}

/// A published site with its region in cell 0's frame and what its diagnostics
/// name.
struct PublicSite<'a> {
    port: &'a InterfacePort,
    site: &'a Site,
    region: Region,
    label: String,
    declaring_loc: Option<SourceLocation>,
    net_graph: &'a NetGraph,
    locations: &'a LocationLookup<'a>,
}

/// The direct child sites that a published site declares as its operands, all
/// in one external component.
struct ExplicitOrigins {
    comp: CompId,
    /// Their nodes, each once, in the order of the declaration.
    nodes: Vec<usize>,
    /// Their names, in the same order.
    operands: Vec<String>,
    instances: Vec<String>,
}

/// The child sites of one component that forwarded copies show inside a
/// published site.
#[derive(Default)]
struct ForwardedCompGroup {
    nodes: Vec<usize>,
    labels: Vec<String>,
    instances: Vec<String>,
    rects: Vec<Rect>,
}

type ForwardedSites = BTreeMap<CompId, ForwardedCompGroup>;

impl<'a> PublicSite<'a> {
    fn read(
        port: &'a InterfacePort,
        site: &'a Site,
        net_graph: &'a NetGraph,
        locations: &'a LocationLookup<'a>,
    ) -> Result<Self, Box<InterfaceCheckEntry>> {
        let site_label = if site.key.is_empty() {
            port.name.clone()
        } else {
            format!("{}:{}", port.name, site.key)
        };
        let mut public = Self {
            port,
            site,
            region: Region::empty(),
            label: site_label,
            declaring_loc: locations.site_decl(&port.name, &site.key),
            net_graph,
            locations,
        };
        let site_label = &public.label;
        let Some(proto_reg) = site.region.as_option() else {
            return Err(public.violation(
                format!("published site `{site_label}` has no canonical region"),
                "export_support",
                None,
            ));
        };
        let Ok(site_reg) = Region::from_proto_normalized(proto_reg) else {
            return Err(public.violation(
                format!("published site `{site_label}` has an invalid canonical region"),
                "export_support",
                None,
            ));
        };
        public.region = site_reg;
        Ok(public)
    }

    fn violation(
        &self,
        msg: String,
        rule: &str,
        using_loc: Option<SourceLocation>,
    ) -> Box<InterfaceCheckEntry> {
        let resolved_using = using_loc.or_else(|| self.declaring_loc.clone());
        Box::new(InterfaceCheckEntry {
            port: self.port.name.clone(),
            site_key: self.site.key.clone(),
            diagnostics: vec![diagnostic(
                msg,
                rule,
                self.declaring_loc.clone(),
                resolved_using,
            )],
            ..entry(
                format!(
                    "external_wiring:export:{}:{}",
                    self.port.name, self.site.key
                ),
                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
            )
        })
    }

    /// The violation of a site whose operands, listed by component in `groups`,
    /// no external wiring joins.
    fn unjoined_operands(
        &self,
        groups: &[String],
        using_loc: Option<SourceLocation>,
    ) -> Box<InterfaceCheckEntry> {
        self.violation(
            format!(
                "published site `{}` on `{}` combines child site operands that lack a \
                 genuine external join ({})",
                self.label,
                self.site.layer,
                groups.join("; ")
            ),
            "export_union",
            using_loc,
        )
    }

    /// The violation of a site that `support`, from component `comp`, covers
    /// only in part: another component has metal in the rest, or it is a gap.
    fn partly_supported(
        &self,
        comp: CompId,
        support: &Region,
        using_loc: Option<SourceLocation>,
    ) -> Box<InterfaceCheckEntry> {
        let site_label = &self.label;
        let layer = &self.site.layer;
        let other_comps =
            overlapping_other_components(self.net_graph, comp, layer, &self.region, support);
        if !other_comps.is_empty() {
            return self.violation(
                format!(
                    "published site `{site_label}` on `{layer}` spans disconnected external \
                     component(s) ({}) without a genuine external join",
                    other_comps.join(", ")
                ),
                "export_union",
                using_loc,
            );
        }
        self.violation(
            format!(
                "published site `{site_label}` on `{layer}` leaves an uncovered gap not backed by \
                 same-layer metal in component #{comp} (an external bridge on another layer \
                 cannot fill a gap on `{layer}`)"
            ),
            "export_gap",
            using_loc,
        )
    }

    /// Reads the site's declared child operands, or `None` if it declares none.
    fn explicit_origins(&self) -> Result<Option<ExplicitOrigins>, Box<InterfaceCheckEntry>> {
        let mut nodes: Vec<usize> = Vec::with_capacity(self.site.origins.len());
        let mut operands: Vec<String> = Vec::new();
        let mut instances: Vec<String> = Vec::new();
        let mut by_comp: BTreeMap<CompId, Vec<String>> = BTreeMap::new();
        for origin in &self.site.origins {
            let op_name = if origin.site_key.is_empty() {
                format!("{}.{}", origin.instance, origin.port)
            } else {
                format!("{}.{}:{}", origin.instance, origin.port, origin.site_key)
            };
            let placed = self.placed_operand(&op_name, origin)?;
            if !nodes.contains(&placed.node_id) {
                nodes.push(placed.node_id);
                operands.push(op_name.clone());
                let comp = self.net_graph.comp_of[placed.node_id];
                by_comp.entry(comp).or_default().push(op_name);
                if !instances.contains(&origin.instance) {
                    instances.push(origin.instance.clone());
                }
            }
        }
        if by_comp.len() > 1 {
            let groups: Vec<String> = by_comp
                .iter()
                .map(|(&cid, ops)| component_group(cid, ops))
                .collect();
            let first_use = self.locations.first_instance_use(&instances);
            return Err(self.unjoined_operands(&groups, first_use));
        }
        Ok(by_comp.into_keys().next().map(|comp| ExplicitOrigins {
            comp,
            nodes,
            operands,
            instances,
        }))
    }

    /// The placed child site that a declared operand names.
    fn placed_operand(
        &self,
        op_name: &str,
        origin: &SiteOrigin,
    ) -> Result<&'a PlacedSiteInfo, Box<InterfaceCheckEntry>> {
        let site_label = &self.label;
        let inst_loc = self.locations.instance_use(&origin.instance);
        let Some(&site_idx) = self.net_graph.child_site_index.get(&(
            origin.instance.clone(),
            origin.port.clone(),
            origin.site_key.clone(),
        )) else {
            return Err(self.violation(
                format!(
                    "published site `{site_label}` references child site operand `{op_name}` \
                     which is not present on net `{}`",
                    self.port.name
                ),
                "export_union",
                inst_loc,
            ));
        };
        let placed = &self.net_graph.placed_sites[site_idx];
        if placed.layer != self.site.layer {
            return Err(self.violation(
                format!(
                    "published site `{site_label}` on `{}` references child site operand \
                     `{op_name}` on different layer `{}`",
                    self.site.layer, placed.layer
                ),
                "export_union",
                inst_loc,
            ));
        }
        Ok(placed)
    }

    /// Collects the placed child sites whose forwarded copies overlap this
    /// site, by component.
    fn forwarded_sites(&self, forwarded_copies: &[ForwardedCopy]) -> ForwardedSites {
        let mut fwd_by_comp = ForwardedSites::new();
        for fc in forwarded_copies {
            if fc.parent_port != self.port.name || fc.layer != self.site.layer {
                continue;
            }
            if !fc.parent_site_key.is_empty() && fc.parent_site_key != self.site.key {
                continue;
            }
            let Some(fc_reg) = forwarded_copy_region(fc) else {
                continue;
            };
            if !fc_reg.overlaps_interior(&self.region) {
                continue;
            }
            let Some(&site_idx) = self.net_graph.child_site_index.get(&(
                fc.instance.clone(),
                fc.child_port.clone(),
                fc.child_site_key.clone(),
            )) else {
                // Forwarded copy of a private subcell's own native metal (not a
                // placed checked child): rely on parent-drawn metal for coverage.
                continue;
            };
            let placed = &self.net_graph.placed_sites[site_idx];
            if placed.layer != self.site.layer {
                continue;
            }
            let clipped = fc_reg.intersect(&placed.region);
            if clipped.is_empty() {
                continue;
            }
            let comp = self.net_graph.comp_of[placed.node_id];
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
        fwd_by_comp
    }

    /// The support of component `comp` on the site's layer, from its parent
    /// metal, its child sites among `origin_nodes` and its forwarded copies.
    fn support_with_fwd(
        &self,
        comp: CompId,
        origin_nodes: &[usize],
        fwd_by_comp: &ForwardedSites,
    ) -> Region {
        let allowed_child_nodes: HashSet<usize> = origin_nodes.iter().copied().collect();
        let base_support = self.net_graph.support_region_for_component(
            comp,
            &self.site.layer,
            &allowed_child_nodes,
        );
        match fwd_by_comp.get(&comp) {
            Some(group) if !group.rects.is_empty() => {
                let mut combined_rects = base_support.rects();
                combined_rects.extend(group.rects.iter().copied());
                Region::from_rects(combined_rects).unwrap_or_else(|_| Region::empty())
            }
            _ => base_support,
        }
    }

    /// Resolves a site with declared child operands to their component.
    fn resolve_from_origins(
        &self,
        origins: &ExplicitOrigins,
        fwd_by_comp: &ForwardedSites,
    ) -> Result<(CompId, usize), Box<InterfaceCheckEntry>> {
        let comp = origins.comp;
        let support = self.support_with_fwd(comp, &origins.nodes, fwd_by_comp);
        if support.contains_region(&self.region) {
            let rep_node = self
                .net_graph
                .representative_node_for_site(comp, &self.site.layer, &self.region, &origins.nodes)
                .unwrap_or(origins.nodes[0]);
            return Ok((comp, rep_node));
        }

        let first_origin_use = self.locations.first_instance_use(&origins.instances);
        // If another forwarded-copy component contributes uncovered area inside
        // the site, report both the explicit operand(s) and the uncovered
        // forwarded operand(s) as `export_union`.
        let mut unbridged_groups: BTreeMap<CompId, &[String]> = BTreeMap::new();
        unbridged_groups.insert(comp, &origins.operands);
        for (&other_cid, group) in fwd_by_comp {
            if other_cid == comp {
                continue;
            }
            let other_reg = Region::from_rects(group.rects.iter().copied())
                .unwrap_or_else(|_| Region::empty())
                .intersect(&self.region);
            if !other_reg.is_empty() && !support.contains_region(&other_reg) {
                unbridged_groups.insert(other_cid, &group.labels);
            }
        }
        if unbridged_groups.len() > 1 {
            let groups: Vec<String> = unbridged_groups
                .iter()
                .map(|(&cid, ops)| component_group(cid, ops))
                .collect();
            return Err(self.unjoined_operands(&groups, first_origin_use));
        }
        Err(self.partly_supported(comp, &support, first_origin_use))
    }

    /// Collects every parent-conductor/finishing component overlapping the site
    /// on its layer.
    fn parent_components(&self) -> BTreeSet<CompId> {
        let net_graph = self.net_graph;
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
                    if l == &self.site.layer && self.region.overlaps_interior_rect(rect) =>
                {
                    parent_candidate_comps.insert(cid);
                }
                _ => {}
            }
        }
        for fin in &net_graph.finishing_shapes {
            if fin.layer == self.site.layer
                && self.region.overlaps_interior_rect(&fin.rect)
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
        parent_candidate_comps
    }

    /// Resolves a site without declared operands that forwarded copies overlap.
    fn resolve_from_forwarded(
        &self,
        fwd_by_comp: &ForwardedSites,
        parent_candidate_comps: &BTreeSet<CompId>,
    ) -> Result<(CompId, usize), Box<InterfaceCheckEntry>> {
        let mut all_candidates: BTreeSet<CompId> = fwd_by_comp.keys().copied().collect();
        all_candidates.extend(parent_candidate_comps.iter().copied());
        for &comp in &all_candidates {
            let support = self.support_with_fwd(comp, &[], fwd_by_comp);
            if support.contains_region(&self.region) {
                let origin_nodes = fwd_by_comp
                    .get(&comp)
                    .map(|g| g.nodes.as_slice())
                    .unwrap_or(&[]);
                let rep_node = self
                    .net_graph
                    .representative_node_for_site(
                        comp,
                        &self.site.layer,
                        &self.region,
                        origin_nodes,
                    )
                    .or_else(|| origin_nodes.first().copied())
                    .unwrap_or(0);
                return Ok((comp, rep_node));
            }
        }
        Err(self.uncovered_forwarded(fwd_by_comp, &all_candidates))
    }

    /// No single component covers the site: diagnoses `export_union` vs
    /// `export_gap` strictly from components contributing non-redundant area.
    fn uncovered_forwarded(
        &self,
        fwd_by_comp: &ForwardedSites,
        all_candidates: &BTreeSet<CompId>,
    ) -> Box<InterfaceCheckEntry> {
        let mut comp_cov: Vec<(CompId, Region)> = Vec::new();
        for &comp in all_candidates {
            let cov = self
                .support_with_fwd(comp, &[], fwd_by_comp)
                .intersect(&self.region);
            if !cov.is_empty() {
                comp_cov.push((comp, cov));
            }
        }
        let total_supported = Region::from_rects(comp_cov.iter().flat_map(|(_, r)| r.rects()))
            .unwrap_or_else(|_| Region::empty());
        if let Some(&(sole_comp, _)) = comp_cov
            .iter()
            .find(|(cid, cov)| fwd_by_comp.contains_key(cid) && *cov == total_supported)
            .or_else(|| comp_cov.iter().find(|(_, cov)| *cov == total_supported))
        {
            let support = self.support_with_fwd(sole_comp, &[], fwd_by_comp);
            let first_use = fwd_by_comp
                .get(&sole_comp)
                .and_then(|g| self.locations.first_instance_use(&g.instances));
            return self.partly_supported(sole_comp, &support, first_use);
        }

        let cov_regions: Vec<Region> = comp_cov.iter().map(|(_, r)| r.clone()).collect();
        let kept = contributing_component_indices(&cov_regions);
        let mut groups: Vec<String> = Vec::with_capacity(kept.len());
        let mut first_use: Option<SourceLocation> = None;
        for idx in kept {
            let cid = comp_cov[idx].0;
            if let Some(g) = fwd_by_comp.get(&cid) {
                groups.push(component_group(cid, &g.labels));
                if first_use.is_none() {
                    first_use = self.locations.first_instance_use(&g.instances);
                }
            } else {
                groups.push(format!("component #{cid}: [parent_metal]"));
            }
        }
        self.unjoined_operands(&groups, first_use)
    }

    /// Resolves a parent-drawn site (no declared or forwarded child site
    /// origins).
    fn resolve_from_parent_metal(
        &self,
        parent_candidate_comps: &BTreeSet<CompId>,
    ) -> Result<(CompId, usize), Box<InterfaceCheckEntry>> {
        let empty_allowed: HashSet<usize> = HashSet::new();
        let mut parent_cov: Vec<(CompId, Region, Region)> = Vec::new();
        for &comp in parent_candidate_comps {
            let support =
                self.net_graph
                    .support_region_for_component(comp, &self.site.layer, &empty_allowed);
            if support.contains_region(&self.region) {
                let rep_node = self
                    .net_graph
                    .representative_node_for_site(comp, &self.site.layer, &self.region, &[])
                    .unwrap_or(0);
                return Ok((comp, rep_node));
            }
            let cov = support.intersect(&self.region);
            if !cov.is_empty() {
                parent_cov.push((comp, support, cov));
            }
        }
        Err(self.uncovered_parent_metal(&parent_cov))
    }

    /// The violation of a parent-drawn site that no component of `parent_cov`
    /// covers, each with its support and the part of the site in it.
    fn uncovered_parent_metal(
        &self,
        parent_cov: &[(CompId, Region, Region)],
    ) -> Box<InterfaceCheckEntry> {
        let site_label = &self.label;
        let layer = &self.site.layer;
        let sole_parent_support = if parent_cov.is_empty() {
            None
        } else {
            let total_parent =
                Region::from_rects(parent_cov.iter().flat_map(|(_, _, c)| c.rects()))
                    .unwrap_or_else(|_| Region::empty());
            if let Some((_, support, _)) = parent_cov.iter().find(|(_, _, c)| *c == total_parent) {
                Some(support)
            } else {
                let cov_regions: Vec<Region> =
                    parent_cov.iter().map(|(_, _, c)| c.clone()).collect();
                let kept = contributing_component_indices(&cov_regions);
                let comp_list: Vec<String> = kept
                    .into_iter()
                    .map(|i| format!("#{}", parent_cov[i].0))
                    .collect();
                return self.violation(
                    format!(
                        "published site `{site_label}` on `{layer}` spans multiple disconnected \
                         parent components [{}] without an external join",
                        comp_list.join(", ")
                    ),
                    "export_support",
                    None,
                );
            }
        };

        // Check if unreferenced child sites overlap uncovered area of the site
        // (attempting to export or bridge child sites without a genuine parent
        // wire or declared origin).
        let unref_sites: Vec<&PlacedSiteInfo> = self
            .net_graph
            .placed_sites
            .iter()
            .filter(|ps| {
                if ps.layer != *layer {
                    return false;
                }
                let piece = ps.region.intersect(&self.region);
                !piece.is_empty()
                    && !sole_parent_support.is_some_and(|sup| sup.contains_region(&piece))
            })
            .collect();
        if !unref_sites.is_empty() {
            let names: Vec<String> = unref_sites.iter().map(|ps| ps.display_name()).collect();
            let using_loc = self
                .locations
                .first_instance_use(unref_sites.iter().map(|ps| &ps.instance));
            return self.violation(
                format!(
                    "published site `{site_label}` on `{layer}` is not wholly backed by one \
                     external component (overlaps unbridged child site(s) [{}])",
                    names.join(", ")
                ),
                "export_support",
                using_loc,
            );
        }

        self.violation(
            format!(
                "published site `{site_label}` on `{layer}` is not wholly backed by a single \
                 external parent component on `{layer}`"
            ),
            "export_gap",
            None,
        )
    }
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
