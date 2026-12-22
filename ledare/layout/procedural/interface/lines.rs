// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The line expressions, resolved once the script has run: each to its authored
//! line and, where the lowering can hold it to a coordinate, to the source of its
//! `BoundLine`.

use std::collections::{BTreeMap, BTreeSet};

use buffa::{EnumValue, MessageField};
use expansion_rust_proto::ledare::stick::{
    AuthoredChildLandmark, AuthoredChildSite, AuthoredLine, AuthoredLineAt, AuthoredLineMidpoint,
    AuthoredLineSource, AuthoredSegments, authored_line, authored_line_source,
};
use graph_rust_proto::ledare::routing::correspondence;
use lowering_rust_proto::ledare::lowering::{
    BoundLine, LineAxis, LineMidpoint, LineTerm, MirrorAxis, MirrorSource, PlacedLine, bound_line,
    line_term, mirror_source,
};
use physical_interface_rust_proto::ledare::Axis as ProtoAxis;
use placed_rust_proto::ledare::rows::{Row, Rows};
use procedural_host::{Diagnostic, Place};

use super::access::{resolve_pin_set_single_site, segment_orientation};
use super::declared::{
    ScriptLandmarkTarget, ScriptLine, ScriptLineCoord, ScriptMidlineSource, TrackedDecl,
    TrackedDeclKind,
};
use super::placed::{PlacedSiteValue, intervening_subcell_for_instance, subcell_landmarks_hint};
use super::{Scope, Written, bound_u32};
use crate::host::Inputs;
use crate::recorder::Recorder;

/// A line expression resolved: its authored line and, where the lowering can
/// hold it to a coordinate, the source of its `BoundLine`.
type ResolvedLine = (AuthoredLine, Option<bound_line::Source>);

/// A `line_at(...)` that sets a coordinate.
pub(super) struct LineAt<'a> {
    pub line: &'a ScriptLine,
    coord: ScriptLineCoord,
    at_nm: i64,
    pub place: &'a Place,
}

impl<'a> LineAt<'a> {
    /// `decl` as a `line_at(...)`; none where it is another word's or its
    /// coordinate is None, which constrains nothing.
    pub(super) fn of(decl: &'a TrackedDecl) -> Option<Self> {
        match &decl.kind {
            TrackedDeclKind::LineAt {
                line,
                coord,
                value: Some(at_nm),
            } => Some(LineAt {
                line,
                coord: *coord,
                at_nm: *at_nm,
                place: &decl.place,
            }),
            _ => None,
        }
    }
}

/// Writes `at` as a line position and, where the lowering can hold its line, as
/// a `BoundLine`. `guaranteed` names the landmark by which the interface
/// guarantees the position; none for a local statement.
pub(super) fn author_line_at(
    scope: Scope<'_>,
    recorder: &Recorder,
    at: &LineAt<'_>,
    guaranteed: Option<String>,
    written: &mut Written,
    errors: &mut Vec<Diagnostic>,
) {
    if let Some((position, bound)) = resolve_line_at(scope, recorder, at, guaranteed, errors) {
        written.authored.line_positions.push(position);
        written.bound_lines.extend(bound);
    }
}

