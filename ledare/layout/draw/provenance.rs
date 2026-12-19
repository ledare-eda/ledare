// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Private drawing-to-shape provenance collected during drawing and subcell
//! flattening, emitted as `DrawingBindings` (`<stem>_drawing_bindings.binpb`).
//!
//! Provenance is recorded before any shape unioning so overlapping
//! contributions at identical coordinates remain distinct with their exact
//! `shape_index` and `pin_index` into the drawn top cell's `Geometry`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{Geometry, Rect as ProtoRect, Shape};
use expansion_rust_proto::ledare::stick::Expanded;
use geometry::{Rect, Transform};
use graph_rust_proto::ledare::routing::node;
use physical_interface::FORMAT_VERSION;
use physical_interface_rust_proto::ledare::{
    Axis, ContributionKind, DrawingBindings, ExtractionPoint, FinishingKind, FinishingProvenance,
    ForwardedCopy, InterfaceIdentity, LayerOwnership, PlacedInstanceBinding, RunContribution,
    SiteBacking, SourceHandle, SourceLocation, TerminalPiece,
};

/// Byte-offset to 1-based `(line, column)` lookup table for source files.
struct LineIndex {
    starts: Vec<usize>,
    len: usize,
}

impl LineIndex {
    fn new(bytes: &[u8]) -> Self {
        let mut starts = vec![0usize];
        for (i, &b) in bytes.iter().enumerate() {
            if b == b'\n' {
                starts.push(i + 1);
            }
        }
        Self {
            starts,
            len: bytes.len(),
        }
    }

    fn line_col(&self, offset: u32) -> (u32, u32) {
        if self.len == 0 {
            return (0, 0);
        }
        let byte_off = (offset as usize).min(self.len);
        let idx = match self.starts.binary_search(&byte_off) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        let line = u32::try_from(idx + 1).unwrap_or(u32::MAX);
        let col = u32::try_from(byte_off - self.starts[idx] + 1).unwrap_or(u32::MAX);
        (line, col)
    }

    fn location(&self, file: &str, start: u32, end: u32) -> SourceLocation {
        let (line, column) = self.line_col(start);
        let (end_line, end_column) = if end >= start && end > 0 {
            self.line_col(end)
        } else {
            (line, column)
        };
        SourceLocation {
            file: file.to_string(),
            line,
            column,
            end_line,
            end_column,
            ..Default::default()
        }
    }
}

fn proto_rect(r: &Rect) -> MessageField<ProtoRect, buffa::Inline<ProtoRect>> {
    MessageField::some(ProtoRect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    })
}

fn rotate_axis(axis: EnumValue<Axis>, rotation: i32) -> EnumValue<Axis> {
    if rotation.rem_euclid(180) == 0 {
        return axis;
    }
    match axis.as_known() {
        Some(Axis::AXIS_HORIZONTAL) => EnumValue::from(Axis::AXIS_VERTICAL),
        Some(Axis::AXIS_VERTICAL) => EnumValue::from(Axis::AXIS_HORIZONTAL),
        _ => axis,
    }
}

/// Transforms an [`ExtractionPoint`] by `tf`, returning `None` on 64-bit
/// coordinate overflow.
pub fn transform_extraction_point(tf: &Transform, ep: &ExtractionPoint) -> Option<ExtractionPoint> {
    let (x_nm, y_nm) = tf.checked_point(ep.x_nm, ep.y_nm)?;
    Some(ExtractionPoint {
        layer: ep.layer.clone(),
        x_nm,
        y_nm,
        weight: ep.weight,
        ..Default::default()
    })
}

/// Mutable provenance accumulator held on [`crate::Drawing`] throughout
/// lowering, `pass_through`, finishing, and subcell flattening.
#[derive(Clone, Debug, Default)]
pub struct DrawingProvenance {
    pub source_handles: Vec<SourceHandle>,
    pub run_contributions: Vec<RunContribution>,
    pub instances: Vec<PlacedInstanceBinding>,
    pub terminal_pieces: Vec<TerminalPiece>,
    pub layer_ownership: Vec<LayerOwnership>,
    pub forwarded_copies: Vec<ForwardedCopy>,
    pub finishing_provenance: Vec<FinishingProvenance>,
    /// Optional subcell `DrawingBindings` loaded for flattening, keyed by
    /// subcell instance/part name.
    pub subcell_bindings: HashMap<String, DrawingBindings>,
    next_id: u64,
}

