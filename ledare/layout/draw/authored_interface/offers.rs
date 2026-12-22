// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The strips that `continuable(...)` and `reaches(...)` offer to a neighbour,
//! each along one straight conductor of its site (`resolve_offer_seed`): read
//! and reconciled by site (`read_offers`), then designated in the sites and
//! guaranteed (`designate`).

use std::collections::{BTreeMap, BTreeSet};

use buffa::{EnumValue, MessageField};
use circuit_rust_proto::ledare::port;
use expansion_rust_proto::ledare::stick::{
    AuthoredAccessLeaf, AuthoredContinuable, AuthoredInterface, AuthoredReaches,
    authored_access_leaf,
};
use geometry::Rect;
use physical_interface::Region;
use physical_interface_rust_proto::ledare::{
    Axis, DesignatedConductor, Guarantee, MatingEnd, MatingOfferGuarantee, guarantee,
};

use super::context::EvalContext;
use super::sites::{LeafIdentity, PortSites, SiteAssembly};
use super::{OfferRules, edge_axis, edge_word, is_horizontal, parse_edge};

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
        let site_desc = site_desc(port, site_key);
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

/// A port's site as the offers' errors name it.
fn site_desc(port: &str, site_key: &str) -> String {
    if site_key.is_empty() {
        format!("port {port:?}")
    } else {
        format!("port {port:?} site {site_key:?}")
    }
}

/// How a strip along `axis` runs, as a conflict of designations words it.
fn axis_name(axis: Axis) -> &'static str {
    match axis {
        Axis::AXIS_HORIZONTAL => "horizontal",
        Axis::AXIS_VERTICAL => "vertical",
        Axis::AXIS_UNSPECIFIED => "unspecified",
    }
}

/// A declaration of an offer as its errors name it: its own words, its site
/// and the site's layer.
struct Declared<'a> {
    what: &'a str,
    site: &'a str,
    layer: &'a str,
}

impl std::fmt::Display for Declared<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} on {} (layer {:?})", self.what, self.site, self.layer)
    }
}

impl Declared<'_> {
    /// The strip that the declaration designates in `region`: the longest
    /// along `axis` of the full width of `seed`.
    fn strip(&self, region: &Region, axis: Axis, seed: &Rect) -> Result<Rect, String> {
        let strip = region.maximal_strip(axis, seed).ok_or_else(|| {
            format!(
                "{self}: selected strip ({}, {})-({}, {}) nm is not contained in the site's metal \
                 region",
                seed.x0, seed.y0, seed.x1, seed.y1
            )
        })?;
        if strip.x0 >= strip.x1 || strip.y0 >= strip.y1 {
            return Err(format!("{self}: designated strip has zero area"));
        }
        Ok(strip)
    }

    /// Holds `strip` to reaching the `outline` at each of `edges`, which are
    /// `offered` as the word says.
    fn reaches_edges(
        &self,
        strip: &Rect,
        edges: &[port::Edge],
        outline: &Rect,
        offered: &str,
    ) -> Result<(), String> {
        for &edge in edges {
            let (actual, expected) = match edge {
                port::Edge::LEFT => (strip.x0, outline.x0),
                port::Edge::RIGHT => (strip.x1, outline.x1),
                port::Edge::BOTTOM => (strip.y0, outline.y0),
                port::Edge::TOP => (strip.y1, outline.y1),
                port::Edge::EDGE_UNSPECIFIED => continue,
            };
            if actual != expected {
                return Err(format!(
                    "{self}: strip ({}, {})-({}, {}) nm does not reach {offered} {:?} outline \
                     edge (strip ends at {actual} nm, outline edge is {expected} nm)",
                    strip.x0,
                    strip.y0,
                    strip.x1,
                    strip.y1,
                    edge_word(edge)
                ));
            }
        }
        Ok(())
    }

    /// Holds `strip`, `across` nm wide and `depth` nm long, to what a router
    /// needs to continue it: the manufacturing grid, the layer's least width
    /// and a centreline on the grid, where `rules` give them, and a length of
    /// half its width.
    ///
    /// Router-support checks apply only to `continuable`: legal grid, legal
    /// width, even grid steps across the strip (centre on grid), and
    /// half-width depth (d >= w/2).
    fn supports_router(
        &self,
        strip: &Rect,
        across: i64,
        depth: i64,
        rules: Option<&OfferRules>,
    ) -> Result<(), String> {
        let at = format!(
            "strip ({}, {})-({}, {}) nm",
            strip.x0, strip.y0, strip.x1, strip.y1
        );
        if let Some(offer_rules) = rules
            && offer_rules.grid_nm > 0
        {
            let g = offer_rules.grid_nm;
            for (coord_name, val) in [
                ("x0", strip.x0),
                ("y0", strip.y0),
                ("x1", strip.x1),
                ("y1", strip.y1),
            ] {
                if val % g != 0 {
                    return Err(format!(
                        "{self}: strip {coord_name} = {val} nm is not on the {g} nm manufacturing \
                         grid ({at})"
                    ));
                }
            }
            if let Some(&min_w) = offer_rules.min_widths.get(self.layer)
                && across < min_w
            {
                return Err(format!(
                    "{self}: strip width {across} nm is narrower than minimum width {min_w} nm \
                     ({at})"
                ));
            }
            if across % (2 * g) != 0 {
                return Err(format!(
                    "{self}: strip width {across} nm is not an even multiple of the {g} nm \
                     manufacturing grid ({at}); continuation routing requires the strip \
                     centreline to lie on a grid point"
                ));
            }
        }
        if 2 * i128::from(depth) < i128::from(across) {
            return Err(format!(
                "{self}: strip depth {depth} nm is less than half its width {across} nm (needs at \
                 least {} nm; {at}); continuation anchoring requires depth >= width / 2",
                (across + 1) / 2
            ));
        }
        Ok(())
    }
}

