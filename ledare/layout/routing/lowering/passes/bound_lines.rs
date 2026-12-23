// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Bound-line positioning for physical block interfaces:
//!
//! - Exact quarter-nm coordinate transforms across all 8 orthogonal orientations
//!   ([`transform_line`], [`placed_line_from_child`]).
//! - Lowering of `Placed.bound_lines` into exact linear constraints in `i128`
//!   quarter nm ([`constrain`]), supporting single straight conductors,
//!   bisectors of parallel routed/native/placed conductors, placed child
//!   landmarks, native tap rails, and all mirror axis sources matching
//!   `ledare/layout/draw/strips.rs`, checking exact grid/quarter-nm
//!   divisibility without rounding.
//! - Independent post-draw verification ([`verify`], [`verify_line`],
//!   [`measure_term`], [`measure_midpoint_quarter_nm`]) reconstructing line
//!   coordinates directly from finished `Drawn` + placed `Rows` + `pins`
//!   geometry and distinguishing missing support from wrong coordinates.

use std::collections::HashMap;

use constraints::Constraints;
use exact::{Ordered, gcd_wide};
use geometry::{Rect, Transform};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::correspondence::{
    Axis as CorrAxis, Transform as CorrTransform,
};
use graph_rust_proto::ledare::routing::{Correspondence, Graph, Node};
use lowered_rows::{Frame, Row, Rows};
use metric::{Held, Solver};
use placing::{Expr, Footprint};
use proofs::direction;
use request::{BoundLine, GridAxis, LineAxis, LineSource, LineTerm, MirrorSource, PlacedLine};
use results::Drawn;
use routing_ir::horizontal;
use shapes::Shape;

use crate::{Error, across, transform_name};

/// Format a quarter-nm quantity cleanly for diagnostics (e.g., `400 -> "100 nm"`,
/// `401 -> "100.25 nm"`, `-402 -> "-100.5 nm"`).
pub fn format_quarter_nm(quarter_nm: i128) -> String {
    let sign = if quarter_nm < 0 { "-" } else { "" };
    let mag = quarter_nm.unsigned_abs();
    let whole = mag / 4;
    let frac = match mag % 4 {
        0 => "",
        1 => ".25",
        2 => ".5",
        _ => ".75",
    };
    format!("{sign}{whole}{frac} nm")
}

/// Format an eighth-nm quantity cleanly for diagnostics (e.g., `800 -> "100 nm"`,
/// `801 -> "100.125 nm"`, `802 -> "100.25 nm"`, `-807 -> "-100.875 nm"`).
pub fn format_eighth_nm(eighth_nm: i128) -> String {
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

/// Resolved anchor of a [`PlacedLine`] along a parent coordinate axis, shared
/// identically by [`placed_line_from_child`], constraint emission
/// (`placed_line_expr`), and post-draw verification (`measure_placed_line`).
enum PlacedAnchor<'a> {
    Fixed,
    Row(&'a Row),
    Frame(&'a Frame),
}

fn resolve_placed_anchor<'a>(
    axis: LineAxis,
    row: &str,
    frame: &str,
    rows: Option<&'a Rows>,
) -> Result<PlacedAnchor<'a>, String> {
    let row_record = if row.is_empty() {
        None
    } else {
        let rows = rows
            .ok_or_else(|| format!("row '{row}' requires native rows, but the request has none"))?;
        let found = rows
            .rows
            .iter()
            .find(|r| r.name == row)
            .ok_or_else(|| format!("unknown native row '{row}'"))?;
        Some(found)
    };
    let frame_record = if frame.is_empty() {
        None
    } else {
        let rows = rows.ok_or_else(|| {
            format!("frame '{frame}' requires native rows, but the request has none")
        })?;
        let found = rows
            .frames
            .iter()
            .find(|f| f.name == frame)
            .ok_or_else(|| format!("unknown frame '{frame}'"))?;
        if let Some(r) = row_record
            && r.frame != frame
        {
            return Err(format!(
                "row '{}' belongs to frame '{}', not '{frame}'",
                r.name, r.frame
            ));
        }
        Some(found)
    };
    match axis {
        LineAxis::Y => Ok(match row_record {
            Some(r) => PlacedAnchor::Row(r),
            None => PlacedAnchor::Fixed,
        }),
        LineAxis::X => {
            if let Some(f) = frame_record {
                return Ok(PlacedAnchor::Frame(f));
            }
            if let Some(r) = row_record
                && !r.frame.is_empty()
            {
                let rows = rows.expect("row_record came from rows");
                if !rows.frames.is_empty() {
                    let f = rows
                        .frames
                        .iter()
                        .find(|f| f.name == r.frame)
                        .ok_or_else(|| format!("unknown frame '{}'", r.frame))?;
                    return Ok(PlacedAnchor::Frame(f));
                }
            }
            Ok(PlacedAnchor::Fixed)
        }
    }
}

/// Whether `transform` can supply a mirror symmetry axis along `axis`.
/// Per `docs/proposals/done/physical_interface_checks.md`, only `MIRROR_X` supplies
/// an `X` mirror axis and only `MIRROR_Y` supplies a `Y` mirror axis;
/// `HALF_TURN` cannot supply a mirror axis on either axis.
pub fn correspondence_supplies_axis(
    transform: &buffa::EnumValue<CorrTransform>,
    axis: LineAxis,
) -> bool {
    matches!(
        (transform.as_known(), axis),
        (Some(CorrTransform::MIRROR_X), LineAxis::X) | (Some(CorrTransform::MIRROR_Y), LineAxis::Y)
    )
}

/// Whether `correspondence` has a free centre along `axis`.
pub fn correspondence_is_free(correspondence: &Correspondence, axis: LineAxis) -> bool {
    correspondence.free.iter().any(|a| {
        matches!(
            (a.as_known(), axis),
            (Some(CorrAxis::X), LineAxis::X) | (Some(CorrAxis::Y), LineAxis::Y)
        )
    })
}

