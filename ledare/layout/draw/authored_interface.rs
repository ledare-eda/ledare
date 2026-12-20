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
    AuthoredAccessLeaf, AuthoredInterface, AuthoredLine, AuthoredLineSource, AuthoredSite,
    Expanded, authored_access_leaf, authored_connect, authored_line, authored_line_source,
};
use geometry::Rect;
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
    DesignatedConductor, Guarantee, InterfacePort, Landmark, PhysicalInterface, PortGroup,
    PublishedPositionGuarantee, Requirement, RequirementOrigin, Site, SiteOrigin,
    WholeForwardRequirement, guarantee, requirement, requirement_origin,
};
use placed_rust_proto::ledare::rows::{Contact, Row, Rows};
use placement_rust_proto::ledare::rows::Placed;

struct EvalContext<'a> {
    graph: &'a Graph,
    drawn: &'a Drawn,
    rows: &'a Rows,
    export_pins: HashMap<(String, String, bool), &'a Shape>,
    run_owner_of: HashMap<&'a str, &'a str>,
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
        for run in &drawn.runs {
            for seg in &run.segments {
                run_owner_of.insert(seg.as_str(), run.name.as_str());
            }
            run_owner_of
                .entry(run.name.as_str())
                .or_insert(run.name.as_str());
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
            .filter_map(|n| node_name(n).map(|name| (name, n)))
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
            points,
            segments,
            nodes,
            contacts,
            row_by_name,
            is_subcell,
            pins_by_name,
        }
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

        if expand_whole_run {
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
                let axis = if contact.site_designated_rect.is_set() {
                    contact
                        .site_designated_orientation
                        .as_known()
                        .filter(|&a| a != Axis::AXIS_UNSPECIFIED)
                        .unwrap_or_else(|| {
                            contact
                                .site_orientation
                                .as_known()
                                .unwrap_or(Axis::AXIS_UNSPECIFIED)
                        })
                } else {
                    contact
                        .site_orientation
                        .as_known()
                        .unwrap_or(Axis::AXIS_UNSPECIFIED)
                };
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
                return Err(format!("cyclic landmark reference involving {name:?}"));
            }
            chain.push(name.as_str());
            let Some(&def) = landmark_defs.get(name.as_str()) else {
                for alias in chain {
                    visiting.remove(alias);
                }
                return Err(format!("unknown local landmark {name:?}"));
            };
            cur = def;
        }
        let label = if cur.label.is_empty() {
            "line"
        } else {
            cur.label.as_str()
        };
        let hint = cur.axis.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
        let result = (|| -> Result<(Axis, i128), String> {
            match &cur.kind {
                Some(authored_line::Kind::LocalLandmark(_)) => {
                    unreachable!("local landmarks resolved iteratively above")
                }
                Some(authored_line::Kind::Single(src)) => self.eval_line_source(src),
                Some(authored_line::Kind::Midpoint(mp)) => {
                    let first = mp
                        .first
                        .as_option()
                        .ok_or_else(|| format!("{label}: missing first midpoint source"))?;
                    let second = mp
                        .second
                        .as_option()
                        .ok_or_else(|| format!("{label}: missing second midpoint source"))?;
                    let (a1, q1) = self.eval_line_source(first)?;
                    let (a2, q2) = self.eval_line_source(second)?;
                    if a1 != a2 {
                        return Err(format!(
                            "{label}: midpoint combines perpendicular lines ({a1:?} and {a2:?})"
                        ));
                    }
                    let sum = q1
                        .checked_add(q2)
                        .ok_or_else(|| format!("{label}: quarter-nm midpoint overflow"))?;
                    if sum % 2 != 0 {
                        return Err(format!(
                            "{label}: midpoint of {} and {} is not representable in exact \
                             quarter-nm",
                            format_quarter_nm(q1),
                            format_quarter_nm(q2)
                        ));
                    }
                    Ok((a1, sum / 2))
                }
                Some(authored_line::Kind::Mirror(mirror)) => self.eval_mirror(hint, mirror),
                None => Err(format!("{label}: missing authored line definition")),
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

    fn assemble_site(
        &self,
        port_name: &str,
        site: &AuthoredSite,
    ) -> Result<(Site, Region), String> {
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
        let designated = if contribs.len() == 1
            && let Some((d_axis, d_rect)) = contribs[0].designated
            && region.contains_rect(&d_rect)
        {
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
        Ok((emitted, region))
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
                    rects.extend(seg_rects);
                }
                Ok(LeafContribData {
                    label: label.to_string(),
                    layer,
                    rects,
                    orientation: orient,
                    origins: Vec::new(),
                    designated: None,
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
                for seg_name in &rail.extra_segments {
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
                    rects.extend(seg_rects);
                }
                Ok(LeafContribData {
                    label: label.to_string(),
                    layer: shape.layer.clone(),
                    rects,
                    orientation: Axis::AXIS_HORIZONTAL,
                    origins: Vec::new(),
                    designated: None,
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
                let rects = if contact.checked_site
                    && let Some(proto_reg) = contact.site_region.as_option()
                {
                    let reg = Region::from_proto_normalized(proto_reg).map_err(|e| {
                        format!(
                            "{site_desc} ({label}): invalid site region on `{}`: {e}",
                            cs.contact
                        )
                    })?;
                    reg.rects().to_vec()
                } else {
                    let r = rect_of(shape.rect.as_option()).ok_or_else(|| {
                        format!(
                            "{site_desc} ({label}): contact `{}` has no rect",
                            cs.contact
                        )
                    })?;
                    vec![r]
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
                Ok(LeafContribData {
                    label: label.to_string(),
                    layer: shape.layer.clone(),
                    rects,
                    orientation,
                    origins,
                    designated,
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
                })
            }
            None => Err(format!("{site_desc} ({label}): missing leaf kind")),
        }
    }
}

struct LeafContribData {
    label: String,
    layer: String,
    rects: Vec<Rect>,
    orientation: Axis,
    origins: Vec<SiteOrigin>,
    designated: Option<(Axis, Rect)>,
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

fn node_name(n: &Node) -> Option<&str> {
    match &n.kind {
        Some(node::Kind::Pin(p)) => Some(p.name.as_str()),
        Some(node::Kind::Junction(j)) => Some(j.name.as_str()),
        Some(node::Kind::Via(v)) => Some(v.name.as_str()),
        Some(node::Kind::Boundary(b)) => Some(b.name.as_str()),
        None => None,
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

fn parse_edge(word: &str) -> Result<port::Edge, String> {
    match word {
        "top" => Ok(port::Edge::TOP),
        "bottom" => Ok(port::Edge::BOTTOM),
        "left" => Ok(port::Edge::LEFT),
        "right" => Ok(port::Edge::RIGHT),
        other => Err(format!("unknown abutment edge {other:?}")),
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
        .unwrap_or_else(Placed::default);
    let empty_rows = Rows::default();
    let rows = placed_res.rows.as_option().unwrap_or(&empty_rows);

    check_and_emit_with_part(
        authored,
        top_module,
        inputs.part.as_ref(),
        graph,
        lowered_drawn,
        rows,
        outline,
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
    check_and_emit_with_part(
        authored,
        top_module,
        None,
        graph,
        lowered_drawn,
        rows,
        outline,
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
    for la in &authored.line_positions {
        let line = la
            .line
            .as_option()
            .ok_or_else(|| format!("`line_at` ({}) has no line definition", la.label))?;
        let want_axis = la.axis.as_known().unwrap_or(Axis::AXIS_UNSPECIFIED);
        let (actual_axis, actual_q) =
            ctx.eval_line(line, &landmark_defs, &mut resolved_landmarks, &mut visiting)?;
        if want_axis != Axis::AXIS_UNSPECIFIED && actual_axis != want_axis {
            return Err(format!(
                "`line_at` on {}: orientation mismatch (expected {want_axis:?}, got {actual_axis:?})",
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
                "`line_at` on {} failed: requested {coord} = {} nm, actual {coord} = {}",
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
    let mut assembled_by_port: BTreeMap<String, (bool, Vec<Site>)> = BTreeMap::new();
    let mut whole_forwards_by_port: HashMap<String, (String, String, Vec<String>)> = HashMap::new();
    let mut sites_by_layer: HashMap<String, Vec<(String, String, Region)>> = HashMap::new();
    for ap in &authored.ports {
        let mut sites: Vec<Site> = Vec::with_capacity(ap.sites.len());
        for asite in &ap.sites {
            let (site, reg) = ctx.assemble_site(&ap.name, asite)?;
            let same_layer = sites_by_layer.entry(site.layer.clone()).or_default();
            for (prev_port, prev_key, prev_reg) in same_layer.iter() {
                if prev_reg.overlaps_interior(&reg) {
                    if *prev_port == ap.name {
                        return Err(format!(
                            "port `{}`: sites {:?} and {:?} have intersecting interiors on layer \
                             {:?}",
                            ap.name, prev_key, site.key, site.layer
                        ));
                    }
                    return Err(format!(
                        "port `{prev_port}` site {prev_key:?} and port `{}` site {:?} have \
                         intersecting interiors on layer {:?}",
                        ap.name, site.key, site.layer
                    ));
                }
            }
            same_layer.push((ap.name.clone(), site.key.clone(), reg));
            sites.push(site);
        }
        let single_unnamed_site = !ap.named_sites && sites.len() == 1 && sites[0].key.is_empty();
        if let Some(wf) = ap.whole_forward.as_option() {
            let all_keys: Vec<String> = sites.iter().map(|s| s.key.clone()).collect();
            whole_forwards_by_port.insert(
                ap.name.clone(),
                (wf.instance.clone(), wf.child_port.clone(), all_keys),
            );
        }
        assembled_by_port.insert(ap.name.clone(), (single_unnamed_site, sites));
    }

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

    // 4. Emit guarantees (`Abutment` + `PublishedPosition`).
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
