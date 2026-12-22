// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of line expressions, `axis`, `midline`, `landmark` and
//! `landmark_of`, and of the statements that place and align them, `line_at`
//! and `align_lines`.

use std::collections::BTreeSet;

use crate::document::Span;
use crate::facts::DeviceKind;
use crate::variant::*;

use super::Checker;

#[cfg(test)]
#[path = "line_expressions_tests.rs"]
mod tests;

impl<'a> Checker<'a> {
    /// Resolve a `Landmark` reference through `interface.landmarks`, returning
    /// the resolved non-landmark `LineExpr` if it exists and is acyclic.
    fn resolve_local_landmark<'b>(&'b self, start: &'b LineExpr) -> Option<&'b LineExpr> {
        let iface = self.v.interface.as_ref()?;
        let mut cur = start;
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        while let LineExpr::Landmark { name, .. } = cur {
            if !seen.insert(name.as_str()) {
                return None;
            }
            let next = iface.landmarks.iter().find(|l| l.name == *name)?;
            cur = &next.line;
        }
        Some(cur)
    }

    /// Statically determine a strap's line coordinate when unambiguous from its
    /// joins: straps joining contacts/gates across distinct rows run vertically
    /// (`LineCoord::X`); side-by-side straps run horizontally (`LineCoord::Y`);
    /// diode straps and lone-terminal pin straps have no straight orientation
    /// (`None`).
    fn strap_static_coord(&self, strap: &Strap) -> Option<LineCoord> {
        if strap.is_diode() {
            return None;
        }
        let joins: Vec<&StrapJoin> = strap.joins.iter().flat_map(Item::joins).collect();
        if joins.len() <= 1 {
            return None;
        }
        let mut bands = Vec::new();
        let mut all_sets = true;
        for join in &joins {
            match join {
                StrapJoin::Contacts(c) => bands.push(c.of.band),
                StrapJoin::Gate(g) => bands.push(g.of.band),
                _ => all_sets = false,
            }
        }
        if all_sets {
            bands.dedup();
            if bands.len() > 1 {
                return Some(LineCoord::X);
            }
        }
        Some(LineCoord::Y)
    }

    /// Statically determine whether a `midline` source is known to be
    /// horizontal (`LineCoord::Y`) or vertical (`LineCoord::X`), returning
    /// `None` when orientation depends on placed geometry or expansion.
    fn static_midline_source_coord(&self, src: &MidlineSource) -> Option<LineCoord> {
        match src {
            MidlineSource::Conductor(id, _) => match &self.v.thing(*id).def {
                Def::Wire(_) | Def::Rail(_) => Some(LineCoord::Y),
                Def::Column(_) => Some(LineCoord::X),
                Def::Strap(_) => self.strap_static_coord(self.v.strap_of(*id)),
                _ => None,
            },
            MidlineSource::Site { .. } | MidlineSource::ContactSet(_) => None,
        }
    }

    /// Statically determine whether a line expression is known to be horizontal
    /// (`LineCoord::Y`) or vertical (`LineCoord::X`), returning `None` when
    /// orientation depends on placed child geometry or an unknown/cyclic landmark.
    fn static_line_coord(&self, expr: &LineExpr) -> Option<LineCoord> {
        let resolved = match expr {
            LineExpr::Landmark { .. } => self.resolve_local_landmark(expr)?,
            other => other,
        };
        match resolved {
            LineExpr::Axis { mirror, .. } => {
                let (_, sym) = self.v.mirror_of(*mirror);
                match sym.kind {
                    SymmetryKind::MirrorX => Some(LineCoord::X),
                    SymmetryKind::MirrorY => Some(LineCoord::Y),
                    SymmetryKind::HalfTurn => None,
                }
            }
            LineExpr::Midline { first, second, .. } => match second {
                None => self.static_midline_source_coord(first),
                Some(second) => match (
                    self.static_midline_source_coord(first),
                    self.static_midline_source_coord(second),
                ) {
                    (Some(a), Some(b)) if a == b => Some(a),
                    (Some(_), Some(_)) => None,
                    (Some(a), None) | (None, Some(a)) => Some(a),
                    (None, None) => None,
                },
            },
            LineExpr::Landmark { .. } | LineExpr::LandmarkOf { .. } => None,
        }
    }