/// Transform a line `(axis, quarter_nm)` from child coordinates into parent
/// coordinates under orthogonal placement `transform`, exact in `i128` quarter
/// nm. Handles all 8 orientations (4 quarter turns × optional y-mirror) and
/// negative shifts; a 90° or 270° rotation swaps `X` and `Y`.
pub fn transform_line(
    transform: &Transform,
    axis: LineAxis,
    quarter_nm: i128,
) -> Result<(LineAxis, i128), String> {
    let overflow = || "line transform overflows 128 bits".to_string();
    let (x0, y0) = transform.wide_point(0, 0).ok_or_else(overflow)?;
    let (ux, uy) = match axis {
        LineAxis::X => transform.wide_point(1, 0).ok_or_else(overflow)?,
        LineAxis::Y => transform.wide_point(0, 1).ok_or_else(overflow)?,
    };
    let dx = ux.checked_sub(x0).ok_or_else(overflow)?;
    let dy = uy.checked_sub(y0).ok_or_else(overflow)?;
    match (dx, dy) {
        (s, 0) if s == 1 || s == -1 => {
            let scaled = quarter_nm.checked_mul(s).ok_or_else(overflow)?;
            let shift = x0.checked_mul(4).ok_or_else(overflow)?;
            let out = scaled.checked_add(shift).ok_or_else(overflow)?;
            Ok((LineAxis::X, out))
        }
        (0, s) if s == 1 || s == -1 => {
            let scaled = quarter_nm.checked_mul(s).ok_or_else(overflow)?;
            let shift = y0.checked_mul(4).ok_or_else(overflow)?;
            let out = scaled.checked_add(shift).ok_or_else(overflow)?;
            Ok((LineAxis::Y, out))
        }
        _ => Err(format!(
            "unsupported non-orthogonal transform rotation={} mirror={}",
            transform.rotation, transform.mirror
        )),
    }
}

/// Build an offset-invariant [`PlacedLine`] for a child landmark transformed
/// into parent coordinates by `transform` and anchored to `(row, frame)` in
/// `rows`.
///
/// Uses the exact same anchor resolution as constraint emission and post-draw
/// verification: subtracts `4 * row.offset` (when the transformed axis is `Y`
/// and `row` is nonempty) or `4 * frame.offset` (when the transformed axis is
/// `X` and `frame` is nonempty, or `row`'s owning frame when `frame` is empty
/// and `row` names a framed row). The resulting `PlacedLine` stays valid
/// across `place_again` without rewriting and cannot double-count frame
/// offsets.
pub fn placed_line_from_child(
    transform: &Transform,
    child_axis: LineAxis,
    child_quarter_nm: i128,
    row: &str,
    frame: &str,
    rows: Option<&Rows>,
) -> Result<(LineAxis, PlacedLine), String> {
    let (parent_axis, parent_q) = transform_line(transform, child_axis, child_quarter_nm)?;
    let base_nm: i128 = match resolve_placed_anchor(parent_axis, row, frame, rows)? {
        PlacedAnchor::Row(r) => i128::from(r.offset),
        PlacedAnchor::Frame(f) => i128::from(f.offset),
        PlacedAnchor::Fixed => 0,
    };
    let local_q = parent_q
        .checked_sub(
            base_nm
                .checked_mul(4)
                .ok_or_else(|| "base offset overflows 128 bits".to_string())?,
        )
        .ok_or_else(|| "local quarter-nm offset overflows 128 bits".to_string())?;
    let local_quarter_nm = i64::try_from(local_q)
        .map_err(|_| format!("local quarter-nm offset {local_q} past 64 bits"))?;
    Ok((
        parent_axis,
        PlacedLine {
            row: row.into(),
            frame: frame.into(),
            local_quarter_nm,
            source_id: String::new(),
        },
    ))
}

/// Exact affine expression representing `4 * L` in quarter nm:
/// `4 * L = constant_q + sum_{(var, coeff) in terms} coeff * var`,
/// where every variable in `terms` is a solver coordinate in nm.
#[derive(Clone, Debug, Default)]
struct ExprQ {
    constant_q: i128,
    terms: Ordered<String, i128>,
    names: Vec<String>,
}

impl ExprQ {
    fn add_term(&mut self, var: &str, coeff: i128) -> Result<(), Error> {
        if var == "$zero" || coeff == 0 {
            return Ok(());
        }
        let next = self
            .terms
            .get(var)
            .copied()
            .unwrap_or(0)
            .checked_add(coeff)
            .ok_or_else(|| Error::Layout("bound line coefficient overflows 128 bits".into()))?;
        self.terms.insert(var.to_string(), next);
        Ok(())
    }

    fn add_const(&mut self, delta: i128) -> Result<(), Error> {
        self.constant_q = self
            .constant_q
            .checked_add(delta)
            .ok_or_else(|| Error::Layout("bound line constant overflows 128 bits".into()))?;
        Ok(())
    }

    fn add_name(&mut self, name: &str) {
        if !name.is_empty() && !self.names.iter().any(|existing| existing == name) {
            self.names.push(name.to_string());
        }
    }

    fn add_scaled_expr(&mut self, expr: &Expr, scale: i128) -> Result<(), Error> {
        let delta = expr
            .offset
            .checked_mul(scale)
            .ok_or_else(|| Error::Layout("bound line offset overflows 128 bits".into()))?;
        self.add_const(delta)?;
        self.add_term(&expr.variable, scale)
    }

    fn combine(mut self, other: ExprQ) -> Result<ExprQ, Error> {
        self.add_const(other.constant_q)?;
        for (var, coeff) in other.terms.iter() {
            self.add_term(var, *coeff)?;
        }
        for name in other.names {
            self.add_name(&name);
        }
        Ok(self)
    }
}

fn check_target_grid(line: &BoundLine, grid: i128) -> Result<(), Error> {
    if i128::from(line.at_nm) % grid != 0 {
        return Err(Error::Constraint(metric::Error::held(
            Held::OffGrid,
            &format!(
                "{}: bound {} target {} nm is not on the {} nm manufacturing grid",
                line.label,
                line.axis.name(),
                line.at_nm,
                grid
            ),
        )));
    }
    Ok(())
}

