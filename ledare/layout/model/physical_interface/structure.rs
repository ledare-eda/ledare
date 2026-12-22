// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The structural invariants of a [`PhysicalInterface`]: its identity, outline,
//! ports and their sites, port groups, guarantees and requirements, checked
//! against each other alone, without the drawn cell.

use std::collections::{BTreeSet, HashMap, HashSet};

use buffa::EnumValue;
use circuit_rust_proto::ledare::port;
use geometry::Rect;
use physical_interface_rust_proto::ledare::{
    Axis, ConnectForm, DesignatedConductor, PhysicalInterface, Site, guarantee, requirement,
    requirement_origin,
};

use crate::{FORMAT_VERSION, InterfaceError, Region, SEMANTICS_VERSION, known_axis};

#[cfg(test)]
#[path = "structure_tests.rs"]
mod tests;

/// Validates the structural invariants of a [`PhysicalInterface`].
pub fn validate_structure(iface: &PhysicalInterface) -> Result<(), InterfaceError> {
    if iface.format_version != FORMAT_VERSION {
        return Err(InterfaceError::UnsupportedFormatVersion {
            found: iface.format_version,
            expected: FORMAT_VERSION,
        });
    }
    if iface.semantics_version != SEMANTICS_VERSION {
        return Err(InterfaceError::UnsupportedSemanticsVersion {
            found: iface.semantics_version,
            expected: SEMANTICS_VERSION,
        });
    }
    let identity = iface
        .identity
        .as_option()
        .ok_or_else(|| InterfaceError::Malformed("missing identity".to_string()))?;
    if identity.target_label.is_empty() {
        return Err(InterfaceError::Malformed(
            "identity.target_label must be non-empty".to_string(),
        ));
    }
    if identity.pdk.is_empty() {
        return Err(InterfaceError::Malformed(
            "identity.pdk must be non-empty".to_string(),
        ));
    }
    if identity.top_cell.is_empty() {
        return Err(InterfaceError::Malformed(
            "identity.top_cell must be non-empty".to_string(),
        ));
    }
    if identity.cell_fingerprint.is_empty() {
        return Err(InterfaceError::Malformed(
            "identity.cell_fingerprint must be non-empty".to_string(),
        ));
    }
    let outline = iface
        .outline
        .as_option()
        .ok_or_else(|| InterfaceError::Malformed("missing outline".to_string()))?;
    if outline.x0 >= outline.x1 || outline.y0 >= outline.y1 {
        return Err(InterfaceError::Malformed(format!(
            "outline ({}, {})-({}, {}) is empty",
            outline.x0, outline.y0, outline.x1, outline.y1
        )));
    }
    let outline_rect = Rect::new(outline.x0, outline.y0, outline.x1, outline.y1);

    // Validate child interface digest entries.
    let mut child_fields = HashSet::new();
    for child in &identity.child_interfaces {
        if child.field.is_empty() {
            return Err(InterfaceError::Malformed(
                "identity.child_interfaces contains an entry with empty field".to_string(),
            ));
        }
        if !child_fields.insert(child.field.as_str()) {
            return Err(InterfaceError::Malformed(format!(
                "duplicate child field `{}` in identity.child_interfaces",
                child.field
            )));
        }
        if child.target_label.is_empty() || child.interface_digest.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "child interface entry `{}` is missing target_label or interface_digest",
                child.field
            )));
        }
    }

    // Validate landmarks.
    let mut landmarks: HashMap<&str, Axis> = HashMap::new();
    for landmark in &iface.landmarks {
        if landmark.name.is_empty() {
            return Err(InterfaceError::Malformed(
                "landmark name must be non-empty".to_string(),
            ));
        }
        let axis = known_axis(landmark.axis).ok_or_else(|| {
            InterfaceError::Malformed(format!(
                "landmark `{}` has unspecified or unknown axis",
                landmark.name
            ))
        })?;
        if landmarks.insert(landmark.name.as_str(), axis).is_some() {
            return Err(InterfaceError::Malformed(format!(
                "duplicate landmark `{}`",
                landmark.name
            )));
        }
    }

    // Validate ports and sites.
    struct PortSites<'a> {
        all: HashSet<&'a str>,
        optional: HashSet<&'a str>,
        active: HashSet<&'a str>,
        site_count: usize,
    }
    let mut port_sites: HashMap<&str, PortSites<'_>> = HashMap::new();
    let mut sites_by_layer: HashMap<&str, Vec<(&str, &str, Region)>> = HashMap::new();
    let mut port_groups_seen: Vec<(String, Vec<String>)> = Vec::new();
    let mut closed_groups: HashSet<&str> = HashSet::new();
    let mut active_group: Option<&str> = None;

    for port in &iface.ports {
        if port.name.is_empty() {
            return Err(InterfaceError::Malformed(
                "port name must be non-empty".to_string(),
            ));
        }
        if port_sites.contains_key(port.name.as_str()) {
            return Err(InterfaceError::Malformed(format!(
                "duplicate port `{}`",
                port.name
            )));
        }
        if port.group.is_empty() {
            if let Some(prev) = active_group.take() {
                closed_groups.insert(prev);
            }
        } else {
            let group = port.group.as_str();
            if active_group != Some(group) {
                if let Some(prev) = active_group.take() {
                    closed_groups.insert(prev);
                }
                if closed_groups.contains(group) {
                    return Err(InterfaceError::Malformed(format!(
                        "port group `{group}` is not a single contiguous run in ports"
                    )));
                }
                active_group = Some(group);
                port_groups_seen.push((group.to_string(), Vec::new()));
            }
            if let Some((_, members)) = port_groups_seen.last_mut() {
                members.push(port.name.clone());
            }
        }

        let mut site_keys = HashSet::new();
        let mut optional_sites = HashSet::new();
        let mut active_sites = HashSet::new();
        if port.single_unnamed_site {
            if port.sites.len() != 1 || !port.sites[0].key.is_empty() {
                return Err(InterfaceError::Malformed(format!(
                    "port `{}` has single_unnamed_site=true but does not have exactly one site \
                     with an empty key",
                    port.name
                )));
            }
        } else if !identity.unchecked && port.sites.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "port `{}` must export at least one physical site",
                port.name
            )));
        }

        for site in &port.sites {
            if !port.single_unnamed_site && site.key.is_empty() {
                return Err(InterfaceError::Malformed(format!(
                    "port `{}` has single_unnamed_site=false but contains a site with an empty key",
                    port.name
                )));
            }
            if !site_keys.insert(site.key.as_str()) {
                return Err(InterfaceError::Malformed(format!(
                    "port `{}` defines duplicate site key `{}`",
                    port.name, site.key
                )));
            }
            if site.optional_site {
                optional_sites.insert(site.key.as_str());
            } else {
                active_sites.insert(site.key.as_str());
            }
            let region = validate_site(&port.name, site, outline_rect, !identity.unchecked)?;
            if !identity.unchecked {
                let same_layer = sites_by_layer.entry(site.layer.as_str()).or_default();
                for (prev_port, prev_key, prev_region) in same_layer.iter() {
                    if prev_region.overlaps_interior(&region) {
                        return Err(InterfaceError::Malformed(format!(
                            "port `{prev_port}` site `{prev_key}` and port `{}` site `{}` have \
                             intersecting interiors on layer `{}`",
                            port.name, site.key, site.layer
                        )));
                    }
                }
                same_layer.push((port.name.as_str(), site.key.as_str(), region));
            }
        }
        if !identity.unchecked && !port.sites.is_empty() && active_sites.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "port `{}` marks every site as optional_site",
                port.name
            )));
        }
        port_sites.insert(
            port.name.as_str(),
            PortSites {
                all: site_keys,
                optional: optional_sites,
                active: active_sites,
                site_count: port.sites.len(),
            },
        );
    }

    // Validate port_groups match contiguous runs on ports in schematic order.
    let declared_groups: Vec<(String, Vec<String>)> = iface
        .port_groups
        .iter()
        .map(|g| (g.name.clone(), g.ports.clone()))
        .collect();
    if declared_groups != port_groups_seen {
        return Err(InterfaceError::Malformed(
            "port_groups do not match the contiguous port group runs and order of ports"
                .to_string(),
        ));
    }

    // Validate guarantees.
    let mut seen_abutment_edges: HashSet<i32> = HashSet::new();
    let mut seen_published_positions: HashSet<&str> = HashSet::new();
    let mut seen_mating_offers: HashSet<(&str, &str, i32)> = HashSet::new();
    for g in &iface.guarantees {
        match &g.kind {
            Some(guarantee::Kind::Abutment(abut)) => {
                if abut.edges.is_empty() {
                    return Err(InterfaceError::Malformed(
                        "abutment guarantee must specify at least one edge".to_string(),
                    ));
                }
                for edge in &abut.edges {
                    let known = known_edge(*edge).ok_or_else(|| {
                        InterfaceError::Malformed(
                            "abutment guarantee contains unspecified or unknown edge".to_string(),
                        )
                    })?;
                    if !seen_abutment_edges.insert(known as i32) {
                        return Err(InterfaceError::Malformed(
                            "abutment guarantee lists duplicate edge".to_string(),
                        ));
                    }
                }
            }
            Some(guarantee::Kind::PublishedPosition(pos)) => {
                let Some(&landmark_axis) = landmarks.get(pos.landmark.as_str()) else {
                    return Err(InterfaceError::Malformed(format!(
                        "published position references unknown local landmark `{}`",
                        pos.landmark
                    )));
                };
                let axis = known_axis(pos.axis).ok_or_else(|| {
                    InterfaceError::Malformed(format!(
                        "published position on `{}` has unspecified or unknown axis",
                        pos.landmark
                    ))
                })?;
                if axis != landmark_axis {
                    return Err(InterfaceError::Malformed(format!(
                        "published position on `{}` axis does not match landmark axis",
                        pos.landmark
                    )));
                }
                if !seen_published_positions.insert(pos.landmark.as_str()) {
                    return Err(InterfaceError::Malformed(format!(
                        "duplicate published position guarantee on landmark `{}`",
                        pos.landmark
                    )));
                }
            }
            Some(guarantee::Kind::MatingOffer(offer)) => {
                let Some(sites) = port_sites.get(offer.port.as_str()) else {
                    return Err(InterfaceError::Malformed(format!(
                        "mating offer references unknown port `{}`",
                        offer.port
                    )));
                };
                if !sites.all.contains(offer.site_key.as_str()) {
                    return Err(InterfaceError::Malformed(format!(
                        "mating offer references unknown site `{}` on port `{}`",
                        offer.site_key, offer.port
                    )));
                }
                let side = known_edge(offer.side).ok_or_else(|| {
                    InterfaceError::Malformed(format!(
                        "mating offer on port `{}` has unspecified or unknown side",
                        offer.port
                    ))
                })?;
                if !seen_mating_offers.insert((
                    offer.port.as_str(),
                    offer.site_key.as_str(),
                    side as i32,
                )) {
                    return Err(InterfaceError::Malformed(format!(
                        "duplicate mating offer guarantee on port `{}` site `{}` side {side:?}",
                        offer.port, offer.site_key
                    )));
                }
            }
            None => {
                return Err(InterfaceError::Malformed(
                    "guarantee has no kind set".to_string(),
                ));
            }
        }
    }

    // Validate requirements, per-port policy coverage, and non-redundancy.
    #[derive(Default)]
    struct PortPolicy<'a> {
        has_whole_forward: bool,
        has_resolved_whole_forward: bool,
        has_connect: bool,
        covered_sites: HashSet<&'a str>,
        choices: Vec<BTreeSet<&'a str>>,
    }
    let mut port_policies: HashMap<&str, PortPolicy<'_>> = HashMap::new();

    for req in &iface.requirements {
        let Some(sites) = port_sites.get(req.port.as_str()) else {
            return Err(InterfaceError::Malformed(format!(
                "requirement references unknown port `{}`",
                req.port
            )));
        };
        if let Some(origin) = req.origin.as_option() {
            match &origin.source {
                Some(requirement_origin::Source::Own(_)) => {}
                Some(requirement_origin::Source::Child(child)) => {
                    if child.instance.is_empty() || child.child_port.is_empty() {
                        return Err(InterfaceError::Malformed(format!(
                            "child requirement origin on port `{}` must name instance and \
                             child_port",
                            req.port
                        )));
                    }
                }
                None => {
                    return Err(InterfaceError::Malformed(format!(
                        "requirement on port `{}` has empty origin",
                        req.port
                    )));
                }
            }
        }
        let policy = port_policies.entry(req.port.as_str()).or_default();
        match &req.kind {
            Some(requirement::Kind::Connect(connect)) => {
                let form = match connect.form.as_known() {
                    Some(
                        f @ (ConnectForm::CONNECT_FORM_ANY_OF | ConnectForm::CONNECT_FORM_ALL_OF),
                    ) => f,
                    _ => {
                        return Err(InterfaceError::Malformed(format!(
                            "connect requirement on port `{}` has invalid form",
                            req.port
                        )));
                    }
                };
                if connect.site_keys.is_empty() {
                    return Err(InterfaceError::Malformed(format!(
                        "connect requirement on port `{}` has no site_keys",
                        req.port
                    )));
                }
                policy.has_connect = true;
                let mut seen_keys = HashSet::new();
                for key in &connect.site_keys {
                    if !sites.all.contains(key.as_str()) {
                        return Err(InterfaceError::Malformed(format!(
                            "connect requirement on port `{}` references unknown site `{key}`",
                            req.port
                        )));
                    }
                    if !seen_keys.insert(key.as_str()) {
                        return Err(InterfaceError::Malformed(format!(
                            "connect requirement on port `{}` lists duplicate site `{key}`",
                            req.port
                        )));
                    }
                    if sites.optional.contains(key.as_str()) {
                        return Err(InterfaceError::Malformed(format!(
                            "connect requirement on port `{}` references optional site `{key}`",
                            req.port
                        )));
                    }
                    policy.covered_sites.insert(key.as_str());
                }
                match form {
                    ConnectForm::CONNECT_FORM_ALL_OF => {
                        for key in &connect.site_keys {
                            policy.choices.push(BTreeSet::from([key.as_str()]));
                        }
                    }
                    ConnectForm::CONNECT_FORM_ANY_OF => {
                        policy.choices.push(
                            connect
                                .site_keys
                                .iter()
                                .map(String::as_str)
                                .collect::<BTreeSet<&str>>(),
                        );
                    }
                    ConnectForm::CONNECT_FORM_UNSPECIFIED => unreachable!(),
                }
            }
            Some(requirement::Kind::WholeForward(fwd)) => {
                if fwd.instance.is_empty() || fwd.child_port.is_empty() {
                    return Err(InterfaceError::Malformed(format!(
                        "whole_forward requirement on port `{}` must name instance and child_port",
                        req.port
                    )));
                }
                if policy.has_whole_forward {
                    return Err(InterfaceError::Malformed(format!(
                        "port `{}` declares duplicate whole_forward requirements",
                        req.port
                    )));
                }
                if fwd.site_keys.is_empty() {
                    return Err(InterfaceError::Malformed(format!(
                        "whole_forward requirement on port `{}` has no site_keys",
                        req.port
                    )));
                }
                policy.has_whole_forward = true;
                let mut seen_keys = HashSet::new();
                for key in &fwd.site_keys {
                    if !sites.all.contains(key.as_str()) {
                        return Err(InterfaceError::Malformed(format!(
                            "whole_forward requirement on port `{}` references unknown site \
                             `{key}`",
                            req.port
                        )));
                    }
                    if !seen_keys.insert(key.as_str()) {
                        return Err(InterfaceError::Malformed(format!(
                            "whole_forward requirement on port `{}` lists duplicate site `{key}`",
                            req.port
                        )));
                    }
                }
                if seen_keys != sites.all {
                    let mut missing: Vec<&str> = sites
                        .all
                        .iter()
                        .copied()
                        .filter(|k| !seen_keys.contains(k))
                        .collect();
                    missing.sort_unstable();
                    return Err(InterfaceError::Malformed(format!(
                        "whole_forward requirement on port `{}` does not cover all sites of the \
                         port (missing: {})",
                        req.port,
                        missing.join(", ")
                    )));
                }
                if let Some(origin) = req.origin.as_option() {
                    match &origin.source {
                        Some(requirement_origin::Source::Child(child))
                            if child.instance == fwd.instance
                                && child.child_port == fwd.child_port => {}
                        Some(requirement_origin::Source::Child(child)) => {
                            return Err(InterfaceError::Malformed(format!(
                                "whole_forward requirement on port `{}` forwards `{}.{}`, but \
                                 origin names `{}.{}`",
                                req.port,
                                fwd.instance,
                                fwd.child_port,
                                child.instance,
                                child.child_port
                            )));
                        }
                        _ => {
                            return Err(InterfaceError::Malformed(format!(
                                "whole_forward requirement on port `{}` forwarding `{}.{}` cannot \
                                 have a non-child origin",
                                req.port, fwd.instance, fwd.child_port
                            )));
                        }
                    }
                }
                if let Some(port_msg) = iface.ports.iter().find(|p| p.name == req.port) {
                    let port_key_order: Vec<&str> =
                        port_msg.sites.iter().map(|s| s.key.as_str()).collect();
                    let fwd_key_order: Vec<&str> =
                        fwd.site_keys.iter().map(String::as_str).collect();
                    if fwd_key_order != port_key_order {
                        return Err(InterfaceError::Malformed(format!(
                            "whole_forward requirement on port `{}` lists site_keys \
                             {fwd_key_order:?} out of port site declaration order \
                             {port_key_order:?}",
                            req.port
                        )));
                    }
                    for site in &port_msg.sites {
                        if site.origins.len() != 1 {
                            return Err(InterfaceError::Malformed(format!(
                                "site `{}` on whole_forward port `{}` (forwarding `{}.{}`) must \
                                 declare exactly one direct SiteOrigin (`{}.{}` site `{}`), found \
                                 {}",
                                site.key,
                                req.port,
                                fwd.instance,
                                fwd.child_port,
                                fwd.instance,
                                fwd.child_port,
                                site.key,
                                site.origins.len()
                            )));
                        }
                        let origin = &site.origins[0];
                        if origin.instance != fwd.instance
                            || origin.port != fwd.child_port
                            || origin.site_key != site.key
                        {
                            return Err(InterfaceError::Malformed(format!(
                                "site `{}` on whole_forward port `{}` (forwarding `{}.{}`) has \
                                 contradictory origin `{}.{}` site `{}`",
                                site.key,
                                req.port,
                                fwd.instance,
                                fwd.child_port,
                                origin.instance,
                                origin.port,
                                origin.site_key
                            )));
                        }
                    }
                }
                if !fwd.resolved_connects.is_empty() {
                    policy.has_resolved_whole_forward = true;
                    for connect in &fwd.resolved_connects {
                        let form = match connect.form.as_known() {
                            Some(
                                f @ (ConnectForm::CONNECT_FORM_ANY_OF
                                | ConnectForm::CONNECT_FORM_ALL_OF),
                            ) => f,
                            _ => {
                                return Err(InterfaceError::Malformed(format!(
                                    "whole_forward requirement on port `{}` has resolved connect \
                                     with invalid form",
                                    req.port
                                )));
                            }
                        };
                        if connect.site_keys.is_empty() {
                            return Err(InterfaceError::Malformed(format!(
                                "whole_forward requirement on port `{}` has resolved connect with \
                                 no site_keys",
                                req.port
                            )));
                        }
                        let mut seen_resolved = HashSet::new();
                        for key in &connect.site_keys {
                            if !sites.all.contains(key.as_str()) {
                                return Err(InterfaceError::Malformed(format!(
                                    "whole_forward requirement on port `{}` resolved connect \
                                     references unknown site `{key}`",
                                    req.port
                                )));
                            }
                            if !seen_resolved.insert(key.as_str()) {
                                return Err(InterfaceError::Malformed(format!(
                                    "whole_forward requirement on port `{}` resolved connect \
                                     lists duplicate site `{key}`",
                                    req.port
                                )));
                            }
                            if sites.optional.contains(key.as_str()) {
                                return Err(InterfaceError::Malformed(format!(
                                    "whole_forward requirement on port `{}` resolved connect \
                                     references optional site `{key}`",
                                    req.port
                                )));
                            }
                            policy.covered_sites.insert(key.as_str());
                        }
                        match form {
                            ConnectForm::CONNECT_FORM_ALL_OF => {
                                for key in &connect.site_keys {
                                    policy.choices.push(BTreeSet::from([key.as_str()]));
                                }
                            }
                            ConnectForm::CONNECT_FORM_ANY_OF => {
                                policy.choices.push(
                                    connect
                                        .site_keys
                                        .iter()
                                        .map(String::as_str)
                                        .collect::<BTreeSet<&str>>(),
                                );
                            }
                            ConnectForm::CONNECT_FORM_UNSPECIFIED => unreachable!(),
                        }
                    }
                }
            }
            None => {
                return Err(InterfaceError::Malformed(format!(
                    "requirement on port `{}` has no kind set",
                    req.port
                )));
            }
        }
    }

    for port in &iface.ports {
        let sites = &port_sites[port.name.as_str()];
        let policy = port_policies.get(port.name.as_str());
        if let Some(policy) = policy {
            if policy.has_whole_forward && policy.has_connect {
                return Err(InterfaceError::Malformed(format!(
                    "port `{}` mixes whole_forward and explicit connect requirements",
                    port.name
                )));
            }
            for i in 0..policy.choices.len() {
                for j in (i + 1)..policy.choices.len() {
                    let a = &policy.choices[i];
                    let b = &policy.choices[j];
                    if a.is_subset(b) || b.is_subset(a) {
                        let fmt_choice = |s: &BTreeSet<&str>| -> String {
                            s.iter().copied().collect::<Vec<_>>().join(", ")
                        };
                        return Err(InterfaceError::Malformed(format!(
                            "port `{}` has redundant connect choices [{}] and [{}]",
                            port.name,
                            fmt_choice(a),
                            fmt_choice(b)
                        )));
                    }
                }
            }
        }
        if !identity.unchecked && sites.site_count > 1 {
            let has_whole_forward = policy.is_some_and(|p| p.has_whole_forward);
            let has_resolved_wf = policy.is_some_and(|p| p.has_resolved_whole_forward);
            if !has_whole_forward || has_resolved_wf {
                let Some(policy) = policy.filter(|p| p.has_connect || p.has_resolved_whole_forward)
                else {
                    return Err(InterfaceError::Malformed(format!(
                        "multi-site port `{}` requires at least one connect requirement",
                        port.name
                    )));
                };
                let mut uncovered: Vec<&str> = sites
                    .active
                    .iter()
                    .copied()
                    .filter(|k| !policy.covered_sites.contains(k))
                    .collect();
                uncovered.sort_unstable();
                if !uncovered.is_empty() {
                    return Err(InterfaceError::Malformed(format!(
                        "multi-site port `{}` leaves active site(s) uncovered by connect \
                         requirements: {}",
                        port.name,
                        uncovered.join(", ")
                    )));
                }
            }
        }
    }

    Ok(())
}