fn resolve_line_at(
    scope: Scope<'_>,
    recorder: &Recorder,
    at: &LineAt<'_>,
    guaranteed: Option<String>,
    errors: &mut Vec<Diagnostic>,
) -> Option<(AuthoredLineAt, Option<BoundLine>)> {
    let LineAt {
        line,
        coord,
        at_nm,
        place,
    } = *at;
    let (authored_line, _) = resolve_script_line(scope, recorder, line, false, errors)?;
    let (resolved_line, bound_source) = resolve_script_line(scope, recorder, line, true, errors)?;
    let want_axis = match coord {
        ScriptLineCoord::X => ProtoAxis::AXIS_VERTICAL,
        ScriptLineCoord::Y => ProtoAxis::AXIS_HORIZONTAL,
    };
    if let Some(known) = resolved_line.axis.as_known()
        && known != ProtoAxis::AXIS_UNSPECIFIED
        && known != want_axis
    {
        let want_kw = if known == ProtoAxis::AXIS_VERTICAL {
            "x"
        } else {
            "y"
        };
        errors.push(Diagnostic::at(
            place,
            format!(
                "`line_at` sets `{}`, but this line is {:?} and takes `{want_kw}`",
                coord.word(),
                known
            ),
        ));
        return None;
    }
    let label = match &guaranteed {
        Some(landmark) if !landmark.is_empty() => format!("landmark({landmark:?})"),
        _ => authored_line.label.clone(),
    };
    let bound = bound_source.map(|src| BoundLine {
        label: label.clone(),
        axis: EnumValue::from(match coord {
            ScriptLineCoord::X => LineAxis::X,
            ScriptLineCoord::Y => LineAxis::Y,
        }),
        at_nm,
        source: Some(src),
        ..Default::default()
    });
    Some((
        AuthoredLineAt {
            label,
            axis: EnumValue::from(want_axis),
            at_nm,
            line: MessageField::some(authored_line),
            guaranteed: guaranteed.is_some(),
            guaranteed_landmark: guaranteed.unwrap_or_default(),
            start: bound_u32(place.call.start),
            end: bound_u32(place.call.end),
            ..Default::default()
        },
        bound,
    ))
}

/// `kind`, as the line called `label` along `axis`, written at `place`.
fn author_line(
    label: String,
    axis: ProtoAxis,
    place: &Place,
    kind: authored_line::Kind,
) -> AuthoredLine {
    AuthoredLine {
        label,
        axis: EnumValue::from(axis),
        start: bound_u32(place.call.start),
        end: bound_u32(place.call.end),
        kind: Some(kind),
        ..Default::default()
    }
}

/// Resolves a line expression. A local `landmark(...)` stays a reference to
/// its name, or, where `follow_landmarks` is set, is resolved to the line that
/// it names in the end.
pub(super) fn resolve_script_line(
    scope: Scope<'_>,
    recorder: &Recorder,
    line: &ScriptLine,
    follow_landmarks: bool,
    errors: &mut Vec<Diagnostic>,
) -> Option<ResolvedLine> {
    match line {
        ScriptLine::Landmark { name, place } => {
            resolve_landmark(scope, recorder, name, place, follow_landmarks, errors)
        }
        ScriptLine::Axis {
            correspondence,
            place,
        } => resolve_axis(recorder, correspondence, place, errors),
        ScriptLine::LandmarkOf {
            target,
            name,
            place,
        } => {
            let (src, axis, term) =
                resolve_landmark_of_source(scope.inputs, recorder, target, name, place, errors)?;
            Some((
                author_line(
                    src.label.clone(),
                    axis,
                    place,
                    authored_line::Kind::Single(Box::new(src)),
                ),
                term.map(|t| bound_line::Source::Single(Box::new(t))),
            ))
        }
        ScriptLine::Midline {
            first,
            second,
            place,
        } => resolve_midline(scope, recorder, first, second.as_deref(), place, errors),
    }
}

/// Resolves `landmark(name)`, a landmark of the returned interface.
fn resolve_landmark(
    scope: Scope<'_>,
    recorder: &Recorder,
    name: &str,
    place: &Place,
    follow_landmarks: bool,
    errors: &mut Vec<Diagnostic>,
) -> Option<ResolvedLine> {
    let found = scope.landmarks.iter().find(|(n, ..)| n == name);
    let Some((_, target_line, _)) = found else {
        let port_hint = if scope.inputs.module().ports.iter().any(|p| p.name == *name) {
            " (a port of the same name is not a landmark; declare it in `landmarks`)"
        } else {
            ""
        };
        errors.push(Diagnostic::at(
            place,
            format!("unknown landmark {name:?}{port_hint}"),
        ));
        return None;
    };
    if follow_landmarks {
        let mut cur = target_line;
        let mut seen: BTreeSet<&str> = BTreeSet::from([name]);
        while let ScriptLine::Landmark { name: next, .. } = cur {
            if !seen.insert(next.as_str()) {
                return None;
            }
            cur = &scope.landmarks.iter().find(|(n, ..)| n == next)?.1;
        }
        return resolve_script_line(scope, recorder, cur, true, errors);
    }
    Some((
        author_line(
            format!("landmark({name:?})"),
            ProtoAxis::AXIS_UNSPECIFIED,
            place,
            authored_line::Kind::LocalLandmark(name.to_string()),
        ),
        None,
    ))
}