/// Emit exact quarter-nm constraints for every [`BoundLine`] in `bound_lines`.
#[allow(clippy::too_many_arguments)]
pub fn constrain<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    bound_lines: &[BoundLine],
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    local_segments: &Ordered<String, Footprint>,
    terminals: &Ordered<String, Shape>,
    native_rows: Option<&Rows>,
    pin_rows: &Ordered<String, String>,
    pin_frames: &Ordered<String, String>,
    rows_at: &Ordered<String, i64>,
    grid: i64,
) -> Result<(), Error> {
    if bound_lines.is_empty() {
        return Ok(());
    }
    let ctx = ConstrainContext {
        graph,
        nodes,
        local_segments,
        terminals,
        native_rows,
        pin_rows,
        pin_frames,
        rows_at,
        grid: i128::from(grid),
    };
    for line in bound_lines {
        if line.label.is_empty() {
            return Err(Error::Layout("bound line label must be nonempty".into()));
        }
        check_target_grid(line, ctx.grid)?;
        match &line.source {
            LineSource::Single(term) => {
                let expr = ctx.term_expr(&line.label, line.axis, term)?;
                let target_q = i128::from(line.at_nm) * 4;
                let reason = format!(
                    "{}: bound {} line at {} nm",
                    line.label,
                    line.axis.name(),
                    line.at_nm
                );
                emit_equation(constraints, expr, target_q, ctx.grid, &reason)?;
            }
            LineSource::Midpoint { first, second } => {
                let a = ctx.term_expr(&line.label, line.axis, first)?;
                let b = ctx.term_expr(&line.label, line.axis, second)?;
                let sum = a.combine(b)?;
                // `(L_a + L_b) / 2 == at_nm`  <=>  `4 * L_a + 4 * L_b == 8 * at_nm`.
                let target_q = i128::from(line.at_nm) * 8;
                let reason = format!(
                    "{}: bound {} midpoint at {} nm",
                    line.label,
                    line.axis.name(),
                    line.at_nm
                );
                emit_equation(constraints, sum, target_q, ctx.grid, &reason)?;
            }
            LineSource::Mirror { name, sources } => {
                let mirror_name = if name.is_empty() {
                    line.label.as_str()
                } else {
                    name.as_str()
                };
                if sources.is_empty() {
                    return Err(Error::Layout(format!(
                        "{}: mirror '{}' has no available sources",
                        line.label, mirror_name
                    )));
                }
                let target_q = i128::from(line.at_nm) * 4;
                for source in sources {
                    let (what, expr) = ctx.mirror_source_expr(&line.label, line.axis, source)?;
                    let reason = format!(
                        "{}: mirror '{}' ({what}) at {} = {} nm",
                        line.label,
                        mirror_name,
                        line.axis.name(),
                        line.at_nm
                    );
                    emit_equation(constraints, expr, target_q, ctx.grid, &reason)?;
                }
            }
        }
    }
    Ok(())
}

/// Stands `axis`, a subcell's own, on the grid (`Placed.grid_axis`): of each
/// pair of rows that it is midway between, twice its height, the two rows'
/// offsets and the constant that the pair carries, is twice one coordinate of
/// the solve's, which stands on the grid as every one does. The coordinate is
/// named as a free centre of the correspondence is, which a conflict's words
/// place at its statement.
pub fn axis_on_grid<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    axis: Option<&GridAxis>,
    grid: i64,
) -> Result<(), Error> {
    let Some(axis) = axis else {
        return Ok(());
    };
    let reason = format!(
        "{}: its axis stands on the {grid} nm grid, so that another frame can stand level with \
         it, unless `exact_gap` pins the gaps between its rows",
        axis.name
    );
    for rows in &axis.midway {
        constraints.summed_sourced(
            &[
                (format!("$centre.{}.y", axis.name), 2),
                (format!("$row.{}", rows.upper), -1),
                (format!("$row.{}", rows.lower), -1),
            ],
            i128::from(rows.twice_nm),
            &reason,
            &[],
            &axis.name,
        )?;
    }
    Ok(())
}

/// Emit the exact bound-line equation for a deferred construction-site-only
/// `MirrorSource::Correspondence` once `site_decide` has assembled the site
/// correspondences and ensured active suppliers exist.
#[allow(clippy::too_many_arguments)]
pub fn constrain_deferred_correspondence<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    line: &BoundLine,
    mirror_name: &str,
    correspondence: &Correspondence,
    terminals: &Ordered<String, Shape>,
    pin_rows: &Ordered<String, String>,
    pin_frames: &Ordered<String, String>,
    rows_at: &Ordered<String, i64>,
    grid: i64,
) -> Result<(), Error> {
    if line.label.is_empty() {
        return Err(Error::Layout("bound line label must be nonempty".into()));
    }
    let grid_w = i128::from(grid);
    check_target_grid(line, grid_w)?;
    let (what, expr) = correspondence_expr(
        &line.label,
        line.axis,
        correspondence,
        None,
        terminals,
        pin_rows,
        pin_frames,
        rows_at,
    )?;
    let target_q = i128::from(line.at_nm) * 4;
    let reason = format!(
        "{}: mirror '{}' ({what}) at {} = {} nm",
        line.label,
        mirror_name,
        line.axis.name(),
        line.at_nm
    );
    emit_equation(constraints, expr, target_q, grid_w, &reason)
}

#[allow(clippy::too_many_arguments)]
fn correspondence_expr(
    label: &str,
    axis: LineAxis,
    c: &Correspondence,
    check_active_nodes: Option<&Ordered<String, Node>>,
    terminals: &Ordered<String, Shape>,
    pin_rows: &Ordered<String, String>,
    pin_frames: &Ordered<String, String>,
    rows_at: &Ordered<String, i64>,
) -> Result<(String, ExprQ), Error> {
    let corr_name = c.name.as_str();
    if !correspondence_supplies_axis(&c.transform, axis) {
        return Err(Error::Layout(format!(
            "{label}: correspondence '{corr_name}' ({}) cannot supply a {} mirror axis",
            transform_name(&c.transform),
            axis.name()
        )));
    }
    if correspondence_is_free(c, axis) {
        if let Some(nodes) = check_active_nodes {
            let has_active_pair = c.pairs.iter().any(|pair| {
                !across(nodes.get(pair.first.as_str()), axis.name())
                    && !across(nodes.get(pair.second.as_str()), axis.name())
            });
            if !has_active_pair {
                return Err(Error::Layout(format!(
                    "{label}: correspondence '{corr_name}' has no active pair along {}",
                    axis.name()
                )));
            }
        }
        let mut expr = ExprQ::default();
        expr.add_term(&format!("$centre.{corr_name}.{}", axis.name()), 4)?;
        return Ok((format!("correspondence '{corr_name}' free centre"), expr));
    }
    let about = c.about.as_option().cloned().unwrap_or_default();
    let (p, q) = (about.first.as_str(), about.second.as_str());
    let (Some(first), Some(second)) = (terminals.get(p), terminals.get(q)) else {
        return Err(Error::Layout(format!(
            "{label}: correspondence '{corr_name}' about ({p}, {q}) must name two native pins"
        )));
    };
    let (first_sum, second_sum) = match axis {
        LineAxis::X => (
            i128::from(first.rect.x0) + i128::from(first.rect.x1),
            i128::from(second.rect.x0) + i128::from(second.rect.x1),
        ),
        LineAxis::Y => (
            i128::from(first.rect.y0) + i128::from(first.rect.y1),
            i128::from(second.rect.y0) + i128::from(second.rect.y1),
        ),
    };
    let pin_bases = match axis {
        LineAxis::Y => pin_rows,
        LineAxis::X => pin_frames,
    };
    let mut expr = ExprQ::default();
    expr.add_const(first_sum + second_sum)?;
    for pin in [p, q] {
        expr.add_name(pin);
        if let Some(base) = pin_bases.get(pin) {
            let at = rows_at
                .get(base.as_str())
                .copied()
                .map(i128::from)
                .ok_or_else(|| Error::Layout(format!("{label}: missing offset for '{base}'")))?;
            expr.add_const(-2 * at)?;
            expr.add_term(base, 2)?;
        }
    }
    Ok((format!("correspondence '{corr_name}' about {p}, {q}"), expr))
}