    /// Check a line expression (`axis`, `midline`, `landmark`, `landmark_of`).
    pub(super) fn check_line_expr(&mut self, expr: &LineExpr) {
        match expr {
            LineExpr::Axis { mirror, range } => {
                let (_, sym) = self.v.mirror_of(*mirror);
                if sym.within.is_some()
                    || !matches!(sym.kind, SymmetryKind::MirrorX | SymmetryKind::MirrorY)
                {
                    self.fail(
                        *range,
                        format!(
                            "`axis` requires a whole-frame `mirror_x` or `mirror_y`, not {}",
                            self.name(*mirror)
                        ),
                    );
                }
            }
            LineExpr::Midline {
                first,
                second,
                range,
            } => {
                for src in std::iter::once(first.as_ref()).chain(second.as_deref()) {
                    match src {
                        MidlineSource::Conductor(_, _) => {}
                        MidlineSource::Site { pin, range } => {
                            self.check_site_pin(pin, None, *range);
                        }
                        MidlineSource::ContactSet(set) => {
                            self.set(set.of, &set.net, false, set.pins.as_ref(), set.range);
                        }
                    }
                }
                if let Some(second) = second
                    && let (Some(a), Some(b)) = (
                        self.static_midline_source_coord(first),
                        self.static_midline_source_coord(second),
                    )
                    && a != b
                {
                    self.fail(
                        *range,
                        "`midline` requires two parallel conductors, not one horizontal and one \
                         vertical",
                    );
                }
            }
            LineExpr::Landmark { name, range } => {
                let found = self
                    .v
                    .interface
                    .as_ref()
                    .is_some_and(|iface| iface.landmarks.iter().any(|l| l.name == *name));
                if !found {
                    let port_hint = if self
                        .v
                        .interface
                        .as_ref()
                        .is_some_and(|iface| iface.ports.iter().any(|p| p.name == *name))
                        || self.facts.ports.contains_key(name)
                    {
                        " (a port of the same name is not a landmark; declare it in `landmarks`)"
                    } else {
                        ""
                    };
                    self.fail(*range, format!("unknown landmark {name:?}{port_hint}"));
                }
            }
            LineExpr::LandmarkOf { target, range, .. } => match target {
                LandmarkTarget::Instance(inst, inst_range) => {
                    let Some(dev) = self.facts.devices.get(inst) else {
                        self.fail(
                            *inst_range,
                            format!(
                                "`landmark_of` names unknown instance {inst:?}: not a block \
                                 instance of the schematic"
                            ),
                        );
                        return;
                    };
                    if dev.kind != DeviceKind::Instance {
                        self.fail(
                            *inst_range,
                            format!(
                                "`landmark_of` names {inst:?}, which is {}, not a block instance",
                                dev.kind.what()
                            ),
                        );
                        return;
                    }
                    let rows = self.placed_cell_instance_rows(inst);
                    if rows.is_empty() {
                        if let Some((row_id, sub)) = self.intervening_subcell_for_instance(inst) {
                            let row_name = self.name(row_id);
                            let lm_hint = self
                                .subcell_landmarks_hint(sub)
                                .map(|lms| format!(" (available landmarks on `{sub}`: {lms})"))
                                .unwrap_or_default();
                            self.fail(
                                *range,
                                format!(
                                    "`landmark_of` cannot reach through private subcell `{sub}` \
                                     placed in {row_name} to inner instance {inst:?}: use \
                                     `landmark_of({row_name}, \"<landmark>\")`{lm_hint}"
                                ),
                            );
                        } else {
                            self.fail(
                                *range,
                                format!(
                                    "`landmark_of` names instance {inst:?}, which is not placed \
                                     in any active row of cells"
                                ),
                            );
                        }
                    } else if rows.len() > 1 {
                        self.fail(
                            *range,
                            format!(
                                "`landmark_of` names instance {inst:?}, which appears in more \
                                 than one active row of cells"
                            ),
                        );
                    }
                }
                LandmarkTarget::Row(row_id, row_range) => {
                    if !matches!(self.v.thing(*row_id).def, Def::Cells(_)) {
                        self.fail(
                            *row_range,
                            format!(
                                "`landmark_of` requires a block instance name or a row of cells, \
                                 not {}",
                                self.name(*row_id)
                            ),
                        );
                    }
                }
            },
        }
    }

    /// Check a `line_at(line, x = ... | y = ...)` declaration or statement.
    pub(super) fn check_line_at(&mut self, spec: &LineAtSpec) {
        self.check_line_expr(&spec.line);
        if let Some(expected) = self.static_line_coord(&spec.line)
            && expected != spec.coord
        {
            let got = match spec.coord {
                LineCoord::X => "x",
                LineCoord::Y => "y",
            };
            let want = match expected {
                LineCoord::X => "x",
                LineCoord::Y => "y",
            };
            let dir = match expected {
                LineCoord::X => "vertical",
                LineCoord::Y => "horizontal",
            };
            self.fail(
                spec.range,
                format!("`line_at` sets `{got}`, but this line is {dir} and takes `{want}`"),
            );
        }
    }