fn validate_site(
    port_name: &str,
    site: &Site,
    outline: Rect,
    checked: bool,
) -> Result<Region, InterfaceError> {
    if site.layer.is_empty() {
        return Err(InterfaceError::Malformed(format!(
            "site `{}` on port `{port_name}` has empty layer",
            site.key
        )));
    }
    let proto_region = site.region.as_option().ok_or_else(|| {
        InterfaceError::Malformed(format!(
            "site `{}` on port `{port_name}` has no region",
            site.key
        ))
    })?;
    let region =
        Region::from_proto_normalized(proto_region).map_err(|error| InterfaceError::Region {
            port: port_name.to_string(),
            site_key: site.key.clone(),
            error,
        })?;
    if region.is_empty() {
        return Err(InterfaceError::Malformed(format!(
            "site `{}` on port `{port_name}` has an empty region",
            site.key
        )));
    }
    if checked && !region.is_connected() {
        return Err(InterfaceError::Malformed(format!(
            "site `{}` on port `{port_name}` region is disconnected",
            site.key
        )));
    }
    if checked
        && let Some(bounds) = region.bounds()
        && (bounds.x0 < outline.x0
            || bounds.x1 > outline.x1
            || bounds.y0 < outline.y0
            || bounds.y1 > outline.y1)
    {
        return Err(InterfaceError::Malformed(format!(
            "site `{}` on port `{port_name}` region bounds {bounds} extend outside cell outline \
             {outline}",
            site.key
        )));
    }
    let straight_orientation = match site.straight_orientation.as_known() {
        Some(Axis::AXIS_UNSPECIFIED) => None,
        Some(axis @ (Axis::AXIS_HORIZONTAL | Axis::AXIS_VERTICAL)) => Some(axis),
        None => {
            return Err(InterfaceError::Malformed(format!(
                "site `{}` on port `{port_name}` has unknown straight_orientation ({})",
                site.key,
                site.straight_orientation.to_i32()
            )));
        }
    };
    if let Some(axis) = straight_orientation
        && !region.is_rectangle()
    {
        return Err(InterfaceError::Malformed(format!(
            "site `{}` on port `{port_name}` declares straight_orientation ({axis:?}) on a \
             non-rectangular region",
            site.key
        )));
    }
    let mut seen_origins: HashSet<(&str, &str, &str)> = HashSet::new();
    for origin in &site.origins {
        if origin.instance.is_empty() || origin.port.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "site `{}` on port `{port_name}` has an origin missing instance or port",
                site.key
            )));
        }
        if !seen_origins.insert((
            origin.instance.as_str(),
            origin.port.as_str(),
            origin.site_key.as_str(),
        )) {
            return Err(InterfaceError::Malformed(format!(
                "site `{}` on port `{port_name}` lists duplicate origin `{}.{}` site `{}`",
                site.key, origin.instance, origin.port, origin.site_key
            )));
        }
    }
    if let Some(designated) = site.designated.as_option() {
        let designated_axis =
            validate_designated(port_name, &site.key, designated, &region, outline)?;
        if let Some(axis) = straight_orientation
            && axis != designated_axis
        {
            return Err(InterfaceError::Malformed(format!(
                "site `{}` on port `{port_name}` straight_orientation ({axis:?}) contradicts \
                 designated conductor orientation ({designated_axis:?})",
                site.key
            )));
        }
    }
    Ok(region)
}

