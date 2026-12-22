// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Post-lowering assembly, verification, and emission of authored physical
//! interfaces (`Expanded.authored_interface`).
//!
//! Both Stick diagrams and procedural layout scripts populate the same
//! `AuthoredInterface` message in `Expanded`. After routing lowering and
//! finishing checks succeed, this module:
//! 1. Evaluates every local landmark and `line_at` constraint (both local and
//!    guaranteed) against finalized cell geometry in exact signed quarter-nm
//!    arithmetic (zero rounding).
//! 2. Assembles each authored port site's exact `CanonicalRegion` from
//!    finished cell-0 metal (routed segments/runs, rails + continuations,
//!    copied child sites, pin nodes, and flattened unions), enforcing single
//!    layer, declared net, non-empty geometry, edge-connected single component,
//!    and same-layer interior disjointness across sites of a port.
//! 3. Preserves straight-conductor orientation (`Axis`) for directed straight
//!    conductors (including square proportions and placement transforms).
//! 4. Emits a deterministic `PhysicalInterface` protobuf message ready for
//!    `physical_interface_tool emit` + `validate`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{Rect as ProtoRect, Shape};
use circuit_rust_proto::ledare::{Module, port};
use draw_inputs::Inputs;
use draw_rows::Drawing;
use expansion_rust_proto::ledare::stick::{
    AuthoredAccessLeaf, AuthoredInterface, AuthoredLine, AuthoredLineSource, AuthoredSegments,
    AuthoredSite, Expanded, authored_access_leaf, authored_connect, authored_line,
    authored_line_source,
};
use geometry::{Rect, Side};
use graph_rust_proto::ledare::routing::{
    Graph, Node, Segment, correspondence, node, segment::Direction,
};
use lowering_rust_proto::ledare::lowering::{Drawn, MirrorAxis, MirrorSource, mirror_source};
use part_rust_proto::ledare::stick::Part;
use physical_interface::{
    FORMAT_VERSION, Region, SEMANTICS_VERSION, format_quarter_nm, proto_rect,
};
use physical_interface_rust_proto::ledare::{
    AbutmentGuarantee, Axis, ChildRequirementOrigin, ConnectForm, ConnectRequirement,
    DesignatedConductor, Guarantee, InterfacePort, Landmark, MatingEnd, MatingOfferGuarantee,
    PhysicalInterface, PortGroup, PublishedPositionGuarantee, Requirement, RequirementOrigin, Site,
    SiteOrigin, WholeForwardRequirement, guarantee, requirement, requirement_origin,
};
use placed_rust_proto::ledare::rows::{Contact, Row, Rows, contact::Kind as ContactKind};
use relaxed_room::{CheckedAbutment, EligibleEnd};

/// PDK grid and minimum-width rules required to validate `continuable` offers
/// against router support limits at the child's boundary.
#[derive(Clone, Debug, Default)]
pub struct OfferRules {
    pub grid_nm: i64,
    pub min_widths: BTreeMap<String, i64>,
}

impl OfferRules {
    /// Extracts manufacturing grid and metal minimum widths from `tech`.
    pub fn from_tech(tech: &tech::Tech) -> Self {
        let mut min_widths = BTreeMap::new();
        for metal in &tech.pdk().layout.metals {
            if let Ok(width) = tech.width(metal) {
                min_widths.insert(metal.clone(), width);
            }
        }
        Self {
            grid_nm: tech.grid(),
            min_widths,
        }
    }
}

struct EvalContext<'a> {
    graph: &'a Graph,
    drawn: &'a Drawn,
    rows: &'a Rows,
    export_pins: HashMap<(String, String, bool), &'a Shape>,
    run_owner_of: HashMap<&'a str, &'a str>,
    run_segments_of: HashMap<&'a str, Vec<&'a str>>,
    points: HashMap<&'a str, (i64, i64)>,
    segments: HashMap<&'a str, &'a Segment>,
    nodes: HashMap<&'a str, &'a Node>,
    contacts: HashMap<&'a str, (&'a Row, &'a Contact)>,
    row_by_name: HashMap<&'a str, &'a Row>,
    is_subcell: HashMap<(&'a str, &'a str), bool>,
    pins_by_name: HashMap<&'a str, &'a Shape>,
}

