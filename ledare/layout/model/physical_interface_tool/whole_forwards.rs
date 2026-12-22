// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Ports that forward a placed child's port whole: whether they match it, and the
//! `connect` choices that they inherit from it.

use std::collections::{BTreeMap, HashMap};

use buffa::EnumValue;
use geometry::{Rect, Transform};
use physical_interface::{PlacedChildInstances, Region, resolve_port_connect_requirements};
use physical_interface_rust_proto::ledare::{
    Axis, InterfacePort, PhysicalInterface, Requirement, Site, requirement,
};

use crate::children::ValidatedChild;

fn transform_axis(axis: EnumValue<Axis>, tf: &Transform) -> EnumValue<Axis> {
    let swaps = matches!(tf.rotation, 90 | 270);
    match axis.as_known() {
        Some(Axis::AXIS_HORIZONTAL) if swaps => EnumValue::from(Axis::AXIS_VERTICAL),
        Some(Axis::AXIS_VERTICAL) if swaps => EnumValue::from(Axis::AXIS_HORIZONTAL),
        _ => axis,
    }
}

/// Verifies every `WholeForward` requirement on `iface` against actual placed
/// direct-child instances (`bound_field_by_inst`), their validated
/// `PhysicalInterface`s (`validated_children`), and (when circuit connections
/// are available) the parent's netlist connections.
///
/// Returns `(parent_port, message)` violations for any forward targeting an
/// unplaced/nonexistent instance, a missing child port, a child port connected
/// to a different parent net, mismatched `single_unnamed_site`/site keys/per-site
/// `optional_site` flags, or incomplete `fwd.site_keys`.
pub(super) fn validate_whole_forwards(
    iface: &PhysicalInterface,
    placed_scan: &PlacedChildInstances,
    bound_field_by_inst: &BTreeMap<&str, &str>,
    validated_children: &HashMap<&str, ValidatedChild>,
    inst_connections: Option<&HashMap<(&str, &str), &str>>,
    require_resolved: bool,
) -> Vec<(String, String)> {
    let mut violations = Vec::new();
    let parent_ports: HashMap<&str, &InterfacePort> =
        iface.ports.iter().map(|p| (p.name.as_str(), p)).collect();
    for req in &iface.requirements {
        let Some(requirement::Kind::WholeForward(fwd)) = &req.kind else {
            continue;
        };
        let Some(&child_field) = bound_field_by_inst.get(fwd.instance.as_str()) else {
            violations.push((
                req.port.clone(),
                format!(
                    "whole_forward requirement on port `{}` references instance `{}` which is not \
                     a placed direct-child instance",
                    req.port, fwd.instance
                ),
            ));
            continue;
        };
        let Some(validated_child) = validated_children.get(child_field) else {
            violations.push((
                req.port.clone(),
                format!(
                    "whole_forward requirement on port `{}` references instance `{}` (child field \
                     `{child_field}`), whose validated child interface is unavailable",
                    req.port, fwd.instance
                ),
            ));
            continue;
        };
        let Some(parent_port) = parent_ports.get(req.port.as_str()).copied() else {
            violations.push((
                req.port.clone(),
                format!(
                    "whole_forward requirement references unknown parent port `{}`",
                    req.port
                ),
            ));
            continue;
        };
        let Some(child_port) = validated_child
            .interface
            .ports
            .iter()
            .find(|p| p.name == fwd.child_port)
        else {
            violations.push((
                req.port.clone(),
                format!(
                    "whole_forward requirement on port `{}` references unknown child port `{}` on \
                     instance `{}` (child field `{child_field}`)",
                    req.port, fwd.child_port, fwd.instance
                ),
            ));
            continue;
        };
        if let Some(conns) = inst_connections {
            match conns
                .get(&(fwd.instance.as_str(), fwd.child_port.as_str()))
                .copied()
            {
                Some(net) if net == req.port => {}
                Some(net) => {
                    violations.push((
                        req.port.clone(),
                        format!(
                            "whole_forward requirement on port `{}` forwards `{}.{}`, which the \
                             circuit connects to net `{net}` instead of `{}`",
                            req.port, fwd.instance, fwd.child_port, req.port
                        ),
                    ));
                    continue;
                }
                None => {
                    violations.push((
                        req.port.clone(),
                        format!(
                            "whole_forward requirement on port `{}` forwards `{}.{}`, which is \
                             not connected in the circuit top module",
                            req.port, fwd.instance, fwd.child_port
                        ),
                    ));
                    continue;
                }
            }
        }
        if parent_port.single_unnamed_site != child_port.single_unnamed_site {
            violations.push((
                req.port.clone(),
                format!(
                    "whole_forward requirement on port `{}` has single_unnamed_site={} but child \
                     port `{}` on `{}` has single_unnamed_site={}",
                    req.port,
                    parent_port.single_unnamed_site,
                    fwd.child_port,
                    fwd.instance,
                    child_port.single_unnamed_site
                ),
            ));
            continue;
        }
        let parent_sites: Vec<(&str, bool)> = parent_port
            .sites
            .iter()
            .map(|s| (s.key.as_str(), s.optional_site))
            .collect();
        let child_sites: Vec<(&str, bool)> = child_port
            .sites
            .iter()
            .map(|s| (s.key.as_str(), s.optional_site))
            .collect();
        if parent_sites != child_sites {
            violations.push((
                req.port.clone(),
                format!(
                    "whole_forward requirement on port `{}` sites {:?} do not match child port \
                     `{}` on `{}` in declaration order ({:?})",
                    req.port, parent_sites, fwd.child_port, fwd.instance, child_sites
                ),
            ));
            continue;
        }
        let fwd_key_order: Vec<&str> = fwd.site_keys.iter().map(String::as_str).collect();
        let expected_key_order: Vec<&str> = child_sites.iter().map(|(k, _)| *k).collect();
        if fwd_key_order.is_empty() || fwd_key_order != expected_key_order {
            violations.push((
                req.port.clone(),
                format!(
                    "whole_forward requirement on port `{}` site_keys {:?} do not match child \
                     port `{}` sites in declaration order ({:?})",
                    req.port, fwd.site_keys, fwd.child_port, expected_key_order
                ),
            ));
            continue;
        }
        let Some(embedded) = placed_scan.instances.get(fwd.instance.as_str()) else {
            violations.push((
                req.port.clone(),
                format!(
                    "whole_forward requirement on port `{}` references unplaced instance `{}`",
                    req.port, fwd.instance
                ),
            ));
            continue;
        };
        let child_site_by_key: HashMap<&str, &Site> = child_port
            .sites
            .iter()
            .map(|s| (s.key.as_str(), s))
            .collect();
        for parent_site in &parent_port.sites {
            let Some(&child_site) = child_site_by_key.get(parent_site.key.as_str()) else {
                continue;
            };
            if parent_site.layer != child_site.layer {
                violations.push((
                    req.port.clone(),
                    format!(
                        "whole_forward requirement on port `{}` site `{}` declares layer {:?}, \
                         but forwarded `{}.{}` site `{}` is on layer {:?}",
                        req.port,
                        parent_site.key,
                        parent_site.layer,
                        fwd.instance,
                        fwd.child_port,
                        child_site.key,
                        child_site.layer
                    ),
                ));
                continue;
            }
            let expected_straight =
                transform_axis(child_site.straight_orientation, &embedded.transform);
            if parent_site.straight_orientation != expected_straight {
                violations.push((
                    req.port.clone(),
                    format!(
                        "whole_forward requirement on port `{}` site `{}` straight_orientation \
                         {:?} does not match transformed `{}.{}` straight_orientation {:?}",
                        req.port,
                        parent_site.key,
                        parent_site.straight_orientation,
                        fwd.instance,
                        fwd.child_port,
                        expected_straight
                    ),
                ));
            }
            let Some(parent_proto) = parent_site.region.as_option() else {
                continue;
            };
            let Ok(parent_reg) = Region::from_proto_normalized(parent_proto) else {
                continue;
            };
            let Some(child_proto) = child_site.region.as_option() else {
                continue;
            };
            let Ok(child_reg) = Region::from_proto_normalized(child_proto) else {
                continue;
            };
            let Ok(expected_reg) = child_reg.transform(&embedded.transform) else {
                violations.push((
                    req.port.clone(),
                    format!(
                        "whole_forward requirement on port `{}` site `{}` overflowed transforming \
                         `{}.{}`",
                        req.port, parent_site.key, fwd.instance, fwd.child_port
                    ),
                ));
                continue;
            };
            if parent_reg != expected_reg {
                violations.push((
                    req.port.clone(),
                    format!(
                        "whole_forward requirement on port `{}` site `{}` region does not match \
                         exact transformed `{}.{}` site `{}` region",
                        req.port, parent_site.key, fwd.instance, fwd.child_port, child_site.key
                    ),
                ));
            }
            match (
                child_site.designated.as_option(),
                parent_site.designated.as_option(),
            ) {
                (Some(cd), Some(pd)) => {
                    let expected_orient = transform_axis(cd.orientation, &embedded.transform);
                    let expected_strip = embedded
                        .transform
                        .checked_rect(&Rect::new(cd.x0, cd.y0, cd.x1, cd.y1));
                    let actual_strip = Rect::new(pd.x0, pd.y0, pd.x1, pd.y1);
                    if pd.orientation != expected_orient || expected_strip != Some(actual_strip) {
                        violations.push((
                            req.port.clone(),
                            format!(
                                "whole_forward requirement on port `{}` site `{}` designated \
                                 conductor ({:?}, {actual_strip}) does not match transformed \
                                 `{}.{}` conductor ({expected_orient:?}, {expected_strip:?})",
                                req.port,
                                parent_site.key,
                                pd.orientation,
                                fwd.instance,
                                fwd.child_port
                            ),
                        ));
                    }
                }
                (Some(_), None) => {
                    violations.push((
                        req.port.clone(),
                        format!(
                            "whole_forward requirement on port `{}` site `{}` dropped designated \
                             conductor metadata from `{}.{}`",
                            req.port, parent_site.key, fwd.instance, fwd.child_port
                        ),
                    ));
                }
                (None, Some(pd)) => {
                    let actual_strip = Rect::new(pd.x0, pd.y0, pd.x1, pd.y1);
                    if parent_reg.single_rect() != Some(actual_strip) {
                        violations.push((
                            req.port.clone(),
                            format!(
                                "whole_forward requirement on port `{}` site `{}` declares \
                                 designated conductor {actual_strip} not matching the intact \
                                 forwarded rectangular site of `{}.{}`",
                                req.port, parent_site.key, fwd.instance, fwd.child_port
                            ),
                        ));
                    }
                }
                (None, None) => {}
            }
        }
        let child_reqs: Vec<&Requirement> = validated_child
            .interface
            .requirements
            .iter()
            .filter(|r| r.port == child_port.name)
            .collect();
        let expected_connects = resolve_port_connect_requirements(child_port, &child_reqs);
        if require_resolved && fwd.resolved_connects.is_empty() {
            violations.push((
                req.port.clone(),
                format!(
                    "whole_forward requirement on port `{}` is missing resolved connect choices \
                     inherited from `{}.{}`",
                    req.port, fwd.instance, fwd.child_port
                ),
            ));
        } else if !fwd.resolved_connects.is_empty() && fwd.resolved_connects != expected_connects {
            violations.push((
                req.port.clone(),
                format!(
                    "whole_forward requirement on port `{}` resolved connect choices do not match \
                     `{}.{}`",
                    req.port, fwd.instance, fwd.child_port
                ),
            ));
        }
    }
    violations
}

/// Populates `WholeForwardRequirement.resolved_connects` on `iface` from each
/// forwarded direct child's validated `PhysicalInterface` so published
/// interfaces preserve `any_of` / `all_of` choices across forwarding chains.
pub(super) fn resolve_whole_forward_connects(
    iface: &mut PhysicalInterface,
    bound_field_by_inst: &BTreeMap<&str, &str>,
    validated_children: &HashMap<&str, ValidatedChild>,
) {
    for req in &mut iface.requirements {
        let Some(requirement::Kind::WholeForward(fwd)) = &mut req.kind else {
            continue;
        };
        let Some(&child_field) = bound_field_by_inst.get(fwd.instance.as_str()) else {
            continue;
        };
        let Some(validated_child) = validated_children.get(child_field) else {
            continue;
        };
        let Some(child_port) = validated_child
            .interface
            .ports
            .iter()
            .find(|p| p.name == fwd.child_port)
        else {
            continue;
        };
        let child_reqs: Vec<&Requirement> = validated_child
            .interface
            .requirements
            .iter()
            .filter(|r| r.port == child_port.name)
            .collect();
        fwd.resolved_connects = resolve_port_connect_requirements(child_port, &child_reqs);
    }
}
