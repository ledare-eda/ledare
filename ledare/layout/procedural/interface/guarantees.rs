// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the returned interface guarantees, written into the authored interface:
//! the mating offers of `reaches` and `reaches_group`.

use std::collections::BTreeMap;

use buffa::MessageField;
use expansion_rust_proto::ledare::stick::{AuthoredInterface, AuthoredReaches};
use procedural_host::{Diagnostic, Place};

use super::access::{PortExportTracker, resolve_access_leaf};
use super::declared::ScriptAccessLeaf;
use super::{bound_u32, line_number};
use crate::host::Inputs;
use crate::recorder::Recorder;

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_authored_reaches(
    inputs: &Inputs,
    recorder: &mut Recorder,
    run_members: &BTreeMap<String, Vec<String>>,
    authored: &mut AuthoredInterface,
    seen_reaches: &mut BTreeMap<(String, String, String), (Place, String)>,
    port: String,
    to: Vec<String>,
    site: Option<String>,
    along: Option<ScriptAccessLeaf>,
    from_group: Option<String>,
    place: &Place,
    errors: &mut Vec<Diagnostic>,
) {
    let decl_label = match (from_group.as_deref(), site.as_deref()) {
        (Some(group), _) => format!("reaches_group({group:?}) (member {port:?})"),
        (None, Some(k)) => format!("reaches({port:?}, site = {k:?})"),
        (None, None) => format!("reaches({port:?})"),
    };
    let Some(ap) = authored.ports.iter().find(|p| p.name == port) else {
        errors.push(Diagnostic::at(
            place,
            format!("`{decl_label}` references unknown or inactive port {port:?}"),
        ));
        return;
    };
    let resolved_site = match &site {
        Some(req) => {
            if !ap.named_sites {
                errors.push(Diagnostic::at(
                    place,
                    format!(
                        "`{decl_label}` specifies `site = {req:?}`, but port {port:?} has a \
                         single unnamed site: omit `site`"
                    ),
                ));
                return;
            }
            if !ap.sites.iter().any(|s| s.key == *req) {
                let keys: Vec<String> = ap.sites.iter().map(|s| format!("{:?}", s.key)).collect();
                errors.push(Diagnostic::at(
                    place,
                    format!(
                        "`{decl_label}` references unknown site {req:?} (available sites: {})",
                        keys.join(", ")
                    ),
                ));
                return;
            }
            req.clone()
        }
        None => {
            if ap.sites.len() == 1 {
                ap.sites[0].key.clone()
            } else if ap.sites.is_empty() {
                errors.push(Diagnostic::at(
                    place,
                    format!("`{decl_label}` on port {port:?} has no active site to bind"),
                ));
                return;
            } else {
                let keys: Vec<String> = ap.sites.iter().map(|s| format!("{:?}", s.key)).collect();
                if let Some(group) = from_group.as_deref() {
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "`reaches_group({group:?})` member {port:?} has {} sites ({}): \
                             `reaches_group` requires exactly one site on each member port; \
                             declare individual `reaches({port:?}, site = ..., to = ...)` \
                             guarantees instead",
                            ap.sites.len(),
                            keys.join(", ")
                        ),
                    ));
                } else {
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "`{decl_label}` on multi-site port {port:?} requires `site = ...` \
                             (available sites: {})",
                            keys.join(", ")
                        ),
                    ));
                }
                return;
            }
        }
    };
    let label = match (from_group.as_deref(), resolved_site.is_empty()) {
        (Some(group), _) => format!("reaches_group({group:?}) (member {port:?})"),
        (None, true) => format!("reaches({port:?})"),
        (None, false) => format!("reaches({port:?}, site = {resolved_site:?})"),
    };
    let mut dup = false;
    for edge in &to {
        if let Some((first_place, first_label)) =
            seen_reaches.get(&(port.clone(), resolved_site.clone(), edge.clone()))
        {
            let site_desc = if resolved_site.is_empty() {
                String::new()
            } else {
                format!(" site {resolved_site:?}")
            };
            errors.push(Diagnostic::at(
                place,
                format!(
                    "duplicate explicit mating offer on port {port:?}{site_desc} side {edge:?}: \
                     `{label}` conflicts with earlier `{first_label}` (at line {})",
                    line_number(inputs, first_place)
                ),
            ));
            dup = true;
        } else {
            seen_reaches.insert(
                (port.clone(), resolved_site.clone(), edge.clone()),
                (place.clone(), label.clone()),
            );
        }
    }
    if dup {
        return;
    }
    let along_leaf = if let Some(leaf) = along {
        let mut noop = PortExportTracker {
            suppress_exports: true,
            ..Default::default()
        };
        let Some(resolved) = resolve_access_leaf(
            inputs,
            &port,
            &leaf,
            recorder,
            run_members,
            &mut noop,
            errors,
        ) else {
            return;
        };
        MessageField::some(resolved)
    } else {
        MessageField::none()
    };
    authored.reaches.push(AuthoredReaches {
        port,
        site_key: resolved_site,
        site_explicit: site.is_some(),
        to_edges: to,
        along: along_leaf,
        label,
        from_group: from_group.unwrap_or_default(),
        start: bound_u32(place.call.start),
        end: bound_u32(place.call.end),
        ..Default::default()
    });
}

#[cfg(test)]
#[path = "guarantees_tests.rs"]
mod tests;