impl DrawingProvenance {
    fn next_contribution_id(&mut self) -> String {
        let id = self.next_id;
        self.next_id += 1;
        format!("c:{id}")
    }

    fn next_piece_id(&mut self) -> String {
        let id = self.next_id;
        self.next_id += 1;
        format!("t:{id}")
    }

    /// Records authored local handles, tracks, columns, wires, and provenance
    /// origins from `expanded` along with source locations computed from
    /// `source_path`.
    pub fn record_source_handles_from_expanded(&mut self, expanded: &Expanded, source_path: &Path) {
        let source_bytes = std::fs::read(source_path).unwrap_or_default();
        let line_index = LineIndex::new(&source_bytes);
        let file = source_path.to_string_lossy().into_owned();

        let mut origin_by_name: HashMap<&str, (u32, u32)> = HashMap::new();
        for origin in &expanded.provenance {
            origin_by_name
                .entry(origin.name.as_str())
                .or_insert((origin.start, origin.end));
        }

        let mut seen: HashSet<(String, String)> = self
            .source_handles
            .iter()
            .map(|h| (h.handle.clone(), h.kind.clone()))
            .collect();

        for frame in &expanded.frames {
            let frame_name = if !frame.label.is_empty() {
                frame.label.as_str()
            } else {
                frame.name.as_str()
            };
            if !frame_name.is_empty() && seen.insert((frame_name.to_string(), "frame".to_string()))
            {
                self.source_handles.push(SourceHandle {
                    handle: frame_name.to_string(),
                    kind: "frame".to_string(),
                    scope: String::new(),
                    location: MessageField::some(line_index.location(
                        &file,
                        frame.start,
                        frame.end,
                    )),
                    along_handle: String::new(),
                    orientation: EnumValue::from(Axis::AXIS_UNSPECIFIED),
                    ..Default::default()
                });
            }
            for track in &frame.tracks {
                for wire in &track.wires {
                    if !wire.name.is_empty() && seen.insert((wire.name.clone(), "wire".to_string()))
                    {
                        self.source_handles.push(SourceHandle {
                            handle: wire.name.clone(),
                            kind: "wire".to_string(),
                            scope: String::new(),
                            location: MessageField::some(
                                line_index.location(&file, wire.start, wire.end),
                            ),
                            along_handle: track.label.clone(),
                            orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                            ..Default::default()
                        });
                    }
                }
            }
            for col in &frame.columns {
                if !col.label.is_empty() && seen.insert((col.label.clone(), "column".to_string())) {
                    let (start, end) = origin_by_name
                        .get(col.label.as_str())
                        .copied()
                        .unwrap_or((0, 0));
                    self.source_handles.push(SourceHandle {
                        handle: col.label.clone(),
                        kind: "column".to_string(),
                        scope: String::new(),
                        location: MessageField::some(line_index.location(&file, start, end)),
                        along_handle: col.label.clone(),
                        orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                        ..Default::default()
                    });
                }
            }
        }

        let mut node_kinds: HashMap<&str, &'static str> = HashMap::new();
        let mut segment_names: HashSet<&str> = HashSet::new();
        if let Some(graph) = expanded.graph.as_option() {
            for n in &graph.nodes {
                let entry = match &n.kind {
                    Some(node::Kind::Via(v)) => Some((v.name.as_str(), "via")),
                    Some(node::Kind::Pin(p)) => Some((p.name.as_str(), "pin")),
                    Some(node::Kind::Boundary(b)) => Some((b.name.as_str(), "boundary")),
                    Some(node::Kind::Junction(j)) => Some((j.name.as_str(), "junction")),
                    None => None,
                };
                if let Some((name, kind)) = entry {
                    node_kinds.insert(name, kind);
                }
            }
            for s in &graph.segments {
                segment_names.insert(s.name.as_str());
            }
        }

        for origin in &expanded.provenance {
            if origin.name.is_empty() {
                continue;
            }
            let kind = if !origin.row.is_empty() {
                "row_object"
            } else if let Some(&k) = node_kinds.get(origin.name.as_str()) {
                k
            } else if segment_names.contains(origin.name.as_str()) {
                "segment"
            } else {
                "origin"
            };
            if seen.insert((origin.name.clone(), kind.to_string())) {
                self.source_handles.push(SourceHandle {
                    handle: origin.name.clone(),
                    kind: kind.to_string(),
                    scope: String::new(),
                    location: MessageField::some(line_index.location(
                        &file,
                        origin.start,
                        origin.end,
                    )),
                    along_handle: origin.row.clone(),
                    orientation: EnumValue::from(Axis::AXIS_UNSPECIFIED),
                    ..Default::default()
                });
            }
        }
    }

