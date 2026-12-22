// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Layer-wise parent via landings on child sites.
//!
//! Evaluated in two stratified passes so verified private-subcell surfaces can
//! witness genuine cross-layer bridges (e.g., two child M1 sites joined
//! through independent M1->M2 vias and an M2 strap inside a private subcell)
//! without ever letting an unverified via bootstrap its own support:
//!
//! - First pass: admit ordinary single-site landings, wire+site composite
//!   landings, pure parent-wire landings, and intermediate pass-through layers
//!   of multi-layer stacks. Defer any other via layer overlapping child sites
//!   without adding cut-to-site edges yet.
//! - Second pass: compute baseline external components while excluding every
//!   pad and cut of all still-deferred via stacks, admit each `PrivateSite` on
//!   `(net, layer)` wholly backed by non-excluded parent wire/terminal pieces
//!   and child sites in one baseline component, and evaluate deferred vias
//!   against those verified surfaces (repeating only while strictly more
//!   nested private landings qualify).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use cell_rust_proto::ledare::Rect as ProtoRect;
use geometry::Rect;
use physical_interface::region::Region;
use physical_interface_rust_proto::ledare::{
    AttachmentEvent, InterfaceCheckEntry, InterfaceCheckEntryKind, InterfaceCheckStatus,
    PrivateSite,
};

use crate::context::WiringContext;
use crate::entries::{diagnostic, entry};
use crate::layer_support::ComponentLayerSupport;
use crate::locations::strip_scope_prefix;
use crate::net_graph::{CompId, PlacedSiteInfo, add_edge, compute_components_excluding};
use crate::nodes::NetNodes;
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
    fn mark_nodes_excluded(&self, excluded: &mut [bool]) {
        for &(nid, _, _) in &self.cuts {
            excluded[nid] = true;
        }
        for pads in self.pads_by_layer.values() {
            for &(nid, _) in pads {
                excluded[nid] = true;
            }
        }
    }

    /// Gathers every conductor layer participating in this via stack (any
    /// endpoint layer of its cuts, plus any layer carrying its via pads).
    fn layers(&self, rules: &WiringRules) -> BTreeSet<String> {
        let mut layers: BTreeSet<String> = BTreeSet::new();
        for (_, cut_layer, _) in &self.cuts {
            if let Some(spec) = rules.cut_spec(cut_layer) {
                for b in &spec.below {
                    layers.insert(b.clone());
                }
                if !spec.above.is_empty() {
                    layers.insert(spec.above.clone());
                }
            }
        }
        for pad_layer in self.pads_by_layer.keys() {
            layers.insert(pad_layer.clone());
        }
        layers
    }
}

/// Connected same-layer surface formed by genuine wire-to-site joins or a
/// verified composite private-subcell site.
pub(super) struct CompositeLandingSurface {
    pub(super) region: Region,
    pub(super) site_indices: HashSet<usize>,
}

/// The metal on one layer that a via may land on besides a single site, as the
/// first pass knows it.
pub(super) struct LayerSurfaces {
    /// Union of the parent's wires and terminals.
    pub(super) wires: Region,
    /// Connected same-layer wire+site surfaces formed by genuine same-layer
    /// wire-to-site joins (strictly excluding via pads, forwarded copies,
    /// finishing shapes, and unbridged same-instance site pairs). Verified
    /// composite private-subcell surfaces are evaluated in the second pass from
    /// baseline external connectivity (including cross-layer verified bridges)
    /// while excluding all deferred vias so no unverified via can bootstrap its
    /// own support.
    pub(super) wire_site: Vec<CompositeLandingSurface>,
}

/// What became of a net's via stacks.
pub(super) struct ViaLandings {
    /// The attachments of the vias that landed on every layer.
    pub(super) attachments: Vec<AttachmentEvent>,
    /// Failed via stacks' nodes, so their cuts and pads stay excluded from the
    /// verified connectivity graph used by policy coverage, `can_leave_open`,
    /// internal-net checks, private-site support, and witness path
    /// reconstruction.
    pub(super) rejected_nodes: Vec<bool>,
    pub(super) violations: Vec<InterfaceCheckEntry>,
}