    /// Check `align_lines(...)` statements: multi-frame only, no statically
    /// vertical lines, no cross-frame midpoints, distinct frames per statement,
    /// and a connected group of aligned frames.
    pub(super) fn check_align_lines(&mut self) {
        let mut statements: Vec<(Span, &[LineExpr])> = Vec::new();
        for s in &self.v.statements {
            if let StatementKind::AlignLines { lines } = &s.kind {
                statements.push((s.range, lines.as_slice()));
            }
        }
        if statements.is_empty() {
            return;
        }
        if self.v.frames.len() < 2 {
            for &(range, _) in &statements {
                self.fail(
                    range,
                    "this `align_lines` aligns frames side by side, but the layout has only one \
                     frame",
                );
            }
            return;
        }
        let mut groups: Vec<(BTreeSet<usize>, Span)> = Vec::new();
        for (range, lines) in statements {
            let mut own: BTreeSet<usize> = BTreeSet::new();
            let mut ok = true;
            for line in lines {
                if self.static_line_coord(line) == Some(LineCoord::X) {
                    self.fail(
                        line.range(),
                        "`align_lines` aligns horizontal lines vertically across frames, not a \
                         vertical line",
                    );
                    ok = false;
                    continue;
                }
                // Check for wires or straps still to be routed.
                let unfixed_conductors: Vec<(Span, Id)> = {
                    let resolved = match line {
                        LineExpr::Landmark { .. } => self.resolve_local_landmark(line),
                        other => Some(other),
                    };
                    if let Some(LineExpr::Midline { first, second, .. }) = resolved {
                        std::iter::once(first.as_ref())
                            .chain(second.as_deref())
                            .filter_map(|src| match src {
                                MidlineSource::Conductor(id, src_range)
                                    if matches!(
                                        self.v.thing(*id).def,
                                        Def::Wire(_) | Def::Strap(_)
                                    ) =>
                                {
                                    Some((*src_range, *id))
                                }
                                _ => None,
                            })
                            .collect()
                    } else {
                        Vec::new()
                    }
                };
                for (src_range, id) in unfixed_conductors {
                    self.fail(
                        src_range,
                        format!(
                            "`align_lines` requires a line fixed during row placement, not {} \
                             which is routed after frames are placed",
                            self.name(id)
                        ),
                    );
                    ok = false;
                }
                let frame_res = self.align_line_frame(line);
                match frame_res {
                    Ok(Some(f)) => {
                        if !own.insert(f) {
                            let frame_desc =
                                self.v.thing(self.v.frames[f]).label.as_ref().map_or_else(
                                    || "the same frame".to_string(),
                                    |label| format!("frame `{label}`"),
                                );
                            self.fail(
                                line.range(),
                                format!(
                                    "more than one line in this `align_lines` belongs to \
                                     {frame_desc}: give at most one horizontal line per frame"
                                ),
                            );
                            ok = false;
                        }
                    }
                    Ok(None) => {
                        ok = false;
                    }
                    Err(msg) => {
                        self.fail(line.range(), msg);
                        ok = false;
                    }
                }
            }
            if !ok || own.len() < 2 {
                continue;
            }
            let (meeting, apart): (Vec<_>, Vec<_>) = groups
                .into_iter()
                .partition(|(g, _)| own.iter().any(|f| g.contains(f)));
            let mut merged = own;
            for (g, _) in meeting {
                merged.extend(g);
            }
            groups = apart;
            groups.push((merged, range));
        }
        if groups.len() > 1 {
            for &(_, range) in &groups[1..] {
                self.fail(
                    range,
                    "these `align_lines` statements align separate groups of frames: connect them \
                     through a shared frame or combine them into one group",
                );
            }
        }
        if let Some((group, range)) = groups.first()
            && group.len() == self.v.frames.len()
            && self.v.align.is_some()
        {
            self.fail(
                *range,
                "`align_lines` already aligns every frame, so `layout(align = ...)` is redundant \
                 and conflicts with it: remove `align` from `layout`",
            );
        }
    }

    /// Determine the single frame index of a line expression used in
    /// `align_lines`, returning `Err` if a `midline(a, b)` spans two frames.
    fn align_line_frame(&self, expr: &LineExpr) -> Result<Option<usize>, String> {
        let source_frame = |src: &MidlineSource| -> Option<usize> {
            match src {
                MidlineSource::Conductor(id, _) => self.v.thing(*id).frame,
                MidlineSource::Site { pin, .. } => {
                    let rows = self.placed_cell_instance_rows(&pin.device);
                    (rows.len() == 1).then(|| rows[0].1)
                }
                MidlineSource::ContactSet(set) => self.v.thing(set.of.band).frame,
            }
        };
        let resolved = match expr {
            LineExpr::Landmark { .. } => match self.resolve_local_landmark(expr) {
                Some(inner) => inner,
                None => return Ok(None),
            },
            other => other,
        };
        match resolved {
            LineExpr::Axis { mirror, .. } => Ok(Some(self.v.mirror_of(*mirror).0)),
            LineExpr::LandmarkOf { target, .. } => match target {
                LandmarkTarget::Instance(inst, _) => {
                    let rows = self.placed_cell_instance_rows(inst);
                    Ok((rows.len() == 1).then(|| rows[0].1))
                }
                LandmarkTarget::Row(row_id, _) => Ok(self.v.thing(*row_id).frame),
            },
            LineExpr::Midline { first, second, .. } => match second {
                None => Ok(source_frame(first)),
                Some(second) => {
                    let fa = source_frame(first);
                    let fb = source_frame(second);
                    match (fa, fb) {
                        (Some(a), Some(b)) if a != b => Err(
                            "`align_lines` cannot align a `midline` that spans two different \
                             frames: pass a line fixed within a single frame"
                                .to_string(),
                        ),
                        (Some(a), Some(_)) => Ok(Some(a)),
                        _ => Ok(None),
                    }
                }
            },
            LineExpr::Landmark { .. } => Ok(None),
        }
    }
}
