// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Which single component wholly backs a region on a layer, and why none does.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use geometry::Rect;
use physical_interface::region::Region;

use crate::net_graph::{CompId, GraphNode, GraphNodeKind, PlacedSiteInfo};

/// Component-grouped same-layer planar support on one `(net, layer)`.
///
/// Shared by both deferred composite via-landing evaluation and unconditional
/// `PrivateSite` connected-support validation so both enforce the exact same
/// single-component coverage predicate:
///
/// `∃ verified component c: (child_sites[c] ∪ parent_metal[c]) ⊇ target`
///
/// Verified native via pads are retained separately and permitted only when
/// `allow_via_pads` is true (pure parent/subcell private sites overlapping zero
/// placed checked child sites).
pub(super) struct ComponentLayerSupport {
    /// Combined planar support per verified component from `ParentWire`,
    /// `ParentTerminal`, and `ChildSite` nodes only (never via pads).
    region_by_comp: BTreeMap<CompId, Region>,
    /// Placed checked child site indices belonging to each verified component.
    child_sites_by_comp: BTreeMap<CompId, HashSet<usize>>,
    /// Eligible parent wire/terminal rectangles with `(comp_id, label, rect)`.
    parent_shapes: Vec<(CompId, String, Rect)>,
    /// Verified non-deferred parent via pads with `(comp_id, label, rect)`
    /// (used only when a private site overlaps zero placed child sites, e.g.
    /// a native MIM capacitor top-plate via landing pad).
    parent_via_pads: Vec<(CompId, String, Rect)>,
    /// Placed checked child sites with
    /// `(comp_id, site_idx, instance, display_name, region)`.
    child_sites: Vec<(CompId, usize, String, String, Region)>,
}

impl ComponentLayerSupport {
    /// Extracts eligible same-layer support (`ParentWire`, `ParentTerminal`,
    /// placed `ChildSite`, and `ParentViaPad` nodes grouped by the external
    /// components `comp_of`, strictly excluding finishing shapes, forwarded
    /// copies, and the nodes that `comp_of` leaves out as failed or deferred
    /// vias) on `layer`.
    pub(super) fn on_layer(
        nodes: &[GraphNode],
        placed_sites: &[PlacedSiteInfo],
        comp_of: &[CompId],
        layer: &str,
    ) -> Option<Self> {
        let mut parent_shapes: Vec<(CompId, String, Rect)> = Vec::new();
        let mut parent_via_pads: Vec<(CompId, String, Rect)> = Vec::new();
        let mut child_sites: Vec<(CompId, usize, String, String, Region)> = Vec::new();

        for (nid, node) in nodes.iter().enumerate() {
            let cid = comp_of[nid];
            if cid == usize::MAX {
                continue;
            }
            match &node.kind {
                GraphNodeKind::ParentWire { layer: l, rect }
                | GraphNodeKind::ParentTerminal { layer: l, rect }
                    if l == layer =>
                {
                    parent_shapes.push((cid, node.label.clone(), *rect));
                }
                GraphNodeKind::ParentViaPad { layer: l, rect } if l == layer => {
                    parent_via_pads.push((cid, node.label.clone(), *rect));
                }
                _ => {}
            }
        }
        for (s_idx, site) in placed_sites.iter().enumerate() {
            if site.layer != layer {
                continue;
            }
            let cid = comp_of[site.node_id];
            if cid == usize::MAX {
                continue;
            }
            child_sites.push((
                cid,
                s_idx,
                site.instance.clone(),
                site.display_name(),
                site.region.clone(),
            ));
        }
        Self::from_parts(parent_shapes, parent_via_pads, child_sites)
    }

    fn from_parts(
        parent_shapes: Vec<(CompId, String, Rect)>,
        parent_via_pads: Vec<(CompId, String, Rect)>,
        child_sites: Vec<(CompId, usize, String, String, Region)>,
    ) -> Option<Self> {
        if parent_shapes.is_empty() && parent_via_pads.is_empty() && child_sites.is_empty() {
            return None;
        }
        let mut rects_by_comp: BTreeMap<CompId, Vec<Rect>> = BTreeMap::new();
        let mut child_sites_by_comp: BTreeMap<CompId, HashSet<usize>> = BTreeMap::new();
        for &(cid, _, rect) in &parent_shapes {
            rects_by_comp.entry(cid).or_default().push(rect);
        }
        for (cid, s_idx, _, _, reg) in &child_sites {
            child_sites_by_comp.entry(*cid).or_default().insert(*s_idx);
            rects_by_comp
                .entry(*cid)
                .or_default()
                .extend(reg.rects().iter().copied());
        }
        let region_by_comp: BTreeMap<CompId, Region> = rects_by_comp
            .into_iter()
            .filter_map(|(cid, rects)| {
                let reg = Region::from_rects(rects).ok()?;
                (!reg.is_empty()).then_some((cid, reg))
            })
            .collect();
        Some(Self {
            region_by_comp,
            child_sites_by_comp,
            parent_shapes,
            parent_via_pads,
            child_sites,
        })
    }

