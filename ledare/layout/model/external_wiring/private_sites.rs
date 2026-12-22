// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Whether one component backs each site that a private subcell advertises.

use std::collections::{BTreeMap, HashSet};

use physical_interface::region::Region;
use physical_interface_rust_proto::ledare::{
    InterfaceCheckEntry, InterfaceCheckEntryKind, InterfaceCheckStatus, PrivateSite, SourceLocation,
};

use crate::entries::{diagnostic, entry};
use crate::layer_support::{ComponentLayerSupport, UncoveredSupportDiagnosis, component_group};
use crate::locations::LocationLookup;
use crate::net_graph::NetGraph;

/// The verified components' support of private sites, by net and layer.
pub(super) type PrivateSupport = BTreeMap<String, BTreeMap<String, ComponentLayerSupport>>;

/// What a net's verified components give private sites, on each of `layers`
/// where they have metal.
pub(super) fn private_support_on(
    layers: &HashSet<&str>,
    net_graph: &NetGraph,
) -> BTreeMap<String, ComponentLayerSupport> {
    let mut per_layer: BTreeMap<String, ComponentLayerSupport> = BTreeMap::new();
    for &layer in layers {
        if let Some(support) = ComponentLayerSupport::on_layer(
            &net_graph.nodes,
            &net_graph.placed_sites,
            &net_graph.comp_of,
            layer,
        ) {
            per_layer.insert(layer.to_string(), support);
        }
    }
    per_layer
}

/// Validates that one flattened private subcell site (`PrivateSite`) has its
/// exact advertised region wholly backed on `ps.layer` by a single verified
/// external component (using non-excluded parent wire/terminal metal and placed
/// child sites in that single component, strictly excluding via pads, finishing
/// strips, forwarded copies, and failed deferred vias).
pub(super) fn validate_private_site_support(
    ps: &PrivateSite,
    private_support_by_net: &PrivateSupport,
    locations: &LocationLookup<'_>,
) -> Result<(), Box<InterfaceCheckEntry>> {
    let site = CheckedPrivateSite {
        ps,
        label: if ps.site_key.is_empty() {
            format!("{}.{}", ps.scope, ps.port)
        } else {
            format!("{}.{}:{}", ps.scope, ps.port, ps.site_key)
        },
        declaring_loc: locations.scoped_site_decl(&ps.scope, &ps.port, &ps.site_key),
        locations,
    };
    let ps_reg = site.region()?;
    let (matched_net, layer_support) = site.matched_support(&ps_reg, private_support_by_net)?;

    // Verified native via pads (e.g. a MIM capacitor's native `capm_via` top
    // landing pad inside a pure device-level private subcell) are permitted
    // ONLY when the private site overlaps zero placed checked child sites; via
    // pads are strictly excluded whenever any placed child site participates.
    let allow_native_via_pads = !layer_support.overlaps_child_site(&ps_reg);

    // 1. Unified single-component coverage check: pass whenever ANY single
    //    verified component wholly covers `ps_reg` via
    //    `(child_sites[c] ∪ parent_metal[c])` (pure parent metal, pure child
    //    sites, or mixed child+parent union), regardless of incidental overlap
    //    with unselected child sites or wires from unrelated components.
    if layer_support
        .covering_component(&ps_reg, allow_native_via_pads)
        .is_some()
    {
        return Ok(());
    }

    // 2. No single verified component wholly covers `ps_reg`: diagnose
    //    disconnected multi-component unions (`export_union`) vs uncovered
    //    same-layer gaps (`export_gap`) strictly from components contributing
    //    actual non-redundant area inside `ps_reg`.
    let diagnosis = layer_support.diagnose_uncovered(&ps_reg, allow_native_via_pads);
    Err(site.uncovered(matched_net, diagnosis))
}

/// A private site with what its diagnostics name.
struct CheckedPrivateSite<'a> {
    ps: &'a PrivateSite,
    label: String,
    declaring_loc: Option<SourceLocation>,
    locations: &'a LocationLookup<'a>,
}