/// Lands the parent's vias on the child sites of `net`, connecting in `adj` the
/// cuts to the sites that they attach to.
pub(super) fn land_vias(
    net: &str,
    context: &WiringContext<'_>,
    nodes: &NetNodes,
    surfaces_by_layer: &HashMap<&str, LayerSurfaces>,
    adj: &mut [Vec<usize>],
) -> ViaLandings {
    let mut landing = Landing {
        net,
        context,
        nodes,
        adj,
        attachments: Vec::new(),
    };
    let mut deferred_vias: Vec<DeferredVia<'_>> = Vec::new();
    for ((scope, via_name), vg) in &nodes.via_groups {
        for layer in vg.layers(&context.rules) {
            let Some(surfaces) = surfaces_by_layer.get(layer.as_str()) else {
                continue;
            };
            let via = ViaLayer::new((scope, via_name), vg, layer, &context.rules);
            if via.cuts.is_empty() && via.pads.is_empty() {
                continue;
            }
            deferred_vias.extend(landing.land_directly(via, surfaces));
        }
    }
    let failed_vias = landing.land_on_private_sites(deferred_vias);

    // Report failed requested landings even when another route supplies the
    // feed, using normalized local names to resolve nested private scopes.
    let violations = failed_vias.iter().map(|d| landing.violation(d)).collect();
    let failed_via_keys: HashSet<(&str, &str)> = failed_vias.iter().map(|d| d.via.key).collect();
    ViaLandings {
        attachments: landing
            .attachments
            .into_iter()
            .filter(|(via_key, _)| !failed_via_keys.contains(via_key))
            .map(|(_, ev)| ev)
            .collect(),
        rejected_nodes: excluded_nodes(nodes, &failed_vias),
        violations,
    }
}

/// A via stack's part on one conductor layer.
struct ViaLayer<'a> {
    /// `(scope, via_name)` of the stack.
    key: (&'a str, &'a str),
    vg: &'a ViaGroup,
    layer: String,
    /// Cuts touching the layer, as `(node_id, cut_layer, rect)`.
    cuts: Vec<(usize, &'a str, Rect)>,
    pads: &'a [(usize, Rect)],
}

impl<'a> ViaLayer<'a> {
    fn new(key: (&'a str, &'a str), vg: &'a ViaGroup, layer: String, rules: &WiringRules) -> Self {
        let cuts: Vec<(usize, &str, Rect)> = vg
            .cuts
            .iter()
            .filter(|(_, cl, _)| {
                rules
                    .cut_spec(cl)
                    .is_some_and(|sp| sp.touches_layer(&layer))
            })
            .map(|(nid, cl, r)| (*nid, cl.as_str(), *r))
            .collect();
        let pads: &[(usize, Rect)] = vg
            .pads_by_layer
            .get(&layer)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        Self {
            key,
            vg,
            layer,
            cuts,
            pads,
        }
    }

    /// The cuts and pads on the layer.
    fn rects(&self) -> impl Iterator<Item = Rect> {
        self.cuts
            .iter()
            .map(|&(_, _, r)| r)
            .chain(self.pads.iter().map(|&(_, r)| r))
    }

    /// A qualifying via landing on `region` requires:
    /// - at least one actual cut touching the layer,
    /// - every required `ViaPad` of this via on the layer contained in `region`,
    /// - every participating cut enclosed (sides/ends) within `region`.
    fn lands_within(&self, region: &Region, rules: &WiringRules) -> bool {
        !self.cuts.is_empty()
            && self.pads.iter().all(|&(_, pad)| region.contains_rect(&pad))
            && self.cuts_enclosed_in(region, rules)
    }

    fn cuts_enclosed_in(&self, region: &Region, rules: &WiringRules) -> bool {
        self.cuts.iter().all(|&(_, cut_layer, cut_rect)| {
            let (sides, ends) = rules.cut_enclosure(&self.layer, cut_layer);
            rect_enclosed_in_region(region, &cut_rect, sides, ends)
        })
    }

