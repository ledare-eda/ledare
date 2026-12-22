// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Whether one component backs each site that a private subcell advertises.

use std::collections::BTreeMap;

use buffa::EnumValue;
use physical_interface::region::Region;
use physical_interface_rust_proto::ledare::{
    InterfaceCheckEntry, InterfaceCheckEntryKind, InterfaceCheckStatus, InterfaceDiagnostic,
    PrivateSite, SourceLocation,
};

use crate::layer_support::{ComponentLayerSupport, UncoveredSupportDiagnosis};
use crate::locations::{LocationLookup, opt_loc};

/// Validates that one flattened private subcell site (`PrivateSite`) has its
/// exact advertised region wholly backed on `ps.layer` by a single verified
/// external component (using non-excluded parent wire/terminal metal and placed
/// child sites in that single component, strictly excluding via pads, finishing
/// strips, forwarded copies, and failed deferred vias).
pub(super) fn validate_private_site_support(
    ps: &PrivateSite,
    private_support_by_net: &BTreeMap<String, BTreeMap<String, ComponentLayerSupport>>,
    locations: &LocationLookup<'_>,
) -> Result<(), Box<InterfaceCheckEntry>> {
    let site_label = if ps.site_key.is_empty() {
        format!("{}.{}", ps.scope, ps.port)
    } else {
        format!("{}.{}:{}", ps.scope, ps.port, ps.site_key)
    };
    let declaring_loc = locations.scoped_site_decl(&ps.scope, &ps.port, &ps.site_key);
    let make_err = |msg: String, rule: &str, using_loc: Option<SourceLocation>| {
        let resolved_using = using_loc.or_else(|| declaring_loc.clone());
        Box::new(InterfaceCheckEntry {
            key: format!(
                "external_wiring:private_site:{}:{}:{}",
                ps.scope, ps.port, ps.site_key
            ),
            kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION),
            status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
            occurrence_path: ps.scope.clone(),
            port: ps.port.clone(),
            site_key: ps.site_key.clone(),
            diagnostics: vec![InterfaceDiagnostic {
                message: msg,
                rule: rule.to_string(),
                declaring_location: opt_loc(declaring_loc.clone()),
                using_location: opt_loc(resolved_using),
                ..Default::default()
            }],
            ..Default::default()
        })
    };

    let Some(proto_reg) = ps.region.as_option() else {
        return Err(make_err(
            format!("private site `{site_label}` has no canonical region"),
            "export_support",
            None,
        ));
    };
    let Ok(ps_reg) = Region::from_proto_normalized(proto_reg) else {
        return Err(make_err(
            format!("private site `{site_label}` has an invalid canonical region"),
            "export_support",
            None,
        ));
    };
    if ps_reg.is_empty() {
        return Err(make_err(
            format!("private site `{site_label}` has an empty canonical region"),
            "export_support",
            None,
        ));
    }

    // Match the private site to the net whose non-excluded conductors or placed
    // child sites overlap `ps_reg` on `ps.layer` (handling renamed private
    // ports cleanly), falling back to verified native via pads (when no child
    // site or wire overlaps) and finally to `ps.port`.
    let mut overlapping_nets: Vec<(&str, &ComponentLayerSupport)> = private_support_by_net
        .iter()
        .filter_map(|(net, layers)| {
            let support = layers.get(ps.layer.as_str())?;
            support
                .overlaps_wire_or_child(&ps_reg)
                .then_some((net.as_str(), support))
        })
        .collect();
    if overlapping_nets.is_empty() {
        overlapping_nets = private_support_by_net
            .iter()
            .filter_map(|(net, layers)| {
                let support = layers.get(ps.layer.as_str())?;
                support
                    .overlaps_via_pad(&ps_reg)
                    .then_some((net.as_str(), support))
            })
            .collect();
    }

    if overlapping_nets.len() > 1 {
        let net_names: Vec<&str> = overlapping_nets.iter().map(|&(n, _)| n).collect();
        return Err(make_err(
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

    let Some((matched_net, layer_support)) = overlapping_nets.first().copied().or_else(|| {
        private_support_by_net
            .get(ps.port.as_str())
            .and_then(|layers| layers.get(ps.layer.as_str()))
            .map(|support| (ps.port.as_str(), support))
    }) else {
        return Err(make_err(
            format!(
                "private site `{site_label}` on `{}` leaves an uncovered gap with no non-excluded \
                 same-layer supporting metal on `{}`",
                ps.layer, ps.layer
            ),
            "export_gap",
            None,
        ));
    };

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
    match layer_support.diagnose_uncovered(&ps_reg, allow_native_via_pads) {
        UncoveredSupportDiagnosis::DisconnectedComponents {
            components,
            child_instances,
            multiple_child_components,
        } => {
            let first_child_use = child_instances
                .iter()
                .find_map(|inst| locations.instance_use(inst));
            let groups: Vec<String> = components
                .iter()
                .map(|(cid, ops)| format!("component #{cid}: [{}]", ops.join(", ")))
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
                    "private site `{site_label}` on `{}` (net `{matched_net}`) spans disconnected \
                     external components ({}) without a genuine external join",
                    ps.layer,
                    groups.join("; ")
                )
            };
            Err(make_err(detail, "export_union", first_child_use))
        }
        UncoveredSupportDiagnosis::UncoveredGap {
            sole_comp,
            child_instances,
        } => {
            let first_child_use = child_instances
                .iter()
                .find_map(|inst| locations.instance_use(inst));
            if let Some(comp) = sole_comp {
                Err(make_err(
                    format!(
                        "private site `{site_label}` on `{}` (net `{matched_net}`) leaves an \
                         uncovered gap not backed by non-excluded same-layer metal in component \
                         #{comp} (finishing strips, forwarded copies, via pads, and bridges on \
                         other layers cannot fill a gap on `{}`)",
                        ps.layer, ps.layer
                    ),
                    "export_gap",
                    first_child_use,
                ))
            } else {
                Err(make_err(
                    format!(
                        "private site `{site_label}` on `{}` (net `{matched_net}`) leaves an \
                         uncovered gap with no non-excluded same-layer supporting metal \
                         (finishing strips, forwarded copies, and via pads cannot support a \
                         private site)",
                        ps.layer
                    ),
                    "export_gap",
                    first_child_use,
                ))
            }
        }
    }
}

#[cfg(test)]
#[path = "private_sites_tests.rs"]
mod tests;