impl CheckedPrivateSite<'_> {
    fn violation(
        &self,
        msg: String,
        rule: &str,
        using_loc: Option<SourceLocation>,
    ) -> Box<InterfaceCheckEntry> {
        let ps = self.ps;
        let resolved_using = using_loc.or_else(|| self.declaring_loc.clone());
        Box::new(InterfaceCheckEntry {
            occurrence_path: ps.scope.clone(),
            port: ps.port.clone(),
            site_key: ps.site_key.clone(),
            diagnostics: vec![diagnostic(
                msg,
                rule,
                self.declaring_loc.clone(),
                resolved_using,
            )],
            ..entry(
                format!(
                    "external_wiring:private_site:{}:{}:{}",
                    ps.scope, ps.port, ps.site_key
                ),
                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION,
                InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
            )
        })
    }

    fn region(&self) -> Result<Region, Box<InterfaceCheckEntry>> {
        let site_label = &self.label;
        let Some(proto_reg) = self.ps.region.as_option() else {
            return Err(self.violation(
                format!("private site `{site_label}` has no canonical region"),
                "export_support",
                None,
            ));
        };
        let Ok(ps_reg) = Region::from_proto_normalized(proto_reg) else {
            return Err(self.violation(
                format!("private site `{site_label}` has an invalid canonical region"),
                "export_support",
                None,
            ));
        };
        if ps_reg.is_empty() {
            return Err(self.violation(
                format!("private site `{site_label}` has an empty canonical region"),
                "export_support",
                None,
            ));
        }
        Ok(ps_reg)
    }

    /// Matches the private site to the net whose non-excluded conductors or
    /// placed child sites overlap `ps_reg` on `ps.layer` (handling renamed
    /// private ports cleanly), falling back to verified native via pads (when
    /// no child site or wire overlaps) and finally to `ps.port`.
    fn matched_support<'s>(
        &self,
        ps_reg: &Region,
        private_support_by_net: &'s PrivateSupport,
    ) -> Result<(&'s str, &'s ComponentLayerSupport), Box<InterfaceCheckEntry>> {
        let ps = self.ps;
        let site_label = &self.label;
        let nets_where = |overlaps: fn(&ComponentLayerSupport, &Region) -> bool| {
            private_support_by_net
                .iter()
                .filter_map(|(net, layers)| {
                    let support = layers.get(ps.layer.as_str())?;
                    overlaps(support, ps_reg).then_some((net.as_str(), support))
                })
                .collect::<Vec<(&str, &ComponentLayerSupport)>>()
        };
        let mut overlapping_nets = nets_where(ComponentLayerSupport::overlaps_wire_or_child);
        if overlapping_nets.is_empty() {
            overlapping_nets = nets_where(ComponentLayerSupport::overlaps_via_pad);
        }

        if overlapping_nets.len() > 1 {
            let net_names: Vec<&str> = overlapping_nets.iter().map(|&(n, _)| n).collect();
            return Err(self.violation(
                format!(
                    "private site `{site_label}` on `{}` spans conductors across multiple distinct \
                     nets [{}] instead of one single external component",
                    ps.layer,
                    net_names.join(", ")
                ),
                "export_union",
                None,
            ));
        }

        overlapping_nets
            .first()
            .copied()
            .or_else(|| {
                let (net, layers) = private_support_by_net.get_key_value(ps.port.as_str())?;
                Some((net.as_str(), layers.get(ps.layer.as_str())?))
            })
            .ok_or_else(|| {
                self.violation(
                    format!(
                        "private site `{site_label}` on `{}` leaves an uncovered gap with no \
                         non-excluded same-layer supporting metal on `{}`",
                        ps.layer, ps.layer
                    ),
                    "export_gap",
                    None,
                )
            })
    }

    /// The violation of a site that no single component of `matched_net` covers.
    fn uncovered(
        &self,
        matched_net: &str,
        diagnosis: UncoveredSupportDiagnosis,
    ) -> Box<InterfaceCheckEntry> {
        let ps = self.ps;
        let site_label = &self.label;
        match diagnosis {
            UncoveredSupportDiagnosis::DisconnectedComponents {
                components,
                child_instances,
                multiple_child_components,
            } => {
                let first_child_use = self.locations.first_instance_use(&child_instances);
                let groups: Vec<String> = components
                    .iter()
                    .map(|(cid, ops)| component_group(*cid, ops))
                    .collect();
                let detail = if multiple_child_components {
                    format!(
                        "private site `{site_label}` on `{}` (net `{matched_net}`) combines child \
                         site operands that lack a genuine external join ({})",
                        ps.layer,
                        groups.join("; ")
                    )
                } else {
                    format!(
                        "private site `{site_label}` on `{}` (net `{matched_net}`) spans \
                         disconnected external components ({}) without a genuine external join",
                        ps.layer,
                        groups.join("; ")
                    )
                };
                self.violation(detail, "export_union", first_child_use)
            }
            UncoveredSupportDiagnosis::UncoveredGap {
                sole_comp,
                child_instances,
            } => {
                let first_child_use = self.locations.first_instance_use(&child_instances);
                let detail = if let Some(comp) = sole_comp {
                    format!(
                        "private site `{site_label}` on `{}` (net `{matched_net}`) leaves an \
                         uncovered gap not backed by non-excluded same-layer metal in component \
                         #{comp} (finishing strips, forwarded copies, via pads, and bridges on \
                         other layers cannot fill a gap on `{}`)",
                        ps.layer, ps.layer
                    )
                } else {
                    format!(
                        "private site `{site_label}` on `{}` (net `{matched_net}`) leaves an \
                         uncovered gap with no non-excluded same-layer supporting metal \
                         (finishing strips, forwarded copies, and via pads cannot support a \
                         private site)",
                        ps.layer
                    )
                };
                self.violation(detail, "export_gap", first_child_use)
            }
        }
    }
}

#[cfg(test)]
#[path = "private_sites_tests.rs"]
mod tests;