/// What the declarations of a site offer together: its one straight strip,
/// the declaration that first designated it, each side that it mates on, by
/// its number, with whether a parent may continue it there, and the `reaches`
/// that names each side.
pub(super) struct SiteOffers {
    strip: (Axis, Rect),
    first_label: String,
    merged_ends: BTreeMap<i32, (port::Edge, bool)>,
    explicit_reaches: BTreeMap<i32, String>,
}

impl SiteOffers {
    fn of(strip: (Axis, Rect), first_label: String) -> SiteOffers {
        SiteOffers {
            strip,
            first_label,
            merged_ends: BTreeMap::new(),
            explicit_reaches: BTreeMap::new(),
        }
    }
}

/// The offers of the interface's sites, by port and site, in that order.
pub(super) type OffersBySite = BTreeMap<(String, String), SiteOffers>;

/// The reading of the offers' declarations: what each is held to, and the
/// offers so far.
struct Reading<'a> {
    ctx: &'a EvalContext<'a>,
    ports: &'a BTreeMap<String, PortSites>,
    outline: Rect,
    rules: Option<&'a OfferRules>,
    offers: OffersBySite,
    seen_continuables: BTreeSet<(String, String)>,
}

/// Resolves and reconciles all active `continuable(...)` and `reaches(...)`
/// offers per `(port, site)`: designates the single straight strip, computes
/// its maximal continuous full-width interval, verifies edge coverage (and
/// router-support rules for `continuable` only), enforces single-designation
/// agreement across declarations on the same site, and rejects duplicate
/// explicit `reaches` offers on the same `(port, site, side)`.
pub(super) fn read_offers(
    ctx: &EvalContext<'_>,
    authored: &AuthoredInterface,
    ports: &BTreeMap<String, PortSites>,
    outline: Rect,
    rules: Option<&OfferRules>,
) -> Result<OffersBySite, String> {
    let mut reading = Reading {
        ctx,
        ports,
        outline,
        rules,
        offers: BTreeMap::new(),
        seen_continuables: BTreeSet::new(),
    };
    for ac in &authored.continuables {
        reading.continuable(ac)?;
    }
    for ar in &authored.reaches {
        reading.reaches(ar)?;
    }
    Ok(reading.offers)
}