struct ConstrainContext<'a> {
    graph: &'a Graph,
    nodes: &'a Ordered<String, Node>,
    local_segments: &'a Ordered<String, Footprint>,
    terminals: &'a Ordered<String, Shape>,
    native_rows: Option<&'a Rows>,
    pin_rows: &'a Ordered<String, String>,
    pin_frames: &'a Ordered<String, String>,
    rows_at: &'a Ordered<String, i64>,
    grid: i128,
}

impl<'a> ConstrainContext<'a> {
    fn rows(&self, label: &str, what: &str) -> Result<&'a Rows, Error> {
        self.native_rows.ok_or_else(|| {
            Error::Layout(format!(
                "{label}: {what} requires native rows, but the request has none"
            ))
        })
    }

    fn row_named(&self, label: &str, name: &str) -> Result<&'a Row, Error> {
        let rows = self.rows(label, &format!("row '{name}'"))?;
        rows.rows
            .iter()
            .find(|r| r.name == name)
            .ok_or_else(|| Error::Layout(format!("{label}: unknown native row '{name}'")))
    }

    fn offset_of(&self, label: &str, var: &str) -> Result<i128, Error> {
        self.rows_at
            .get(var)
            .copied()
            .map(i128::from)
            .ok_or_else(|| Error::Layout(format!("{label}: missing offset for '{var}'")))
    }

    fn term_expr(&self, label: &str, axis: LineAxis, term: &LineTerm) -> Result<ExprQ, Error> {
        match term {
            LineTerm::Segment(seg_name) => {
                let seg = self
                    .graph
                    .segments
                    .iter()
                    .find(|s| s.name == *seg_name)
                    .ok_or_else(|| {
                        Error::Layout(format!("{label}: unknown segment '{seg_name}'"))
                    })?;
                let actual = if horizontal(seg) {
                    LineAxis::Y
                } else {
                    LineAxis::X
                };
                if actual != axis {
                    return Err(Error::Layout(format!(
                        "{label}: segment '{seg_name}' runs {} and defines a {}-line, not a {}-line",
                        direction(seg),
                        actual.name(),
                        axis.name()
                    )));
                }
                let fp = self.local_segments.get(seg_name.as_str()).ok_or_else(|| {
                    Error::Layout(format!(
                        "{label}: segment '{seg_name}' has no wire footprint"
                    ))
                })?;
                let (lo, hi) = match axis {
                    LineAxis::Y => (&fp.y0, &fp.y1),
                    LineAxis::X => (&fp.x0, &fp.x1),
                };
                let mut expr = ExprQ::default();
                // `4 * ((lo + hi) / 2) = 2 * lo + 2 * hi`.
                expr.add_scaled_expr(lo, 2)?;
                expr.add_scaled_expr(hi, 2)?;
                expr.add_name(seg_name);
                Ok(expr)
            }
            LineTerm::Node(node_name) => {
                if self.nodes.get(node_name.as_str()).is_none() {
                    return Err(Error::Layout(format!(
                        "{label}: unknown node '{node_name}'"
                    )));
                }
                let mut expr = ExprQ::default();
                expr.add_term(&format!("{node_name}.{}", axis.name()), 4)?;
                expr.add_name(node_name);
                Ok(expr)
            }
            LineTerm::RailRow(row_name) => self.rail_row_expr(label, axis, row_name),
            LineTerm::Placed(placed) => self.placed_line_expr(label, axis, placed),
        }
    }

    fn rail_row_expr(&self, label: &str, axis: LineAxis, row_name: &str) -> Result<ExprQ, Error> {
        if axis != LineAxis::Y {
            return Err(Error::Layout(format!(
                "{label}: native tap rail '{row_name}' defines a y-line, not an x-line"
            )));
        }
        let row = self.row_named(label, row_name)?;
        let contact = row
            .rail
            .as_ref()
            .ok_or_else(|| Error::Layout(format!("{label}: row '{row_name}' has no tap rail")))?;
        let var = format!("$row.{row_name}");
        let placed_offset = self.offset_of(label, &var)?;
        let r = contact.shape.rect;
        let mut expr = ExprQ::default();
        // `4 * ((y0 + y1) / 2 + ($row - offset)) = 2*(y0 + y1) - 4*offset + 4*$row`.
        expr.add_const(2 * (i128::from(r.y0) + i128::from(r.y1)) - 4 * placed_offset)?;
        expr.add_term(&var, 4)?;
        expr.add_name(&contact.name);
        Ok(expr)
    }

    fn placed_line_expr(
        &self,
        label: &str,
        axis: LineAxis,
        placed: &PlacedLine,
    ) -> Result<ExprQ, Error> {
        let anchor = resolve_placed_anchor(axis, &placed.row, &placed.frame, self.native_rows)
            .map_err(|msg| Error::Layout(format!("{label}: {msg}")))?;
        let mut expr = ExprQ::default();
        expr.add_const(i128::from(placed.local_quarter_nm))?;
        match anchor {
            PlacedAnchor::Fixed => {}
            PlacedAnchor::Row(row) => {
                let var = format!("$row.{}", row.name);
                let _ = self.offset_of(label, &var)?;
                expr.add_term(&var, 4)?;
            }
            PlacedAnchor::Frame(frame) => {
                let var = format!("$frame.{}", frame.name);
                let _ = self.offset_of(label, &var)?;
                expr.add_term(&var, 4)?;
            }
        }
        Ok(expr)
    }

    fn mirror_source_expr(
        &self,
        label: &str,
        axis: LineAxis,
        source: &MirrorSource,
    ) -> Result<(String, ExprQ), Error> {
        match source {
            MirrorSource::FrameOrigin(frame_name) => {
                if axis != LineAxis::X {
                    return Err(Error::Layout(format!(
                        "{label}: frame origin mirror defines an x-line, not a y-line"
                    )));
                }
                let has_frames = self.native_rows.is_some_and(|r| !r.frames.is_empty());
                if has_frames {
                    if frame_name.is_empty() {
                        return Err(Error::Layout(format!(
                            "{label}: framed layout mirror_x must name a frame"
                        )));
                    }
                    let rows = self.native_rows.expect("checked framed");
                    if !rows.frames.iter().any(|f| f.name == *frame_name) {
                        return Err(Error::Layout(format!(
                            "{label}: unknown frame '{frame_name}'"
                        )));
                    }
                    let var = format!("$frame.{frame_name}");
                    let _ = self.offset_of(label, &var)?;
                    let mut expr = ExprQ::default();
                    expr.add_term(&var, 4)?;
                    Ok((format!("frame '{frame_name}' origin"), expr))
                } else {
                    if !frame_name.is_empty() {
                        return Err(Error::Layout(format!(
                            "{label}: unknown frame '{frame_name}' (layout has no frames)"
                        )));
                    }
                    Ok(("frame origin".into(), ExprQ::default()))
                }
            }
            MirrorSource::RailRow(row_name) => {
                let expr = self.rail_row_expr(label, axis, row_name)?;
                Ok((format!("rail '{row_name}'"), expr))
            }
            MirrorSource::PassiveRows { upper, lower } => {
                if axis != LineAxis::Y {
                    return Err(Error::Layout(format!(
                        "{label}: passive rows mirror ({upper}, {lower}) defines a y-line, not an x-line"
                    )));
                }
                let rows = self.rows(label, "passive rows mirror")?;
                let _ = self.row_named(label, upper)?;
                let _ = self.row_named(label, lower)?;
                let upper_box = netted_row_box(rows, upper).ok_or_else(|| {
                    Error::Layout(format!(
                        "{label}: passive row '{upper}' owns no netted shape"
                    ))
                })?;
                let lower_box = netted_row_box(rows, lower).ok_or_else(|| {
                    Error::Layout(format!(
                        "{label}: passive row '{lower}' owns no netted shape"
                    ))
                })?;
                let u_var = format!("$row.{upper}");
                let l_var = format!("$row.{lower}");
                let u_at = self.offset_of(label, &u_var)?;
                let l_at = self.offset_of(label, &l_var)?;
                let mut expr = ExprQ::default();
                // Matches `strips.rs:426`: `twice = upper.y0 + lower.y1`.
                // `4 * L = 2 * ((upper.y0 + $row.u - u_at) + (lower.y1 + $row.l - l_at))`.
                expr.add_const(
                    2 * (i128::from(upper_box.y0) + i128::from(lower_box.y1) - u_at - l_at),
                )?;
                expr.add_term(&u_var, 2)?;
                expr.add_term(&l_var, 2)?;
                let what = if upper == lower {
                    format!("passive row '{upper}'")
                } else {
                    format!("passive rows '{upper}' and '{lower}'")
                };
                Ok((what, expr))
            }
            MirrorSource::Placed(placed) => {
                let expr = self.placed_line_expr(label, axis, placed)?;
                let what = if !placed.row.is_empty() {
                    format!("placed axis in row '{}'", placed.row)
                } else if !placed.frame.is_empty() {
                    format!("placed axis in frame '{}'", placed.frame)
                } else {
                    "placed axis".into()
                };
                Ok((what, expr))
            }
            MirrorSource::Correspondence(corr_name) => {
                let c = self
                    .graph
                    .correspondences
                    .iter()
                    .find(|c| c.name == *corr_name)
                    .ok_or_else(|| {
                        Error::Layout(format!("{label}: unknown correspondence '{corr_name}'"))
                    })?;
                correspondence_expr(
                    label,
                    axis,
                    c,
                    Some(self.nodes),
                    self.terminals,
                    self.pin_rows,
                    self.pin_frames,
                    self.rows_at,
                )
            }
        }
    }
}