    /// Records a single pre-union lowered shape pushed at `shape_index`,
    /// preserving distinct contributions even when shapes overlap at identical
    /// coordinates.
    pub fn record_lowered_shape(
        &mut self,
        shape_index: u32,
        shape: &Shape,
        owner: &str,
        run_id: Option<&str>,
        is_cut: bool,
        is_via_owner: bool,
    ) {
        let (kind, resolved_run_id, is_via_cut, is_via_pad, via_name) = if is_cut {
            (
                ContributionKind::CONTRIBUTION_VIA_CUT,
                String::new(),
                true,
                false,
                owner.to_string(),
            )
        } else if let Some(run) = run_id {
            (
                ContributionKind::CONTRIBUTION_WIRE,
                run.to_string(),
                false,
                false,
                String::new(),
            )
        } else if is_via_owner {
            (
                ContributionKind::CONTRIBUTION_VIA_PAD,
                String::new(),
                false,
                true,
                owner.to_string(),
            )
        } else if owner.starts_with('$') {
            (
                ContributionKind::CONTRIBUTION_NOTCH_FILL,
                String::new(),
                false,
                false,
                String::new(),
            )
        } else {
            (
                ContributionKind::CONTRIBUTION_WIRE,
                owner.to_string(),
                false,
                false,
                String::new(),
            )
        };

        let contribution_id = self.next_contribution_id();
        self.run_contributions.push(RunContribution {
            contribution_id,
            run_id: resolved_run_id,
            scope: shape.scope.clone(),
            layer: shape.layer.clone(),
            net: shape.net.clone(),
            rect: shape.rect.clone(),
            shape_index,
            kind: EnumValue::from(kind),
            ..Default::default()
        });
        self.layer_ownership.push(LayerOwnership {
            layer: shape.layer.clone(),
            net: shape.net.clone(),
            owner_id: owner.to_string(),
            via_name,
            scope: shape.scope.clone(),
            rect: shape.rect.clone(),
            shape_index,
            is_via_cut,
            is_via_pad,
            ..Default::default()
        });
    }

    /// Records a forwarded child pin copy (`pass_pin`) with its exact pushed
    /// `shape_index` and `pin_index`.
    #[allow(clippy::too_many_arguments)]
    pub fn record_forwarded_copy(
        &mut self,
        shape_index: u32,
        pin_index: u32,
        scope: &str,
        instance: &str,
        child_port: &str,
        child_site_key: &str,
        parent_port: &str,
        layer: &str,
        rect: &Rect,
    ) {
        let contribution_id = self.next_contribution_id();
        let owner_id = format!("{instance}.{child_port}");
        self.run_contributions.push(RunContribution {
            contribution_id,
            run_id: owner_id.clone(),
            scope: scope.to_string(),
            layer: layer.to_string(),
            net: parent_port.to_string(),
            rect: proto_rect(rect),
            shape_index,
            kind: EnumValue::from(ContributionKind::CONTRIBUTION_FORWARDED_COPY),
            ..Default::default()
        });
        self.layer_ownership.push(LayerOwnership {
            layer: layer.to_string(),
            net: parent_port.to_string(),
            owner_id,
            via_name: String::new(),
            scope: scope.to_string(),
            rect: proto_rect(rect),
            shape_index,
            is_via_cut: false,
            is_via_pad: false,
            ..Default::default()
        });
        self.forwarded_copies.push(ForwardedCopy {
            scope: scope.to_string(),
            instance: instance.to_string(),
            child_port: child_port.to_string(),
            child_site_key: child_site_key.to_string(),
            parent_port: parent_port.to_string(),
            parent_site_key: String::new(),
            layer: layer.to_string(),
            rect: proto_rect(rect),
            pin_index,
            ..Default::default()
        });
    }