    fn overlaps(&self, region: &Region) -> bool {
        self.rects().any(|r| region.overlaps_interior_rect(&r))
    }

    /// Whether the stack only passes through the layer: it has cuts below and
    /// above, enclosed by its own pads.
    fn passes_through(&self, rules: &WiringRules) -> bool {
        let has_cut_below = self.cuts.iter().any(|&(_, cl, _)| {
            rules
                .cut_spec(cl)
                .is_some_and(|sp| sp.is_above(&self.layer))
        });
        let has_cut_above = self.cuts.iter().any(|&(_, cl, _)| {
            rules
                .cut_spec(cl)
                .is_some_and(|sp| sp.is_below(&self.layer))
        });
        if !(has_cut_below && has_cut_above) {
            return false;
        }
        let pad_union = Region::from_rects(self.pads.iter().map(|&(_, r)| r))
            .unwrap_or_else(|_| Region::empty());
        self.cuts_enclosed_in(&pad_union, rules)
    }

    /// Returns the child site indices belonging to composite surfaces on the
    /// layer whose verified single-component region wholly contains all pads
    /// and encloses all cuts of the via on the layer, or `None` if no composite
    /// surface qualifies.
    ///
    /// Only child sites in the returned set may receive cut attachment edges
    /// for this via, so incidental overlap with unselected child sites from
    /// another component neither rejects a valid landing nor falsely bridges
    /// that component.
    fn qualifying_composite_site_indices(
        &self,
        surfaces: &[CompositeLandingSurface],
        rules: &WiringRules,
    ) -> Option<HashSet<usize>> {
        let mut qualified = false;
        let mut allowed_sites: HashSet<usize> = HashSet::new();
        for surface in surfaces {
            if self.lands_within(&surface.region, rules) {
                qualified = true;
                allowed_sites.extend(surface.site_indices.iter().copied());
            }
        }
        qualified.then_some(allowed_sites)
    }
}

/// A via layer over child sites that the first pass found no landing for.
struct DeferredVia<'a> {
    via: ViaLayer<'a>,
    overlapped_site_indices: Vec<usize>,
}

