// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Whether each published site names a metal, comes from the child sites that it
//! cites, and is drawn.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use cell_rust_proto::ledare::cell;
use cell_tree::Tree;
use geometry::{Rect, Transform};
use physical_interface::{PlacedChildInstances, Region};
use physical_interface_rust_proto::ledare::{PhysicalInterface, requirement, requirement_origin};

use crate::children::ValidatedChild;

/// One site-level or requirement-origin violation `(entry_key, port, site_key, message)`.
pub(super) type SiteViolation = (String, String, String, String);

/// Result of verifying drawn same-net, same-layer metal coverage for every site.
pub(super) struct SiteMetalCoverage {
    pub(super) violations: Vec<SiteViolation>,
    pub(super) support_by_site: HashMap<(String, String), Region>,
}

/// Verifies that every site layer is a metal layer declared by the active PDK
/// descriptor and that every `SiteOrigin` and child `RequirementOrigin`
/// references a real placed direct-child instance, port, and (for sites) site
/// key on that validated child's `PhysicalInterface`, and (when circuit
/// instance connections are available) matches the destination parent port net.
pub(super) fn validate_site_and_origin_references(
    iface: &PhysicalInterface,
    valid_metals: &BTreeSet<&str>,
    placed_scan: &PlacedChildInstances,
    bound_field_by_inst: &BTreeMap<&str, &str>,
    validated_children: &HashMap<&str, ValidatedChild>,
    inst_connections: Option<&HashMap<(&str, &str), &str>>,
) -> Vec<SiteViolation> {
    let mut violations = Vec::new();
    for port in &iface.ports {
        for site in &port.sites {
            if !valid_metals.contains(site.layer.as_str()) {
                violations.push((
                    format!("site:layer:{}:{}", port.name, site.key),
                    port.name.clone(),
                    site.key.clone(),
                    format!(
                        "site `{}` on port `{}` names layer {:?}, which is not a routing metal \
                         layer declared by the PDK descriptor ({:?})",
                        site.key, port.name, site.layer, valid_metals
                    ),
                ));
            }
            let parent_region = site
                .region
                .as_option()
                .and_then(|r| Region::from_proto_normalized(r).ok());
            for origin in &site.origins {
                let Some(&child_field) = bound_field_by_inst.get(origin.instance.as_str()) else {
                    violations.push((
                        format!("site:origin:{}:{}", port.name, site.key),
                        port.name.clone(),
                        site.key.clone(),
                        format!(
                            "site `{}` on port `{}` references origin instance `{}` which is not \
                             a placed direct-child instance",
                            site.key, port.name, origin.instance
                        ),
                    ));
                    continue;
                };
                let Some(validated_child) = validated_children.get(child_field) else {
                    violations.push((
                        format!("site:origin:{}:{}", port.name, site.key),
                        port.name.clone(),
                        site.key.clone(),
                        format!(
                            "site `{}` on port `{}` references origin instance `{}` (child field \
                             `{child_field}`), whose validated child interface is unavailable",
                            site.key, port.name, origin.instance
                        ),
                    ));
                    continue;
                };
                let Some(child_port) = validated_child
                    .interface
                    .ports
                    .iter()
                    .find(|p| p.name == origin.port)
                else {
                    violations.push((
                        format!("site:origin:{}:{}", port.name, site.key),
                        port.name.clone(),
                        site.key.clone(),
                        format!(
                            "site `{}` on port `{}` references unknown child port `{}` on \
                             instance `{}`",
                            site.key, port.name, origin.port, origin.instance
                        ),
                    ));
                    continue;
                };
                let Some(child_site) = child_port.sites.iter().find(|s| s.key == origin.site_key)
                else {
                    violations.push((
                        format!("site:origin:{}:{}", port.name, site.key),
                        port.name.clone(),
                        site.key.clone(),
                        format!(
                            "site `{}` on port `{}` references unknown child site `{}` on `{}.{}`",
                            site.key, port.name, origin.site_key, origin.instance, origin.port
                        ),
                    ));
                    continue;
                };
                if let Some(conns) = inst_connections {
                    match conns
                        .get(&(origin.instance.as_str(), origin.port.as_str()))
                        .copied()
                    {
                        Some(net) if net == port.name => {}
                        Some(net) => {
                            violations.push((
                                format!("site:origin:{}:{}", port.name, site.key),
                                port.name.clone(),
                                site.key.clone(),
                                format!(
                                    "site `{}` on port `{}` references origin `{}.{}`, which the \
                                     circuit connects to net `{net}` instead of `{}`",
                                    site.key, port.name, origin.instance, origin.port, port.name
                                ),
                            ));
                            continue;
                        }
                        None => {
                            violations.push((
                                format!("site:origin:{}:{}", port.name, site.key),
                                port.name.clone(),
                                site.key.clone(),
                                format!(
                                    "site `{}` on port `{}` references origin `{}.{}`, which is \
                                     not connected in the circuit top module",
                                    site.key, port.name, origin.instance, origin.port
                                ),
                            ));
                            continue;
                        }
                    }
                }
                if child_site.layer != site.layer {
                    violations.push((
                        format!("site:origin:{}:{}", port.name, site.key),
                        port.name.clone(),
                        site.key.clone(),
                        format!(
                            "site `{}` on port `{}` (layer {:?}) cites origin `{}.{}` site `{}` \
                             on layer {:?}",
                            site.key,
                            port.name,
                            site.layer,
                            origin.instance,
                            origin.port,
                            origin.site_key,
                            child_site.layer
                        ),
                    ));
                    continue;
                }
                if let (Some(embedded), Some(parent_reg), Some(child_proto)) = (
                    placed_scan.instances.get(origin.instance.as_str()),
                    parent_region.as_ref(),
                    child_site.region.as_option(),
                ) && let Ok(child_reg) = Region::from_proto_normalized(child_proto)
                    && let Ok(transformed) = child_reg.transform(&embedded.transform)
                    && !parent_reg.contains_region(&transformed)
                {
                    violations.push((
                        format!("site:origin:{}:{}", port.name, site.key),
                        port.name.clone(),
                        site.key.clone(),
                        format!(
                            "site `{}` on port `{}` region does not contain transformed origin \
                             `{}.{}` site `{}`",
                            site.key, port.name, origin.instance, origin.port, origin.site_key
                        ),
                    ));
                }
            }
        }
    }
    for req in &iface.requirements {
        if let Some(origin) = req.origin.as_option()
            && let Some(requirement_origin::Source::Child(child)) = &origin.source
        {
            let Some(&child_field) = bound_field_by_inst.get(child.instance.as_str()) else {
                violations.push((
                    format!("requirements:origin:{}", req.port),
                    req.port.clone(),
                    String::new(),
                    format!(
                        "requirement on port `{}` references origin instance `{}` which is not a \
                         placed direct-child instance",
                        req.port, child.instance
                    ),
                ));
                continue;
            };
            let Some(validated_child) = validated_children.get(child_field) else {
                violations.push((
                    format!("requirements:origin:{}", req.port),
                    req.port.clone(),
                    String::new(),
                    format!(
                        "requirement on port `{}` references origin instance `{}` (child field \
                         `{child_field}`), whose validated child interface is unavailable",
                        req.port, child.instance
                    ),
                ));
                continue;
            };
            if !validated_child
                .interface
                .ports
                .iter()
                .any(|p| p.name == child.child_port)
            {
                violations.push((
                    format!("requirements:origin:{}", req.port),
                    req.port.clone(),
                    String::new(),
                    format!(
                        "requirement on port `{}` references unknown child port `{}` on instance \
                         `{}`",
                        req.port, child.child_port, child.instance
                    ),
                ));
                continue;
            }
            if let Some(conns) = inst_connections {
                match conns
                    .get(&(child.instance.as_str(), child.child_port.as_str()))
                    .copied()
                {
                    Some(net) if net == req.port => {}
                    Some(net) => violations.push((
                        format!("requirements:origin:{}", req.port),
                        req.port.clone(),
                        String::new(),
                        format!(
                            "requirement on port `{}` references origin `{}.{}`, which the \
                             circuit connects to net `{net}` instead of `{}`",
                            req.port, child.instance, child.child_port, req.port
                        ),
                    )),
                    None => violations.push((
                        format!("requirements:origin:{}", req.port),
                        req.port.clone(),
                        String::new(),
                        format!(
                            "requirement on port `{}` references origin `{}.{}`, which is not \
                             connected in the circuit top module",
                            req.port, child.instance, child.child_port
                        ),
                    )),
                }
            }
        }
    }
    violations
}