    pub(super) fn overlaps_child_site(&self, region: &Region) -> bool {
        self.child_sites
            .iter()
            .any(|(_, _, _, _, sreg)| sreg.overlaps_interior(region))
    }

    pub(super) fn overlaps_wire_or_child(&self, region: &Region) -> bool {
        self.overlaps_child_site(region)
            || self
                .parent_shapes
                .iter()
                .any(|(_, _, rect)| region.overlaps_interior_rect(rect))
    }

    pub(super) fn overlaps_via_pad(&self, region: &Region) -> bool {
        self.parent_via_pads
            .iter()
            .any(|(_, _, rect)| region.overlaps_interior_rect(rect))
    }

    pub(super) fn child_sites_for_comp(&self, cid: CompId) -> HashSet<usize> {
        self.child_sites_by_comp
            .get(&cid)
            .cloned()
            .unwrap_or_default()
    }

    fn support_region_for(&self, cid: CompId, allow_via_pads: bool) -> Region {
        if !allow_via_pads {
            return self
                .region_by_comp
                .get(&cid)
                .cloned()
                .unwrap_or_else(Region::empty);
        }
        let mut rects: Vec<Rect> = self
            .region_by_comp
            .get(&cid)
            .map(Region::rects)
            .unwrap_or_default();
        for &(pad_cid, _, rect) in &self.parent_via_pads {
            if pad_cid == cid {
                rects.push(rect);
            }
        }
        Region::from_rects(rects).unwrap_or_else(|_| Region::empty())
    }

    /// Returns a verified component `cid` whose combined same-layer support
    /// `(child_sites[cid] ∪ parent_metal[cid])` (plus verified native via pads
    /// when `allow_via_pads` is true) completely contains `target`, uniformly
    /// handling pure parent metal, pure child sites, and mixed child+parent
    /// unions without rejecting incidental overlaps with unrelated components.
    pub(super) fn covering_component(
        &self,
        target: &Region,
        allow_via_pads: bool,
    ) -> Option<CompId> {
        if target.is_empty() {
            return None;
        }
        if !allow_via_pads {
            return self
                .region_by_comp
                .iter()
                .find_map(|(&cid, reg)| reg.contains_region(target).then_some(cid));
        }
        let mut candidate_comps: BTreeSet<CompId> = BTreeSet::new();
        for &(cid, _, rect) in &self.parent_shapes {
            if target.overlaps_interior_rect(&rect) {
                candidate_comps.insert(cid);
            }
        }
        for &(cid, _, rect) in &self.parent_via_pads {
            if target.overlaps_interior_rect(&rect) {
                candidate_comps.insert(cid);
            }
        }
        for (cid, _, _, _, sreg) in &self.child_sites {
            if sreg.overlaps_interior(target) {
                candidate_comps.insert(*cid);
            }
        }
        candidate_comps
            .into_iter()
            .find(|&cid| self.support_region_for(cid, true).contains_region(target))
    }