    /// Records a post-lowering finishing shape added during `relax` (relaxed
    /// line-width strip, relaxed enclosure / end pad, notch fill, or gate end
    /// cap).
    #[allow(clippy::too_many_arguments)]
    pub fn record_finishing_shape(
        &mut self,
        shape_index: u32,
        fin_kind: FinishingKind,
        contrib_kind: ContributionKind,
        layer: &str,
        net: &str,
        rect: &Rect,
        owner_id: &str,
        reason: &str,
    ) {
        let contribution_id = self.next_contribution_id();
        self.finishing_provenance.push(FinishingProvenance {
            kind: EnumValue::from(fin_kind),
            scope: String::new(),
            layer: layer.to_string(),
            net: net.to_string(),
            rect: proto_rect(rect),
            shape_index,
            owner_id: owner_id.to_string(),
            reason: reason.to_string(),
            ..Default::default()
        });
        self.run_contributions.push(RunContribution {
            contribution_id,
            run_id: owner_id.to_string(),
            scope: String::new(),
            layer: layer.to_string(),
            net: net.to_string(),
            rect: proto_rect(rect),
            shape_index,
            kind: EnumValue::from(contrib_kind),
            ..Default::default()
        });
        self.layer_ownership.push(LayerOwnership {
            layer: layer.to_string(),
            net: net.to_string(),
            owner_id: owner_id.to_string(),
            via_name: String::new(),
            scope: String::new(),
            rect: proto_rect(rect),
            shape_index,
            is_via_cut: false,
            is_via_pad: false,
            ..Default::default()
        });
    }