impl Reading<'_> {
    fn continuable(&mut self, ac: &AuthoredContinuable) -> Result<(), String> {
        let site_desc = site_desc(&ac.port, &ac.site_key);
        let decl_label = if ac.label.is_empty() {
            format!("`continuable` on {site_desc}")
        } else {
            format!("`{}`", ac.label)
        };
        if !self
            .seen_continuables
            .insert((ac.port.clone(), ac.site_key.clone()))
        {
            return Err(format!(
                "duplicate active `continuable` guarantee on {site_desc}: one site offers at most \
                 one continuable conductor"
            ));
        }
        let Some(port) = self.ports.get(&ac.port) else {
            return Err(format!(
                "`continuable` references unknown port {:?}",
                ac.port
            ));
        };
        let Some(assembly) = port.sites.iter().find(|a| a.site.key == ac.site_key) else {
            return Err(format!(
                "`continuable` on port {:?} references unknown site {:?}",
                ac.port, ac.site_key
            ));
        };
        let to_edges: Vec<port::Edge> = if ac.to_edge.is_empty() {
            Vec::new()
        } else {
            vec![parse_edge(&ac.to_edge)?]
        };
        let (axis, seed_rect) = self.ctx.resolve_offer_seed(
            "`continuable`",
            &ac.port,
            &ac.site_key,
            ac.along.as_option(),
            assembly,
            &to_edges,
            self.outline,
        )?;
        let declared = Declared {
            what: "`continuable`",
            site: &site_desc,
            layer: &assembly.site.layer,
        };
        let strip = declared.strip(&assembly.region, axis, &seed_rect)?;
        let (across, depth, both_ends) = match axis {
            Axis::AXIS_HORIZONTAL => (
                strip.y1 - strip.y0,
                strip.x1 - strip.x0,
                [port::Edge::LEFT, port::Edge::RIGHT],
            ),
            Axis::AXIS_VERTICAL => (
                strip.x1 - strip.x0,
                strip.y1 - strip.y0,
                [port::Edge::BOTTOM, port::Edge::TOP],
            ),
            Axis::AXIS_UNSPECIFIED => {
                return Err(format!(
                    "`continuable` on {site_desc}: designated strip has unspecified orientation"
                ));
            }
        };
        let promised_edges = if to_edges.is_empty() {
            both_ends.to_vec()
        } else {
            to_edges
        };
        declared.reaches_edges(&strip, &promised_edges, &self.outline, "promised")?;
        declared.supports_router(&strip, across, depth, self.rules)?;

        let state = self
            .offers
            .entry((ac.port.clone(), ac.site_key.clone()))
            .or_insert_with(|| SiteOffers::of((axis, strip), decl_label));
        for &side in &promised_edges {
            state
                .merged_ends
                .insert(EnumValue::from(side).to_i32(), (side, true));
        }
        Ok(())
    }

    fn reaches(&mut self, ar: &AuthoredReaches) -> Result<(), String> {
        let site_desc = site_desc(&ar.port, &ar.site_key);
        let decl_label = if !ar.label.is_empty() {
            format!("`{}`", ar.label)
        } else if !ar.from_group.is_empty() {
            format!(
                "`reaches_group({:?})` (member {:?})",
                ar.from_group, ar.port
            )
        } else {
            format!("`reaches` on {site_desc}")
        };
        let Some(port) = self.ports.get(&ar.port) else {
            return Err(format!(
                "{decl_label} references unknown port {:?}",
                ar.port
            ));
        };
        let Some(assembly) = port.sites.iter().find(|a| a.site.key == ar.site_key) else {
            return Err(format!(
                "{decl_label} references unknown site {:?}",
                ar.site_key
            ));
        };
        if ar.to_edges.is_empty() {
            return Err(format!(
                "{decl_label} on {site_desc}: `to` must name at least one outline edge"
            ));
        }
        let mut to_edges = Vec::with_capacity(ar.to_edges.len());
        for word in &ar.to_edges {
            let e = parse_edge(word)?;
            if to_edges.contains(&e) {
                return Err(format!(
                    "{decl_label} on {site_desc}: `to` names edge {word:?} more than once"
                ));
            }
            to_edges.push(e);
        }
        let (axis, seed_rect) = self.ctx.resolve_offer_seed(
            &decl_label,
            &ar.port,
            &ar.site_key,
            ar.along.as_option(),
            assembly,
            &to_edges,
            self.outline,
        )?;
        let declared = Declared {
            what: &decl_label,
            site: &site_desc,
            layer: &assembly.site.layer,
        };
        // Geometric mating check: full-width coverage by the site up to and
        // including every offered local outline edge, with positive depth.
        // Router-support depth/grid checks do NOT apply to plain `reaches`.
        let strip = declared.strip(&assembly.region, axis, &seed_rect)?;
        declared.reaches_edges(&strip, &to_edges, &self.outline, "offered")?;

        let state = self
            .offers
            .entry((ar.port.clone(), ar.site_key.clone()))
            .or_insert_with(|| SiteOffers::of((axis, strip), decl_label.clone()));
        state.mate(&declared, (axis, strip), &to_edges)
    }
}