/// Emit `expr == target_q` into `constraints` using exact quarter-nm / grid
/// divisibility without rounding.
fn emit_equation<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    expr: ExprQ,
    target_q: i128,
    grid: i128,
    reason: &str,
) -> Result<(), Error> {
    let rhs = target_q.checked_sub(expr.constant_q).ok_or_else(|| {
        Error::Layout(format!(
            "{reason}: equation right-hand side overflows 128 bits"
        ))
    })?;
    let terms: Vec<(String, i128)> = expr
        .terms
        .iter()
        .filter(|&(_, &v)| v != 0)
        .map(|(k, &v)| (k.clone(), v))
        .collect();
    if terms.is_empty() {
        if rhs == 0 {
            return Ok(());
        }
        // Fixed (constant) line disagrees with target: check whether the
        // difference has an incompatible quarter-nm / off-grid residue vs an
        // on-grid fixed-line conflict.
        let step = 4 * grid;
        if rhs % step != 0 {
            let residue = format_quarter_nm(rhs);
            return Err(Error::Constraint(metric::Error::held(
                Held::OffGrid,
                &format!("{reason} (incompatible offset {residue} for {grid} nm grid)"),
            )));
        }
        let delta_nm = rhs / 4;
        constraints.summed(&[], delta_nm, reason, &expr.names)?;
        return Ok(());
    }
    let divisor = terms
        .iter()
        .fold(0_i128, |acc, (_, coeff)| gcd_wide(acc, *coeff));
    let step = divisor
        .checked_mul(grid)
        .ok_or_else(|| Error::Layout(format!("{reason}: grid step overflows 128 bits")))?;
    if rhs % step != 0 {
        return Err(Error::Constraint(metric::Error::held(
            Held::OffGrid,
            &format!(
                "{reason} (quarter-nm residue {} is not divisible by {} * {grid} nm)",
                rhs.rem_euclid(step),
                divisor
            ),
        )));
    }
    let total_nm = rhs / divisor;
    if terms.len() == 1 {
        let (var, coeff) = &terms[0];
        let sign = if *coeff < 0 { -1_i128 } else { 1_i128 };
        let value_nm = total_nm
            .checked_mul(sign)
            .ok_or_else(|| Error::Layout(format!("{reason}: value overflows 128 bits")))?;
        // Single variable equality: emit as two opposite differences so
        // `between()`, `open_orders`, `access_bounds`, `keep_off`, and
        // `frames_apart` all see the exact bound directly.
        constraints.add("$zero", var, value_nm, reason, &expr.names, "")?;
        constraints.add(var, "$zero", -value_nm, reason, &expr.names, "")?;
        return Ok(());
    }
    let reduced: Vec<(String, i64)> = terms
        .into_iter()
        .map(|(var, coeff)| {
            let k = i64::try_from(coeff / divisor).map_err(|_| {
                Error::Layout(format!("{reason}: coefficient of {var} past 64 bits"))
            })?;
            Ok((var, k))
        })
        .collect::<Result<_, Error>>()?;
    constraints.summed(&reduced, total_nm, reason, &expr.names)?;
    Ok(())
}

/// Bounding box of all netted shapes owned by row `name` in `rows.owners`,
/// matching `ledare/layout/draw/strips.rs::netted`.
fn netted_row_box(rows: &Rows, name: &str) -> Option<Rect> {
    Rect::bounding(
        rows.owners
            .iter()
            .filter(|(shape, owner)| owner.as_str() == name && !shape.net.is_empty())
            .map(|(shape, _)| shape.rect),
    )
}