/// Resolves `axis(correspondence)`, the axis of a checked reflection.
fn resolve_axis(
    recorder: &Recorder,
    correspondence: &str,
    place: &Place,
    errors: &mut Vec<Diagnostic>,
) -> Option<ResolvedLine> {
    let matches: Vec<&graph_rust_proto::ledare::routing::Correspondence> = recorder
        .routing
        .graph
        .correspondences
        .iter()
        .filter(|c| c.name == *correspondence)
        .collect();
    let [corr] = matches.as_slice() else {
        errors.push(Diagnostic::at(
            place,
            format!(
                "`axis({correspondence:?})` does not name a unique checked mirror \
                 correspondence (found {})",
                matches.len()
            ),
        ));
        return None;
    };
    let axis = match corr.transform.as_known() {
        Some(correspondence::Transform::MIRROR_X) => ProtoAxis::AXIS_VERTICAL,
        Some(correspondence::Transform::MIRROR_Y) => ProtoAxis::AXIS_HORIZONTAL,
        Some(correspondence::Transform::HALF_TURN) => {
            errors.push(Diagnostic::at(
                place,
                format!(
                    "`axis({correspondence:?})` names a `half_turn`, not a reflection \
                     mirror (`mirror_x` or `mirror_y`)"
                ),
            ));
            return None;
        }
        _ => {
            errors.push(Diagnostic::at(
                place,
                format!("`axis({correspondence:?})` has unknown transform"),
            ));
            return None;
        }
    };
    let mirror = MirrorAxis {
        name: correspondence.to_string(),
        sources: vec![MirrorSource {
            kind: Some(mirror_source::Kind::Correspondence(
                correspondence.to_string(),
            )),
            ..Default::default()
        }],
        ..Default::default()
    };
    Some((
        author_line(
            format!("axis({correspondence:?})"),
            axis,
            place,
            authored_line::Kind::Mirror(Box::new(mirror.clone())),
        ),
        Some(bound_line::Source::Mirror(Box::new(mirror))),
    ))
}

/// Resolves `midline(first)`, a conductor's centreline, or
/// `midline(first, second)`, the line halfway between two parallel ones.
fn resolve_midline(
    scope: Scope<'_>,
    recorder: &Recorder,
    first: &ScriptMidlineSource,
    second: Option<&ScriptMidlineSource>,
    place: &Place,
    errors: &mut Vec<Diagnostic>,
) -> Option<ResolvedLine> {
    let (s1, a1, t1) = resolve_midline_source(scope, recorder, first, place, errors)?;
    let Some(second) = second else {
        return Some((
            author_line(
                format!("midline({})", s1.label),
                a1,
                place,
                authored_line::Kind::Single(Box::new(s1)),
            ),
            t1.map(|t| bound_line::Source::Single(Box::new(t))),
        ));
    };
    let (s2, a2, t2) = resolve_midline_source(scope, recorder, second, place, errors)?;
    let axis = match (a1, a2) {
        (ProtoAxis::AXIS_UNSPECIFIED, other) | (other, ProtoAxis::AXIS_UNSPECIFIED) => other,
        (a, b) if a == b => a,
        _ => {
            errors.push(Diagnostic::at(
                place,
                format!(
                    "`midline({}, {})` combines perpendicular lines ({a1:?} and {a2:?})",
                    s1.label, s2.label
                ),
            ));
            return None;
        }
    };
    let bound = match (t1, t2) {
        (Some(ft), Some(st)) => Some(bound_line::Source::Midpoint(Box::new(LineMidpoint {
            first: MessageField::some(ft),
            second: MessageField::some(st),
            ..Default::default()
        }))),
        _ => None,
    };
    let label = format!("midline({}, {})", s1.label, s2.label);
    let midpoint = AuthoredLineMidpoint {
        first: MessageField::some(s1),
        second: MessageField::some(s2),
        ..Default::default()
    };
    Some((
        author_line(
            label,
            axis,
            place,
            authored_line::Kind::Midpoint(Box::new(midpoint)),
        ),
        bound,
    ))
}

