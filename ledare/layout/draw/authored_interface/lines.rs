// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Where the authored lines stand, in exact quarter-nm: a wire's, a rail's or a
//! child's own line (`eval_line_source`), a mirror's axis (`eval_mirror`), and
//! the landmarks and midpoints made of them (`eval_line_checked`); the
//! landmarks that the interface publishes (`Landmarks`), and each `line_at` held
//! to them (`verify_line_positions`).

use std::collections::{BTreeSet, HashMap};

use buffa::EnumValue;
use expansion_rust_proto::ledare::stick::{
    AuthoredInterface, AuthoredLine, AuthoredLineAt, AuthoredLineSource, authored_line,
    authored_line_source,
};
use geometry::Rect;
use graph_rust_proto::ledare::routing::{Node, correspondence, node};
use lowering_rust_proto::ledare::lowering::{MirrorAxis, MirrorSource, mirror_source};
use physical_interface::format_quarter_nm;
use physical_interface_rust_proto::ledare::{Axis, Landmark};
use placed_rust_proto::ledare::rows::Rows;

use super::context::EvalContext;
use super::{OfferRules, is_horizontal, rect_of};

impl EvalContext<'_> {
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
                         `landmark_of(part({:?}), \"<landmark>\")`",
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

/// The name of the coordinate at which a line along `axis` stands.
fn coordinate(axis: Axis) -> &'static str {
    if axis == Axis::AXIS_VERTICAL {
        "x"
    } else {
        "y"
    }
}

/// The interface's landmarks as its lines are evaluated: each one's
/// definition by its name, those evaluated, each its axis and its place in
/// quarter-nm, and those whose evaluation is under way, by which a cycle is
/// found.
pub(super) struct Landmarks<'a> {
    defs: HashMap<&'a str, &'a AuthoredLine>,
    resolved: HashMap<String, (Axis, i128)>,
    visiting: BTreeSet<String>,
}

impl<'a> Landmarks<'a> {
    /// Every landmark of `authored` evaluated, in their order, and as the
    /// interface publishes them.
    pub(super) fn evaluated(
        ctx: &EvalContext<'_>,
        authored: &'a AuthoredInterface,
    ) -> Result<(Landmarks<'a>, Vec<Landmark>), String> {
        let mut landmarks = Landmarks {
            defs: authored
                .landmarks
                .iter()
                .filter_map(|lm| lm.line.as_option().map(|line| (lm.name.as_str(), line)))
                .collect(),
            resolved: HashMap::new(),
            visiting: BTreeSet::new(),
        };
        let mut emitted: Vec<Landmark> = Vec::with_capacity(authored.landmarks.len());
        for lm in &authored.landmarks {
            let line = lm
                .line
                .as_option()
                .ok_or_else(|| format!("landmark {:?} has no line definition", lm.name))?;
            let (axis, q) = ctx.eval_line(
                line,
                &landmarks.defs,
                &mut landmarks.resolved,
                &mut landmarks.visiting,
            )?;
            let q_i64 = i64::try_from(q).map_err(|_| {
                format!(
                    "landmark {:?} quarter-nm coordinate {q} exceeds 64-bit range",
                    lm.name
                )
            })?;
            landmarks.resolved.insert(lm.name.clone(), (axis, q));
            emitted.push(Landmark {
                name: lm.name.clone(),
                axis: EnumValue::from(axis),
                coordinate_quarter_nm: q_i64,
                ..Default::default()
            });
        }
        Ok((landmarks, emitted))
    }

    /// The axis of the landmark `name`, if it is one.
    pub(super) fn axis_of(&self, name: &str) -> Option<Axis> {
        self.resolved.get(name).map(|(axis, _)| *axis)
    }
}

/// Holds every `line_at` of `authored`, both local and guaranteed, to where
/// its line stands, in exact quarter-nm; `frame_desc` names the frame whose
/// coordinates they give.
pub(super) fn verify_line_positions(
    ctx: &EvalContext<'_>,
    authored: &AuthoredInterface,
    landmarks: &mut Landmarks<'_>,
    rules: Option<&OfferRules>,
    frame_desc: &str,
) -> Result<(), String> {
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
            let coord = coordinate(want_axis);
            return Err(format!(
                "`line_at` on {} in {frame_desc} failed: requested {coord} = {} nm is off the {} \
                 nm manufacturing grid",
                la.label, la.at_nm, r.grid_nm
            ));
        }
        let evaluated = ctx.eval_line_checked(
            line,
            &landmarks.defs,
            &mut landmarks.resolved,
            &mut landmarks.visiting,
        );
        verify_line_at(la, want_axis, evaluated, frame_desc)?;
    }
    Ok(())
}

/// Holds the `line_at` `la` to its line as `evaluated`: along `want_axis`,
/// where that is given, and at the coordinate that it requests.
fn verify_line_at(
    la: &AuthoredLineAt,
    want_axis: Axis,
    evaluated: Result<(Axis, i128), LineEvalError>,
    frame_desc: &str,
) -> Result<(), String> {
    let mismatch = |axis: Axis| {
        format!(
            "`line_at` on {} in {frame_desc}: orientation mismatch (expected {want_axis:?}, got \
             {axis:?})",
            la.label
        )
    };
    let elsewhere = |axis: Axis, measured: String| {
        let coord = coordinate(axis);
        format!(
            "`line_at` on {} in {frame_desc} failed (wrong coordinate): requested {coord} = {} \
             nm, measured {coord} = {measured}",
            la.label, la.at_nm
        )
    };
    let turned = |axis: Axis| want_axis != Axis::AXIS_UNSPECIFIED && axis != want_axis;
    match evaluated {
        Err(LineEvalError::MissingSupport(detail)) => Err(format!(
            "`line_at` on {} in {frame_desc} failed (missing support): {detail}",
            la.label
        )),
        Err(LineEvalError::NonQuarterMidpoint { axis, .. }) if turned(axis) => Err(mismatch(axis)),
        Err(LineEvalError::NonQuarterMidpoint {
            axis, eighth_nm, ..
        }) => Err(elsewhere(axis, format_eighth_nm(eighth_nm))),
        Ok((axis, _)) if turned(axis) => Err(mismatch(axis)),
        Ok((axis, q)) if q != i128::from(la.at_nm) * 4 => {
            Err(elsewhere(axis, format_quarter_nm(q)))
        }
        Ok(_) => Ok(()),
    }
}