// ---------------------------------------------------------------------------
// Independent post-draw verification and landmark reconstruction
// ---------------------------------------------------------------------------

/// Verified line measurement reconstructed independently from finished geometry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeasuredLine {
    pub label: String,
    pub axis: LineAxis,
    pub requested_nm: i64,
    /// Exact reconstructed coordinate in quarter nm (`4 * requested_nm` when
    /// satisfied).
    pub measured_quarter_nm: i128,
}

/// Post-draw verification error, distinguishing missing physical support from
/// an actual coordinate mismatch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerifyError {
    MissingSupport {
        label: String,
        axis: LineAxis,
        source: String,
        detail: String,
    },
    WrongCoordinate {
        label: String,
        axis: LineAxis,
        source: String,
        requested_nm: i64,
        /// Exact reconstructed coordinate in eighth nm (`8 * requested_nm`
        /// when satisfied), preserving odd midpoint sums such as `100.125 nm`
        /// without truncation or rounding.
        measured_eighth_nm: i128,
    },
}

impl std::fmt::Display for VerifyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VerifyError::MissingSupport {
                label,
                axis,
                source,
                detail,
            } => write!(
                f,
                "{label} ({}, {source}): missing support: {detail}",
                axis.name()
            ),
            VerifyError::WrongCoordinate {
                label,
                axis,
                source,
                requested_nm,
                measured_eighth_nm,
            } => write!(
                f,
                "{label} ({}, {source}): requested {requested_nm} nm, measured {}",
                axis.name(),
                format_eighth_nm(*measured_eighth_nm)
            ),
        }
    }
}

/// Combine two measured line terms `(4 * L_1, 4 * L_2)` into their exact
/// quarter-nm midpoint `4 * ((L_1 + L_2) / 2) = (4 * L_1 + 4 * L_2) / 2`.
/// Refuses odd sums (eighth-nm residues) without rounding.
pub fn measure_midpoint_quarter_nm(first_q: i128, second_q: i128) -> Result<i128, String> {
    let sum = first_q
        .checked_add(second_q)
        .ok_or_else(|| "midpoint quarter-nm sum overflows 128 bits".to_string())?;
    if sum % 2 != 0 {
        return Err(format!(
            "midpoint of {} and {} is not an exact quarter nm",
            format_quarter_nm(first_q),
            format_quarter_nm(second_q)
        ));
    }
    Ok(sum / 2)
}

/// Independently reconstruct `4 * L` (exact quarter nm) for a single
/// [`LineTerm`] from finished `Drawn` + final placed `Rows` geometry.
///
/// For routed segments, inspects actual drawn wire rectangles in `drawn.shapes`
/// belonging to the segment's straight run on the segment's layer (ignoring
/// via pads and unrelated fills) and requires every piece of that run to agree
/// on `lo + hi`.
pub fn measure_term(
    axis: LineAxis,
    term: &LineTerm,
    graph: &Graph,
    drawn: &Drawn,
    rows: Option<&Rows>,
) -> Result<i128, String> {
    match term {
        LineTerm::Segment(seg_name) => {
            let seg = graph
                .segments
                .iter()
                .find(|s| s.name == *seg_name)
                .ok_or_else(|| format!("graph holds no segment '{seg_name}'"))?;
            let actual = if horizontal(seg) {
                LineAxis::Y
            } else {
                LineAxis::X
            };
            if actual != axis {
                return Err(format!(
                    "segment '{seg_name}' runs {} (a {}-line, not a {}-line)",
                    direction(seg),
                    actual.name(),
                    axis.name()
                ));
            }
            let point_along = |node_name: &str| -> Result<i64, String> {
                let (_, x, y) = drawn
                    .points
                    .iter()
                    .find(|(n, _, _)| n == node_name)
                    .ok_or_else(|| {
                        format!("drawn points omit endpoint '{node_name}' of segment '{seg_name}'")
                    })?;
                Ok(match axis {
                    LineAxis::Y => *x,
                    LineAxis::X => *y,
                })
            };
            let start_along = point_along(&seg.start)?;
            let end_along = point_along(&seg.end)?;
            let lo_along = start_along.min(end_along);
            let hi_along = start_along.max(end_along);
            let run_owner = drawn
                .runs
                .iter()
                .find_map(|(owner, members)| {
                    members
                        .iter()
                        .any(|m| m == seg_name)
                        .then_some(owner.as_str())
                })
                .unwrap_or(seg_name.as_str());
            let mut measured: Option<i128> = None;
            let mut spans: Vec<(i64, i64)> = Vec::new();
            for (owner, shape) in &drawn.shapes {
                if owner != run_owner || shape.layer != seg.layer {
                    continue;
                }
                let twice = match axis {
                    LineAxis::Y => i128::from(shape.rect.y0) + i128::from(shape.rect.y1),
                    LineAxis::X => i128::from(shape.rect.x0) + i128::from(shape.rect.x1),
                };
                match measured {
                    None => measured = Some(twice),
                    Some(prev) if prev != twice => {
                        return Err(format!(
                            "segment '{seg_name}' (run '{run_owner}') has backing shapes with \
                             conflicting transverse centres: {} vs {}",
                            format_quarter_nm(2 * prev),
                            format_quarter_nm(2 * twice)
                        ));
                    }
                    Some(_) => {}
                }
                let (s_lo, s_hi) = match axis {
                    LineAxis::Y => (shape.rect.x0, shape.rect.x1),
                    LineAxis::X => (shape.rect.y0, shape.rect.y1),
                };
                spans.push((s_lo, s_hi));
            }
            let twice = measured.ok_or_else(|| {
                format!(
                    "drawn shapes contain no wire on layer '{}' for segment '{seg_name}' (run '{run_owner}')",
                    seg.layer
                )
            })?;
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
            let covered = merged
                .iter()
                .any(|&(m_lo, m_hi)| m_lo <= lo_along && hi_along <= m_hi);
            if !covered {
                return Err(format!(
                    "drawn shapes for segment '{seg_name}' (run '{run_owner}') on layer '{}' do \
                     not continuously cover longitudinal span [{lo_along}, {hi_along}]",
                    seg.layer
                ));
            }
            Ok(2 * twice)
        }
        LineTerm::Node(node_name) => {
            let (_, x, y) = drawn
                .points
                .iter()
                .find(|(n, _, _)| n == node_name)
                .ok_or_else(|| format!("drawn points omit node '{node_name}'"))?;
            Ok(4 * i128::from(match axis {
                LineAxis::X => *x,
                LineAxis::Y => *y,
            }))
        }
        LineTerm::RailRow(row_name) => measure_rail_row(axis, row_name, rows),
        LineTerm::Placed(placed) => measure_placed_line(axis, placed, rows),
    }
}

