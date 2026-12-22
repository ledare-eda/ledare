// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the finished cell drew, as the interface reads it (`EvalContext`): the
//! routing's segments, runs and points, the placed rows' contacts, rails and
//! pins, each by its name, and a segment's own metal (`segment_shapes`).

use std::collections::HashMap;

use cell_rust_proto::ledare::Shape;
use expansion_rust_proto::ledare::stick::AuthoredSegments;
use geometry::Rect;
use graph_rust_proto::ledare::routing::{Graph, Node, Segment, node};
use lowering_rust_proto::ledare::lowering::Drawn;
use placed_rust_proto::ledare::rows::{Contact, Row, Rows};

use super::{is_horizontal, rect_of};

pub(super) struct EvalContext<'a> {
    pub(super) graph: &'a Graph,
    pub(super) drawn: &'a Drawn,
    pub(super) rows: &'a Rows,
    pub(super) export_pins: HashMap<(String, String, bool), &'a Shape>,
    pub(super) run_owner_of: HashMap<&'a str, &'a str>,
    pub(super) run_segments_of: HashMap<&'a str, Vec<&'a str>>,
    pub(super) points: HashMap<&'a str, (i64, i64)>,
    pub(super) segments: HashMap<&'a str, &'a Segment>,
    pub(super) nodes: HashMap<&'a str, &'a Node>,
    pub(super) contacts: HashMap<&'a str, (&'a Row, &'a Contact)>,
    pub(super) row_by_name: HashMap<&'a str, &'a Row>,
    pub(super) is_subcell: HashMap<(&'a str, &'a str), bool>,
    pub(super) pins_by_name: HashMap<&'a str, &'a Shape>,
}

impl<'a> EvalContext<'a> {
    pub(super) fn new(graph: &'a Graph, drawn: &'a Drawn, rows: &'a Rows) -> Self {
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

    pub(super) fn expand_segment_names(
        &self,
        names: &[String],
        expand_whole_run: bool,
    ) -> Vec<String> {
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

    pub(super) fn expand_authored_segments(&self, segs: &AuthoredSegments) -> Vec<String> {
        self.expand_segment_names(&segs.segments, segs.expand_whole_run)
    }

    pub(super) fn pin_source_of<'b>(&'b self, node_name: &'b str) -> &'b str {
        match self.nodes.get(node_name).and_then(|n| n.kind.as_ref()) {
            Some(node::Kind::Pin(p)) => p.source.as_str(),
            _ => node_name,
        }
    }

    /// Collects the finished wire rectangle(s) of `seg_name` on its layer.
    ///
    /// When `expand_whole_run` is true, returns all wire shapes owned by the
    /// segment's straight run in `drawn.shapes`. When false, prefers the exact
    /// realized `Export` shape in `drawn.pins` (when exported for `port_net`)
    /// and otherwise derives the exact segment span from `drawn.shapes` and
    /// `drawn.points`.
    pub(super) fn segment_shapes(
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
}