fn placed_line_term(
    rows: &Rows,
    row: &Row,
    axis: ProtoAxis,
    coord_quarter_nm: i64,
    source_id: String,
) -> LineTerm {
    let frame_offset = if rows.frames.is_empty() {
        0
    } else {
        rows.frames
            .iter()
            .find(|f| f.name == row.frame)
            .map_or(0, |f| f.offset)
    };
    let anchor_offset = match axis {
        ProtoAxis::AXIS_HORIZONTAL => row.offset,
        ProtoAxis::AXIS_VERTICAL => frame_offset,
        ProtoAxis::AXIS_UNSPECIFIED => 0,
    };
    let local_quarter_nm =
        i64::try_from(i128::from(coord_quarter_nm) - 4_i128 * i128::from(anchor_offset))
            .unwrap_or(0);
    LineTerm {
        kind: Some(line_term::Kind::Placed(Box::new(PlacedLine {
            row: row.name.clone(),
            frame: row.frame.clone(),
            local_quarter_nm,
            source_id,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn resolve_landmark_of_source(
    inputs: &Inputs,
    recorder: &Recorder,
    target: &ScriptLandmarkTarget,
    landmark: &str,
    place: &Place,
    errors: &mut Vec<Diagnostic>,
) -> Option<(AuthoredLineSource, ProtoAxis, Option<LineTerm>)> {
    let Some(placed) = recorder.placed.as_ref() else {
        errors.push(Diagnostic::at(
            place,
            "`landmark_of` requires `place_rows` to have been called",
        ));
        return None;
    };
    let (inst_name, expect_subcell) = match target {
        ScriptLandmarkTarget::Instance(i) => (i.as_str(), false),
        ScriptLandmarkTarget::Subcell(i) => (i.as_str(), true),
    };
    let mut found = None;
    for row in &placed.rows.rows {
        if let Some(pi) = row
            .placed_instances
            .iter()
            .find(|p| p.is_subcell == expect_subcell && p.instance == inst_name)
        {
            found = Some((row, pi));
            break;
        }
    }
    let Some((row, pi)) = found else {
        if !expect_subcell {
            if placed.rows.rows.iter().any(|row| {
                row.placed_instances
                    .iter()
                    .any(|p| p.is_subcell && p.instance == inst_name)
            }) {
                errors.push(Diagnostic::at(
                    place,
                    format!(
                        "`landmark_of({inst_name:?}, {landmark:?})`: {inst_name:?} is a private \
                         subcell, not a direct schematic instance; pass the `subcell(...)` \
                         handle, parameterless subcell function, or row handle instead of a string"
                    ),
                ));
                return None;
            }
            if let Some((sub_row, sub_name)) =
                intervening_subcell_for_instance(inputs, recorder, inst_name)
            {
                let lm_hint = subcell_landmarks_hint(inputs, &sub_name)
                    .map(|lms| format!(" (available landmarks on `{sub_name}`: {lms})"))
                    .unwrap_or_default();
                errors.push(Diagnostic::at(
                    place,
                    format!(
                        "`landmark_of({inst_name:?}, {landmark:?})` cannot reach through private \
                         subcell `{sub_name}` placed in row `{sub_row}` to inner instance \
                         {inst_name:?}: use `landmark_of({sub_row}, \"<landmark>\")` or pass the \
                         subcell handle instead{lm_hint}"
                    ),
                ));
                return None;
            }
        }
        errors.push(Diagnostic::at(
            place,
            format!(
                "`landmark_of({inst_name:?}, {landmark:?})`: {} {inst_name:?} has no checked \
                 physical interface as placed",
                if expect_subcell {
                    "private subcell"
                } else {
                    "instance"
                }
            ),
        ));
        return None;
    };
    if !pi.checked {
        errors.push(Diagnostic::at(
            place,
            format!(
                "`landmark_of({inst_name:?}, {landmark:?})`: instance {inst_name:?} does not have \
                 a checked physical interface"
            ),
        ));
        return None;
    }
    let Some(lm) = pi.landmarks.iter().find(|l| l.name == landmark) else {
        let avail: Vec<String> = pi
            .landmarks
            .iter()
            .map(|l| format!("{:?}", l.name))
            .collect();
        errors.push(Diagnostic::at(
            place,
            format!(
                "`landmark_of({inst_name:?}, {landmark:?})`: unknown landmark {landmark:?} on \
                 instance {inst_name:?} (available landmarks: {})",
                if avail.is_empty() {
                    "none".to_string()
                } else {
                    avail.join(", ")
                }
            ),
        ));
        return None;
    };
    let axis = lm.axis.as_known().unwrap_or(ProtoAxis::AXIS_UNSPECIFIED);
    let term = placed_line_term(
        &placed.rows,
        row,
        axis,
        lm.coordinate_quarter_nm,
        format!("{inst_name}.{landmark}"),
    );
    Some((
        AuthoredLineSource {
            label: format!("landmark_of({inst_name:?}, {landmark:?})"),
            kind: Some(authored_line_source::Kind::ChildLandmark(Box::new(
                AuthoredChildLandmark {
                    row: row.name.clone(),
                    instance: inst_name.to_string(),
                    landmark: landmark.to_string(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        },
        axis,
        Some(term),
    ))
}

fn canonical_run_segment(run_members: &BTreeMap<String, Vec<String>>, seg: &str) -> String {
    run_members
        .get(seg)
        .and_then(|members| members.iter().min())
        .cloned()
        .unwrap_or_else(|| seg.to_string())
}

fn resolve_midline_source(
    scope: Scope<'_>,
    recorder: &Recorder,
    src: &ScriptMidlineSource,
    place: &Place,
    errors: &mut Vec<Diagnostic>,
) -> Option<(AuthoredLineSource, ProtoAxis, Option<LineTerm>)> {
    match src {
        ScriptMidlineSource::Segment {
            thing,
            expand_whole_run,
        } => {
            let axis = segment_orientation(thing);
            // Canonicalize segments sharing one straight run under lowering's
            // chaining rules to a single deterministic representative segment
            // name so duplicate `line_at` validation rejects whole-run aliases.
            let term = LineTerm {
                kind: Some(line_term::Kind::Segment(canonical_run_segment(
                    scope.run_members,
                    &thing.name,
                ))),
                ..Default::default()
            };
            Some((
                AuthoredLineSource {
                    label: thing.name.clone(),
                    kind: Some(authored_line_source::Kind::Segments(Box::new(
                        AuthoredSegments {
                            segments: vec![thing.name.clone()],
                            expand_whole_run: *expand_whole_run,
                            straight_orientation: EnumValue::from(axis),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                },
                axis,
                Some(term),
            ))
        }
        ScriptMidlineSource::Rail { row } => {
            let term = LineTerm {
                kind: Some(line_term::Kind::RailRow(row.clone())),
                ..Default::default()
            };
            Some((
                AuthoredLineSource {
                    label: format!("rail `{row}`"),
                    kind: Some(authored_line_source::Kind::RailRow(row.clone())),
                    ..Default::default()
                },
                ProtoAxis::AXIS_HORIZONTAL,
                Some(term),
            ))
        }
        ScriptMidlineSource::ChildSite { site } => {
            resolve_child_site_midline(recorder, site, place, errors)
        }
        ScriptMidlineSource::PinSet { set } => {
            let site =
                resolve_pin_set_single_site(scope.inputs, recorder, set, None, place, errors)?;
            resolve_child_site_midline(recorder, &site, place, errors)
        }
    }
}

fn resolve_child_site_midline(
    recorder: &Recorder,
    site: &PlacedSiteValue,
    place: &Place,
    errors: &mut Vec<Diagnostic>,
) -> Option<(AuthoredLineSource, ProtoAxis, Option<LineTerm>)> {
    let Some(placed) = recorder.placed.as_ref() else {
        errors.push(Diagnostic::at(
            place,
            "`midline` on a placed site requires `place_rows`",
        ));
        return None;
    };
    let Some(row) = placed.rows.rows.iter().find(|r| r.name == site.row) else {
        errors.push(Diagnostic::at(
            place,
            format!("placed row `{}` not found for {site}", site.row),
        ));
        return None;
    };
    let axis = if site.site_designated_rect.is_some()
        && site.site_designated_orientation != ProtoAxis::AXIS_UNSPECIFIED
    {
        site.site_designated_orientation
    } else {
        site.site_orientation
    };
    let strip_rect = if axis == ProtoAxis::AXIS_UNSPECIFIED {
        None
    } else if let Some(ref r) = site.site_designated_rect {
        (r.x0 < r.x1 && r.y0 < r.y1).then_some(r)
    } else if site.is_rectangle {
        Some(&site.rect)
    } else {
        None
    };
    let Some(strip_rect) = strip_rect else {
        errors.push(Diagnostic::at(
            place,
            format!(
                "`midline({site})` cannot derive a centreline from an undirected or bent site: \
                 publish a named child landmark and reference it with `landmark_of({:?}, \
                 \"<landmark>\")`",
                site.instance
            ),
        ));
        return None;
    };
    let coord_qnm = match axis {
        ProtoAxis::AXIS_HORIZONTAL => {
            i64::try_from(2_i128 * (i128::from(strip_rect.y0) + i128::from(strip_rect.y1))).ok()?
        }
        ProtoAxis::AXIS_VERTICAL => {
            i64::try_from(2_i128 * (i128::from(strip_rect.x0) + i128::from(strip_rect.x1))).ok()?
        }
        ProtoAxis::AXIS_UNSPECIFIED => return None,
    };
    let term = placed_line_term(
        &placed.rows,
        row,
        axis,
        coord_qnm,
        format!("site:{}", site.contact),
    );
    Some((
        AuthoredLineSource {
            label: format!("{site}"),
            kind: Some(authored_line_source::Kind::ChildSite(Box::new(
                AuthoredChildSite {
                    contact: site.contact.clone(),
                    row: site.row.clone(),
                    instance: site.instance.clone(),
                    child_port: site.port.clone(),
                    child_site_key: site.site_key.clone(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        },
        axis,
        Some(term),
    ))
}

/// Refuses each cycle of landmarks that name one another, at the landmark from
/// which it is first met.
pub(super) fn check_landmark_cycles(
    landmarks: &[(String, ScriptLine, Place)],
    errors: &mut Vec<Diagnostic>,
) {
    let lm_map: BTreeMap<&str, &ScriptLine> =
        landmarks.iter().map(|(n, l, _)| (n.as_str(), l)).collect();
    let mut visited: BTreeSet<&str> = BTreeSet::new();
    for (name, _, place) in landmarks {
        if visited.contains(name.as_str()) {
            continue;
        }
        let mut chain: Vec<&str> = Vec::new();
        let mut cur = name.as_str();
        loop {
            if let Some(pos) = chain.iter().position(|&c| c == cur) {
                let mut cyc = chain[pos..].to_vec();
                cyc.push(cur);
                errors.push(Diagnostic::at(
                    place,
                    format!("cyclic landmark definition: {}", cyc.join(" -> ")),
                ));
                break;
            }
            if visited.contains(cur) {
                break;
            }
            chain.push(cur);
            if let Some(ScriptLine::Landmark { name: next, .. }) = lm_map.get(cur) {
                cur = next.as_str();
                continue;
            }
            break;
        }
        for n in chain {
            visited.insert(n);
        }
    }
}

#[cfg(test)]
#[path = "lines_tests.rs"]
mod tests;