fn validate_designated(
    port_name: &str,
    site_key: &str,
    designated: &DesignatedConductor,
    region: &Region,
    outline: Rect,
) -> Result<Axis, InterfaceError> {
    let orientation = known_axis(designated.orientation).ok_or_else(|| {
        InterfaceError::Malformed(format!(
            "designated conductor on port `{port_name}` site `{site_key}` has unspecified or \
             unknown orientation"
        ))
    })?;
    if designated.x0 >= designated.x1 || designated.y0 >= designated.y1 {
        return Err(InterfaceError::Malformed(format!(
            "designated conductor on port `{port_name}` site `{site_key}` has empty bounds"
        )));
    }
    let strip = Rect::new(designated.x0, designated.y0, designated.x1, designated.y1);
    if !region.contains_rect(&strip) {
        return Err(InterfaceError::Malformed(format!(
            "designated conductor {strip} on port `{port_name}` site `{site_key}` is not \
             contained in the site's region"
        )));
    }
    let maximal = region.maximal_strip(orientation, &strip);
    if maximal != Some(strip) {
        return Err(InterfaceError::Malformed(format!(
            "designated conductor {strip} on port `{port_name}` site `{site_key}` is not the \
             maximal continuous full-width strip in the site's region (maximal is {maximal:?})"
        )));
    }
    if designated.mating_ends.len() > 2 {
        return Err(InterfaceError::Malformed(format!(
            "designated conductor on port `{port_name}` site `{site_key}` has more than 2 mating \
             ends"
        )));
    }
    let mut sides = HashSet::new();
    for end in &designated.mating_ends {
        let side = known_edge(end.side).ok_or_else(|| {
            InterfaceError::Malformed(format!(
                "designated conductor on port `{port_name}` site `{site_key}` has invalid mating \
                 end side"
            ))
        })?;
        let compatible = match orientation {
            Axis::AXIS_HORIZONTAL => matches!(side, port::Edge::LEFT | port::Edge::RIGHT),
            Axis::AXIS_VERTICAL => matches!(side, port::Edge::TOP | port::Edge::BOTTOM),
            Axis::AXIS_UNSPECIFIED => false,
        };
        if !compatible {
            return Err(InterfaceError::Malformed(format!(
                "designated conductor mating end side does not match orientation on port \
                 `{port_name}` site `{site_key}`"
            )));
        }
        let reaches_outline = match side {
            port::Edge::LEFT => strip.x0 == outline.x0,
            port::Edge::RIGHT => strip.x1 == outline.x1,
            port::Edge::BOTTOM => strip.y0 == outline.y0,
            port::Edge::TOP => strip.y1 == outline.y1,
            _ => false,
        };
        if !reaches_outline {
            return Err(InterfaceError::Malformed(format!(
                "designated conductor {strip} on port `{port_name}` site `{site_key}` offers \
                 mating end {side:?} that does not reach cell outline {outline}"
            )));
        }
        if !sides.insert(side as i32) {
            return Err(InterfaceError::Malformed(format!(
                "duplicate mating end side on port `{port_name}` site `{site_key}`"
            )));
        }
    }
    if designated.mating_ends.iter().any(|end| end.continuable) {
        let (across, depth) = match orientation {
            Axis::AXIS_HORIZONTAL => (
                i128::from(strip.y1) - i128::from(strip.y0),
                i128::from(strip.x1) - i128::from(strip.x0),
            ),
            Axis::AXIS_VERTICAL => (
                i128::from(strip.x1) - i128::from(strip.x0),
                i128::from(strip.y1) - i128::from(strip.y0),
            ),
            Axis::AXIS_UNSPECIFIED => unreachable!(),
        };
        if 2 * depth < across {
            return Err(InterfaceError::Malformed(format!(
                "continuable designated conductor {strip} on port `{port_name}` site `{site_key}` \
                 has depth {depth} nm, less than half its width ({across} nm)"
            )));
        }
    }
    Ok(orientation)
}

fn known_edge(value: EnumValue<port::Edge>) -> Option<port::Edge> {
    match value.as_known() {
        Some(
            edge @ (port::Edge::TOP | port::Edge::BOTTOM | port::Edge::LEFT | port::Edge::RIGHT),
        ) => Some(edge),
        _ => None,
    }
}
