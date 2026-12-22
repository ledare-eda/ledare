// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The authored ports' sites (`assemble_site`): the metal that each access leaf
//! gives (`collect_leaf`), and its union on one layer, connected, with the
//! straight conductor's way and the designated strip that it keeps.

use std::collections::BTreeMap;

use buffa::{EnumValue, MessageField};
use expansion_rust_proto::ledare::stick::{AuthoredAccessLeaf, AuthoredSite, authored_access_leaf};
use geometry::Rect;
use graph_rust_proto::ledare::routing::node;
use physical_interface::Region;
use physical_interface_rust_proto::ledare::{Axis, DesignatedConductor, Site, SiteOrigin};

use super::context::EvalContext;
use super::{is_horizontal, rect_of};

impl EvalContext<'_> {
    /// Returns the drawn rectangle contributed by `seg_name` to `assembly`
    /// (whether contributed directly via `LeafIdentity::Segments` or as a
    /// tap-rail continuation inside `LeafIdentity::Rail`), or `None` if
    /// `seg_name` does not contribute to this site.
    pub(super) fn segment_contribution_rect(
        &self,
        assembly: &SiteAssembly,
        seg_name: &str,
    ) -> Option<Rect> {
        for c in &assembly.contribs {
            match &c.identity {
                LeafIdentity::Segments {
                    expanded_segments,
                    rect_by_segment,
                } if expanded_segments.iter().any(|s| s == seg_name) => {
                    return rect_by_segment
                        .get(seg_name)
                        .copied()
                        .or_else(|| Rect::bounding(c.rects.iter().copied()));
                }
                LeafIdentity::Rail {
                    extra_segments,
                    rect_by_segment,
                    ..
                } if extra_segments.iter().any(|s| s == seg_name) => {
                    return rect_by_segment
                        .get(seg_name)
                        .copied()
                        .or_else(|| Rect::bounding(c.rects.iter().copied()));
                }
                _ => {}
            }
        }
        None
    }

    pub(super) fn assemble_site(
        &self,
        port_name: &str,
        site: &AuthoredSite,
    ) -> Result<SiteAssembly, String> {
        let site_desc = if site.key.is_empty() {
            format!("port `{port_name}`")
        } else {
            format!("port `{port_name}` site {:?}", site.key)
        };
        if site.leaves.is_empty() {
            return Err(format!("{site_desc}: has no contributing access leaves"));
        }

        let mut contribs: Vec<LeafContribData> = Vec::with_capacity(site.leaves.len());
        for leaf in &site.leaves {
            let label = if leaf.label.is_empty() {
                "access leaf".to_string()
            } else {
                leaf.label.clone()
            };
            let contrib = self.collect_leaf(port_name, &site_desc, &label, leaf)?;
            contribs.push(contrib);
        }

        // 1. Require every contribution to be on ONE layer.
        let layer = contribs[0].layer.clone();
        for c in &contribs[1..] {
            if c.layer != layer {
                return Err(format!(
                    "{site_desc}: access contributions mix layers {:?} ({}) and {:?} ({}): one \
                     site must lie on a single metal layer",
                    layer, contribs[0].label, c.layer, c.label
                ));
            }
        }

        // 2. Form exact canonical union of all rects and verify non-empty + single edge-connected component.
        let mut all_rects: Vec<Rect> = Vec::new();
        for c in &contribs {
            all_rects.extend(c.rects.iter().copied());
        }
        let region = Region::from_rects(all_rects.iter().copied())
            .map_err(|e| format!("{site_desc}: invalid or empty site metal: {e}"))?;
        if region.is_empty() {
            return Err(format!("{site_desc}: site metal region is empty"));
        }
        if !region.is_connected() {
            let components = region.connected_components();
            let comp_descs: Vec<String> = components
                .iter()
                .enumerate()
                .map(|(idx, comp)| {
                    let leaves_in_comp: Vec<&str> = contribs
                        .iter()
                        .filter(|c| {
                            c.rects.iter().any(|r| {
                                Region::from_rects([*r])
                                    .ok()
                                    .is_some_and(|rr| comp.overlaps_interior(&rr))
                            })
                        })
                        .map(|c| c.label.as_str())
                        .collect();
                    let bounds_str = comp
                        .bounds()
                        .map(|b| format!("({}, {})-({}, {}) nm", b.x0, b.y0, b.x1, b.y1))
                        .unwrap_or_else(|| "empty".to_string());
                    format!(
                        "component {} [{bounds_str}] from [{}]",
                        idx + 1,
                        leaves_in_comp.join(", ")
                    )
                })
                .collect();
            return Err(format!(
                "{site_desc}: selected metal on layer {layer:?} is disconnected into {} \
                 edge-connected components (corner-only touch does not connect): {}",
                components.len(),
                comp_descs.join("; ")
            ));
        }

        // 3. Determine preserved straight-conductor orientation.
        let straight_orientation = compute_straight_orientation(&region, &contribs);

        // 4. Collect deterministic deduplicated checked direct-child origins.
        let mut origins: Vec<SiteOrigin> = Vec::new();
        for c in &contribs {
            for orig in &c.origins {
                if !origins.iter().any(|o| {
                    o.instance == orig.instance
                        && o.port == orig.port
                        && o.site_key == orig.site_key
                }) {
                    origins.push(orig.clone());
                }
            }
        }
        origins.sort_by(|a, b| {
            (&a.instance, &a.port, &a.site_key).cmp(&(&b.instance, &b.port, &b.site_key))
        });

        // 5. Preserve transformed designated conductor strip (without mating ends)
        //    when the site copies a single checked child/subcell site carrying one.
        let intact_forward_designated = if contribs.len() == 1
            && matches!(contribs[0].identity, LeafIdentity::ChildSite { .. })
            && let Some((d_axis, d_rect)) = contribs[0].designated
            && region.contains_rect(&d_rect)
        {
            Some((d_axis, d_rect))
        } else {
            None
        };
        let designated = if let Some((d_axis, d_rect)) = intact_forward_designated {
            MessageField::some(DesignatedConductor {
                x0: d_rect.x0,
                y0: d_rect.y0,
                x1: d_rect.x1,
                y1: d_rect.y1,
                orientation: EnumValue::from(d_axis),
                mating_ends: Vec::new(),
                ..Default::default()
            })
        } else {
            MessageField::none()
        };

        let emitted = Site {
            key: site.key.clone(),
            layer,
            region: MessageField::some(region.to_proto()),
            straight_orientation: EnumValue::from(straight_orientation),
            optional_site: site.optional_site,
            origins,
            designated,
            ..Default::default()
        };
        Ok(SiteAssembly {
            site: emitted,
            region,
            contribs,
            intact_forward_designated,
        })
    }

    fn collect_leaf(
        &self,
        port_name: &str,
        site_desc: &str,
        label: &str,
        leaf: &AuthoredAccessLeaf,
    ) -> Result<LeafContribData, String> {
        match &leaf.kind {
            Some(authored_access_leaf::Kind::Segments(segs)) => {
                if segs.segments.is_empty() {
                    return Err(format!("{site_desc} ({label}): has no segments"));
                }
                let mut layer = String::new();
                let mut rects = Vec::new();
                let mut orient = segs
                    .straight_orientation
                    .as_known()
                    .unwrap_or(Axis::AXIS_UNSPECIFIED);
                let mut per_input_rect = BTreeMap::new();
                for seg_name in &segs.segments {
                    let (seg_layer, seg_net, seg_rects) =
                        self.segment_shapes(seg_name, segs.expand_whole_run, Some(port_name))?;
                    if !seg_net.is_empty() && seg_net != port_name {
                        return Err(format!(
                            "{site_desc} ({label}): segment `{seg_name}` is on net {seg_net:?}, \
                             not declared port {port_name:?}"
                        ));
                    }
                    if layer.is_empty() {
                        layer = seg_layer;
                    } else if layer != seg_layer {
                        return Err(format!(
                            "{site_desc} ({label}): segments mix layers {layer:?} and {seg_layer:?}"
                        ));
                    }
                    if let Some(seg) = self.segments.get(seg_name.as_str()).copied() {
                        let s_axis = if is_horizontal(seg) {
                            Axis::AXIS_HORIZONTAL
                        } else {
                            Axis::AXIS_VERTICAL
                        };
                        if segs.segments.len() > 1
                            && orient != Axis::AXIS_UNSPECIFIED
                            && orient != s_axis
                        {
                            orient = Axis::AXIS_UNSPECIFIED;
                        }
                    }
                    if let Some(r) = Rect::bounding(seg_rects.iter().copied()) {
                        per_input_rect.insert(seg_name.clone(), r);
                    }
                    rects.extend(seg_rects);
                }
                let expanded_segments = self.expand_authored_segments(segs);
                let mut rect_by_segment = BTreeMap::new();
                if segs.segments.len() == 1 && !segs.expand_whole_run {
                    if let Some(r) = Rect::bounding(rects.iter().copied()) {
                        rect_by_segment.insert(segs.segments[0].clone(), r);
                    }
                } else {
                    let fallback = Rect::bounding(rects.iter().copied());
                    for s in &expanded_segments {
                        let seg_rect = self
                            .segment_shapes(s, false, None)
                            .ok()
                            .and_then(|(_, _, rs)| Rect::bounding(rs))
                            .or_else(|| per_input_rect.get(s).copied())
                            .or(fallback);
                        if let Some(r) = seg_rect {
                            rect_by_segment.insert(s.clone(), r);
                        }
                    }
                }
                Ok(LeafContribData {
                    label: label.to_string(),
                    layer,
                    rects,
                    orientation: orient,
                    origins: Vec::new(),
                    designated: None,
                    identity: LeafIdentity::Segments {
                        expanded_segments,
                        rect_by_segment,
                    },
                })
            }
            Some(authored_access_leaf::Kind::Rail(rail)) => {
                let row = self
                    .row_by_name
                    .get(rail.row.as_str())
                    .copied()
                    .ok_or_else(|| {
                        format!("{site_desc} ({label}): placed row `{}` not found", rail.row)
                    })?;
                let rc = row.rail.as_option().ok_or_else(|| {
                    format!("{site_desc} ({label}): row `{}` has no tap rail", rail.row)
                })?;
                let shape = rc.shape.as_option().ok_or_else(|| {
                    format!("{site_desc} ({label}): rail `{}` has no shape", rail.row)
                })?;
                if shape.net != port_name {
                    return Err(format!(
                        "{site_desc} ({label}): rail `{}` carries net {:?}, not declared port \
                         {port_name:?}",
                        rail.row, shape.net
                    ));
                }
                let rail_rect = rect_of(shape.rect.as_option()).ok_or_else(|| {
                    format!(
                        "{site_desc} ({label}): rail `{}` has no rectangle",
                        rail.row
                    )
                })?;
                let mut rects = vec![rail_rect];
                let exact_extra = self.expand_segment_names(&rail.extra_segments, false);
                let mut rect_by_segment = BTreeMap::new();
                for seg_name in &exact_extra {
                    let (seg_layer, seg_net, seg_rects) =
                        self.segment_shapes(seg_name, false, None)?;
                    if !seg_net.is_empty() && seg_net != port_name {
                        return Err(format!(
                            "{site_desc} ({label}): rail continuation `{seg_name}` carries net \
                             {seg_net:?}, not {port_name:?}"
                        ));
                    }
                    if seg_layer != shape.layer {
                        return Err(format!(
                            "{site_desc} ({label}): rail continuation `{seg_name}` is on layer \
                             {seg_layer:?}, not rail layer {:?}",
                            shape.layer
                        ));
                    }
                    if let Some(r) = Rect::bounding(seg_rects.iter().copied()) {
                        rect_by_segment.insert(seg_name.clone(), r);
                    }
                    rects.extend(seg_rects);
                }
                Ok(LeafContribData {
                    label: label.to_string(),
                    layer: shape.layer.clone(),
                    rects,
                    orientation: Axis::AXIS_HORIZONTAL,
                    origins: Vec::new(),
                    designated: None,
                    identity: LeafIdentity::Rail {
                        row: rail.row.clone(),
                        rail_rect,
                        extra_segments: exact_extra,
                        rect_by_segment,
                    },
                })
            }
            Some(authored_access_leaf::Kind::ChildSite(cs)) => {
                let (row, contact) =
                    self.contacts
                        .get(cs.contact.as_str())
                        .copied()
                        .ok_or_else(|| {
                            format!(
                                "{site_desc} ({label}): placed contact `{}` not found",
                                cs.contact
                            )
                        })?;
                let shape = contact.shape.as_option().ok_or_else(|| {
                    format!(
                        "{site_desc} ({label}): contact `{}` has no shape",
                        cs.contact
                    )
                })?;
                if shape.net != port_name {
                    return Err(format!(
                        "{site_desc} ({label}): child site `{}.{}` connects to net {:?}, not \
                         declared port {port_name:?}",
                        cs.instance, cs.child_port, shape.net
                    ));
                }
                let (rects, is_rectangle, bounds) = if contact.checked_site {
                    let proto_reg = contact.site_region.as_option().ok_or_else(|| {
                        format!(
                            "{site_desc} ({label}): checked child contact `{}` is missing \
                             canonical site_region",
                            cs.contact
                        )
                    })?;
                    let reg = Region::from_proto_normalized(proto_reg).map_err(|e| {
                        format!(
                            "{site_desc} ({label}): invalid site region on `{}`: {e}",
                            cs.contact
                        )
                    })?;
                    let b = reg.bounds().ok_or_else(|| {
                        format!(
                            "{site_desc} ({label}): empty site region on `{}`",
                            cs.contact
                        )
                    })?;
                    (reg.rects().to_vec(), reg.is_rectangle(), b)
                } else {
                    let r = rect_of(shape.rect.as_option()).ok_or_else(|| {
                        format!(
                            "{site_desc} ({label}): contact `{}` has no rect",
                            cs.contact
                        )
                    })?;
                    (vec![r], true, r)
                };
                let orientation = contact
                    .site_orientation
                    .as_known()
                    .unwrap_or(Axis::AXIS_UNSPECIFIED);
                let is_subcell = self
                    .is_subcell
                    .get(&(row.name.as_str(), cs.instance.as_str()))
                    .copied()
                    .unwrap_or(false);
                let origins = if !contact.site_origins.is_empty() {
                    contact.site_origins.clone()
                } else if contact.checked_site && !is_subcell {
                    vec![SiteOrigin {
                        instance: cs.instance.clone(),
                        port: cs.child_port.clone(),
                        site_key: contact.site_key.clone(),
                        ..Default::default()
                    }]
                } else {
                    Vec::new()
                };
                let designated = if contact.checked_site
                    && let Some(dr) = rect_of(contact.site_designated_rect.as_option())
                {
                    let d_axis = contact
                        .site_designated_orientation
                        .as_known()
                        .filter(|&a| a != Axis::AXIS_UNSPECIFIED)
                        .unwrap_or(orientation);
                    (d_axis != Axis::AXIS_UNSPECIFIED).then_some((d_axis, dr))
                } else {
                    None
                };
                let instance = if cs.instance.is_empty() {
                    contact.device.clone()
                } else {
                    cs.instance.clone()
                };
                Ok(LeafContribData {
                    label: label.to_string(),
                    layer: shape.layer.clone(),
                    rects,
                    orientation,
                    origins,
                    designated,
                    identity: LeafIdentity::ChildSite {
                        contact: cs.contact.clone(),
                        instance,
                        designated,
                        orientation,
                        is_rectangle,
                        bounds,
                    },
                })
            }
            Some(authored_access_leaf::Kind::PinNode(node_name)) => {
                if let Some(shape) =
                    self.export_pins
                        .get(&(port_name.to_string(), node_name.clone(), false))
                {
                    let r = rect_of(shape.rect.as_option()).ok_or_else(|| {
                        format!("{site_desc} ({label}): pin node `{node_name}` has no rect")
                    })?;
                    return Ok(LeafContribData {
                        label: label.to_string(),
                        layer: shape.layer.clone(),
                        rects: vec![r],
                        orientation: Axis::AXIS_UNSPECIFIED,
                        origins: Vec::new(),
                        designated: None,
                        identity: LeafIdentity::PinNode {
                            node: node_name.clone(),
                        },
                    });
                }
                let source = match self
                    .nodes
                    .get(node_name.as_str())
                    .and_then(|n| n.kind.as_ref())
                {
                    Some(node::Kind::Pin(p)) => p.source.as_str(),
                    _ => node_name.as_str(),
                };
                let shape = self.pins_by_name.get(source).copied().ok_or_else(|| {
                    format!("{site_desc} ({label}): pin node `{node_name}` not found")
                })?;
                if shape.net != port_name {
                    return Err(format!(
                        "{site_desc} ({label}): pin `{source}` carries net {:?}, not {port_name:?}",
                        shape.net
                    ));
                }
                let r = rect_of(shape.rect.as_option())
                    .ok_or_else(|| format!("{site_desc} ({label}): pin `{source}` has no rect"))?;
                Ok(LeafContribData {
                    label: label.to_string(),
                    layer: shape.layer.clone(),
                    rects: vec![r],
                    orientation: Axis::AXIS_UNSPECIFIED,
                    origins: Vec::new(),
                    designated: None,
                    identity: LeafIdentity::PinNode {
                        node: node_name.clone(),
                    },
                })
            }
            None => Err(format!("{site_desc} ({label}): missing leaf kind")),
        }
    }
}