/// The nodes of every via stack that has a layer in `deferred_vias`.
fn excluded_nodes(nodes: &NetNodes, deferred_vias: &[DeferredVia<'_>]) -> Vec<bool> {
    let mut excluded = vec![false; nodes.all.len()];
    for d in deferred_vias {
        d.via.vg.mark_nodes_excluded(&mut excluded);
    }
    excluded
}

/// The two passes over a net's via stacks, with the edges and attachments that
/// they have made.
struct Landing<'a, 'g> {
    net: &'a str,
    context: &'a WiringContext<'a>,
    nodes: &'a NetNodes,
    adj: &'g mut [Vec<usize>],
    /// Each attachment with its via's `(scope, via_name)`.
    attachments: Vec<((&'a str, &'a str), AttachmentEvent)>,
}

impl<'a> Landing<'a, '_> {
    /// The first pass on one via layer. Returns the via if it overlaps child
    /// sites and has to wait for the second pass.
    fn land_directly(
        &mut self,
        via: ViaLayer<'a>,
        surfaces: &LayerSurfaces,
    ) -> Option<DeferredVia<'a>> {
        let rules = &self.context.rules;
        let placed_sites = &self.nodes.placed_sites;
        let site_indices = self.nodes.sites_by_layer.get(&via.layer)?;

        let qualifying_sites: Vec<&PlacedSiteInfo> = site_indices
            .iter()
            .map(|&s_idx| &placed_sites[s_idx])
            .filter(|site| via.lands_within(&site.region, rules))
            .collect();
        if !qualifying_sites.is_empty() {
            let landing_bbox = bounding_box_of(via.rects());
            for site in qualifying_sites {
                for &(cut_nid, _, _) in &via.cuts {
                    add_edge(self.adj, site.node_id, cut_nid);
                }
                let cut_count = via.cuts.len() as u32;
                let ev = site.attachment(self.net, landing_bbox.map(to_pi_rect), cut_count);
                self.attachments.push((via.key, ev));
            }
            return None;
        }

        let overlapped_site_indices: Vec<usize> = site_indices
            .iter()
            .copied()
            .filter(|&s_idx| via.overlaps(&placed_sites[s_idx].region))
            .collect();
        if overlapped_site_indices.is_empty() {
            return None;
        }
        if let Some(allowed_sites) =
            via.qualifying_composite_site_indices(&surfaces.wire_site, rules)
        {
            self.attach_composite(&via, &overlapped_site_indices, &allowed_sites);
            return None;
        }
        let supported_by_parent_wire = via.lands_within(&surfaces.wires, rules);
        if supported_by_parent_wire || via.passes_through(rules) {
            return None;
        }
        Some(DeferredVia {
            via,
            overlapped_site_indices,
        })
    }

    /// Second pass: evaluates deferred vias against verified private-subcell
    /// surfaces backed by baseline external components (excluding all
    /// still-deferred vias' own pads and cuts). Returns the vias that fail.
    fn land_on_private_sites(
        &mut self,
        mut deferred_vias: Vec<DeferredVia<'a>>,
    ) -> Vec<DeferredVia<'a>> {
        if self.context.input.drawing_bindings.private_sites.is_empty() {
            return deferred_vias;
        }
        while !deferred_vias.is_empty() {
            let verified_private_surfaces = self.verified_private_surfaces(&deferred_vias);
            let mut newly_verified = false;
            let mut still_deferred: Vec<DeferredVia<'_>> = Vec::with_capacity(deferred_vias.len());
            for d in deferred_vias {
                let qualified_sites =
                    verified_private_surfaces
                        .get(&d.via.layer)
                        .and_then(|surfaces| {
                            d.via
                                .qualifying_composite_site_indices(surfaces, &self.context.rules)
                        });
                if let Some(allowed_sites) = qualified_sites {
                    self.attach_composite(&d.via, &d.overlapped_site_indices, &allowed_sites);
                    newly_verified = true;
                } else {
                    still_deferred.push(d);
                }
            }
            deferred_vias = still_deferred;
            if !newly_verified {
                break;
            }
        }
        deferred_vias
    }

    /// The private sites on the deferred vias' layers that one component of
    /// the baseline connectivity wholly backs.
    fn verified_private_surfaces(
        &self,
        deferred_vias: &[DeferredVia<'_>],
    ) -> HashMap<String, Vec<CompositeLandingSurface>> {
        let excluded = excluded_nodes(self.nodes, deferred_vias);
        let baseline_comp_of = compute_components_excluding(self.adj, &excluded);
        let deferred_layers: BTreeSet<&str> =
            deferred_vias.iter().map(|d| d.via.layer.as_str()).collect();
        deferred_layers
            .into_iter()
            .map(|layer| {
                let surfaces = self.private_surfaces_on(layer, &baseline_comp_of);
                (layer.to_string(), surfaces)
            })
            .collect()
    }

    fn private_surfaces_on(
        &self,
        layer: &str,
        baseline_comp_of: &[CompId],
    ) -> Vec<CompositeLandingSurface> {
        let private_on_layer: Vec<&PrivateSite> = self
            .context
            .input
            .drawing_bindings
            .private_sites
            .iter()
            .filter(|ps| ps.layer == layer)
            .collect();
        if private_on_layer.is_empty() {
            return Vec::new();
        }
        let Some(layer_support) = ComponentLayerSupport::on_layer(
            &self.nodes.all,
            &self.nodes.placed_sites,
            baseline_comp_of,
            layer,
        ) else {
            return Vec::new();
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
            // Never on a via's pad, landed or not: a pad is no metal that
            // another via may land on, and `layer_support` holds the pads too.
            if let Some(cid) = layer_support.covering_component(&ps_reg, false) {
                surfaces.push(CompositeLandingSurface {
                    region: ps_reg,
                    site_indices: layer_support.child_sites_for_comp(cid),
                });
            }
        }
        surfaces
    }

    /// Attaches a qualified composite via landing (wire+site or verified
    /// private site) to the overlapped child sites that `allowed_sites` holds,
    /// connecting each site only to the cuts whose own rectangle physically
    /// overlaps `site.region` and emitting a cut [`AttachmentEvent`] only for
    /// sites overlapped by at least one cut.
    fn attach_composite(
        &mut self,
        via: &ViaLayer<'a>,
        overlapped_site_indices: &[usize],
        allowed_sites: &HashSet<usize>,
    ) {
        let landing_region = Region::from_rects(via.rects()).unwrap_or_else(|_| Region::empty());
        for s_idx in overlapped_site_indices {
            if !allowed_sites.contains(s_idx) {
                continue;
            }
            let site = &self.nodes.placed_sites[*s_idx];
            let mut site_cut_rects: Vec<Rect> = Vec::new();
            for &(cut_nid, _, cut_rect) in &via.cuts {
                if site.region.overlaps_interior_rect(&cut_rect) {
                    add_edge(self.adj, site.node_id, cut_nid);
                    site_cut_rects.push(cut_rect);
                }
            }
            if !site_cut_rects.is_empty() {
                let site_cut_count = site_cut_rects.len() as u32;
                let clipped_bbox = site
                    .region
                    .intersect(&landing_region)
                    .bounds()
                    .or_else(|| bounding_box_of(site_cut_rects.into_iter()));
                let ev = site.attachment(self.net, clipped_bbox.map(to_pi_rect), site_cut_count);
                self.attachments.push((via.key, ev));
            }
        }
    }

    fn violation(&self, failed: &DeferredVia<'_>) -> InterfaceCheckEntry {
        let net = self.net;
        let locations = &self.context.locations;
        let via = &failed.via;
        let (scope, via_name) = via.key;
        let overlapped_sites: Vec<&PlacedSiteInfo> = failed
            .overlapped_site_indices
            .iter()
            .map(|&s_idx| &self.nodes.placed_sites[s_idx])
            .collect();
        let site_names: Vec<String> = overlapped_sites.iter().map(|s| s.display_name()).collect();
        let local_via_name = strip_scope_prefix(scope, via_name);
        let key_scope = if scope.is_empty() {
            local_via_name.to_string()
        } else {
            format!("{scope}/{local_via_name}")
        };
        let detail = if via.cuts.is_empty() {
            format!(
                "parent via pad `{key_scope}` on `{}` (net `{net}`) overlaps \
                 child site(s) [{}] without an actual cut; a via pad cannot attach \
                 as a same-layer wire",
                via.layer,
                site_names.join(", ")
            )
        } else if overlapped_sites.len() > 1 {
            format!(
                "parent via `{key_scope}` on `{}` (net `{net}`) straddles \
                 multiple child sites [{}] instead of landing wholly inside one site",
                via.layer,
                site_names.join(", ")
            )
        } else {
            format!(
                "parent via `{key_scope}` on `{}` (net `{net}`) overlaps child \
                 site `{}` but its required pads or cut enclosures do not lie wholly \
                 within that site's exact region",
                via.layer, site_names[0]
            )
        };
        let first_site = overlapped_sites[0];
        let declaring_loc = locations
            .instance_use(&first_site.instance)
            .or_else(|| locations.interface_loc());
        let using_loc = locations
            .via_use(scope, via_name)
            .or_else(|| declaring_loc.clone());
        InterfaceCheckEntry {
            occurrence_path: first_site.instance.clone(),
            port: first_site.port.clone(),
            site_key: first_site.site_key.clone(),
            diagnostics: vec![diagnostic(detail, "via_landing", declaring_loc, using_loc)],
            ..entry(
                format!(
                    "external_wiring:via_landing:{net}:{}:{key_scope}",
                    via.layer
                ),
                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
            )
        }
    }
}

fn to_pi_rect(r: Rect) -> ProtoRect {
    ProtoRect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    }
}

fn bounding_box_of(rects: impl Iterator<Item = Rect>) -> Option<Rect> {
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
