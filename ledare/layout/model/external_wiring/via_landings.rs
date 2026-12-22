// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The parent's via stacks, and the surfaces of several pieces of metal that a
//! via may land on where no one child site holds it.

use std::collections::{BTreeMap, HashSet};

use cell_rust_proto::ledare::Rect as ProtoRect;
use geometry::Rect;
use physical_interface::region::Region;
use physical_interface_rust_proto::ledare::AttachmentEvent;

use crate::net_graph::{PlacedSiteInfo, add_edge};
use crate::rules::{WiringRules, rect_enclosed_in_region};

/// One parent via stack on a net, keeping required pre-finishing cuts and pads
/// separate from finishing metal and same-layer wires.
#[derive(Clone, Debug, Default)]
pub(super) struct ViaGroup {
    pub(super) cuts: Vec<(usize, String, Rect)>,
    pub(super) pads_by_layer: BTreeMap<String, Vec<(usize, Rect)>>,
}

impl ViaGroup {
    /// Marks every cut and pad node of this via stack as excluded from
    /// baseline component computation while any layer of the via is deferred.
    pub(super) fn mark_nodes_excluded(&self, excluded: &mut [bool]) {
        for &(nid, _, _) in &self.cuts {
            excluded[nid] = true;
        }
        for pads in self.pads_by_layer.values() {
            for &(nid, _) in pads {
                excluded[nid] = true;
            }
        }
    }
}

/// Connected same-layer surface formed by genuine wire-to-site joins or a
/// verified composite private-subcell site.
pub(super) struct CompositeLandingSurface {
    pub(super) region: Region,
    pub(super) site_indices: HashSet<usize>,
}

/// Returns the child site indices belonging to composite surfaces on `layer`
/// whose verified single-component region wholly contains all pads and encloses
/// all cuts of the via on `layer`, or `None` if no composite surface qualifies.
///
/// Only child sites in the returned set may receive cut attachment edges for
/// this via, so incidental overlap with unselected child sites from another
/// component neither rejects a valid landing nor falsely bridges that component.
pub(super) fn qualifying_composite_site_indices(
    layer: &str,
    rules: &WiringRules,
    surfaces: &[CompositeLandingSurface],
    cuts_on_layer: &[(usize, &str, Rect)],
    pads_on_layer: &[(usize, Rect)],
) -> Option<HashSet<usize>> {
    if cuts_on_layer.is_empty() {
        return None;
    }
    let mut qualified = false;
    let mut allowed_sites: HashSet<usize> = HashSet::new();
    for surface in surfaces {
        let pads_ok = pads_on_layer
            .iter()
            .all(|&(_, pad)| surface.region.contains_rect(&pad));
        if !pads_ok {
            continue;
        }
        let cuts_ok = cuts_on_layer.iter().all(|&(_, cut_layer, cut_rect)| {
            let (sides, ends) = rules.cut_enclosure(layer, cut_layer);
            rect_enclosed_in_region(&surface.region, &cut_rect, sides, ends)
        });
        if cuts_ok {
            qualified = true;
            allowed_sites.extend(surface.site_indices.iter().copied());
        }
    }
    qualified.then_some(allowed_sites)
}

/// Attaches a qualified composite via landing (wire+site or verified private
/// site) to the overlapped child sites, connecting each site only to the cuts
/// whose own rectangle physically overlaps `site.region` and emitting a cut
/// [`AttachmentEvent`] only for sites overlapped by at least one cut.
#[allow(clippy::too_many_arguments)]
pub(super) fn attach_composite_via_landing(
    net: &str,
    layer: &str,
    overlapped_site_indices: &[usize],
    cuts_on_layer: &[(usize, &str, Rect)],
    pads_on_layer: &[(usize, Rect)],
    placed_sites: &[PlacedSiteInfo],
    adj: &mut [Vec<usize>],
    attachments: &mut Vec<AttachmentEvent>,
) {
    let landing_region = Region::from_rects(
        cuts_on_layer
            .iter()
            .map(|&(_, _, r)| r)
            .chain(pads_on_layer.iter().map(|&(_, r)| r)),
    )
    .unwrap_or_else(|_| Region::empty());

    for &s_idx in overlapped_site_indices {
        let site = &placed_sites[s_idx];
        let mut site_cut_count: u32 = 0;
        let mut site_cut_rects: Vec<Rect> = Vec::new();
        for &(cut_nid, _, cut_rect) in cuts_on_layer {
            if site.region.overlaps_interior_rect(&cut_rect) {
                add_edge(adj, site.node_id, cut_nid);
                site_cut_count += 1;
                site_cut_rects.push(cut_rect);
            }
        }
        if site_cut_count > 0 {
            let clipped_bbox = site
                .region
                .intersect(&landing_region)
                .bounds()
                .or_else(|| bounding_box_of(site_cut_rects.into_iter()));
            attachments.push(AttachmentEvent {
                instance: site.instance.clone(),
                port: site.port.clone(),
                site_key: site.site_key.clone(),
                layer: layer.to_string(),
                rect: clipped_bbox.map(to_pi_rect).into(),
                cut_count: site_cut_count,
                parent_net: net.to_string(),
                ..Default::default()
            });
        }
    }
}

pub(super) fn to_pi_rect(r: Rect) -> ProtoRect {
    ProtoRect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    }
}

pub(super) fn bounding_box_of(rects: impl Iterator<Item = Rect>) -> Option<Rect> {
    let mut acc: Option<Rect> = None;
    for r in rects {
        acc = Some(match acc {
            None => r,
            Some(cur) => Rect::new(
                cur.x0.min(r.x0),
                cur.y0.min(r.y0),
                cur.x1.max(r.x1),
                cur.y1.max(r.y1),
            ),
        });
    }
    acc
}

#[cfg(test)]
#[path = "via_landings_tests.rs"]
mod tests;