    /// Diagnoses why no single verified component covers `target`, attributing
    /// `DisconnectedComponents` only when multiple verified components
    /// contribute actual non-redundant area inside `target` (never blaming
    /// incidental overlaps wholly covered by another component).
    pub(super) fn diagnose_uncovered(
        &self,
        target: &Region,
        allow_via_pads: bool,
    ) -> UncoveredSupportDiagnosis {
        struct CompTargetOverlap {
            cid: CompId,
            covered: Region,
            child_labels: Vec<String>,
            child_instances: Vec<String>,
            parent_labels: Vec<String>,
        }

        let mut overlapping_cids: BTreeSet<CompId> = BTreeSet::new();
        for (cid, _, _, _, sreg) in &self.child_sites {
            if sreg.overlaps_interior(target) {
                overlapping_cids.insert(*cid);
            }
        }
        for &(cid, _, rect) in &self.parent_shapes {
            if target.overlaps_interior_rect(&rect) {
                overlapping_cids.insert(cid);
            }
        }
        if allow_via_pads {
            for &(cid, _, rect) in &self.parent_via_pads {
                if target.overlaps_interior_rect(&rect) {
                    overlapping_cids.insert(cid);
                }
            }
        }

        let mut overlaps: Vec<CompTargetOverlap> = Vec::new();
        for cid in overlapping_cids {
            let covered = self
                .support_region_for(cid, allow_via_pads)
                .intersect(target);
            if covered.is_empty() {
                continue;
            }
            let mut child_labels: Vec<String> = Vec::new();
            let mut child_instances: Vec<String> = Vec::new();
            for (s_cid, _, inst, display, sreg) in &self.child_sites {
                if *s_cid == cid && sreg.overlaps_interior(target) {
                    if !child_labels.contains(display) {
                        child_labels.push(display.clone());
                    }
                    if !child_instances.contains(inst) {
                        child_instances.push(inst.clone());
                    }
                }
            }
            let mut parent_labels: Vec<String> = Vec::new();
            for (p_cid, label, rect) in &self.parent_shapes {
                if *p_cid == cid
                    && target.overlaps_interior_rect(rect)
                    && !parent_labels.contains(label)
                {
                    parent_labels.push(label.clone());
                }
            }
            if allow_via_pads {
                for (p_cid, label, rect) in &self.parent_via_pads {
                    if *p_cid == cid
                        && target.overlaps_interior_rect(rect)
                        && !parent_labels.contains(label)
                    {
                        parent_labels.push(label.clone());
                    }
                }
            }
            overlaps.push(CompTargetOverlap {
                cid,
                covered,
                child_labels,
                child_instances,
                parent_labels,
            });
        }

        if overlaps.is_empty() {
            return UncoveredSupportDiagnosis::UncoveredGap {
                sole_comp: None,
                child_instances: Vec::new(),
            };
        }

        let total_supported = Region::from_rects(overlaps.iter().flat_map(|o| o.covered.rects()))
            .unwrap_or_else(|_| Region::empty());
        if let Some(sole) = overlaps
            .iter()
            .find(|o| !o.child_labels.is_empty() && o.covered == total_supported)
            .or_else(|| overlaps.iter().find(|o| o.covered == total_supported))
        {
            return UncoveredSupportDiagnosis::UncoveredGap {
                sole_comp: Some(sole.cid),
                child_instances: sole.child_instances.clone(),
            };
        }

        let covered_regions: Vec<Region> = overlaps.iter().map(|o| o.covered.clone()).collect();
        let kept = contributing_component_indices(&covered_regions);
        let mut components: Vec<(CompId, Vec<String>)> = Vec::with_capacity(kept.len());
        let mut child_instances: Vec<String> = Vec::new();
        let mut child_comp_count = 0usize;
        for idx in kept {
            let o = &overlaps[idx];
            let labels = if !o.child_labels.is_empty() {
                child_comp_count += 1;
                o.child_labels.clone()
            } else {
                o.parent_labels.clone()
            };
            for inst in &o.child_instances {
                if !child_instances.contains(inst) {
                    child_instances.push(inst.clone());
                }
            }
            components.push((o.cid, labels));
        }
        UncoveredSupportDiagnosis::DisconnectedComponents {
            components,
            child_instances,
            multiple_child_components: child_comp_count > 1,
        }
    }
}

/// Diagnosis when no single verified component wholly covers a target region on
/// a layer.
pub(super) enum UncoveredSupportDiagnosis {
    /// Multiple verified components contribute distinct non-redundant area
    /// inside the target region without a genuine external join.
    DisconnectedComponents {
        /// `(comp_id, operand_labels)` for each non-redundant contributing component.
        components: Vec<(CompId, Vec<String>)>,
        /// Child instances belonging to the contributing components.
        child_instances: Vec<String>,
        /// Whether more than one contributing component carries child sites.
        multiple_child_components: bool,
    },
    /// At most one verified component accounts for all supported area inside
    /// the target region, leaving an uncovered same-layer gap.
    UncoveredGap {
        /// The single dominant component covering all supported area, if any.
        sole_comp: Option<CompId>,
        /// Child instances in `sole_comp` overlapping the target region.
        child_instances: Vec<String>,
    },
}

/// Given non-empty per-component coverage regions inside a target whose union
/// is not covered by any single component, returns the indices of components
/// that contribute non-redundant coverage.
///
/// Prefers strictly essential components (each uniquely covering at least one
/// point covered by no other component); falls back to non-strictly-subsumed
/// components if fewer than two are strictly essential.
pub(super) fn contributing_component_indices(covered: &[Region]) -> Vec<usize> {
    let essential: Vec<usize> = (0..covered.len())
        .filter(|&i| {
            let others = Region::from_rects(
                covered
                    .iter()
                    .enumerate()
                    .filter(|&(j, _)| j != i)
                    .flat_map(|(_, reg)| reg.rects()),
            )
            .unwrap_or_else(|_| Region::empty());
            !others.contains_region(&covered[i])
        })
        .collect();
    if essential.len() >= 2 {
        return essential;
    }
    (0..covered.len())
        .filter(|&i| {
            !(0..covered.len()).any(|j| {
                j != i && covered[j] != covered[i] && covered[j].contains_region(&covered[i])
            })
        })
        .collect()
}

/// Names a component by its number and the operands that belong to it.
pub(super) fn component_group(cid: CompId, operands: &[String]) -> String {
    format!("component #{cid}: [{}]", operands.join(", "))
}
