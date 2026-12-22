// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The strips that `continuable(...)` and `reaches(...)` offer to a neighbour
//! (`resolve_offer_seed`), each along one straight conductor of its site.

use circuit_rust_proto::ledare::port;
use expansion_rust_proto::ledare::stick::{AuthoredAccessLeaf, authored_access_leaf};
use geometry::Rect;
use physical_interface::Region;
use physical_interface_rust_proto::ledare::Axis;

use super::context::EvalContext;
use super::sites::{LeafIdentity, SiteAssembly};
use super::{edge_axis, edge_word, is_horizontal};

impl EvalContext<'_> {
    /// Resolves an explicit `along = ...` source against the leaves that
    /// actually contributed to `assembly`, returning its straight `(axis,
    /// seed_rect)`. Shared across `continuable(...)` and `reaches(...)`
    /// offers so whole rails, rail extensions, straight segments/runs, and
    /// placed child sites resolve uniformly.
    fn resolve_along_contribution<'b>(
        &self,
        offer_kind: &str,
        port_name: &str,
        site_desc: &str,
        along: &'b AuthoredAccessLeaf,
        assembly: &SiteAssembly,
        to_axis: Option<Axis>,
    ) -> Result<(Axis, Rect, &'b str), String> {
        let along_label = if along.label.is_empty() {
            "along source"
        } else {
            along.label.as_str()
        };
        let validate_collinear = |axis: Axis, matched_rects: &[Rect]| -> Result<Rect, String> {
            let seed_bounds = Rect::bounding(matched_rects.iter().copied()).ok_or_else(|| {
                format!(
                    "{offer_kind} on {site_desc}: `along = {along_label}` has empty contribution"
                )
            })?;
            // Require the selected source's own contribution to this site to be one
            // continuous full-width straight rectangle with no gap, bend, or step
            // (never bridged across a gap by another source in the site).
            let all_collinear = matched_rects.iter().all(|r| match axis {
                Axis::AXIS_HORIZONTAL => r.y0 == seed_bounds.y0 && r.y1 == seed_bounds.y1,
                Axis::AXIS_VERTICAL => r.x0 == seed_bounds.x0 && r.x1 == seed_bounds.x1,
                Axis::AXIS_UNSPECIFIED => false,
            });
            let single = Region::from_rects(matched_rects.iter().copied())
                .ok()
                .and_then(|r| r.single_rect());
            if !all_collinear || single != Some(seed_bounds) {
                return Err(format!(
                    "{offer_kind} on {site_desc}: `along = {along_label}` contributes disjoint, \
                     bent, or offset pieces to {site_desc}: select a single straight piece"
                ));
            }
            Ok(seed_bounds)
        };

        match &along.kind {
            Some(authored_access_leaf::Kind::Segments(segs)) => {
                let want = self.expand_authored_segments(segs);
                if want.is_empty() {
                    return Err(format!(
                        "{offer_kind} on {site_desc}: `along = {along_label}` has no segments"
                    ));
                }
                // Verify net & layer of `along`'s segments.
                for seg_name in &want {
                    if let Ok((seg_layer, seg_net, _)) =
                        self.segment_shapes(seg_name, segs.expand_whole_run, Some(port_name))
                    {
                        if !seg_net.is_empty() && seg_net != port_name {
                            return Err(format!(
                                "{offer_kind} on {site_desc}: `along = {along_label}` segment \
                                 `{seg_name}` is on net {seg_net:?}, not port {port_name:?}"
                            ));
                        }
                        if seg_layer != assembly.site.layer {
                            return Err(format!(
                                "{offer_kind} on {site_desc}: `along = {along_label}` segment \
                                 `{seg_name}` is on layer {seg_layer:?}, not site layer {:?}",
                                assembly.site.layer
                            ));
                        }
                    }
                }
                // Intersect `want` with segments that actually contribute to THIS site.
                let mut matched_rects: Vec<Rect> = Vec::new();
                let mut matched_axis: Option<Axis> = None;
                let fallback_axis = segs
                    .straight_orientation
                    .as_known()
                    .unwrap_or(Axis::AXIS_UNSPECIFIED);
                for seg_name in &want {
                    let Some(r) = self.segment_contribution_rect(assembly, seg_name) else {
                        continue;
                    };
                    let seg_axis = self
                        .segments
                        .get(seg_name.as_str())
                        .map(|s| {
                            if is_horizontal(s) {
                                Axis::AXIS_HORIZONTAL
                            } else {
                                Axis::AXIS_VERTICAL
                            }
                        })
                        .unwrap_or(fallback_axis);
                    if seg_axis == Axis::AXIS_UNSPECIFIED {
                        return Err(format!(
                            "{offer_kind} on {site_desc}: `along = {along_label}` segment \
                             `{seg_name}` has no straight orientation"
                        ));
                    }
                    match matched_axis {
                        None => matched_axis = Some(seg_axis),
                        Some(prev) if prev != seg_axis => {
                            return Err(format!(
                                "{offer_kind} on {site_desc}: `along = {along_label}` is bent \
                                 (mixes horizontal and vertical segments)"
                            ));
                        }
                        Some(_) => {}
                    }
                    matched_rects.push(r);
                }
                if matched_rects.is_empty() {
                    return Err(format!(
                        "{offer_kind} on {site_desc}: `along = {along_label}` does not \
                         contribute to {site_desc} on layer {:?}",
                        assembly.site.layer
                    ));
                }
                let axis = matched_axis.expect("non-empty matched segments");
                let seed_bounds = validate_collinear(axis, &matched_rects)?;
                Ok((axis, seed_bounds, along_label))
            }
            Some(authored_access_leaf::Kind::Rail(along_rail)) => {
                let mut rail_contact_name: Option<&str> = None;
                if let Some(row) = self.row_by_name.get(along_rail.row.as_str()).copied()
                    && let Some(rc) = row.rail.as_option()
                {
                    rail_contact_name = Some(rc.name.as_str());
                    if let Some(shape) = rc.shape.as_option() {
                        if !shape.net.is_empty() && shape.net != port_name {
                            return Err(format!(
                                "{offer_kind} on {site_desc}: `along = {along_label}` (rail \
                                 `{}`) is on net {:?}, not port {port_name:?}",
                                along_rail.row, shape.net
                            ));
                        }
                        if !shape.layer.is_empty() && shape.layer != assembly.site.layer {
                            return Err(format!(
                                "{offer_kind} on {site_desc}: `along = {along_label}` (rail \
                                 `{}`) is on layer {:?}, not site layer {:?}",
                                along_rail.row, shape.layer, assembly.site.layer
                            ));
                        }
                    }
                }
                // Match whole exported rail leaves, rail pin nodes, and any
                // exported portion of this rail's continuation segments (such as
                // Stick `run_at_end(rail, ...)` / `edge_part(rail, ...)` or
                // procedural extension segments).
                let mut matched_rects: Vec<Rect> = Vec::new();
                for c in &assembly.contribs {
                    match &c.identity {
                        LeafIdentity::Rail { row, rail_rect, .. } if *row == along_rail.row => {
                            matched_rects.push(*rail_rect);
                        }
                        LeafIdentity::PinNode { node }
                            if rail_contact_name == Some(self.pin_source_of(node)) =>
                        {
                            matched_rects.extend(c.rects.iter().copied());
                        }
                        _ => {}
                    }
                }
                for seg_name in self.expand_segment_names(&along_rail.extra_segments, false) {
                    if let Some(r) = self.segment_contribution_rect(assembly, &seg_name) {
                        matched_rects.push(r);
                    }
                }
                if matched_rects.is_empty() {
                    return Err(format!(
                        "{offer_kind} on {site_desc}: `along = {along_label}` (rail `{}`) does \
                         not contribute to {site_desc}",
                        along_rail.row
                    ));
                }
                let axis = Axis::AXIS_HORIZONTAL;
                let seed_bounds = validate_collinear(axis, &matched_rects)?;
                Ok((axis, seed_bounds, along_label))
            }
            Some(authored_access_leaf::Kind::ChildSite(along_cs)) => {
                // Check whether the child site exists at all to give a precise net/layer error.
                if let Some((_, contact)) = self.contacts.get(along_cs.contact.as_str())
                    && let Some(shape) = contact.shape.as_option()
                {
                    if shape.net != port_name {
                        return Err(format!(
                            "{offer_kind} on {site_desc}: `along = {along_label}` is on net \
                             {:?}, not port {port_name:?}",
                            shape.net
                        ));
                    }
                    if shape.layer != assembly.site.layer {
                        return Err(format!(
                            "{offer_kind} on {site_desc}: `along = {along_label}` is on layer \
                             {:?}, not site layer {:?}",
                            shape.layer, assembly.site.layer
                        ));
                    }
                }
                for c in &assembly.contribs {
                    if let LeafIdentity::ChildSite {
                        contact,
                        designated,
                        orientation,
                        is_rectangle,
                        bounds,
                        ..
                    } = &c.identity
                        && *contact == along_cs.contact
                    {
                        let (axis, seed_rect) = if let Some((d_axis, d_rect)) = designated {
                            (*d_axis, *d_rect)
                        } else if *is_rectangle && *orientation != Axis::AXIS_UNSPECIFIED {
                            (*orientation, *bounds)
                        } else if *is_rectangle
                            && *orientation == Axis::AXIS_UNSPECIFIED
                            && let Some(axis) = to_axis
                        {
                            (axis, *bounds)
                        } else {
                            return Err(format!(
                                "{offer_kind} on {site_desc}: `along = {along_label}` has no \
                                 checked straight strip or straight orientation"
                            ));
                        };
                        return Ok((axis, seed_rect, along_label));
                    }
                }
                Err(format!(
                    "{offer_kind} on {site_desc}: `along = {along_label}` does not contribute to \
                     {site_desc}"
                ))
            }
            Some(authored_access_leaf::Kind::PinNode(_)) | None => Err(format!(
                "{offer_kind} on {site_desc}: `along = {along_label}` is not a straight run, \
                 straight piece, rail, or placed strip"
            )),
        }
    }

    /// Resolves `(axis, seed_rect)` for a mating or continuation offer
    /// (`reaches(...)` or `continuable(...)`) following the common strip
    /// designation rule: explicit `along`, intact forward reuse, directed
    /// straight source, or undirected rectangular edge span.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn resolve_offer_seed(
        &self,
        decl_label: &str,
        port: &str,
        site_key: &str,
        along: Option<&AuthoredAccessLeaf>,
        assembly: &SiteAssembly,
        to_edges: &[port::Edge],
        outline: Rect,
    ) -> Result<(Axis, Rect), String> {
        let site_desc = if site_key.is_empty() {
            format!("port {port:?}")
        } else {
            format!("port {port:?} site {site_key:?}")
        };
        let axis_word = |a: Axis| match a {
            Axis::AXIS_HORIZONTAL => "horizontally",
            Axis::AXIS_VERTICAL => "vertically",
            Axis::AXIS_UNSPECIFIED => "undirected",
        };
        let mut to_axis: Option<Axis> = None;
        for &edge in to_edges {
            let ea = edge_axis(edge);
            if ea == Axis::AXIS_UNSPECIFIED {
                continue;
            }
            match to_axis {
                None => to_axis = Some(ea),
                Some(prev) if prev != ea => {
                    return Err(format!(
                        "{decl_label} on {site_desc}: requested sides mix horizontal and \
                         vertical edges; one site's designated strip can only run along a single \
                         axis"
                    ));
                }
                Some(_) => {}
            }
        }
        let check_to = |axis: Axis, what: &str| -> Result<(), String> {
            for &edge in to_edges {
                if edge_axis(edge) != axis {
                    return Err(format!(
                        "{decl_label} on {site_desc}: {what} runs {}, which is perpendicular to \
                         `to = {:?}`",
                        axis_word(axis),
                        edge_word(edge)
                    ));
                }
            }
            Ok(())
        };

        if let Some(along) = along {
            let (axis, seed_rect, along_label) = self.resolve_along_contribution(
                decl_label, port, &site_desc, along, assembly, to_axis,
            )?;
            check_to(axis, &format!("`along = {along_label}`"))?;
            return Ok((axis, seed_rect));
        }

        // No `along`: reuse intact forward designation if present.
        if let Some((d_axis, d_rect)) = assembly.intact_forward_designated {
            check_to(d_axis, "intact forwarded strip")?;
            return Ok((d_axis, d_rect));
        }

        // Otherwise require a single rectangular locally assembled site.
        if !assembly.region.is_rectangle() {
            return Err(format!(
                "{decl_label} on {site_desc}: locally assembled site on layer {:?} is not a \
                 single rectangle (branched or bent); pass `along = ...` to designate the strip",
                assembly.site.layer
            ));
        }
        let rect = assembly
            .region
            .bounds()
            .ok_or_else(|| format!("{decl_label} on {site_desc}: site metal region is empty"))?;

        // Check direction evidence from contributing leaves.
        let mut directed: Option<Axis> = None;
        for c in &assembly.contribs {
            if c.orientation == Axis::AXIS_UNSPECIFIED {
                continue;
            }
            match directed {
                None => directed = Some(c.orientation),
                Some(prev) if prev != c.orientation => {
                    return Err(format!(
                        "{decl_label} on {site_desc}: contributing sources disagree on \
                         orientation ({} vs {}); pass `along = ...` to designate the strip",
                        axis_word(prev),
                        axis_word(c.orientation)
                    ));
                }
                Some(_) => {}
            }
        }
        if let Some(axis) = directed {
            let all_collinear =
                assembly
                    .contribs
                    .iter()
                    .flat_map(|c| &c.rects)
                    .all(|r| match axis {
                        Axis::AXIS_HORIZONTAL => r.y0 == rect.y0 && r.y1 == rect.y1,
                        Axis::AXIS_VERTICAL => r.x0 == rect.x0 && r.x1 == rect.x1,
                        Axis::AXIS_UNSPECIFIED => false,
                    });
            if !all_collinear {
                return Err(format!(
                    "{decl_label} on {site_desc}: contributing runs are offset or stepped across \
                     the rectangle; pass `along = ...` to designate one strip"
                ));
            }
            check_to(axis, "conductor")?;
            return Ok((axis, rect));
        }

        // Undirected rectangle: `to` fixes the normal axis; without `to`,
        // require exactly one axis spanning both opposite outline edges.
        if let Some(axis) = to_axis {
            return Ok((axis, rect));
        }
        let spans_h = rect.x0 == outline.x0 && rect.x1 == outline.x1;
        let spans_v = rect.y0 == outline.y0 && rect.y1 == outline.y1;
        match (spans_h, spans_v) {
            (true, false) => Ok((Axis::AXIS_HORIZONTAL, rect)),
            (false, true) => Ok((Axis::AXIS_VERTICAL, rect)),
            (true, true) => Err(format!(
                "{decl_label} on {site_desc}: undirected rectangular site spans both opposite \
                 horizontal and vertical outline edges; pass `to = ...` or `along = ...` with a \
                 directed source"
            )),
            (false, false) => Err(format!(
                "{decl_label} on {site_desc}: undirected rectangular site has no direction \
                 evidence and does not span either pair of opposite outline edges; pass `to = \
                 ...` or `along = ...` with a directed source"
            )),
        }
    }
}