pub(super) enum LeafIdentity {
    Segments {
        expanded_segments: Vec<String>,
        rect_by_segment: BTreeMap<String, Rect>,
    },
    Rail {
        row: String,
        rail_rect: Rect,
        extra_segments: Vec<String>,
        rect_by_segment: BTreeMap<String, Rect>,
    },
    ChildSite {
        contact: String,
        instance: String,
        designated: Option<(Axis, Rect)>,
        orientation: Axis,
        is_rectangle: bool,
        bounds: Rect,
    },
    PinNode {
        #[allow(dead_code)]
        node: String,
    },
}

pub(super) struct SiteAssembly {
    pub(super) site: Site,
    pub(super) region: Region,
    pub(super) contribs: Vec<LeafContribData>,
    pub(super) intact_forward_designated: Option<(Axis, Rect)>,
}

pub(super) struct LeafContribData {
    label: String,
    layer: String,
    pub(super) rects: Vec<Rect>,
    pub(super) orientation: Axis,
    origins: Vec<SiteOrigin>,
    designated: Option<(Axis, Rect)>,
    pub(super) identity: LeafIdentity,
}

fn compute_straight_orientation(region: &Region, contribs: &[LeafContribData]) -> Axis {
    if !region.is_rectangle() {
        return Axis::AXIS_UNSPECIFIED;
    }
    let Some(bounds) = region.bounds() else {
        return Axis::AXIS_UNSPECIFIED;
    };
    let mut shared: Option<Axis> = None;
    for c in contribs {
        if c.orientation == Axis::AXIS_UNSPECIFIED {
            return Axis::AXIS_UNSPECIFIED;
        }
        match shared {
            None => shared = Some(c.orientation),
            Some(prev) if prev != c.orientation => return Axis::AXIS_UNSPECIFIED,
            Some(_) => {}
        }
    }
    let Some(axis) = shared else {
        return Axis::AXIS_UNSPECIFIED;
    };
    // Verify every contributing rect shares the full transverse extent of the
    // rectangular region (collinear straight strip with no transverse step).
    let collinear = contribs.iter().flat_map(|c| &c.rects).all(|r| match axis {
        Axis::AXIS_HORIZONTAL => r.y0 == bounds.y0 && r.y1 == bounds.y1,
        Axis::AXIS_VERTICAL => r.x0 == bounds.x0 && r.x1 == bounds.x1,
        Axis::AXIS_UNSPECIFIED => false,
    });
    if collinear {
        axis
    } else {
        Axis::AXIS_UNSPECIFIED
    }
}