fn measure_rail_row(axis: LineAxis, row_name: &str, rows: Option<&Rows>) -> Result<i128, String> {
    if axis != LineAxis::Y {
        return Err(format!(
            "tap rail '{row_name}' defines a y-line, not an x-line"
        ));
    }
    let rows = rows.ok_or_else(|| format!("no placed rows for tap rail '{row_name}'"))?;
    let row = rows
        .rows
        .iter()
        .find(|r| r.name == row_name)
        .ok_or_else(|| format!("placed rows omit row '{row_name}'"))?;
    let contact = row
        .rail
        .as_ref()
        .ok_or_else(|| format!("row '{row_name}' has no tap rail"))?;
    Ok(2 * (i128::from(contact.shape.rect.y0) + i128::from(contact.shape.rect.y1)))
}

fn measure_placed_line(
    axis: LineAxis,
    placed: &PlacedLine,
    rows: Option<&Rows>,
) -> Result<i128, String> {
    let offset_nm: i128 = match resolve_placed_anchor(axis, &placed.row, &placed.frame, rows)? {
        PlacedAnchor::Fixed => 0,
        PlacedAnchor::Row(row) => i128::from(row.offset),
        PlacedAnchor::Frame(frame) => i128::from(frame.offset),
    };
    Ok(i128::from(placed.local_quarter_nm) + 4 * offset_nm)
}

fn measure_mirror_source(
    axis: LineAxis,
    source: &MirrorSource,
    graph: &Graph,
    drawn: &Drawn,
    rows: Option<&Rows>,
    pins: &Ordered<String, Shape>,
) -> Result<Vec<(String, i128)>, String> {
    match source {
        MirrorSource::FrameOrigin(frame_name) => {
            if axis != LineAxis::X {
                return Err("frame origin mirror defines an x-line, not a y-line".into());
            }
            let has_frames = rows.is_some_and(|r| !r.frames.is_empty());
            if has_frames {
                let rows = rows.expect("checked framed");
                let frame = rows
                    .frames
                    .iter()
                    .find(|f| f.name == *frame_name)
                    .ok_or_else(|| format!("placed rows omit frame '{frame_name}'"))?;
                Ok(vec![(
                    format!("frame '{frame_name}' origin"),
                    4 * i128::from(frame.offset),
                )])
            } else if frame_name.is_empty() {
                Ok(vec![("frame origin".into(), 0)])
            } else {
                Err(format!("layout has no frames for '{frame_name}'"))
            }
        }
        MirrorSource::RailRow(row_name) => Ok(vec![(
            format!("rail '{row_name}'"),
            measure_rail_row(axis, row_name, rows)?,
        )]),
        MirrorSource::PassiveRows { upper, lower } => {
            if axis != LineAxis::Y {
                return Err(format!(
                    "passive rows ({upper}, {lower}) define a y-line, not an x-line"
                ));
            }
            let rows = rows.ok_or_else(|| "no placed rows for passive rows mirror".to_string())?;
            let u = netted_row_box(rows, upper)
                .ok_or_else(|| format!("passive row '{upper}' owns no netted shape"))?;
            let l = netted_row_box(rows, lower)
                .ok_or_else(|| format!("passive row '{lower}' owns no netted shape"))?;
            let what = if upper == lower {
                format!("passive row '{upper}'")
            } else {
                format!("passive rows '{upper}' and '{lower}'")
            };
            Ok(vec![(what, 2 * (i128::from(u.y0) + i128::from(l.y1)))])
        }
        MirrorSource::Placed(placed) => Ok(vec![(
            "placed axis".into(),
            measure_placed_line(axis, placed, rows)?,
        )]),
        MirrorSource::Correspondence(corr_name) => {
            let c = graph
                .correspondences
                .iter()
                .find(|c| c.name == *corr_name)
                .ok_or_else(|| format!("graph holds no correspondence '{corr_name}'"))?;
            if !correspondence_supplies_axis(&c.transform, axis) {
                return Err(format!(
                    "correspondence '{corr_name}' ({}) cannot supply a {} mirror axis",
                    transform_name(&c.transform),
                    axis.name()
                ));
            }
            let nodes: HashMap<&str, &Node> =
                graph.nodes.iter().map(|n| (proofs::name(n), n)).collect();
            let is_free = correspondence_is_free(c, axis);
            if is_free {
                let points: HashMap<&str, (i64, i64)> = drawn
                    .points
                    .iter()
                    .map(|(n, x, y)| (n.as_str(), (*x, *y)))
                    .collect();
                let mut found = Vec::new();
                for pair in &c.pairs {
                    let (a, b) = (pair.first.as_str(), pair.second.as_str());
                    if across(nodes.get(a).copied(), axis.name())
                        || across(nodes.get(b).copied(), axis.name())
                    {
                        continue;
                    }
                    let (Some(&(ax, ay)), Some(&(bx, by))) = (points.get(a), points.get(b)) else {
                        return Err(format!(
                            "correspondence '{corr_name}': drawn points omit '{a}' or '{b}'"
                        ));
                    };
                    let twice = match axis {
                        LineAxis::X => i128::from(ax) + i128::from(bx),
                        LineAxis::Y => i128::from(ay) + i128::from(by),
                    };
                    found.push((
                        format!("correspondence '{corr_name}' pair ({a}, {b})"),
                        2 * twice,
                    ));
                }
                if found.is_empty() {
                    return Err(format!(
                        "correspondence '{corr_name}' has no active pair along {}",
                        axis.name()
                    ));
                }
                return Ok(found);
            }
            let about = c.about.as_option().cloned().unwrap_or_default();
            let lookup_pin = |node_name: &str| -> Result<Rect, String> {
                let source = match nodes.get(node_name).and_then(|n| n.kind.as_ref()) {
                    Some(Kind::Pin(pin)) => pin.source.as_str(),
                    _ => {
                        return Err(format!(
                            "correspondence '{corr_name}' about '{node_name}' is not a pin node"
                        ));
                    }
                };
                if let Some(shape) = pins.get(source).or_else(|| pins.get(node_name)) {
                    return Ok(shape.rect);
                }
                if let Some(shape) = rows.and_then(|r| r.pins.get(source)) {
                    return Ok(shape.rect);
                }
                Err(format!(
                    "correspondence '{corr_name}' about pin '{node_name}' (source '{source}') is missing"
                ))
            };
            let first = lookup_pin(&about.first)?;
            let second = lookup_pin(&about.second)?;
            let quarter = match axis {
                LineAxis::X => {
                    i128::from(first.x0)
                        + i128::from(first.x1)
                        + i128::from(second.x0)
                        + i128::from(second.x1)
                }
                LineAxis::Y => {
                    i128::from(first.y0)
                        + i128::from(first.y1)
                        + i128::from(second.y0)
                        + i128::from(second.y1)
                }
            };
            Ok(vec![(
                format!(
                    "correspondence '{corr_name}' about {}, {}",
                    about.first, about.second
                ),
                quarter,
            )])
        }
    }
}

