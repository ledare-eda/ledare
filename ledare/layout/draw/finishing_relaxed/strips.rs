// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The strips that G13's pads, fills and end caps add to the cell
//! (`draw_strip`), each drawn with what it came from: the shape that it pads,
//! fills beside or lengthens, and that shape's owner in the drawing's
//! provenance.

use cell_rust_proto::ledare::shape::Source;
use draw_inputs::Failure;
use geometry::Rect;
use physical_interface_rust_proto::ledare::{ContributionKind, FinishingKind};
use relaxed_room::Kept;

use super::rect_message;
use crate::{Finishing, Stop};

/// A strip that a pass adds to the cell: its shape, what it is, and the
/// pass's reason, which stands for its owner where none is found; the index
/// of the shape that it was drawn for, where the cell drew that; and that
/// shape's drawing's scope, for a strip on its net.
pub(super) struct Strip<'a> {
    pub(super) shape: &'a Kept,
    pub(super) finishing: FinishingKind,
    pub(super) contribution: ContributionKind,
    pub(super) reason: &'static str,
    pub(super) origin: Option<u32>,
    pub(super) scope: &'a str,
}

impl Finishing<'_, '_> {
    /// Finds the cell-0 `Geometry.shapes` index matching `(layer, net, rect,
    /// scope)`, preferring a non-finishing shape (`!relaxed_strip`) when both
    /// exist at identical coordinates.
    fn find_own_shape_index(
        &self,
        layer: &str,
        net: &str,
        rect: &Rect,
        scope: &str,
    ) -> Option<u32> {
        let mut fallback: Option<u32> = None;
        for (i, s) in self.drawing.cell.shapes.iter().enumerate() {
            if s.layer != layer || s.net != net || s.scope != scope {
                continue;
            }
            if cell_tree::rect(s.rect.as_option()) != *rect {
                continue;
            }
            let idx = u32::try_from(i).ok()?;
            if !s.relaxed_strip {
                return Some(idx);
            }
            fallback.get_or_insert(idx);
        }
        fallback
    }

    /// Returns whether two closed rectangles share at least one point
    /// (overlapping interiors or touching edges/corners).
    fn rects_touch(a: &Rect, b: &Rect) -> bool {
        a.x0 <= b.x1 && b.x0 <= a.x1 && a.y0 <= b.y1 && b.y0 <= a.y1
    }

    /// Looks up the cell-0 `Geometry.shapes` index for an `EndPad` outcome,
    /// preferring its originating conductor `line` and falling back to its
    /// `cut`.
    pub(super) fn outcome_origin_shape_index(
        &self,
        outcome: &relaxed_pads::EndPad,
        cuts: &[relaxed_pads::Scoped],
    ) -> Option<u32> {
        let cut = &cuts[outcome.cut];
        self.find_own_shape_index(
            &outcome.line.shape.layer,
            &outcome.line.shape.net,
            &outcome.line.shape.rect,
            &outcome.line.scope,
        )
        .or_else(|| {
            self.find_own_shape_index(
                &cut.shape.layer,
                &cut.shape.net,
                &cut.shape.rect,
                &cut.scope,
            )
        })
    }