impl SiteOffers {
    /// Adds the `reaches` `declared` of `strip` at `edges`, which must be the
    /// site's one strip, at sides that no other `reaches` names.
    fn mate(
        &mut self,
        declared: &Declared<'_>,
        strip: (Axis, Rect),
        edges: &[port::Edge],
    ) -> Result<(), String> {
        let Declared {
            what: decl_label,
            site: site_desc,
            layer,
        } = declared;
        // Reject duplicate explicit `reaches` offers on the same `(port, site, side)`.
        for &edge in edges {
            let code = EnumValue::from(edge).to_i32();
            if let Some(prev_label) = self.explicit_reaches.get(&code) {
                return Err(format!(
                    "duplicate explicit mating offer on {site_desc} side {:?}: {decl_label} \
                     conflicts with earlier {prev_label}",
                    edge_word(edge)
                ));
            }
        }
        // Enforce single straight strip designation per site across all
        // active `continuable` and `reaches` declarations.
        if self.strip != strip {
            let (prev_axis, prev_strip) = self.strip;
            let (axis, strip) = strip;
            return Err(format!(
                "conflicting strip designations on {site_desc} (layer {layer:?}): {} designates \
                 {} strip ({}, {})-({}, {}) nm, whereas {decl_label} designates {} strip ({}, \
                 {})-({}, {}) nm: one site can designate at most one straight strip",
                self.first_label,
                axis_name(prev_axis),
                prev_strip.x0,
                prev_strip.y0,
                prev_strip.x1,
                prev_strip.y1,
                axis_name(axis),
                strip.x0,
                strip.y0,
                strip.x1,
                strip.y1
            ));
        }
        for &edge in edges {
            let code = EnumValue::from(edge).to_i32();
            self.explicit_reaches.insert(code, decl_label.to_string());
            self.merged_ends.entry(code).or_insert((edge, false));
        }
        Ok(())
    }
}

/// Designates each site's strip in the site (`Site.designated`), with the
/// ends that it mates on: the guarantee of each end, by port, site and side.
pub(super) fn designate(
    offers: OffersBySite,
    ports: &mut BTreeMap<String, PortSites>,
) -> Vec<Guarantee> {
    let mut mating_guarantees: Vec<Guarantee> = Vec::new();
    for ((port_name, site_key), state) in offers {
        let Some(port) = ports.get_mut(&port_name) else {
            continue;
        };
        let Some(assembly) = port.sites.iter_mut().find(|a| a.site.key == site_key) else {
            continue;
        };
        let (axis, strip) = state.strip;
        let mating_ends: Vec<MatingEnd> = state
            .merged_ends
            .values()
            .map(|&(side, continuable)| MatingEnd {
                side: EnumValue::from(side),
                continuable,
                ..Default::default()
            })
            .collect();
        assembly.site.designated = MessageField::some(DesignatedConductor {
            x0: strip.x0,
            y0: strip.y0,
            x1: strip.x1,
            y1: strip.y1,
            orientation: EnumValue::from(axis),
            mating_ends,
            ..Default::default()
        });
        for &(side, continuable) in state.merged_ends.values() {
            mating_guarantees.push(Guarantee {
                kind: Some(guarantee::Kind::MatingOffer(Box::new(
                    MatingOfferGuarantee {
                        port: port_name.clone(),
                        site_key: site_key.clone(),
                        side: EnumValue::from(side),
                        continuable,
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            });
        }
    }
    mating_guarantees
}