/// Independently verify a single [`BoundLine`] against finished `Drawn` +
/// placed `Rows` + final `pins` geometry.
pub fn verify_line(
    line: &BoundLine,
    graph: &Graph,
    drawn: &Drawn,
    rows: Option<&Rows>,
    pins: &Ordered<String, Shape>,
) -> Result<MeasuredLine, Vec<VerifyError>> {
    let target_q = i128::from(line.at_nm) * 4;
    match &line.source {
        LineSource::Single(term) => {
            let source_desc = describe_term(term);
            let measured = measure_term(line.axis, term, graph, drawn, rows).map_err(|detail| {
                vec![VerifyError::MissingSupport {
                    label: line.label.clone(),
                    axis: line.axis,
                    source: source_desc.clone(),
                    detail,
                }]
            })?;
            if measured != target_q {
                return Err(vec![VerifyError::WrongCoordinate {
                    label: line.label.clone(),
                    axis: line.axis,
                    source: source_desc,
                    requested_nm: line.at_nm,
                    measured_eighth_nm: measured * 2,
                }]);
            }
            Ok(MeasuredLine {
                label: line.label.clone(),
                axis: line.axis,
                requested_nm: line.at_nm,
                measured_quarter_nm: measured,
            })
        }
        LineSource::Midpoint { first, second } => {
            let mut errors = Vec::new();
            let first_desc = describe_term(first);
            let second_desc = describe_term(second);
            let a = match measure_term(line.axis, first, graph, drawn, rows) {
                Ok(v) => Some(v),
                Err(detail) => {
                    errors.push(VerifyError::MissingSupport {
                        label: line.label.clone(),
                        axis: line.axis,
                        source: first_desc.clone(),
                        detail,
                    });
                    None
                }
            };
            let b = match measure_term(line.axis, second, graph, drawn, rows) {
                Ok(v) => Some(v),
                Err(detail) => {
                    errors.push(VerifyError::MissingSupport {
                        label: line.label.clone(),
                        axis: line.axis,
                        source: second_desc.clone(),
                        detail,
                    });
                    None
                }
            };
            if !errors.is_empty() {
                return Err(errors);
            }
            let (a, b) = (a.expect("checked"), b.expect("checked"));
            let sum = a + b;
            let source_desc = format!("midpoint({first_desc}, {second_desc})");
            if sum != i128::from(line.at_nm) * 8 {
                return Err(vec![VerifyError::WrongCoordinate {
                    label: line.label.clone(),
                    axis: line.axis,
                    source: source_desc,
                    requested_nm: line.at_nm,
                    measured_eighth_nm: sum,
                }]);
            }
            Ok(MeasuredLine {
                label: line.label.clone(),
                axis: line.axis,
                requested_nm: line.at_nm,
                measured_quarter_nm: target_q,
            })
        }
        LineSource::Mirror { name, sources } => {
            let mirror_name = if name.is_empty() {
                line.label.as_str()
            } else {
                name.as_str()
            };
            if sources.is_empty() {
                return Err(vec![VerifyError::MissingSupport {
                    label: line.label.clone(),
                    axis: line.axis,
                    source: format!("mirror '{mirror_name}'"),
                    detail: "mirror has no sources".into(),
                }]);
            }
            let mut errors = Vec::new();
            for source in sources {
                match measure_mirror_source(line.axis, source, graph, drawn, rows, pins) {
                    Err(detail) => errors.push(VerifyError::MissingSupport {
                        label: line.label.clone(),
                        axis: line.axis,
                        source: format!(
                            "mirror '{mirror_name}': {}",
                            describe_mirror_source(source)
                        ),
                        detail,
                    }),
                    Ok(measurements) => {
                        for (what, measured) in measurements {
                            if measured != target_q {
                                errors.push(VerifyError::WrongCoordinate {
                                    label: line.label.clone(),
                                    axis: line.axis,
                                    source: format!("mirror '{mirror_name}' ({what})"),
                                    requested_nm: line.at_nm,
                                    measured_eighth_nm: measured * 2,
                                });
                            }
                        }
                    }
                }
            }
            if !errors.is_empty() {
                return Err(errors);
            }
            Ok(MeasuredLine {
                label: line.label.clone(),
                axis: line.axis,
                requested_nm: line.at_nm,
                measured_quarter_nm: target_q,
            })
        }
    }
}

/// Independently verify every [`BoundLine`] in `bound_lines` against finished
/// `Drawn` + final placed `Rows` + final `pins` geometry.
pub fn verify(
    bound_lines: &[BoundLine],
    graph: &Graph,
    drawn: &Drawn,
    rows: Option<&Rows>,
    pins: &Ordered<String, Shape>,
) -> Result<Vec<MeasuredLine>, Vec<VerifyError>> {
    let mut measured = Vec::with_capacity(bound_lines.len());
    let mut errors = Vec::new();
    for line in bound_lines {
        match verify_line(line, graph, drawn, rows, pins) {
            Ok(m) => measured.push(m),
            Err(mut errs) => errors.append(&mut errs),
        }
    }
    if errors.is_empty() {
        Ok(measured)
    } else {
        Err(errors)
    }
}

fn describe_term(term: &LineTerm) -> String {
    match term {
        LineTerm::Segment(s) => format!("segment '{s}'"),
        LineTerm::Node(n) => format!("node '{n}'"),
        LineTerm::RailRow(r) => format!("rail '{r}'"),
        LineTerm::Placed(p) => format!(
            "placed(row='{}', frame='{}', {})",
            p.row,
            p.frame,
            format_quarter_nm(i128::from(p.local_quarter_nm))
        ),
    }
}

fn describe_mirror_source(source: &MirrorSource) -> String {
    match source {
        MirrorSource::FrameOrigin(f) => format!("frame '{f}' origin"),
        MirrorSource::RailRow(r) => format!("rail '{r}'"),
        MirrorSource::PassiveRows { upper, lower } => format!("passive_rows({upper}, {lower})"),
        MirrorSource::Placed(p) => format!(
            "placed(row='{}', frame='{}', {})",
            p.row,
            p.frame,
            format_quarter_nm(i128::from(p.local_quarter_nm))
        ),
        MirrorSource::Correspondence(c) => format!("correspondence '{c}'"),
    }
}

#[cfg(test)]
#[path = "bound_lines_tests.rs"]
mod tests;