    /// Records a device/row terminal shape classified by `DeviceTerminalMatcher`.
    #[allow(clippy::too_many_arguments)]
    pub fn record_terminal_piece(
        &mut self,
        shape_index: u32,
        scope: &str,
        owner: &str,
        terminal: &str,
        layer: &str,
        net: &str,
        rect: &Rect,
        add_contribution: bool,
    ) {
        let piece_id = self.next_piece_id();
        self.terminal_pieces.push(TerminalPiece {
            piece_id,
            scope: scope.to_string(),
            owner: owner.to_string(),
            terminal: terminal.to_string(),
            layer: layer.to_string(),
            net: net.to_string(),
            rect: proto_rect(rect),
            shape_index,
            ..Default::default()
        });
        if add_contribution {
            let contribution_id = self.next_contribution_id();
            self.run_contributions.push(RunContribution {
                contribution_id,
                run_id: owner.to_string(),
                scope: scope.to_string(),
                layer: layer.to_string(),
                net: net.to_string(),
                rect: proto_rect(rect),
                shape_index,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_TERMINAL),
                ..Default::default()
            });
        }
    }

    /// Records layer ownership (and optional contribution) for a native/row
    /// netted cut or conductor shape not already covered by lowering,
    /// forwarding, or finishing.
    #[allow(clippy::too_many_arguments)]
    pub fn record_row_shape(
        &mut self,
        shape_index: u32,
        scope: &str,
        owner: &str,
        layer: &str,
        net: &str,
        rect: &Rect,
        is_cut: bool,
        add_contribution: bool,
        add_ownership: bool,
    ) {
        if add_contribution {
            let contribution_id = self.next_contribution_id();
            let kind = if is_cut {
                ContributionKind::CONTRIBUTION_VIA_CUT
            } else {
                ContributionKind::CONTRIBUTION_WIRE
            };
            self.run_contributions.push(RunContribution {
                contribution_id,
                run_id: if is_cut {
                    String::new()
                } else {
                    owner.to_string()
                },
                scope: scope.to_string(),
                layer: layer.to_string(),
                net: net.to_string(),
                rect: proto_rect(rect),
                shape_index,
                kind: EnumValue::from(kind),
                ..Default::default()
            });
        }
        if add_ownership {
            self.layer_ownership.push(LayerOwnership {
                layer: layer.to_string(),
                net: net.to_string(),
                owner_id: owner.to_string(),
                via_name: if is_cut {
                    owner.to_string()
                } else {
                    String::new()
                },
                scope: scope.to_string(),
                rect: proto_rect(rect),
                shape_index,
                is_via_cut: is_cut,
                is_via_pad: false,
                ..Default::default()
            });
        }
    }

    /// Records a resolved non-subcell child placement.
    pub fn record_placed_instance(&mut self, binding: PlacedInstanceBinding) {
        self.instances.push(binding);
    }

    /// Transforms and merges a flattened subcell's `DrawingBindings` into this
    /// drawing's provenance: transforms all rectangles by `tf`, shifts every
    /// `shape_index` by `shape_offset`, rewrites every `scope` via
    /// `scope_rewrite`, namespaces local IDs by `path`, rotates handle axes
    /// on quarter turns, and composes nested `PlacedInstanceBinding`
    /// transforms via `child_tf.checked_then(tf)`.
    ///
    /// Note: `flatten_one` does not append subcell `pins` to the parent's
    /// `cell.pins`, so subcell `forwarded_copies` and `site_backings` are not
    /// copied with invalid `pin_index` values; parent-level `pass_pin` copies
    /// and post-flatten `build_site_backings` index the parent's actual pins
    /// against all merged shapes and contributions.
    pub fn merge_flattened_subcell(
        &mut self,
        path: &str,
        tf: &Transform,
        shape_offset: u32,
        sub_bindings: &DrawingBindings,
        scope_rewrite: impl Fn(&str) -> String,
    ) -> Result<(), String> {
        let ns = |id: &str| -> String {
            if id.is_empty() {
                String::new()
            } else {
                format!("{path}/{id}")
            }
        };
        let moved = |r: Option<&ProtoRect>|
         -> Result<MessageField<ProtoRect, buffa::Inline<ProtoRect>>, String> {
            let rect = cell_tree::rect(r);
            let shifted = tf
                .checked_rect(&rect)
                .ok_or_else(|| format!("rectangle overflow flattening subcell {path}"))?;
            Ok(proto_rect(&shifted))
        };
        let shift_idx = |idx: u32| -> Result<u32, String> {
            idx.checked_add(shape_offset)
                .ok_or_else(|| format!("shape_index overflow flattening subcell {path}"))
        };

        for sh in &sub_bindings.source_handles {
            self.source_handles.push(SourceHandle {
                handle: sh.handle.clone(),
                kind: sh.kind.clone(),
                scope: scope_rewrite(&sh.scope),
                location: sh.location.clone(),
                along_handle: sh.along_handle.clone(),
                orientation: rotate_axis(sh.orientation, tf.rotation),
                ..Default::default()
            });
        }

        for rc in &sub_bindings.run_contributions {
            self.run_contributions.push(RunContribution {
                contribution_id: ns(&rc.contribution_id),
                run_id: ns(&rc.run_id),
                scope: scope_rewrite(&rc.scope),
                layer: rc.layer.clone(),
                net: rc.net.clone(),
                rect: moved(rc.rect.as_option())?,
                shape_index: shift_idx(rc.shape_index)?,
                kind: rc.kind,
                ..Default::default()
            });
        }

        for lo in &sub_bindings.layer_ownership {
            self.layer_ownership.push(LayerOwnership {
                layer: lo.layer.clone(),
                net: lo.net.clone(),
                owner_id: ns(&lo.owner_id),
                via_name: ns(&lo.via_name),
                scope: scope_rewrite(&lo.scope),
                rect: moved(lo.rect.as_option())?,
                shape_index: shift_idx(lo.shape_index)?,
                is_via_cut: lo.is_via_cut,
                is_via_pad: lo.is_via_pad,
                ..Default::default()
            });
        }

        for tp in &sub_bindings.terminal_pieces {
            self.terminal_pieces.push(TerminalPiece {
                piece_id: ns(&tp.piece_id),
                scope: scope_rewrite(&tp.scope),
                owner: tp.owner.clone(),
                terminal: tp.terminal.clone(),
                layer: tp.layer.clone(),
                net: tp.net.clone(),
                rect: moved(tp.rect.as_option())?,
                shape_index: shift_idx(tp.shape_index)?,
                ..Default::default()
            });
        }

        for fp in &sub_bindings.finishing_provenance {
            self.finishing_provenance.push(FinishingProvenance {
                kind: fp.kind,
                scope: scope_rewrite(&fp.scope),
                layer: fp.layer.clone(),
                net: fp.net.clone(),
                rect: moved(fp.rect.as_option())?,
                shape_index: shift_idx(fp.shape_index)?,
                owner_id: ns(&fp.owner_id),
                reason: fp.reason.clone(),
                ..Default::default()
            });
        }

        for inst in &sub_bindings.instances {
            let child_tf =
                Transform::checked(inst.x, inst.y, i64::from(inst.rotation), inst.mirror)
                    .map_err(|u| u.to_string())?;
            let composed = child_tf
                .checked_then(tf)
                .ok_or_else(|| format!("placement overflow flattening subcell {path}"))?;
            self.instances.push(PlacedInstanceBinding {
                instance: inst.instance.clone(),
                scope: scope_rewrite(&inst.scope),
                child_field: inst.child_field.clone(),
                child_target_label: inst.child_target_label.clone(),
                child_top_cell: inst.child_top_cell.clone(),
                child_interface_digest: inst.child_interface_digest.clone(),
                x: composed.x,
                y: composed.y,
                rotation: composed.rotation,
                mirror: composed.mirror,
                ..Default::default()
            });
        }

        Ok(())
    }

    /// Builds `SiteBacking` associations over the finalized `cell.pins` and
    /// `self.run_contributions`, keeping overlapping contributions at
    /// identical coordinates distinct.
    pub fn build_site_backings(&self, cell: &Geometry) -> Vec<SiteBacking> {
        // Group pins by port name in deterministic first-seen order.
        let mut port_order: Vec<&str> = Vec::new();
        let mut pins_by_port: BTreeMap<&str, Vec<(u32, &str, Rect)>> = BTreeMap::new();
        for (idx, pin) in cell.pins.iter().enumerate() {
            let Ok(pin_idx) = u32::try_from(idx) else {
                continue;
            };
            let rect = cell_tree::rect(pin.rect.as_option());
            if !pins_by_port.contains_key(pin.net.as_str()) {
                port_order.push(pin.net.as_str());
            }
            pins_by_port.entry(pin.net.as_str()).or_default().push((
                pin_idx,
                pin.layer.as_str(),
                rect,
            ));
        }

        let mut backings = Vec::with_capacity(port_order.len());
        for port in port_order {
            let port_pins = &pins_by_port[port];
            let pin_indices: Vec<u32> = port_pins.iter().map(|(i, _, _)| *i).collect();
            let mut seen_shapes: HashSet<u32> = HashSet::new();
            let mut shape_indices: Vec<u32> = Vec::new();
            let mut seen_contribs: HashSet<&str> = HashSet::new();
            let mut contribution_ids: Vec<String> = Vec::new();

            for rc in &self.run_contributions {
                if rc.net != port {
                    continue;
                }
                let rc_rect = cell_tree::rect(rc.rect.as_option());
                let overlaps_pin = port_pins.iter().any(|(_, pin_layer, pin_rect)| {
                    *pin_layer == rc.layer && pin_rect.overlaps(&rc_rect)
                });
                if overlaps_pin {
                    if seen_contribs.insert(rc.contribution_id.as_str()) {
                        contribution_ids.push(rc.contribution_id.clone());
                    }
                    if seen_shapes.insert(rc.shape_index) {
                        shape_indices.push(rc.shape_index);
                    }
                }
            }

            // Include any additional drawn backing shapes on the pin's (layer, net).
            for (idx, shape) in cell.shapes.iter().enumerate() {
                if shape.net != port {
                    continue;
                }
                let Ok(shape_idx) = u32::try_from(idx) else {
                    continue;
                };
                if seen_shapes.contains(&shape_idx) {
                    continue;
                }
                let shape_rect = cell_tree::rect(shape.rect.as_option());
                if port_pins.iter().any(|(_, pin_layer, pin_rect)| {
                    *pin_layer == shape.layer && pin_rect.overlaps(&shape_rect)
                }) {
                    seen_shapes.insert(shape_idx);
                    shape_indices.push(shape_idx);
                }
            }

            let extraction_points: Vec<ExtractionPoint> = port_pins
                .iter()
                .map(|(_, layer, rect)| ExtractionPoint {
                    layer: (*layer).to_string(),
                    x_nm: rect.x0 + (rect.x1 - rect.x0) / 2,
                    y_nm: rect.y0 + (rect.y1 - rect.y0) / 2,
                    weight: 1.0,
                    ..Default::default()
                })
                .collect();

            backings.push(SiteBacking {
                port: port.to_string(),
                site_key: String::new(),
                pin_indices,
                shape_indices,
                contribution_ids,
                extraction_points,
                ..Default::default()
            });
        }
        backings
    }

    /// Materializes a finalized [`DrawingBindings`] message for `(top_cell, pdk)`
    /// against `cell`.
    pub fn to_drawing_bindings(
        &self,
        top_cell: &str,
        pdk: &str,
        cell: &Geometry,
    ) -> DrawingBindings {
        DrawingBindings {
            format_version: FORMAT_VERSION,
            identity: MessageField::some(InterfaceIdentity {
                top_cell: top_cell.to_string(),
                pdk: pdk.to_string(),
                ..Default::default()
            }),
            source_handles: self.source_handles.clone(),
            run_contributions: self.run_contributions.clone(),
            instances: self.instances.clone(),
            terminal_pieces: self.terminal_pieces.clone(),
            layer_ownership: self.layer_ownership.clone(),
            forwarded_copies: self.forwarded_copies.clone(),
            finishing_provenance: self.finishing_provenance.clone(),
            site_backings: self.build_site_backings(cell),
            ..Default::default()
        }
    }
}