impl<'a> EvalContext<'a> {
    fn new(graph: &'a Graph, drawn: &'a Drawn, rows: &'a Rows) -> Self {
        let mut export_pins = HashMap::new();
        for (exp, pin) in graph.exports.iter().zip(&drawn.pins) {
            if let Some(shape) = pin.shape.as_option() {
                export_pins
                    .entry((exp.net.clone(), exp.segment.clone(), exp.run))
                    .or_insert(shape);
            }
        }
        let mut run_owner_of = HashMap::new();
        let mut run_segments_of: HashMap<&'a str, Vec<&'a str>> = HashMap::new();
        for run in &drawn.runs {
            let members: Vec<&'a str> = if run.segments.is_empty() {
                vec![run.name.as_str()]
            } else {
                run.segments.iter().map(String::as_str).collect()
            };
            for seg in &run.segments {
                run_owner_of.insert(seg.as_str(), run.name.as_str());
                run_segments_of.insert(seg.as_str(), members.clone());
            }
            run_owner_of
                .entry(run.name.as_str())
                .or_insert(run.name.as_str());
            run_segments_of.entry(run.name.as_str()).or_insert(members);
        }
        let points = drawn
            .points
            .iter()
            .map(|p| (p.name.as_str(), (p.x, p.y)))
            .collect();
        let segments = graph
            .segments
            .iter()
            .map(|s| (s.name.as_str(), s))
            .collect();
        let nodes = graph
            .nodes
            .iter()
            .filter_map(|n| straight_runs::node_name(n).map(|name| (name, n)))
            .collect();
        let mut contacts = HashMap::new();
        let mut row_by_name = HashMap::new();
        let mut is_subcell = HashMap::new();
        for row in &rows.rows {
            row_by_name.insert(row.name.as_str(), row);
            for pi in &row.placed_instances {
                is_subcell.insert((row.name.as_str(), pi.instance.as_str()), pi.is_subcell);
            }
            for c in &row.contacts {
                contacts.entry(c.name.as_str()).or_insert((row, c));
            }
            if let Some(rail) = row.rail.as_option() {
                contacts.entry(rail.name.as_str()).or_insert((row, rail));
            }
        }
        let mut pins_by_name = HashMap::new();
        for p in &rows.pins {
            if let Some(s) = p.shape.as_option() {
                pins_by_name.insert(p.name.as_str(), s);
            }
        }
        Self {
            graph,
            drawn,
            rows,
            export_pins,
            run_owner_of,
            run_segments_of,
            points,
            segments,
            nodes,
            contacts,
            row_by_name,
            is_subcell,
            pins_by_name,
        }
    }

    fn expand_segment_names(&self, names: &[String], expand_whole_run: bool) -> Vec<String> {
        let mut out = Vec::new();
        for name in names {
            if expand_whole_run && let Some(members) = self.run_segments_of.get(name.as_str()) {
                for &m in members {
                    if !out.iter().any(|x| x == m) {
                        out.push(m.to_string());
                    }
                }
            } else if !out.iter().any(|x| x == name) {
                out.push(name.clone());
            }
        }
        out
    }

    fn expand_authored_segments(&self, segs: &AuthoredSegments) -> Vec<String> {
        self.expand_segment_names(&segs.segments, segs.expand_whole_run)
    }

    fn pin_source_of<'b>(&'b self, node_name: &'b str) -> &'b str {
        match self.nodes.get(node_name).and_then(|n| n.kind.as_ref()) {
            Some(node::Kind::Pin(p)) => p.source.as_str(),
            _ => node_name,
        }
    }

    /// Returns the drawn rectangle contributed by `seg_name` to `assembly`
    /// (whether contributed directly via `LeafIdentity::Segments` or as a
    /// tap-rail continuation inside `LeafIdentity::Rail`), or `None` if
    /// `seg_name` does not contribute to this site.
    fn segment_contribution_rect(&self, assembly: &SiteAssembly, seg_name: &str) -> Option<Rect> {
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

    /// Collects the finished wire rectangle(s) of `seg_name` on its layer.
    ///
    /// When `expand_whole_run` is true, returns all wire shapes owned by the
    /// segment's straight run in `drawn.shapes`. When false, prefers the exact
    /// realized `Export` shape in `drawn.pins` (when exported for `port_net`)
    /// and otherwise derives the exact segment span from `drawn.shapes` and
    /// `drawn.points`.
    fn segment_shapes(
        &self,
        seg_name: &str,
        expand_whole_run: bool,
        port_net: Option<&str>,
    ) -> Result<(String, String, Vec<Rect>), String> {
        if let Some(net) = port_net
            && let Some(shape) =
                self.export_pins
                    .get(&(net.to_string(), seg_name.to_string(), expand_whole_run))
        {
            let r = rect_of(shape.rect.as_option())
                .ok_or_else(|| format!("exported segment `{seg_name}` has no rectangle"))?;
            return Ok((shape.layer.clone(), shape.net.clone(), vec![r]));
        }

        let Some(seg) = self.segments.get(seg_name).copied() else {
            return Err(format!("routing graph has no segment `{seg_name}`"));
        };
        let run_owner = self.run_owner_of.get(seg_name).copied().unwrap_or(seg_name);

        let mut run_rects = Vec::new();
        let mut net = String::new();
        for owned in &self.drawn.shapes {
            if owned.owner != run_owner {
                continue;
            }
            let Some(shape) = owned.shape.as_option() else {
                continue;
            };
            if shape.layer != seg.layer {
                continue;
            }
            if let Some(r) = rect_of(shape.rect.as_option()) {
                if net.is_empty() {
                    net = shape.net.clone();
                }
                run_rects.push(r);
            }
        }
        if run_rects.is_empty() {
            return Err(format!(
                "lowered drawing has no wire shape on layer {:?} for segment `{seg_name}` (run \
                 `{run_owner}`)",
                seg.layer
            ));
        }

        if expand_whole_run
            || self
                .run_segments_of
                .get(seg_name)
                .is_some_and(|members| members.len() <= 1)
        {
            return Ok((seg.layer.clone(), net, run_rects));
        }

        // Single segment slice along its longitudinal endpoints, matching
        // lowering's `local_segments`: square half-width caps at both ends
        // (including boundary nodes, whose points sit half a width inside the
        // cell edge), extending to the run box when an overhang is enabled.
        let (sx, sy) = *self.points.get(seg.start.as_str()).ok_or_else(|| {
            format!(
                "lowered points omit start `{}` of segment `{seg_name}`",
                seg.start
            )
        })?;
        let (ex, ey) = *self.points.get(seg.end.as_str()).ok_or_else(|| {
            format!(
                "lowered points omit end `{}` of segment `{seg_name}`",
                seg.end
            )
        })?;
        let horiz = is_horizontal(seg);
        let run_box = Rect::bounding(run_rects.iter().copied())
            .ok_or_else(|| format!("empty run bounds for segment `{seg_name}`"))?;
        let rect = if horiz {
            let half_w = (run_box.y1 - run_box.y0) / 2;
            let lo = sx.min(ex);
            let hi = sx.max(ex);
            let lo_overhang = (sx <= ex && seg.start_overhang) || (ex < sx && seg.end_overhang);
            let hi_overhang = (ex >= sx && seg.end_overhang) || (sx > ex && seg.start_overhang);
            let x0 = if lo_overhang {
                run_box.x0
            } else {
                (lo - half_w).max(run_box.x0)
            };
            let x1 = if hi_overhang {
                run_box.x1
            } else {
                (hi + half_w).min(run_box.x1)
            };
            Rect::checked(x0, run_box.y0, x1, run_box.y1)
                .map_err(|e| format!("degenerate horizontal segment `{seg_name}`: {e}"))?
        } else {
            let half_w = (run_box.x1 - run_box.x0) / 2;
            let lo = sy.min(ey);
            let hi = sy.max(ey);
            let lo_overhang = (sy <= ey && seg.start_overhang) || (ey < sy && seg.end_overhang);
            let hi_overhang = (ey >= sy && seg.end_overhang) || (sy > ey && seg.start_overhang);
            let y0 = if lo_overhang {
                run_box.y0
            } else {
                (lo - half_w).max(run_box.y0)
            };
            let y1 = if hi_overhang {
                run_box.y1
            } else {
                (hi + half_w).min(run_box.y1)
            };
            Rect::checked(run_box.x0, y0, run_box.x1, y1)
                .map_err(|e| format!("degenerate vertical segment `{seg_name}`: {e}"))?
        };
        Ok((seg.layer.clone(), net, vec![rect]))
    }

    fn eval_line_source(&self, src: &AuthoredLineSource) -> Result<(Axis, i128), String> {
        let label = if src.label.is_empty() {
            "line source"
        } else {
            src.label.as_str()
        };
        match &src.kind {
            Some(authored_line_source::Kind::Segments(segs)) => {
                if segs.segments.is_empty() {
                    return Err(format!("{label}: no segments available to compute midline"));
                }
                let mut axis = segs
                    .straight_orientation
                    .as_known()
                    .unwrap_or(Axis::AXIS_UNSPECIFIED);
                let mut measured: Option<i128> = None;
                for seg_name in &segs.segments {
                    if let Some(seg) = self.segments.get(seg_name.as_str()).copied() {
                        let seg_axis = if is_horizontal(seg) {
                            Axis::AXIS_HORIZONTAL
                        } else {
                            Axis::AXIS_VERTICAL
                        };
                        if axis == Axis::AXIS_UNSPECIFIED {
                            axis = seg_axis;
                        } else if axis != seg_axis {
                            return Err(format!(
                                "{label}: conductor is bent or mixes horizontal and vertical \
                                 segments (`{seg_name}`)"
                            ));
                        }
                    }
                    let (_, _, rects) =
                        self.segment_shapes(seg_name, segs.expand_whole_run, None)?;
                    let mut spans: Vec<(i64, i64)> = Vec::with_capacity(rects.len());
                    for r in rects {
                        let q = match axis {
                            Axis::AXIS_HORIZONTAL => 2 * (i128::from(r.y0) + i128::from(r.y1)),
                            Axis::AXIS_VERTICAL => 2 * (i128::from(r.x0) + i128::from(r.x1)),
                            Axis::AXIS_UNSPECIFIED => {
                                return Err(format!(
                                    "{label}: segment `{seg_name}` has no straight orientation"
                                ));
                            }
                        };
                        match measured {
                            None => measured = Some(q),
                            Some(prev) if prev != q => {
                                return Err(format!(
                                    "{label}: pieces do not share a common centreline ({} vs {})",
                                    format_quarter_nm(prev),
                                    format_quarter_nm(q)
                                ));
                            }
                            Some(_) => {}
                        }
                        let (s_lo, s_hi) = match axis {
                            Axis::AXIS_HORIZONTAL => (r.x0, r.x1),
                            Axis::AXIS_VERTICAL => (r.y0, r.y1),
                            Axis::AXIS_UNSPECIFIED => (0, 0),
                        };
                        spans.push((s_lo, s_hi));
                    }
                    if !self.points.is_empty()
                        && let Some(seg) = self.segments.get(seg_name.as_str()).copied()
                    {
                        let (sx, sy) = *self.points.get(seg.start.as_str()).ok_or_else(|| {
                            format!(
                                "{label}: lowered points omit start `{}` of segment `{seg_name}`",
                                seg.start
                            )
                        })?;
                        let (ex, ey) = *self.points.get(seg.end.as_str()).ok_or_else(|| {
                            format!(
                                "{label}: lowered points omit end `{}` of segment `{seg_name}`",
                                seg.end
                            )
                        })?;
                        let (lo_along, hi_along) = match axis {
                            Axis::AXIS_HORIZONTAL => (sx.min(ex), sx.max(ex)),
                            Axis::AXIS_VERTICAL => (sy.min(ey), sy.max(ey)),
                            Axis::AXIS_UNSPECIFIED => (0, 0),
                        };
                        spans.sort_unstable();
                        let mut merged: Vec<(i64, i64)> = Vec::with_capacity(spans.len());
                        for (s_lo, s_hi) in spans {
                            if let Some((_, prev_hi)) = merged.last_mut()
                                && s_lo <= *prev_hi
                            {
                                if s_hi > *prev_hi {
                                    *prev_hi = s_hi;
                                }
                            } else {
                                merged.push((s_lo, s_hi));
                            }
                        }
                        if !merged
                            .iter()
                            .any(|&(m_lo, m_hi)| m_lo <= lo_along && hi_along <= m_hi)
                        {
                            return Err(format!(
                                "{label}: drawn shapes for segment `{seg_name}` on layer {:?} do \
                                 not continuously cover longitudinal span [{lo_along}, {hi_along}]",
                                seg.layer
                            ));
                        }
                    }
                }
                let q = measured
                    .ok_or_else(|| format!("{label}: no backing rectangles found for midline"))?;
                Ok((axis, q))
            }
            Some(authored_line_source::Kind::RailRow(row_name)) => {
                let row = self
                    .row_by_name
                    .get(row_name.as_str())
                    .copied()
                    .ok_or_else(|| format!("{label}: placed rows omit row `{row_name}`"))?;
                let rail = row
                    .rail
                    .as_option()
                    .ok_or_else(|| format!("{label}: row `{row_name}` has no tap rail"))?;
                let r = rail
                    .shape
                    .as_option()
                    .and_then(|s| rect_of(s.rect.as_option()))
                    .ok_or_else(|| format!("{label}: rail `{row_name}` has no rectangle"))?;
                Ok((
                    Axis::AXIS_HORIZONTAL,
                    2 * (i128::from(r.y0) + i128::from(r.y1)),
                ))
            }
            Some(authored_line_source::Kind::ChildLandmark(cl)) => {
                let row = self
                    .row_by_name
                    .get(cl.row.as_str())
                    .copied()
                    .ok_or_else(|| format!("{label}: placed rows omit row `{}`", cl.row))?;
                let pi = row
                    .placed_instances
                    .iter()
                    .find(|p| p.instance == cl.instance)
                    .ok_or_else(|| {
                        format!(
                            "{label}: instance `{}` in row `{}` has no checked interface",
                            cl.instance, cl.row
                        )
                    })?;
                let lm = pi
                    .landmarks
                    .iter()
                    .find(|l| l.name == cl.landmark)
                    .ok_or_else(|| {
                        format!(
                            "{label}: instance `{}` has no landmark {:?}",
                            cl.instance, cl.landmark
                        )
                    })?;
                let axis = lm.axis.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
                if axis == Axis::AXIS_UNSPECIFIED {
                    return Err(format!("{label}: child landmark has unspecified axis"));
                }
                Ok((axis, i128::from(lm.coordinate_quarter_nm)))
            }
            Some(authored_line_source::Kind::ChildSite(cs)) => {
                let (_, contact) = self
                    .contacts
                    .get(cs.contact.as_str())
                    .copied()
                    .ok_or_else(|| format!("{label}: placed contact `{}` not found", cs.contact))?;
                let axis = physical_interface::placed_site_effective_orientation(
                    contact
                        .site_orientation
                        .as_known()
                        .unwrap_or(Axis::AXIS_UNSPECIFIED),
                    contact.site_designated_rect.is_set(),
                    contact
                        .site_designated_orientation
                        .as_known()
                        .unwrap_or(Axis::AXIS_UNSPECIFIED),
                );
                let Some(q) = physical_interface::placed_site_midline_quarter_nm(
                    axis,
                    contact.site_designated_rect.as_option(),
                    contact.site_region.as_option(),
                ) else {
                    return Err(format!(
                        "{label}: site `{}.{}` is undirected or bent and cannot define a \
                         midline; publish a named child landmark and reference it with \
                         `landmark_of({:?}, \"<landmark>\")`",
                        cs.instance, cs.child_port, cs.instance
                    ));
                };
                Ok((axis, q))
            }
            None => Err(format!("{label}: missing line source")),
        }
    }

    fn eval_mirror(&self, axis: Axis, mirror: &MirrorAxis) -> Result<(Axis, i128), String> {
        let name = if mirror.name.is_empty() {
            "mirror"
        } else {
            mirror.name.as_str()
        };
        if mirror.sources.is_empty() {
            return Err(format!("mirror `{name}` has no axis sources"));
        }
        let mut resolved_axis = axis;
        let mut measured: Option<(String, i128)> = None;
        for src in &mirror.sources {
            let (src_axis, measurements) = self.measure_mirror_source(resolved_axis, src)?;
            if resolved_axis == Axis::AXIS_UNSPECIFIED {
                resolved_axis = src_axis;
            } else if src_axis != Axis::AXIS_UNSPECIFIED && src_axis != resolved_axis {
                return Err(format!(
                    "mirror `{name}` mixes conflicting axis orientations ({resolved_axis:?} vs \
                     {src_axis:?})"
                ));
            }
            for (what, q) in measurements {
                match &measured {
                    None => measured = Some((what, q)),
                    Some((prev_what, prev_q)) if *prev_q != q => {
                        return Err(format!(
                            "mirror `{name}` sources disagree on axis position: {prev_what} is at \
                             {}, while {what} is at {}",
                            format_quarter_nm(*prev_q),
                            format_quarter_nm(q)
                        ));
                    }
                    Some(_) => {}
                }
            }
        }
        let (_, q) =
            measured.ok_or_else(|| format!("mirror `{name}` yielded no axis measurements"))?;
        if resolved_axis == Axis::AXIS_UNSPECIFIED {
            return Err(format!("mirror `{name}` has unspecified axis orientation"));
        }
        Ok((resolved_axis, q))
    }

    fn measure_mirror_source(
        &self,
        hint: Axis,
        src: &MirrorSource,
    ) -> Result<(Axis, Vec<(String, i128)>), String> {
        match &src.kind {
            Some(mirror_source::Kind::FrameOrigin(frame_name)) => {
                if hint == Axis::AXIS_HORIZONTAL {
                    return Err(
                        "frame origin mirror defines a vertical x-line, not horizontal".into(),
                    );
                }
                if !self.rows.frames.is_empty() {
                    let frame = self
                        .rows
                        .frames
                        .iter()
                        .find(|f| f.name == *frame_name)
                        .ok_or_else(|| format!("placed rows omit frame `{frame_name}`"))?;
                    Ok((
                        Axis::AXIS_VERTICAL,
                        vec![(
                            format!("frame `{frame_name}` origin"),
                            4 * i128::from(frame.offset),
                        )],
                    ))
                } else if frame_name.is_empty() {
                    Ok((Axis::AXIS_VERTICAL, vec![("frame origin".into(), 0)]))
                } else {
                    Err(format!("layout has no frame `{frame_name}`"))
                }
            }
            Some(mirror_source::Kind::RailRow(row_name)) => {
                let row = self
                    .row_by_name
                    .get(row_name.as_str())
                    .copied()
                    .ok_or_else(|| format!("placed rows omit row `{row_name}`"))?;
                let rail = row
                    .rail
                    .as_option()
                    .ok_or_else(|| format!("row `{row_name}` has no tap rail"))?;
                let r = rail
                    .shape
                    .as_option()
                    .and_then(|s| rect_of(s.rect.as_option()))
                    .ok_or_else(|| format!("rail `{row_name}` has no rectangle"))?;
                Ok((
                    Axis::AXIS_HORIZONTAL,
                    vec![(
                        format!("rail `{row_name}`"),
                        2 * (i128::from(r.y0) + i128::from(r.y1)),
                    )],
                ))
            }
            Some(mirror_source::Kind::PassiveRows(pair)) => {
                let u = netted_row_box(self.rows, &pair.upper)
                    .ok_or_else(|| format!("passive row `{}` owns no netted shape", pair.upper))?;
                let l = netted_row_box(self.rows, &pair.lower)
                    .ok_or_else(|| format!("passive row `{}` owns no netted shape", pair.lower))?;
                let what = if pair.upper == pair.lower {
                    format!("passive row `{}`", pair.upper)
                } else {
                    format!("passive rows `{}` and `{}`", pair.upper, pair.lower)
                };
                Ok((
                    Axis::AXIS_HORIZONTAL,
                    vec![(what, 2 * (i128::from(u.y0) + i128::from(l.y1)))],
                ))
            }
            Some(mirror_source::Kind::Placed(placed)) => {
                let axis = if hint == Axis::AXIS_UNSPECIFIED {
                    Axis::AXIS_HORIZONTAL
                } else {
                    hint
                };
                let offset_nm: i128 = match axis {
                    Axis::AXIS_HORIZONTAL => {
                        if placed.row.is_empty() {
                            0
                        } else {
                            let row = self
                                .row_by_name
                                .get(placed.row.as_str())
                                .copied()
                                .ok_or_else(|| format!("placed rows omit row `{}`", placed.row))?;
                            i128::from(row.offset)
                        }
                    }
                    Axis::AXIS_VERTICAL => {
                        if placed.frame.is_empty() || self.rows.frames.is_empty() {
                            0
                        } else {
                            let frame = self
                                .rows
                                .frames
                                .iter()
                                .find(|f| f.name == placed.frame)
                                .ok_or_else(|| {
                                    format!("placed rows omit frame `{}`", placed.frame)
                                })?;
                            i128::from(frame.offset)
                        }
                    }
                    Axis::AXIS_UNSPECIFIED => 0,
                };
                Ok((
                    axis,
                    vec![(
                        "placed axis".into(),
                        i128::from(placed.local_quarter_nm) + 4 * offset_nm,
                    )],
                ))
            }
            Some(mirror_source::Kind::Correspondence(corr_name)) => {
                let c = self
                    .graph
                    .correspondences
                    .iter()
                    .find(|c| c.name == *corr_name)
                    .ok_or_else(|| format!("graph holds no correspondence `{corr_name}`"))?;
                let axis = match c.transform.as_known() {
                    Some(correspondence::Transform::MIRROR_X) => Axis::AXIS_VERTICAL,
                    Some(correspondence::Transform::MIRROR_Y) => Axis::AXIS_HORIZONTAL,
                    Some(correspondence::Transform::HALF_TURN) => {
                        return Err(format!(
                            "correspondence `{corr_name}` is a half_turn, not a reflection mirror"
                        ));
                    }
                    _ => {
                        return Err(format!(
                            "correspondence `{corr_name}` has unspecified transform"
                        ));
                    }
                };
                let is_free = match axis {
                    Axis::AXIS_VERTICAL => c
                        .free
                        .iter()
                        .any(|a| a.as_known() == Some(correspondence::Axis::X)),
                    Axis::AXIS_HORIZONTAL => c
                        .free
                        .iter()
                        .any(|a| a.as_known() == Some(correspondence::Axis::Y)),
                    Axis::AXIS_UNSPECIFIED => false,
                };
                if is_free {
                    let mut found = Vec::new();
                    for pair in &c.pairs {
                        let (a, b) = (pair.first.as_str(), pair.second.as_str());
                        if is_across_boundary(self.nodes.get(a).copied(), axis)
                            || is_across_boundary(self.nodes.get(b).copied(), axis)
                        {
                            continue;
                        }
                        let (Some(&(ax, ay)), Some(&(bx, by))) =
                            (self.points.get(a), self.points.get(b))
                        else {
                            return Err(format!(
                                "correspondence `{corr_name}`: lowered points omit `{a}` or `{b}`"
                            ));
                        };
                        let twice = match axis {
                            Axis::AXIS_VERTICAL => i128::from(ax) + i128::from(bx),
                            Axis::AXIS_HORIZONTAL => i128::from(ay) + i128::from(by),
                            Axis::AXIS_UNSPECIFIED => 0,
                        };
                        found.push((
                            format!("correspondence `{corr_name}` pair ({a}, {b})"),
                            2 * twice,
                        ));
                    }
                    if found.is_empty() {
                        return Err(format!(
                            "correspondence `{corr_name}` has no active mirrored node pair"
                        ));
                    }
                    return Ok((axis, found));
                }
                let about = c.about.as_option().ok_or_else(|| {
                    format!(
                        "correspondence `{corr_name}` is neither free nor anchored with `about`"
                    )
                })?;
                let lookup_pin = |node_name: &str| -> Result<Rect, String> {
                    let source = match self.nodes.get(node_name).and_then(|n| n.kind.as_ref()) {
                        Some(node::Kind::Pin(pin)) => pin.source.as_str(),
                        _ => {
                            return Err(format!(
                                "correspondence `{corr_name}` about `{node_name}` is not a pin node"
                            ));
                        }
                    };
                    let shape = self
                        .pins_by_name
                        .get(source)
                        .or_else(|| self.pins_by_name.get(node_name))
                        .copied()
                        .ok_or_else(|| {
                            format!(
                                "correspondence `{corr_name}` about pin `{node_name}` (source \
                                 `{source}`) not found in placed rows"
                            )
                        })?;
                    rect_of(shape.rect.as_option()).ok_or_else(|| {
                        format!("pin `{source}` for correspondence `{corr_name}` has no rect")
                    })
                };
                let first = lookup_pin(&about.first)?;
                let second = lookup_pin(&about.second)?;
                let q = match axis {
                    Axis::AXIS_VERTICAL => {
                        i128::from(first.x0)
                            + i128::from(first.x1)
                            + i128::from(second.x0)
                            + i128::from(second.x1)
                    }
                    Axis::AXIS_HORIZONTAL => {
                        i128::from(first.y0)
                            + i128::from(first.y1)
                            + i128::from(second.y0)
                            + i128::from(second.y1)
                    }
                    Axis::AXIS_UNSPECIFIED => 0,
                };
                Ok((
                    axis,
                    vec![(
                        format!(
                            "correspondence `{corr_name}` about {}, {}",
                            about.first, about.second
                        ),
                        q,
                    )],
                ))
            }
            None => Err("mirror axis source is unset".into()),
        }
    }

    fn eval_line(
        &self,
        line: &AuthoredLine,
        landmark_defs: &HashMap<&str, &AuthoredLine>,
        resolved: &mut HashMap<String, (Axis, i128)>,
        visiting: &mut BTreeSet<String>,
    ) -> Result<(Axis, i128), String> {
        self.eval_line_checked(line, landmark_defs, resolved, visiting)
            .map_err(|err| match err {
                LineEvalError::MissingSupport(msg)
                | LineEvalError::NonQuarterMidpoint { detail: msg, .. } => msg,
            })
    }

    fn eval_line_checked(
        &self,
        line: &AuthoredLine,
        landmark_defs: &HashMap<&str, &AuthoredLine>,
        resolved: &mut HashMap<String, (Axis, i128)>,
        visiting: &mut BTreeSet<String>,
    ) -> Result<(Axis, i128), LineEvalError> {
        let mut cur = line;
        let mut chain: Vec<&str> = Vec::new();
        while let Some(authored_line::Kind::LocalLandmark(name)) = &cur.kind {
            if let Some(&val) = resolved.get(name.as_str()) {
                for alias in chain {
                    visiting.remove(alias);
                    resolved.insert(alias.to_string(), val);
                }
                return Ok(val);
            }
            if !visiting.insert(name.clone()) {
                for alias in chain {
                    visiting.remove(alias);
                }
                return Err(LineEvalError::MissingSupport(format!(
                    "cyclic landmark reference involving {name:?}"
                )));
            }
            chain.push(name.as_str());
            let Some(&def) = landmark_defs.get(name.as_str()) else {
                for alias in chain {
                    visiting.remove(alias);
                }
                return Err(LineEvalError::MissingSupport(format!(
                    "unknown local landmark {name:?}"
                )));
            };
            cur = def;
        }
        let label = if cur.label.is_empty() {
            "line"
        } else {
            cur.label.as_str()
        };
        let hint = cur.axis.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
        let result = (|| -> Result<(Axis, i128), LineEvalError> {
            match &cur.kind {
                Some(authored_line::Kind::LocalLandmark(_)) => {
                    unreachable!("local landmarks resolved iteratively above")
                }
                Some(authored_line::Kind::Single(src)) => self
                    .eval_line_source(src)
                    .map_err(LineEvalError::MissingSupport),
                Some(authored_line::Kind::Midpoint(mp)) => {
                    let first = mp.first.as_option().ok_or_else(|| {
                        LineEvalError::MissingSupport(format!(
                            "{label}: missing first midpoint source"
                        ))
                    })?;
                    let second = mp.second.as_option().ok_or_else(|| {
                        LineEvalError::MissingSupport(format!(
                            "{label}: missing second midpoint source"
                        ))
                    })?;
                    let (a1, q1) = self
                        .eval_line_source(first)
                        .map_err(LineEvalError::MissingSupport)?;
                    let (a2, q2) = self
                        .eval_line_source(second)
                        .map_err(LineEvalError::MissingSupport)?;
                    if a1 != a2 {
                        return Err(LineEvalError::MissingSupport(format!(
                            "{label}: midpoint combines perpendicular lines ({a1:?} and {a2:?})"
                        )));
                    }
                    let sum = q1.checked_add(q2).ok_or_else(|| {
                        LineEvalError::MissingSupport(format!(
                            "{label}: quarter-nm midpoint overflow"
                        ))
                    })?;
                    if sum % 2 != 0 {
                        return Err(LineEvalError::NonQuarterMidpoint {
                            axis: a1,
                            eighth_nm: sum,
                            detail: format!(
                                "{label}: midpoint of {} and {} is not representable in exact \
                                 quarter-nm",
                                format_quarter_nm(q1),
                                format_quarter_nm(q2)
                            ),
                        });
                    }
                    Ok((a1, sum / 2))
                }
                Some(authored_line::Kind::Mirror(mirror)) => self
                    .eval_mirror(hint, mirror)
                    .map_err(LineEvalError::MissingSupport),
                None => Err(LineEvalError::MissingSupport(format!(
                    "{label}: missing authored line definition"
                ))),
            }
        })();
        for alias in chain {
            visiting.remove(alias);
            if let Ok(val) = result {
                resolved.insert(alias.to_string(), val);
            }
        }
        result
    }

    fn assemble_site(&self, port_name: &str, site: &AuthoredSite) -> Result<SiteAssembly, String> {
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
    fn resolve_offer_seed(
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

enum LeafIdentity {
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

struct SiteAssembly {
    site: Site,
    region: Region,
    contribs: Vec<LeafContribData>,
    intact_forward_designated: Option<(Axis, Rect)>,
}

struct LeafContribData {
    label: String,
    layer: String,
    rects: Vec<Rect>,
    orientation: Axis,
    origins: Vec<SiteOrigin>,
    designated: Option<(Axis, Rect)>,
    identity: LeafIdentity,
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

fn is_horizontal(seg: &Segment) -> bool {
    matches!(
        seg.direction.as_known(),
        Some(Direction::LEFT | Direction::RIGHT)
    )
}

fn is_across_boundary(n: Option<&Node>, axis: Axis) -> bool {
    let Some(Node {
        kind: Some(node::Kind::Boundary(b)),
        ..
    }) = n
    else {
        return false;
    };
    use graph_rust_proto::ledare::routing::boundary::Side;
    match axis {
        Axis::AXIS_VERTICAL => matches!(b.side.as_known(), Some(Side::TOP | Side::BOTTOM)),
        Axis::AXIS_HORIZONTAL => matches!(b.side.as_known(), Some(Side::LEFT | Side::RIGHT)),
        Axis::AXIS_UNSPECIFIED => false,
    }
}

fn rect_of(r: Option<&ProtoRect>) -> Option<Rect> {
    let r = r?;
    Rect::checked(r.x0, r.y0, r.x1, r.y1).ok()
}

fn netted_row_box(rows: &Rows, row_name: &str) -> Option<Rect> {
    let mut rects = Vec::new();
    for owner in &rows.owners {
        if owner.row != row_name {
            continue;
        }
        let Ok(idx) = usize::try_from(owner.shape) else {
            continue;
        };
        let Some(shape) = rows.shapes.get(idx) else {
            continue;
        };
        if shape.net.is_empty() {
            continue;
        }
        if let Some(r) = rect_of(shape.rect.as_option()) {
            rects.push(r);
        }
    }
    Rect::bounding(rects)
}

enum LineEvalError {
    MissingSupport(String),
    NonQuarterMidpoint {
        axis: Axis,
        eighth_nm: i128,
        detail: String,
    },
}

fn format_eighth_nm(eighth_nm: i128) -> String {
    let sign = if eighth_nm < 0 { "-" } else { "" };
    let mag = eighth_nm.unsigned_abs();
    let whole = mag / 8;
    let frac = match mag % 8 {
        0 => "",
        1 => ".125",
        2 => ".25",
        3 => ".375",
        4 => ".5",
        5 => ".625",
        6 => ".75",
        _ => ".875",
    };
    format!("{sign}{whole}{frac} nm")
}

fn parse_edge(word: &str) -> Result<port::Edge, String> {
    match word {
        "top" => Ok(port::Edge::TOP),
        "bottom" => Ok(port::Edge::BOTTOM),
        "left" => Ok(port::Edge::LEFT),
        "right" => Ok(port::Edge::RIGHT),
        other => Err(format!("unknown edge {other:?}")),
    }
}

fn edge_word(edge: port::Edge) -> &'static str {
    match edge {
        port::Edge::LEFT => "left",
        port::Edge::RIGHT => "right",
        port::Edge::TOP => "top",
        port::Edge::BOTTOM => "bottom",
        port::Edge::EDGE_UNSPECIFIED => "unspecified",
    }
}

fn edge_axis(edge: port::Edge) -> Axis {
    match edge {
        port::Edge::LEFT | port::Edge::RIGHT => Axis::AXIS_HORIZONTAL,
        port::Edge::TOP | port::Edge::BOTTOM => Axis::AXIS_VERTICAL,
        port::Edge::EDGE_UNSPECIFIED => Axis::AXIS_UNSPECIFIED,
    }
}

fn build_port_groups(top_module: &Module) -> Vec<PortGroup> {
    let mut groups: Vec<PortGroup> = Vec::new();
    let mut active: Option<&str> = None;
    for p in &top_module.ports {
        if p.group.is_empty() {
            active = None;
        } else if active != Some(p.group.as_str()) {
            active = Some(p.group.as_str());
            groups.push(PortGroup {
                name: p.group.clone(),
                ports: vec![p.name.clone()],
                ..Default::default()
            });
        } else if let Some(last) = groups.last_mut() {
            last.ports.push(p.name.clone());
        }
    }
    groups
}

/// Verifies all authored landmarks, `line_at` constraints, and site regions
/// against the finished drawing, returning `Ok(Some(PhysicalInterface))` when
/// an explicit `interface(...)` was authored, `Ok(None)` when no explicit
/// interface was authored (e.g. legacy layout or standalone local `line_at`
/// checks only), or `Err(message)` on any violation.
pub fn check_and_emit(
    drawing: &Drawing,
    inputs: &Inputs,
    expanded: &Expanded,
    lowered_drawn: &Drawn,
    outline: Rect,
) -> Result<Option<PhysicalInterface>, String> {
    let Some(authored) = expanded.authored_interface.as_option() else {
        return Ok(None);
    };
    let top_module = inputs
        .package
        .modules
        .iter()
        .find(|m| m.name == inputs.package.top)
        .ok_or_else(|| format!("circuit package has no top module {:?}", inputs.package.top))?;
    let empty_graph = Graph::default();
    let graph = expanded.graph.as_option().unwrap_or(&empty_graph);
    let placed_res = drawing
        .rows
        .native
        .as_ref()
        .and_then(|native| native.placed())
        .transpose()
        .map_err(|e| format!("failed to decode finalized placed rows: {e}"))?
        .unwrap_or_default();
    let empty_rows = Rows::default();
    let rows = placed_res.rows.as_option().unwrap_or(&empty_rows);

    let rules = OfferRules::from_tech(&inputs.tech);
    check_and_emit_with_rules(
        authored,
        top_module,
        inputs.part.as_ref(),
        graph,
        lowered_drawn,
        rows,
        outline,
        Some(&rules),
    )
}

/// Pure core of [`check_and_emit`] taking decoded protos directly for a block
/// boundary (also used by unit tests).
pub fn check_and_emit_inner(
    authored: &AuthoredInterface,
    top_module: &Module,
    graph: &Graph,
    lowered_drawn: &Drawn,
    rows: &Rows,
    outline: Rect,
) -> Result<Option<PhysicalInterface>, String> {
    check_and_emit_with_rules(
        authored,
        top_module,
        None,
        graph,
        lowered_drawn,
        rows,
        outline,
        None,
    )
}

/// Pure core of [`check_and_emit`] supporting both block (`part == None`) and
/// private subcell (`part == Some(part)`) boundaries.
pub fn check_and_emit_with_part(
    authored: &AuthoredInterface,
    top_module: &Module,
    part: Option<&Part>,
    graph: &Graph,
    lowered_drawn: &Drawn,
    rows: &Rows,
    outline: Rect,
) -> Result<Option<PhysicalInterface>, String> {
    check_and_emit_with_rules(
        authored,
        top_module,
        part,
        graph,
        lowered_drawn,
        rows,
        outline,
        None,
    )
}

/// Pure core of [`check_and_emit`] supporting explicit PDK `OfferRules` for
/// validating `continuable` offers (grid parity, legal width, and depth).
#[allow(clippy::too_many_arguments)]
pub fn check_and_emit_with_rules(
    authored: &AuthoredInterface,
    top_module: &Module,
    part: Option<&Part>,
    graph: &Graph,
    lowered_drawn: &Drawn,
    rows: &Rows,
    outline: Rect,
    rules: Option<&OfferRules>,
) -> Result<Option<PhysicalInterface>, String> {
    let ctx = EvalContext::new(graph, lowered_drawn, rows);

    // 1. Evaluate all local landmarks in exact signed quarter-nm.
    let mut landmark_defs: HashMap<&str, &AuthoredLine> = HashMap::new();
    for lm in &authored.landmarks {
        if let Some(line) = lm.line.as_option() {
            landmark_defs.insert(lm.name.as_str(), line);
        }
    }
    let mut resolved_landmarks: HashMap<String, (Axis, i128)> = HashMap::new();
    let mut visiting: BTreeSet<String> = BTreeSet::new();
    let mut emitted_landmarks: Vec<Landmark> = Vec::with_capacity(authored.landmarks.len());
    for lm in &authored.landmarks {
        let line = lm
            .line
            .as_option()
            .ok_or_else(|| format!("landmark {:?} has no line definition", lm.name))?;
        let (axis, q) =
            ctx.eval_line(line, &landmark_defs, &mut resolved_landmarks, &mut visiting)?;
        let q_i64 = i64::try_from(q).map_err(|_| {
            format!(
                "landmark {:?} quarter-nm coordinate {q} exceeds 64-bit range",
                lm.name
            )
        })?;
        resolved_landmarks.insert(lm.name.clone(), (axis, q));
        emitted_landmarks.push(Landmark {
            name: lm.name.clone(),
            axis: EnumValue::from(axis),
            coordinate_quarter_nm: q_i64,
            ..Default::default()
        });
    }

    // 2. Verify every `line_at` (both local and guaranteed) in exact quarter-nm.
    let frame_desc = match part {
        Some(p) => format!("subcell `{}` frame", p.name),
        None => format!("block `{}` frame", top_module.name),
    };
    for la in &authored.line_positions {
        let line = la.line.as_option().ok_or_else(|| {
            format!(
                "`line_at` on {} in {frame_desc} failed (missing support): no line definition",
                la.label
            )
        })?;
        let want_axis = la.axis.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
        if let Some(r) = rules
            && r.grid_nm > 0
            && la.at_nm % r.grid_nm != 0
        {
            let coord = if want_axis == Axis::AXIS_VERTICAL {
                "x"
            } else {
                "y"
            };
            return Err(format!(
                "`line_at` on {} in {frame_desc} failed: requested {coord} = {} nm is off the {} \
                 nm manufacturing grid",
                la.label, la.at_nm, r.grid_nm
            ));
        }
        let (actual_axis, actual_q) = match ctx.eval_line_checked(
            line,
            &landmark_defs,
            &mut resolved_landmarks,
            &mut visiting,
        ) {
            Ok(v) => v,
            Err(LineEvalError::MissingSupport(detail)) => {
                return Err(format!(
                    "`line_at` on {} in {frame_desc} failed (missing support): {detail}",
                    la.label
                ));
            }
            Err(LineEvalError::NonQuarterMidpoint {
                axis, eighth_nm, ..
            }) => {
                if want_axis != Axis::AXIS_UNSPECIFIED && axis != want_axis {
                    return Err(format!(
                        "`line_at` on {} in {frame_desc}: orientation mismatch (expected \
                         {want_axis:?}, got {axis:?})",
                        la.label
                    ));
                }
                let coord = if axis == Axis::AXIS_VERTICAL {
                    "x"
                } else {
                    "y"
                };
                return Err(format!(
                    "`line_at` on {} in {frame_desc} failed (wrong coordinate): requested \
                     {coord} = {} nm, measured {coord} = {}",
                    la.label,
                    la.at_nm,
                    format_eighth_nm(eighth_nm)
                ));
            }
        };
        if want_axis != Axis::AXIS_UNSPECIFIED && actual_axis != want_axis {
            return Err(format!(
                "`line_at` on {} in {frame_desc}: orientation mismatch (expected {want_axis:?}, \
                 got {actual_axis:?})",
                la.label
            ));
        }
        let target_q = i128::from(la.at_nm) * 4;
        if actual_q != target_q {
            let coord = if actual_axis == Axis::AXIS_VERTICAL {
                "x"
            } else {
                "y"
            };
            return Err(format!(
                "`line_at` on {} in {frame_desc} failed (wrong coordinate): requested {coord} = \
                 {} nm, measured {coord} = {}",
                la.label,
                la.at_nm,
                format_quarter_nm(actual_q)
            ));
        }
    }

    if !authored.explicit_interface {
        return Ok(None);
    }

    if part.is_some() && !authored.connects.is_empty() {
        return Err(
            "private subcell interface cannot declare `requires_from_parent`: only blocks author \
             parent wiring requirements"
                .to_string(),
        );
    }

    // 3. Assemble every port and verify region invariants + same-layer interior
    //    disjointness across all sites (within one port and across ports).
    let mut assemblies_by_port: BTreeMap<String, (bool, Vec<SiteAssembly>)> = BTreeMap::new();
    let mut whole_forwards_by_port: HashMap<String, (String, String, Vec<String>)> = HashMap::new();
    let mut sites_by_layer: HashMap<String, Vec<(String, String, Region)>> = HashMap::new();
    for ap in &authored.ports {
        let mut assemblies: Vec<SiteAssembly> = Vec::with_capacity(ap.sites.len());
        for asite in &ap.sites {
            let assembly = ctx.assemble_site(&ap.name, asite)?;
            let same_layer = sites_by_layer
                .entry(assembly.site.layer.clone())
                .or_default();
            for (prev_port, prev_key, prev_reg) in same_layer.iter() {
                if prev_reg.overlaps_interior(&assembly.region) {
                    if *prev_port == ap.name {
                        return Err(format!(
                            "port `{}`: sites {:?} and {:?} have intersecting interiors on layer \
                             {:?}",
                            ap.name, prev_key, assembly.site.key, assembly.site.layer
                        ));
                    }
                    return Err(format!(
                        "port `{prev_port}` site {prev_key:?} and port `{}` site {:?} have \
                         intersecting interiors on layer {:?}",
                        ap.name, assembly.site.key, assembly.site.layer
                    ));
                }
            }
            same_layer.push((
                ap.name.clone(),
                assembly.site.key.clone(),
                assembly.region.clone(),
            ));
            assemblies.push(assembly);
        }
        let single_unnamed_site =
            !ap.named_sites && assemblies.len() == 1 && assemblies[0].site.key.is_empty();
        if let Some(wf) = ap.whole_forward.as_option() {
            let all_keys: Vec<String> = assemblies.iter().map(|a| a.site.key.clone()).collect();
            whole_forwards_by_port.insert(
                ap.name.clone(),
                (wf.instance.clone(), wf.child_port.clone(), all_keys),
            );
        }
        assemblies_by_port.insert(ap.name.clone(), (single_unnamed_site, assemblies));
    }

    // 3b. Resolve and reconcile all active `continuable(...)` and `reaches(...)`
    //     offers per `(port, site)`: designate the single straight strip,
    //     compute its maximal continuous full-width interval, verify edge
    //     coverage (and router-support rules for `continuable` only), enforce
    //     single-designation agreement across declarations on the same site,
    //     reject duplicate explicit `reaches` offers on the same `(port, site,
    //     side)`, and populate `Site.designated` + `MatingOfferGuarantee`.
    struct SiteOfferState {
        strip: (Axis, Rect),
        first_label: String,
        merged_ends: BTreeMap<i32, (port::Edge, bool)>,
        explicit_reaches: BTreeMap<i32, String>,
    }
    let mut offer_states: BTreeMap<(String, String), SiteOfferState> = BTreeMap::new();
    let mut seen_continuables: BTreeSet<(String, String)> = BTreeSet::new();

    let format_axis = |axis: Axis| match axis {
        Axis::AXIS_HORIZONTAL => "horizontal",
        Axis::AXIS_VERTICAL => "vertical",
        Axis::AXIS_UNSPECIFIED => "unspecified",
    };

    for ac in &authored.continuables {
        let site_desc = if ac.site_key.is_empty() {
            format!("port {:?}", ac.port)
        } else {
            format!("port {:?} site {:?}", ac.port, ac.site_key)
        };
        let decl_label = if ac.label.is_empty() {
            format!("`continuable` on {site_desc}")
        } else {
            format!("`{}`", ac.label)
        };
        if !seen_continuables.insert((ac.port.clone(), ac.site_key.clone())) {
            return Err(format!(
                "duplicate active `continuable` guarantee on {site_desc}: one site offers at most \
                 one continuable conductor"
            ));
        }
        let Some((_, port_assemblies)) = assemblies_by_port.get(&ac.port) else {
            return Err(format!(
                "`continuable` references unknown port {:?}",
                ac.port
            ));
        };
        let Some(assembly) = port_assemblies.iter().find(|a| a.site.key == ac.site_key) else {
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
        let (axis, seed_rect) = ctx.resolve_offer_seed(
            "`continuable`",
            &ac.port,
            &ac.site_key,
            ac.along.as_option(),
            assembly,
            &to_edges,
            outline,
        )?;
        let strip = assembly
            .region
            .maximal_strip(axis, &seed_rect)
            .ok_or_else(|| {
                format!(
                    "`continuable` on {site_desc} (layer {:?}): selected strip ({}, {})-({}, {}) \
                     nm is not contained in the site's metal region",
                    assembly.site.layer, seed_rect.x0, seed_rect.y0, seed_rect.x1, seed_rect.y1
                )
            })?;
        if strip.x0 >= strip.x1 || strip.y0 >= strip.y1 {
            return Err(format!(
                "`continuable` on {site_desc} (layer {:?}): designated strip has zero area",
                assembly.site.layer
            ));
        }
        let (across, depth, promised_edges) = match axis {
            Axis::AXIS_HORIZONTAL => (
                strip.y1 - strip.y0,
                strip.x1 - strip.x0,
                if to_edges.is_empty() {
                    vec![port::Edge::LEFT, port::Edge::RIGHT]
                } else {
                    to_edges.clone()
                },
            ),
            Axis::AXIS_VERTICAL => (
                strip.x1 - strip.x0,
                strip.y1 - strip.y0,
                if to_edges.is_empty() {
                    vec![port::Edge::BOTTOM, port::Edge::TOP]
                } else {
                    to_edges.clone()
                },
            ),
            Axis::AXIS_UNSPECIFIED => {
                return Err(format!(
                    "`continuable` on {site_desc}: designated strip has unspecified orientation"
                ));
            }
        };
        for &edge in &promised_edges {
            let (actual, expected) = match edge {
                port::Edge::LEFT => (strip.x0, outline.x0),
                port::Edge::RIGHT => (strip.x1, outline.x1),
                port::Edge::BOTTOM => (strip.y0, outline.y0),
                port::Edge::TOP => (strip.y1, outline.y1),
                port::Edge::EDGE_UNSPECIFIED => continue,
            };
            if actual != expected {
                return Err(format!(
                    "`continuable` on {site_desc} (layer {:?}): strip ({}, {})-({}, {}) nm does \
                     not reach promised {:?} outline edge (strip ends at {actual} nm, outline \
                     edge is {expected} nm)",
                    assembly.site.layer,
                    strip.x0,
                    strip.y0,
                    strip.x1,
                    strip.y1,
                    edge_word(edge)
                ));
            }
        }
        // Router-support checks apply only to `continuable`: legal grid, legal
        // width, even grid steps across the strip (centre on grid), and
        // half-width depth (d >= w/2).
        if let Some(offer_rules) = rules {
            let g = offer_rules.grid_nm;
            if g > 0 {
                for (coord_name, val) in [
                    ("x0", strip.x0),
                    ("y0", strip.y0),
                    ("x1", strip.x1),
                    ("y1", strip.y1),
                ] {
                    if val % g != 0 {
                        return Err(format!(
                            "`continuable` on {site_desc} (layer {:?}): strip {coord_name} = \
                             {val} nm is not on the {g} nm manufacturing grid (strip ({}, {})-\
                             ({}, {}) nm)",
                            assembly.site.layer, strip.x0, strip.y0, strip.x1, strip.y1
                        ));
                    }
                }
                if let Some(&min_w) = offer_rules.min_widths.get(&assembly.site.layer)
                    && across < min_w
                {
                    return Err(format!(
                        "`continuable` on {site_desc} (layer {:?}): strip width {across} nm is \
                         narrower than minimum width {min_w} nm (strip ({}, {})-({}, {}) nm)",
                        assembly.site.layer, strip.x0, strip.y0, strip.x1, strip.y1
                    ));
                }
                if across % (2 * g) != 0 {
                    return Err(format!(
                        "`continuable` on {site_desc} (layer {:?}): strip width {across} nm is \
                         not an even multiple of the {g} nm manufacturing grid (strip ({}, {})-\
                         ({}, {}) nm); continuation routing requires the strip centreline to lie \
                         on a grid point",
                        assembly.site.layer, strip.x0, strip.y0, strip.x1, strip.y1
                    ));
                }
            }
        }
        if 2 * i128::from(depth) < i128::from(across) {
            return Err(format!(
                "`continuable` on {site_desc} (layer {:?}): strip depth {depth} nm is less than \
                 half its width {across} nm (needs at least {} nm; strip ({}, {})-({}, {}) nm); \
                 continuation anchoring requires depth >= width / 2",
                assembly.site.layer,
                (across + 1) / 2,
                strip.x0,
                strip.y0,
                strip.x1,
                strip.y1
            ));
        }

        let key = (ac.port.clone(), ac.site_key.clone());
        let state = offer_states.entry(key).or_insert_with(|| SiteOfferState {
            strip: (axis, strip),
            first_label: decl_label.clone(),
            merged_ends: BTreeMap::new(),
            explicit_reaches: BTreeMap::new(),
        });
        for &side in &promised_edges {
            state
                .merged_ends
                .insert(EnumValue::from(side).to_i32(), (side, true));
        }
    }

    for ar in &authored.reaches {
        let site_desc = if ar.site_key.is_empty() {
            format!("port {:?}", ar.port)
        } else {
            format!("port {:?} site {:?}", ar.port, ar.site_key)
        };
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
        let Some((_, port_assemblies)) = assemblies_by_port.get(&ar.port) else {
            return Err(format!(
                "{decl_label} references unknown port {:?}",
                ar.port
            ));
        };
        let Some(assembly) = port_assemblies.iter().find(|a| a.site.key == ar.site_key) else {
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
        let (axis, seed_rect) = ctx.resolve_offer_seed(
            &decl_label,
            &ar.port,
            &ar.site_key,
            ar.along.as_option(),
            assembly,
            &to_edges,
            outline,
        )?;
        let strip = assembly
            .region
            .maximal_strip(axis, &seed_rect)
            .ok_or_else(|| {
                format!(
                    "{decl_label} on {site_desc} (layer {:?}): selected strip ({}, {})-({}, {}) \
                     nm is not contained in the site's metal region",
                    assembly.site.layer, seed_rect.x0, seed_rect.y0, seed_rect.x1, seed_rect.y1
                )
            })?;
        if strip.x0 >= strip.x1 || strip.y0 >= strip.y1 {
            return Err(format!(
                "{decl_label} on {site_desc} (layer {:?}): designated strip has zero area",
                assembly.site.layer
            ));
        }
        // Geometric mating check: full-width coverage by the site up to and
        // including every offered local outline edge, with positive depth.
        // Router-support depth/grid checks do NOT apply to plain `reaches`.
        for &edge in &to_edges {
            let (actual, expected) = match edge {
                port::Edge::LEFT => (strip.x0, outline.x0),
                port::Edge::RIGHT => (strip.x1, outline.x1),
                port::Edge::BOTTOM => (strip.y0, outline.y0),
                port::Edge::TOP => (strip.y1, outline.y1),
                port::Edge::EDGE_UNSPECIFIED => continue,
            };
            if actual != expected {
                return Err(format!(
                    "{decl_label} on {site_desc} (layer {:?}): strip ({}, {})-({}, {}) nm does \
                     not reach offered {:?} outline edge (strip ends at {actual} nm, outline edge \
                     is {expected} nm)",
                    assembly.site.layer,
                    strip.x0,
                    strip.y0,
                    strip.x1,
                    strip.y1,
                    edge_word(edge)
                ));
            }
        }

        let key = (ar.port.clone(), ar.site_key.clone());
        match offer_states.get_mut(&key) {
            Some(state) => {
                // Reject duplicate explicit `reaches` offers on the same `(port, site, side)`.
                for &edge in &to_edges {
                    let code = EnumValue::from(edge).to_i32();
                    if let Some(prev_label) = state.explicit_reaches.get(&code) {
                        return Err(format!(
                            "duplicate explicit mating offer on {site_desc} side {:?}: \
                             {decl_label} conflicts with earlier {prev_label}",
                            edge_word(edge)
                        ));
                    }
                }
                // Enforce single straight strip designation per site across all
                // active `continuable` and `reaches` declarations.
                if state.strip != (axis, strip) {
                    let (prev_axis, prev_strip) = state.strip;
                    return Err(format!(
                        "conflicting strip designations on {site_desc} (layer {:?}): {} \
                         designates {} strip ({}, {})-({}, {}) nm, whereas {decl_label} \
                         designates {} strip ({}, {})-({}, {}) nm: one site can designate at most \
                         one straight strip",
                        assembly.site.layer,
                        state.first_label,
                        format_axis(prev_axis),
                        prev_strip.x0,
                        prev_strip.y0,
                        prev_strip.x1,
                        prev_strip.y1,
                        format_axis(axis),
                        strip.x0,
                        strip.y0,
                        strip.x1,
                        strip.y1
                    ));
                }
                for &edge in &to_edges {
                    let code = EnumValue::from(edge).to_i32();
                    state.explicit_reaches.insert(code, decl_label.clone());
                    state.merged_ends.entry(code).or_insert((edge, false));
                }
            }
            None => {
                let mut merged_ends = BTreeMap::new();
                let mut explicit_reaches = BTreeMap::new();
                for &edge in &to_edges {
                    let code = EnumValue::from(edge).to_i32();
                    merged_ends.insert(code, (edge, false));
                    explicit_reaches.insert(code, decl_label.clone());
                }
                offer_states.insert(
                    key,
                    SiteOfferState {
                        strip: (axis, strip),
                        first_label: decl_label,
                        merged_ends,
                        explicit_reaches,
                    },
                );
            }
        }
    }

    let mut mating_guarantees: Vec<Guarantee> = Vec::new();
    for ((port_name, site_key), state) in offer_states {
        let Some((_, port_assemblies)) = assemblies_by_port.get_mut(&port_name) else {
            continue;
        };
        let Some(assembly) = port_assemblies.iter_mut().find(|a| a.site.key == site_key) else {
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

    let mut assembled_by_port: BTreeMap<String, (bool, Vec<Site>)> = assemblies_by_port
        .into_iter()
        .map(|(k, (single, list))| (k, (single, list.into_iter().map(|a| a.site).collect())))
        .collect();

    // Emit ports in exact cut order (`part.ports` for private subcells,
    // `top_module.ports` for blocks).
    let mut emitted_ports: Vec<InterfacePort> = Vec::new();
    let mut active_site_keys_by_port: HashMap<String, Vec<String>> = HashMap::new();
    if let Some(sub_part) = part {
        emitted_ports.reserve(sub_part.ports.len());
        for cut_port in &sub_part.ports {
            let Some((single_unnamed_site, sites)) = assembled_by_port.remove(cut_port) else {
                return Err(format!(
                    "authored interface is missing crossing net {cut_port:?} of private subcell \
                     {:?}",
                    sub_part.name
                ));
            };
            let active_keys: Vec<String> = sites
                .iter()
                .filter(|s| !s.optional_site)
                .map(|s| s.key.clone())
                .collect();
            active_site_keys_by_port.insert(cut_port.clone(), active_keys);
            emitted_ports.push(InterfacePort {
                name: cut_port.clone(),
                group: String::new(),
                can_leave_open: false,
                single_unnamed_site,
                sites,
                ..Default::default()
            });
        }
        if let Some((extra, _)) = assembled_by_port.into_iter().next() {
            return Err(format!(
                "authored interface declares net {extra:?} that does not cross private subcell \
                 {:?}",
                sub_part.name
            ));
        }
    } else {
        emitted_ports.reserve(top_module.ports.len());
        for mod_port in &top_module.ports {
            let Some((single_unnamed_site, sites)) = assembled_by_port.remove(&mod_port.name)
            else {
                return Err(format!(
                    "authored interface is missing port {:?} declared by module {:?}",
                    mod_port.name, top_module.name
                ));
            };
            let active_keys: Vec<String> = sites
                .iter()
                .filter(|s| !s.optional_site)
                .map(|s| s.key.clone())
                .collect();
            active_site_keys_by_port.insert(mod_port.name.clone(), active_keys);
            emitted_ports.push(InterfacePort {
                name: mod_port.name.clone(),
                group: mod_port.group.clone(),
                can_leave_open: false,
                single_unnamed_site,
                sites,
                ..Default::default()
            });
        }
        if let Some((extra, _)) = assembled_by_port.into_iter().next() {
            return Err(format!(
                "authored interface declares unknown port {extra:?} not present on module {:?}",
                top_module.name
            ));
        }
    }

    // 4. Emit guarantees (`Abutment` + `PublishedPosition` + `MatingOffer`).
    let mut guarantees: Vec<Guarantee> = Vec::new();
    if !authored.abut_edges.is_empty() {
        let mut edges = Vec::with_capacity(authored.abut_edges.len());
        for word in &authored.abut_edges {
            edges.push(EnumValue::from(parse_edge(word)?));
        }
        guarantees.push(Guarantee {
            kind: Some(guarantee::Kind::Abutment(Box::new(AbutmentGuarantee {
                edges,
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    for la in &authored.line_positions {
        if !la.guaranteed {
            continue;
        }
        let axis = resolved_landmarks
            .get(&la.guaranteed_landmark)
            .map(|(a, _)| *a)
            .unwrap_or_else(|| la.axis.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED));
        guarantees.push(Guarantee {
            kind: Some(guarantee::Kind::PublishedPosition(Box::new(
                PublishedPositionGuarantee {
                    landmark: la.guaranteed_landmark.clone(),
                    axis: EnumValue::from(axis),
                    coordinate_nm: la.at_nm,
                    ..Default::default()
                },
            ))),
            ..Default::default()
        });
    }
    guarantees.extend(mating_guarantees);

    // 5. Emit `ConnectRequirement`s and `WholeForwardRequirement`s.
    let mut requirements: Vec<Requirement> =
        Vec::with_capacity(authored.connects.len() + whole_forwards_by_port.len());
    for ac in &authored.connects {
        if let Some((inst, child_port, _)) = whole_forwards_by_port.get(&ac.port) {
            return Err(format!(
                "cannot attach local `connect(...)` requirement to whole-forwarded port {:?} \
                 (forwarded from `{inst}.{child_port}`): whole-forwarded ports inherit child \
                 requirements unchanged",
                ac.port
            ));
        }
        let (form, site_keys) = match &ac.kind {
            Some(authored_connect::Kind::AllOf(keys)) => {
                (ConnectForm::CONNECT_FORM_ALL_OF, keys.keys.clone())
            }
            Some(authored_connect::Kind::AnyOf(keys)) => {
                (ConnectForm::CONNECT_FORM_ANY_OF, keys.keys.clone())
            }
            Some(authored_connect::Kind::AllSites(true)) => {
                let keys = active_site_keys_by_port
                    .get(&ac.port)
                    .cloned()
                    .unwrap_or_default();
                (ConnectForm::CONNECT_FORM_ALL_OF, keys)
            }
            _ => continue,
        };
        requirements.push(Requirement {
            port: ac.port.clone(),
            origin: MessageField::some(RequirementOrigin {
                source: Some(requirement_origin::Source::Own(Box::default())),
                ..Default::default()
            }),
            kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                form: EnumValue::from(form),
                site_keys,
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    for ep in &emitted_ports {
        if let Some((instance, child_port, site_keys)) = whole_forwards_by_port.get(&ep.name) {
            requirements.push(Requirement {
                port: ep.name.clone(),
                origin: MessageField::some(RequirementOrigin {
                    source: Some(requirement_origin::Source::Child(Box::new(
                        ChildRequirementOrigin {
                            instance: instance.clone(),
                            child_port: child_port.clone(),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                }),
                kind: Some(requirement::Kind::WholeForward(Box::new(
                    WholeForwardRequirement {
                        instance: instance.clone(),
                        child_port: child_port.clone(),
                        site_keys: site_keys.clone(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            });
        }
    }

    Ok(Some(PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: MessageField::none(),
        outline: MessageField::some(proto_rect(outline)),
        port_groups: if part.is_some() {
            Vec::new()
        } else {
            build_port_groups(top_module)
        },
        landmarks: emitted_landmarks,
        ports: emitted_ports,
        guarantees,
        requirements,
        ..Default::default()
    }))
}

fn port_edge_to_side(edge: port::Edge) -> Option<Side> {
    match edge {
        port::Edge::TOP => Some(Side::Top),
        port::Edge::BOTTOM => Some(Side::Bottom),
        port::Edge::LEFT => Some(Side::Left),
        port::Edge::RIGHT => Some(Side::Right),
        port::Edge::EDGE_UNSPECIFIED => None,
    }
}

fn along_side(rect: &Rect, side: Side) -> (i64, i64) {
    match side {
        Side::Top | Side::Bottom => (rect.x0, rect.x1),
        Side::Left | Side::Right => (rect.y0, rect.y1),
    }
}

/// Builds the pre-finishing [`CheckedAbutment`] policy for a layout with an
/// explicit `interface(...)`, binding:
/// 1. Each active `reaches(...)` and `continuable(...)` offer whose designated
///    strip reaches `pre_relax_bbox` on that side to its contributing shapes
///    before G13 relaxation runs.
/// 2. Each genuinely unexported local meeting wire (such as an unexported tap
///    rail continuing to the edge) whose segment and continuation origin
///    sources are not exported anywhere in `authored.ports` or `graph.exports`.
///
/// Offers that fail to resolve or do not reach `pre_relax_bbox` before
/// finishing are omitted so G13 additions cannot manufacture missing original
/// support and `finish`'s `abutment` check rejects unoffered edge metal.
pub fn checked_abutment_policy(
    drawing: &Drawing,
    expanded: &Expanded,
    lowered_drawn: &Drawn,
    pre_relax_bbox: Rect,
) -> CheckedAbutment {
    let Some(authored) = expanded.authored_interface.as_option() else {
        return CheckedAbutment::default();
    };
    if !authored.explicit_interface {
        return CheckedAbutment::default();
    }
    let empty_graph = Graph::default();
    let graph = expanded.graph.as_option().unwrap_or(&empty_graph);
    let placed_res = drawing
        .rows
        .native
        .as_ref()
        .and_then(|native| native.placed())
        .and_then(Result::ok)
        .unwrap_or_default();
    let empty_rows = Rows::default();
    let rows = placed_res.rows.as_option().unwrap_or(&empty_rows);
    checked_abutment_policy_with_shapes(
        authored,
        graph,
        lowered_drawn,
        rows,
        &drawing.cell.shapes,
        pre_relax_bbox,
    )
}

/// Pure core of [`checked_abutment_policy`] taking decoded protos directly
/// (also used by unit tests).
pub fn checked_abutment_policy_inner(
    authored: &AuthoredInterface,
    graph: &Graph,
    lowered_drawn: &Drawn,
    rows: &Rows,
    pre_relax_bbox: Rect,
) -> CheckedAbutment {
    checked_abutment_policy_with_shapes(authored, graph, lowered_drawn, rows, &[], pre_relax_bbox)
}

/// Collects the complete set of exported conductor sources (rails, forwarded
/// child/private-subcell sites, and exported terminal sources), exported
/// routing segments, and exported straight-run owners across both
/// `authored.ports` and `graph.exports`.
fn collect_exported_conductors(
    authored: &AuthoredInterface,
    ctx: &EvalContext<'_>,
) -> (BTreeSet<String>, BTreeSet<String>, BTreeSet<String>) {
    let mut exported_sources: BTreeSet<String> = BTreeSet::new();
    let mut exported_segments: BTreeSet<String> = BTreeSet::new();

    for ap in &authored.ports {
        for asite in &ap.sites {
            for leaf in &asite.leaves {
                match &leaf.kind {
                    Some(authored_access_leaf::Kind::Segments(segs)) => {
                        exported_segments.extend(ctx.expand_authored_segments(segs));
                    }
                    Some(authored_access_leaf::Kind::Rail(rail)) => {
                        if let Some(row) = ctx.row_by_name.get(rail.row.as_str())
                            && let Some(rc) = row.rail.as_option()
                            && !rc.name.is_empty()
                        {
                            exported_sources.insert(rc.name.clone());
                        }
                        exported_segments
                            .extend(ctx.expand_segment_names(&rail.extra_segments, false));
                    }
                    Some(authored_access_leaf::Kind::ChildSite(cs)) if !cs.contact.is_empty() => {
                        exported_sources.insert(cs.contact.clone());
                    }
                    Some(authored_access_leaf::Kind::PinNode(node_name))
                        if !node_name.is_empty() =>
                    {
                        let src = ctx.pin_source_of(node_name);
                        let resolved = if src.is_empty() {
                            node_name.as_str()
                        } else {
                            src
                        };
                        exported_sources.insert(resolved.to_string());
                    }
                    Some(
                        authored_access_leaf::Kind::ChildSite(_)
                        | authored_access_leaf::Kind::PinNode(_),
                    )
                    | None => {}
                }
            }
        }
    }

    for exp in &ctx.graph.exports {
        if let Some(node::Kind::Pin(p)) = ctx
            .nodes
            .get(exp.segment.as_str())
            .and_then(|n| n.kind.as_ref())
        {
            if !p.source.is_empty() {
                exported_sources.insert(p.source.clone());
            }
        } else if exp.run {
            if let Some(members) = ctx.run_segments_of.get(exp.segment.as_str()) {
                exported_segments.extend(members.iter().map(|s| (*s).to_string()));
            } else if !exp.segment.is_empty() {
                exported_segments.insert(exp.segment.clone());
            }
        } else if !exp.segment.is_empty() {
            exported_segments.insert(exp.segment.clone());
        }
        for part in &exp.parts {
            if let Some(node::Kind::Pin(p)) =
                ctx.nodes.get(part.as_str()).and_then(|n| n.kind.as_ref())
            {
                if !p.source.is_empty() {
                    exported_sources.insert(p.source.clone());
                }
            } else if !part.is_empty() {
                exported_segments.insert(part.clone());
            }
        }
    }

    let mut exported_runs: BTreeSet<String> = BTreeSet::new();
    for seg in &exported_segments {
        if let Some(&owner) = ctx.run_owner_of.get(seg.as_str()) {
            exported_runs.insert(owner.to_string());
        }
    }
    (exported_sources, exported_segments, exported_runs)
}

/// Maps every continued routing segment (via either `Pin.continues = true`
/// collinear tracing or legacy `Segment.continues = true` chains) to the set
/// of origin `Pin.source` names it continues.
fn trace_continued_segment_sources(ctx: &EvalContext<'_>) -> BTreeMap<String, BTreeSet<String>> {
    let mut continued: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let aliases = straight_runs::node_aliases(&ctx.graph.nodes);
    let mut pin_source_layer: HashMap<&str, &str> = HashMap::new();
    let mut pin_requests: Vec<(&str, &str)> = Vec::new();
    for n in &ctx.graph.nodes {
        if let Some(node::Kind::Pin(p)) = &n.kind {
            if p.continues {
                pin_requests.push((p.name.as_str(), p.source.as_str()));
            }
            if let Some((_, c)) = ctx.contacts.get(p.source.as_str())
                && let Some(shape) = c.shape.as_option()
            {
                pin_source_layer.insert(p.name.as_str(), shape.layer.as_str());
            } else if let Some(shape) = ctx.pins_by_name.get(p.source.as_str()) {
                pin_source_layer.insert(p.name.as_str(), shape.layer.as_str());
            }
        }
    }

    for (pin_name, source_name) in pin_requests {
        let pin_root = straight_runs::alias_of(&aliases, pin_name);
        let pin_layer = pin_source_layer.get(pin_name).copied();
        for seg in &ctx.graph.segments {
            if let Some(expected_layer) = pin_layer
                && seg.layer != expected_layer
            {
                continue;
            }
            let Some((dir, _)) =
                straight_runs::depart_from(seg, pin_root, |n| straight_runs::alias_of(&aliases, n))
            else {
                continue;
            };
            continued
                .entry(seg.name.clone())
                .or_default()
                .insert(source_name.to_string());
            if let Ok(trace) = straight_runs::trace_collinear_continuation(
                &ctx.graph.segments,
                seg,
                dir,
                pin_root,
                &seg.layer,
                |n| ctx.nodes.get(n).copied(),
                |n| straight_runs::alias_of(&aliases, n),
                |n| pin_source_layer.get(n).copied() == Some(seg.layer.as_str()),
            ) {
                for seg_name in trace.segments {
                    continued
                        .entry(seg_name)
                        .or_default()
                        .insert(source_name.to_string());
                }
            }
        }
    }

    // Legacy `Segment.continues = true` chains starting from `Pin` nodes.
    let legacy_segs: Vec<&Segment> = ctx.graph.segments.iter().filter(|s| s.continues).collect();
    let mut end_sources: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for &seg in &legacy_segs {
        if let Some(node::Kind::Pin(p)) = ctx
            .nodes
            .get(seg.start.as_str())
            .and_then(|n| n.kind.as_ref())
        {
            continued
                .entry(seg.name.clone())
                .or_default()
                .insert(p.source.clone());
            end_sources
                .entry(seg.end.as_str())
                .or_default()
                .insert(p.source.clone());
        }
    }
    let mut changed = true;
    while changed {
        changed = false;
        for &seg in &legacy_segs {
            let Some(incoming) = end_sources.get(seg.start.as_str()).cloned() else {
                continue;
            };
            for src in incoming {
                if continued
                    .entry(seg.name.clone())
                    .or_default()
                    .insert(src.clone())
                {
                    end_sources.entry(seg.end.as_str()).or_default().insert(src);
                    changed = true;
                }
            }
        }
    }

    continued
}

fn checked_abutment_policy_with_shapes(
    authored: &AuthoredInterface,
    graph: &Graph,
    lowered_drawn: &Drawn,
    rows: &Rows,
    own_pre_relax_shapes: &[Shape],
    pre_relax_bbox: Rect,
) -> CheckedAbutment {
    let ctx = EvalContext::new(graph, lowered_drawn, rows);
    let mut assemblies_by_port: BTreeMap<String, Vec<SiteAssembly>> = BTreeMap::new();
    for ap in &authored.ports {
        let mut sites = Vec::new();
        for asite in &ap.sites {
            if let Ok(assembly) = ctx.assemble_site(&ap.name, asite) {
                sites.push(assembly);
            }
        }
        assemblies_by_port.insert(ap.name.clone(), sites);
    }

    let side_idx = |side: Side| match side {
        Side::Top => 0,
        Side::Bottom => 1,
        Side::Left => 2,
        Side::Right => 3,
    };
    let mut by_side: [Vec<EligibleEnd>; 4] = Default::default();

    let mut register_offer =
        |port: &str, assembly: &SiteAssembly, axis: Axis, strip: Rect, edges: &[port::Edge]| {
            if strip.x0 >= strip.x1 || strip.y0 >= strip.y1 {
                return;
            }
            let layer = &assembly.site.layer;
            for &edge in edges {
                let Some(side) = port_edge_to_side(edge) else {
                    continue;
                };
                if edge_axis(edge) != axis {
                    continue;
                }
                if strip.reach(side) != pre_relax_bbox.reach(side) {
                    continue;
                }
                let (strip_lo, strip_hi) = along_side(&strip, side);
                let mut contributors = vec![strip];
                let mut forwarded_instances: Vec<String> = Vec::new();
                let push_if_in_span = |contributors: &mut Vec<Rect>, r: Rect| -> bool {
                    let (lo, hi) = along_side(&r, side);
                    if strip_lo <= lo && hi <= strip_hi {
                        if !contributors.contains(&r) {
                            contributors.push(r);
                        }
                        true
                    } else {
                        false
                    }
                };
                for c in &assembly.contribs {
                    let mut contrib_in_span = false;
                    for &r in &c.rects {
                        if push_if_in_span(&mut contributors, r) {
                            contrib_in_span = true;
                        }
                    }
                    // For forwarded child/subcell sites (e.g. a wrapper forwarding a
                    // child's partial `edge_part(col, "top")`), record the placed
                    // instance so finishing can recover the full backing conductor run
                    // within the offered strip's transverse span without widening the
                    // public access site geometry.
                    if contrib_in_span
                        && let LeafIdentity::ChildSite { instance, .. } = &c.identity
                        && !instance.is_empty()
                        && !forwarded_instances.contains(instance)
                    {
                        forwarded_instances.push(instance.clone());
                    }
                    // For routed segment leaves (e.g. `edge_part(col, "top")`),
                    // segments belonging to the SAME straight run (`Drawn.runs`)
                    // within the strip's transverse span are part of the same
                    // continuous conductor (avoiding false margin failures on the
                    // immediately adjacent collinear segment behind a join).
                    let seg_names: Vec<&str> = match &c.identity {
                        LeafIdentity::Segments {
                            expanded_segments, ..
                        } => expanded_segments.iter().map(String::as_str).collect(),
                        LeafIdentity::Rail { extra_segments, .. } => {
                            extra_segments.iter().map(String::as_str).collect()
                        }
                        _ => Vec::new(),
                    };
                    for seg_name in seg_names {
                        if let Ok((seg_layer, seg_net, seg_rects)) =
                            ctx.segment_shapes(seg_name, true, Some(port))
                            && seg_layer == *layer
                            && (seg_net.is_empty() || seg_net == port)
                        {
                            for r in seg_rects {
                                push_if_in_span(&mut contributors, r);
                            }
                        }
                    }
                }
                by_side[side_idx(side)].push(EligibleEnd {
                    layer: layer.clone(),
                    net: port.to_string(),
                    strip,
                    contributors,
                    forwarded_instances,
                });
            }
        };

    for ac in &authored.continuables {
        let Some(assembly) = assemblies_by_port
            .get(&ac.port)
            .and_then(|sites| sites.iter().find(|a| a.site.key == ac.site_key))
        else {
            continue;
        };
        let to_edges: Vec<port::Edge> = if ac.to_edge.is_empty() {
            Vec::new()
        } else if let Ok(e) = parse_edge(&ac.to_edge) {
            vec![e]
        } else {
            continue;
        };
        let Ok((axis, seed_rect)) = ctx.resolve_offer_seed(
            "`continuable`",
            &ac.port,
            &ac.site_key,
            ac.along.as_option(),
            assembly,
            &to_edges,
            pre_relax_bbox,
        ) else {
            continue;
        };
        let Some(strip) = assembly.region.maximal_strip(axis, &seed_rect) else {
            continue;
        };
        let promised = match axis {
            Axis::AXIS_HORIZONTAL if to_edges.is_empty() => {
                vec![port::Edge::LEFT, port::Edge::RIGHT]
            }
            Axis::AXIS_VERTICAL if to_edges.is_empty() => {
                vec![port::Edge::BOTTOM, port::Edge::TOP]
            }
            Axis::AXIS_HORIZONTAL | Axis::AXIS_VERTICAL => to_edges,
            Axis::AXIS_UNSPECIFIED => continue,
        };
        register_offer(&ac.port, assembly, axis, strip, &promised);
    }

    for ar in &authored.reaches {
        let Some(assembly) = assemblies_by_port
            .get(&ar.port)
            .and_then(|sites| sites.iter().find(|a| a.site.key == ar.site_key))
        else {
            continue;
        };
        let mut to_edges = Vec::with_capacity(ar.to_edges.len());
        let mut ok = !ar.to_edges.is_empty();
        for word in &ar.to_edges {
            if let Ok(e) = parse_edge(word) {
                if !to_edges.contains(&e) {
                    to_edges.push(e);
                }
            } else {
                ok = false;
                break;
            }
        }
        if !ok {
            continue;
        }
        let Ok((axis, seed_rect)) = ctx.resolve_offer_seed(
            "`reaches`",
            &ar.port,
            &ar.site_key,
            ar.along.as_option(),
            assembly,
            &to_edges,
            pre_relax_bbox,
        ) else {
            continue;
        };
        let Some(strip) = assembly.region.maximal_strip(axis, &seed_rect) else {
            continue;
        };
        register_offer(&ar.port, assembly, axis, strip, &to_edges);
    }

    // Preserve the local exception for genuinely unexported local meeting wires
    // (e.g. unexported tap rails continuing to the edge), strictly excluding
    // every segment, straight run, and continuation origin exported in either
    // `authored.ports` (including forwarded child/private-subcell sites, rails,
    // and pin nodes) or `graph.exports`.
    let (exported_sources, exported_segments, exported_runs) =
        collect_exported_conductors(authored, &ctx);
    let continued_sources = trace_continued_segment_sources(&ctx);
    let local_candidates: Vec<(String, Rect, String)> = if !own_pre_relax_shapes.is_empty() {
        own_pre_relax_shapes
            .iter()
            .filter(|s| !s.relaxed_strip)
            .filter_map(|s| {
                rect_of(s.rect.as_option()).map(|r| (s.layer.clone(), r, s.net.clone()))
            })
            .collect()
    } else {
        let mut shapes = Vec::new();
        for owned in &lowered_drawn.shapes {
            if let Some(s) = owned.shape.as_option()
                && let Some(r) = rect_of(s.rect.as_option())
            {
                shapes.push((s.layer.clone(), r, s.net.clone()));
            }
        }
        for row in &rows.rows {
            if let Some(rail) = row.rail.as_option()
                && let Some(s) = rail.shape.as_option()
                && let Some(r) = rect_of(s.rect.as_option())
            {
                shapes.push((s.layer.clone(), r, s.net.clone()));
            }
            for c in &row.contacts {
                if let Some(s) = c.shape.as_option()
                    && let Some(r) = rect_of(s.rect.as_option())
                {
                    shapes.push((s.layer.clone(), r, s.net.clone()));
                }
            }
        }
        shapes
    };
    for to_edge in &lowered_drawn.to_edges {
        let Some(sources) = continued_sources.get(to_edge.segment.as_str()) else {
            continue;
        };
        if exported_segments.contains(to_edge.segment.as_str()) {
            continue;
        }
        if ctx
            .run_owner_of
            .get(to_edge.segment.as_str())
            .is_some_and(|owner| exported_runs.contains(*owner))
        {
            continue;
        }
        if sources.iter().any(|src| exported_sources.contains(src)) {
            continue;
        }
        let Some(side) = to_edge.side.as_known().and_then(port_edge_to_side) else {
            continue;
        };
        let Some(shape) = to_edge.shape.as_option() else {
            continue;
        };
        let Some(wire_rect) = rect_of(shape.rect.as_option()) else {
            continue;
        };
        if wire_rect.reach(side) != pre_relax_bbox.reach(side) {
            continue;
        }
        let mut end = EligibleEnd {
            layer: shape.layer.clone(),
            net: shape.net.clone(),
            strip: wire_rect,
            contributors: vec![wire_rect],
            forwarded_instances: Vec::new(),
        };
        end.collect_in_span_contributors(
            side,
            local_candidates
                .iter()
                .filter(|(layer, _, net)| *layer == shape.layer && *net == shape.net)
                .map(|(_, r, _)| *r),
        );
        by_side[side_idx(side)].push(end);
    }

    let sides = [Side::Top, Side::Bottom, Side::Left, Side::Right]
        .into_iter()
        .zip(by_side)
        .collect();
    CheckedAbutment { sides }
}

/// Verifies every drawn continuation (`Pin.continues = true`) in `expanded`
/// against its offered strip and full-width join using the finalized placed
/// rows and the run's own drawn metal contributions (independent of via pads
/// or fills that may locally widen the net union).
pub fn verify_drawn_continuations(
    drawing: &Drawing,
    expanded: &Expanded,
    lowered_drawn: &Drawn,
) -> Result<(), String> {
    let Some(graph) = expanded.graph.as_option() else {
        return Ok(());
    };
    let has_request = graph.nodes.iter().any(|n| {
        matches!(
            &n.kind,
            Some(node::Kind::Pin(p)) if p.continues
        )
    });
    if !has_request {
        return Ok(());
    }
    let placed_res = drawing
        .rows
        .native
        .as_ref()
        .and_then(|native| native.placed())
        .transpose()
        .map_err(|e| format!("failed to decode finalized placed rows: {e}"))?
        .unwrap_or_default();
    let empty_rows = Rows::default();
    let rows = placed_res.rows.as_option().unwrap_or(&empty_rows);
    verify_drawn_continuations_inner(graph, lowered_drawn, rows)
}

/// Pure core of [`verify_drawn_continuations`] taking decoded protos directly
/// (also used by unit tests).
pub fn verify_drawn_continuations_inner<'a>(
    graph: &'a Graph,
    lowered_drawn: &'a Drawn,
    rows: &'a Rows,
) -> Result<(), String> {
    let ctx = EvalContext::new(graph, lowered_drawn, rows);
    let aliases = straight_runs::node_aliases(&graph.nodes);
    let mut requests: Vec<(&str, &str)> = Vec::new();
    let mut pin_source_layer: HashMap<&str, &str> = HashMap::new();
    for n in &graph.nodes {
        if let Some(node::Kind::Pin(p)) = &n.kind {
            if p.continues {
                requests.push((p.name.as_str(), p.source.as_str()));
            }
            if let Some((_, c)) = ctx.contacts.get(p.source.as_str())
                && let Some(shape) = c.shape.as_option()
            {
                pin_source_layer.insert(p.name.as_str(), shape.layer.as_str());
            } else if let Some(shape) = ctx.pins_by_name.get(p.source.as_str()) {
                pin_source_layer.insert(p.name.as_str(), shape.layer.as_str());
            }
        }
    }
    if requests.is_empty() {
        return Ok(());
    }

    let run_wire_rects = |seg_name: &str, layer: &str| -> Result<(&'a str, Vec<Rect>), String> {
        let owner = ctx.run_owner_of.get(seg_name).copied().unwrap_or("");
        let rects: Vec<Rect> = lowered_drawn
            .shapes
            .iter()
            .filter(|owned| {
                if owner.is_empty() {
                    owned.owner == seg_name
                } else {
                    owned.owner == owner
                }
            })
            .filter_map(|owned| owned.shape.as_option())
            .filter(|shape| shape.layer == layer)
            .filter_map(|shape| rect_of(shape.rect.as_option()))
            .collect();
        if rects.is_empty() {
            let shown_owner = if owner.is_empty() { seg_name } else { owner };
            return Err(format!(
                "drawn continuation check: segment `{seg_name}` (run `{shown_owner}`) has no \
                 drawn wire shape on layer {layer:?}"
            ));
        }
        Ok((owner, rects))
    };

    for (pin_name, source_name) in requests {
        let Some((_, contact)) = ctx.contacts.get(source_name).copied() else {
            return Err(format!(
                "drawn continuation check: requesting pin `{pin_name}` references unknown placed \
                 contact `{source_name}`"
            ));
        };
        let shape = contact.shape.as_option().ok_or_else(|| {
            format!(
                "drawn continuation check: contact `{source_name}` for pin `{pin_name}` has no \
                 shape"
            )
        })?;
        let layer = shape.layer.as_str();
        let (strip, axis) = if contact.checked_site {
            let strip = rect_of(contact.site_designated_rect.as_option()).ok_or_else(|| {
                format!(
                    "drawn continuation check: checked contact `{source_name}` for pin \
                     `{pin_name}` has no designated strip"
                )
            })?;
            let axis = contact
                .site_designated_orientation
                .as_known()
                .unwrap_or(Axis::AXIS_UNSPECIFIED);
            (strip, axis)
        } else if contact.kind.as_known() == Some(ContactKind::RAIL)
            || rows
                .rows
                .iter()
                .any(|r| r.rail.as_option().is_some_and(|c| c.name == source_name))
        {
            let strip = rect_of(shape.rect.as_option()).ok_or_else(|| {
                format!(
                    "drawn continuation check: rail contact `{source_name}` for pin `{pin_name}` \
                     has no rectangle"
                )
            })?;
            let axis = if contact.upright {
                Axis::AXIS_VERTICAL
            } else {
                Axis::AXIS_HORIZONTAL
            };
            (strip, axis)
        } else {
            return Err(format!(
                "drawn continuation check: contact `{source_name}` for pin `{pin_name}` does not \
                 offer a continuable strip"
            ));
        };

        // Find the single outward segment leaving `pin_name` on `layer` using
        // canonical via/junction aliasing matching lowering.
        let pin_root = straight_runs::alias_of(&aliases, pin_name);
        let mut outward: Vec<(&Segment, Direction)> = Vec::new();
        for seg in &graph.segments {
            if seg.layer != layer {
                continue;
            }
            if let Some((dir, _)) =
                straight_runs::depart_from(seg, pin_root, |n| straight_runs::alias_of(&aliases, n))
            {
                outward.push((seg, dir));
            }
        }
        let [(first_seg, dir)] = outward.as_slice() else {
            return Err(format!(
                "drawn continuation check: requesting pin `{pin_name}` on `{source_name}` \
                 expected 1 outward segment on layer {layer:?}, found {}",
                outward.len()
            ));
        };
        let dir = *dir;

        // Check full-width join of the first run against the requested end face.
        let (first_owner, first_rects) = run_wire_rects(&first_seg.name, layer)?;
        let first_box = Rect::bounding(first_rects.iter().copied()).ok_or_else(|| {
            format!(
                "drawn continuation check: empty wire bounds for run `{first_owner}` on layer \
                 {layer:?}"
            )
        })?;
        let joins_end = match dir {
            Direction::RIGHT => first_box.x0 <= strip.x1 && first_box.x1 >= strip.x1,
            Direction::LEFT => first_box.x1 >= strip.x0 && first_box.x0 <= strip.x0,
            Direction::UP => first_box.y0 <= strip.y1 && first_box.y1 >= strip.y1,
            Direction::DOWN => first_box.y1 >= strip.y0 && first_box.y0 <= strip.y0,
            Direction::DIRECTION_UNSPECIFIED => false,
        };
        if !joins_end {
            let shown_owner = if first_owner.is_empty() {
                first_seg.name.as_str()
            } else {
                first_owner
            };
            return Err(format!(
                "drawn continuation check: pin `{pin_name}` on `{source_name}` (layer {layer:?}): \
                 drawn run `{shown_owner}` ({}, {})-({}, {}) nm does not form a full-width join \
                 at the {dir:?} end of strip ({}, {})-({}, {}) nm",
                first_box.x0,
                first_box.y0,
                first_box.x1,
                first_box.y1,
                strip.x0,
                strip.y0,
                strip.x1,
                strip.y1
            ));
        }

        // Trace the full constrained straight path from `pin_name` along `dir`
        // through canonical via/junction aliases matching lowering.
        let trace = straight_runs::trace_collinear_continuation(
            &graph.segments,
            first_seg,
            dir,
            pin_root,
            layer,
            |n| ctx.nodes.get(n).copied(),
            |n| straight_runs::alias_of(&aliases, n),
            |n| pin_source_layer.get(n).copied() == Some(layer),
        )
        .map_err(|err| match err {
            straight_runs::TraceError::Competing { at, segments } => format!(
                "drawn continuation check: pin `{pin_name}` on `{source_name}` meets competing \
                 collinear segments ({}) at `{at}`",
                segments.join(", ")
            ),
            straight_runs::TraceError::Cycle { segment } => format!(
                "drawn continuation check: pin `{pin_name}` on `{source_name}` cycles onto \
                 `{segment}`"
            ),
        })?;

        // Verify every constrained piece's own drawn run rectangles match the
        // strip's exact transverse edges on `layer`, independently of pads.
        for seg_name in &trace.segments {
            let (owner, rects) = run_wire_rects(seg_name, layer)?;
            let shown_owner = if owner.is_empty() {
                seg_name.as_str()
            } else {
                owner
            };
            for r in rects {
                let aligned = match axis {
                    Axis::AXIS_HORIZONTAL => r.y0 == strip.y0 && r.y1 == strip.y1,
                    Axis::AXIS_VERTICAL => r.x0 == strip.x0 && r.x1 == strip.x1,
                    Axis::AXIS_UNSPECIFIED => false,
                };
                if !aligned {
                    return Err(format!(
                        "drawn continuation check: pin `{pin_name}` on `{source_name}` (layer \
                         {layer:?}): constrained segment `{seg_name}` (run `{shown_owner}`) drew \
                         ({}, {})-({}, {}) nm, which does not match strip ({}, {})-({}, {}) nm",
                        r.x0, r.y0, r.x1, r.y1, strip.x0, strip.y0, strip.x1, strip.y1
                    ));
                }
            }
        }
    }
    Ok(())
}