/// Verifies that every declared site's region is covered by actual same-net,
/// same-layer drawn metal in `tree` (cell `0` and any private `subcell == true`
/// subcells, plus validated direct-child sites referenced by `WholeForward` or
/// `SiteOrigin` transformed into cell `0`'s frame).
///
/// Returns `(violations, support_by_site)` where `support_by_site` holds the
/// actual same-net, same-layer metal `Region` collected for each `(port, site_key)`.
pub(super) fn validate_site_metal_coverage(
    iface: &PhysicalInterface,
    tree: &Tree,
    placed_scan: &PlacedChildInstances,
    bound_field_by_inst: &BTreeMap<&str, &str>,
    validated_children: &HashMap<&str, ValidatedChild>,
    inst_connections: Option<&HashMap<(&str, &str), &str>>,
) -> SiteMetalCoverage {
    let mut own_metal_rects: HashMap<(&str, &str), Vec<Rect>> = HashMap::new();
    let identity = Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };
    let mut stack: Vec<(usize, Transform)> = vec![(0, identity)];
    while let Some((cell_idx, cur_tf)) = stack.pop() {
        let Some(cell::Body::Geometry(geom)) = &tree.message(cell_idx).body else {
            continue;
        };
        for (shape, rect) in geom.shapes.iter().zip(&tree.cells()[cell_idx].rects) {
            if shape.net.is_empty() || shape.layer.is_empty() {
                continue;
            }
            if let Some(moved) = cur_tf.checked_rect(rect) {
                own_metal_rects
                    .entry((shape.net.as_str(), shape.layer.as_str()))
                    .or_default()
                    .push(moved);
            }
        }
        for inst in &tree.cells()[cell_idx].instances {
            let is_subcell = matches!(
                &tree.message(inst.cell).body,
                Some(cell::Body::Geometry(cg)) if cg.subcell
            );
            if is_subcell && let Some(next_tf) = inst.transform.checked_then(&cur_tf) {
                stack.push((inst.cell, next_tf));
            }
        }
    }

    let mut whole_forward_by_port: HashMap<&str, (&str, &str)> = HashMap::new();
    for req in &iface.requirements {
        if let Some(requirement::Kind::WholeForward(fwd)) = &req.kind {
            whole_forward_by_port.insert(
                req.port.as_str(),
                (fwd.instance.as_str(), fwd.child_port.as_str()),
            );
        }
    }

    let add_child_site_rects = |inst_name: &str,
                                child_port_name: &str,
                                child_site_key: &str,
                                expected_parent_net: &str,
                                expected_layer: &str,
                                out: &mut Vec<Rect>| {
        if let Some(conns) = inst_connections
            && conns.get(&(inst_name, child_port_name)).copied() != Some(expected_parent_net)
        {
            return;
        }
        let Some(embedded) = placed_scan.instances.get(inst_name) else {
            return;
        };
        let Some(&child_field) = bound_field_by_inst.get(inst_name) else {
            return;
        };
        let Some(validated_child) = validated_children.get(child_field) else {
            return;
        };
        let Some(child_port) = validated_child
            .interface
            .ports
            .iter()
            .find(|p| p.name == child_port_name)
        else {
            return;
        };
        let Some(child_site) = child_port
            .sites
            .iter()
            .find(|s| s.key == child_site_key && s.layer == expected_layer)
        else {
            return;
        };
        let Some(proto_region) = child_site.region.as_option() else {
            return;
        };
        let Ok(child_region) = Region::from_proto_normalized(proto_region) else {
            return;
        };
        if let Ok(transformed) = child_region.transform(&embedded.transform) {
            out.extend(transformed.rects());
        }
    };

    let mut violations = Vec::new();
    let mut support_by_site: HashMap<(String, String), Region> = HashMap::new();
    for port in &iface.ports {
        for site in &port.sites {
            let Some(proto_region) = site.region.as_option() else {
                continue;
            };
            let Ok(site_region) = Region::from_proto_normalized(proto_region) else {
                continue;
            };
            if site_region.is_empty() {
                continue;
            }
            let mut support_rects: Vec<Rect> = own_metal_rects
                .get(&(port.name.as_str(), site.layer.as_str()))
                .cloned()
                .unwrap_or_default();
            if let Some(&(fwd_inst, fwd_port)) = whole_forward_by_port.get(port.name.as_str()) {
                add_child_site_rects(
                    fwd_inst,
                    fwd_port,
                    site.key.as_str(),
                    port.name.as_str(),
                    site.layer.as_str(),
                    &mut support_rects,
                );
            }
            for origin in &site.origins {
                add_child_site_rects(
                    origin.instance.as_str(),
                    origin.port.as_str(),
                    origin.site_key.as_str(),
                    port.name.as_str(),
                    site.layer.as_str(),
                    &mut support_rects,
                );
            }
            let support_region = if support_rects.is_empty() {
                Region::empty()
            } else {
                Region::from_rects(support_rects).unwrap_or_else(|_| Region::empty())
            };
            if !support_region.contains_region(&site_region) {
                violations.push((
                    format!("site:support:{}:{}", port.name, site.key),
                    port.name.clone(),
                    site.key.clone(),
                    format!(
                        "site `{}` on port `{}` (layer {:?}) is not covered by drawn same-net \
                         metal on that layer",
                        site.key, port.name, site.layer
                    ),
                ));
            }
            support_by_site.insert((port.name.clone(), site.key.clone()), support_region);
        }
    }
    SiteMetalCoverage {
        violations,
        support_by_site,
    }
}