    /// Selects the `EndPad` outcome that produced `fill` among all outcomes
    /// sharing `fill` in their proposal, resolving mirrored proposals to the
    /// mirror member whose pad or conductor actually touches `fill` (or connects
    /// to it through the proposal's fills) rather than attributing every shared
    /// fill to the first member visited.
    pub(super) fn fill_owner_outcome<'a>(
        current_idx: usize,
        outcomes: &'a [relaxed_pads::EndPad],
        fill: &Kept,
    ) -> Option<&'a relaxed_pads::EndPad> {
        let candidates: Vec<&relaxed_pads::EndPad> = std::iter::once(current_idx)
            .chain((0..outcomes.len()).filter(|&i| i != current_idx))
            .map(|i| &outcomes[i])
            .filter(|o| o.pad.is_some() && o.fills.contains(fill))
            .collect();
        // Tier 1: outcome whose own pad on `(fill.layer, fill.net)` touches `fill`.
        if let Some(&o) = candidates.iter().find(|o| {
            o.pad.as_ref().is_some_and(|p| {
                p.shape.layer == fill.layer
                    && p.shape.net == fill.net
                    && Self::rects_touch(&p.shape.rect, &fill.rect)
            })
        }) {
            return Some(o);
        }
        // Tier 2: outcome whose originating conductor on `(fill.layer, fill.net)`
        // touches `fill`.
        if let Some(&o) = candidates.iter().find(|o| {
            o.line.shape.layer == fill.layer
                && o.line.shape.net == fill.net
                && Self::rects_touch(&o.line.shape.rect, &fill.rect)
        }) {
            return Some(o);
        }
        // Tier 3: outcome whose pad or conductor connects to `fill` through
        // chained fills in the same proposal.
        let mut reachable: Vec<Rect> = vec![fill.rect];
        let mut changed = true;
        while changed {
            changed = false;
            for other in &outcomes[current_idx].fills {
                if other.layer == fill.layer
                    && other.net == fill.net
                    && !reachable.contains(&other.rect)
                    && reachable.iter().any(|r| Self::rects_touch(r, &other.rect))
                {
                    reachable.push(other.rect);
                    changed = true;
                }
            }
        }
        candidates.iter().copied().find(|o| {
            o.pad.as_ref().is_some_and(|p| {
                p.shape.layer == fill.layer
                    && p.shape.net == fill.net
                    && reachable
                        .iter()
                        .any(|r| Self::rects_touch(&p.shape.rect, r))
            }) || (o.line.shape.layer == fill.layer
                && o.line.shape.net == fill.net
                && reachable
                    .iter()
                    .any(|r| Self::rects_touch(&o.line.shape.rect, r)))
        })
    }

    /// Finds a cell-0 shape on `(layer, net)` touching or overlapping `rect`,
    /// preferring non-finishing conductors (`!relaxed_strip`). Used for
    /// mirror-partner notch fills and pads whose net differs from the driving
    /// cut's line.
    fn find_touching_own_shape_index(&self, layer: &str, net: &str, rect: &Rect) -> Option<u32> {
        let mut fallback: Option<u32> = None;
        for (i, s) in self.drawing.cell.shapes.iter().enumerate() {
            if s.layer != layer || s.net != net {
                continue;
            }
            let r = cell_tree::rect(s.rect.as_option());
            if !Self::rects_touch(&r, rect) {
                continue;
            }
            let idx = u32::try_from(i).ok()?;
            if !s.relaxed_strip {
                return Some(idx);
            }
            fallback.get_or_insert(idx);
        }
        fallback
    }

    /// Resolves `(origin_shape_index, owner_id, origin_contribution_id)` for a
    /// finishing strip on `(layer, net, rect)`. Reuses `primary_origin` only
    /// when its net matches `net` (avoiding cross-net attribution for
    /// mirror-partner notch fills), otherwise falling back to a touching cell-0
    /// shape on the strip's own `(layer, net)`.
    fn resolve_finishing_origin(
        &self,
        primary_origin: Option<u32>,
        layer: &str,
        net: &str,
        rect: &Rect,
        fallback_scope: &str,
        default_owner: &str,
    ) -> (Option<u32>, String, Option<String>) {
        let orig_idx = primary_origin
            .filter(|&i| {
                self.drawing
                    .cell
                    .shapes
                    .get(i as usize)
                    .is_some_and(|s| s.net == net)
            })
            .or_else(|| self.find_touching_own_shape_index(layer, net, rect));
        let (owner_id, origin_contrib_id) =
            self.finishing_origin(orig_idx, fallback_scope, net, default_owner);
        (orig_idx, owner_id, origin_contrib_id)
    }

    /// Resolves `(owner_id, origin_contribution_id)` for a post-lowering
    /// finishing shape from its originating cell-0 shape index (when drawn in
    /// cell 0), falling back to a scoped child-net label or `default_owner`.
    pub(super) fn finishing_origin(
        &self,
        origin_shape_index: Option<u32>,
        fallback_scope: &str,
        fallback_net: &str,
        default_owner: &str,
    ) -> (String, Option<String>) {
        if let Some(orig_idx) = origin_shape_index {
            let (owner, contrib_id) = self.drawing.provenance.origin_of_shape(orig_idx);
            if let Some(owner) = owner {
                return (owner, contrib_id);
            }
            if let Some(shape) = self.drawing.cell.shapes.get(orig_idx as usize)
                && !shape.scope.is_empty()
            {
                let label = if shape.net.is_empty() {
                    shape.scope.clone()
                } else {
                    format!("{}.{}", shape.scope, shape.net)
                };
                return (label, contrib_id);
            }
            return (default_owner.to_string(), contrib_id);
        }
        if !fallback_scope.is_empty() {
            let label = if fallback_net.is_empty() {
                fallback_scope.to_string()
            } else {
                format!("{fallback_scope}.{fallback_net}")
            };
            return (label, None);
        }
        (default_owner.to_string(), None)
    }

    /// `strip` drawn (`add_strip`), with the origin and the owner that the
    /// cell's shapes give it (`resolve_finishing_origin`).
    pub(super) fn draw_strip(&mut self, strip: &Strip<'_>) -> Result<(), Stop> {
        let Kept {
            layer, rect, net, ..
        } = strip.shape;
        let (origin, owner_id, origin_contrib_id) = self.resolve_finishing_origin(
            strip.origin,
            layer,
            net,
            rect,
            strip.scope,
            strip.reason,
        );
        self.add_strip(
            layer,
            rect,
            net,
            strip.finishing,
            strip.contribution,
            &owner_id,
            strip.reason,
            origin,
            origin_contrib_id.as_deref(),
        )
    }

    /// `shape` drawn as Ledare's, a relaxed strip, as `_add_generated`
    /// draws it: refused in `generated_problem`'s words, and recorded in
    /// `DrawingProvenance` with its exact `shape_index`.
    #[allow(clippy::too_many_arguments)]
    fn add_strip(
        &mut self,
        layer: &str,
        rect: &Rect,
        net: &str,
        fin_kind: FinishingKind,
        contrib_kind: ContributionKind,
        owner_id: &str,
        reason: &str,
        origin_shape_index: Option<u32>,
        origin_contribution_id: Option<&str>,
    ) -> Result<(), Stop> {
        let checked = spacing::Shape {
            layer,
            rect: *rect,
            net,
        };
        if let Some(problem) =
            statements::generated_problem(&self.inputs.tech, self.module, &self.name, &checked)
        {
            return Err(Stop::Failed(Failure::Refused(problem)));
        }
        let origin_rect = origin_shape_index.and_then(|idx| {
            let s = self.drawing.cell.shapes.get(idx as usize)?;
            let r = cell_tree::rect(s.rect.as_option());
            if s.relaxed_strip {
                self.relaxed_origins
                    .get(&(s.layer.clone(), r, s.net.clone()))
                    .and_then(|v| v.first().copied())
                    .or(Some(r))
            } else {
                Some(r)
            }
        });
        let shape_index = u32::try_from(self.drawing.cell.shapes.len())
            .map_err(|_| Stop::Failed(Failure::Unread("shapes past u32".to_string())))?;
        self.drawing
            .cell
            .shapes
            .push(cell_rust_proto::ledare::Shape {
                layer: layer.to_string(),
                net: net.to_string(),
                rect: rect_message(rect),
                source: Source::GENERATED.into(),
                relaxed_strip: true,
                ..Default::default()
            });
        if let Some(orig) = origin_rect {
            self.relaxed_origins
                .entry((layer.to_string(), *rect, net.to_string()))
                .or_default()
                .push(orig);
        }
        self.drawing.provenance.record_finishing_shape(
            shape_index,
            fin_kind,
            contrib_kind,
            layer,
            net,
            rect,
            owner_id,
            reason,
            origin_shape_index,
            origin_contribution_id,
        );
        Ok(())
    }
}
