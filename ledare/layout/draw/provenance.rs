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
use expansion_rust_proto::ledare::stick::{ColumnIndex, Expanded, Origin};
use geometry::{Rect, Transform};
use graph_rust_proto::ledare::routing::node;
use physical_interface::FORMAT_VERSION;
use physical_interface_rust_proto::ledare::{
    Axis, ContributionKind, DrawingBindings, ExtractionPoint, FinishingKind, FinishingProvenance,
    ForwardedCopy, InterfaceIdentity, LayerOwnership, PlacedInstanceBinding, RunContribution,
    SiteBacking, SourceHandle, SourceLocation, TerminalPiece,
};

/// Byte-offset to 1-based `(line, column)` lookup table for source files.
struct LineIndex<'a> {
    bytes: &'a [u8],
    starts: Vec<usize>,
}

impl<'a> LineIndex<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        let mut starts = vec![0usize];
        for (i, &b) in bytes.iter().enumerate() {
            if b == b'\n' {
                starts.push(i + 1);
            }
        }
        Self { bytes, starts }
    }

    fn line_col(&self, offset: u32) -> (u32, u32) {
        if self.bytes.is_empty() {
            return (0, 0);
        }
        let byte_off = (offset as usize).min(self.bytes.len());
        let idx = match self.starts.binary_search(&byte_off) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        let line = u32::try_from(idx + 1).unwrap_or(u32::MAX);
        let line_slice = &self.bytes[self.starts[idx]..byte_off];
        let char_col = std::str::from_utf8(line_slice)
            .map(|s| s.chars().count())
            .unwrap_or(line_slice.len());
        let col = u32::try_from(char_col + 1).unwrap_or(u32::MAX);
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

/// Resolves a column declaration's `(start, end)` byte span when `ColumnIndex`
/// does not carry explicit bounds directly, preferring boundary nodes and
/// column segments (whose origins record the `column(...)` declaration) over
/// join vias on tracks.
fn resolve_column_span_from_origins(
    col: &ColumnIndex,
    origin_by_name: &HashMap<&str, (u32, u32)>,
    node_kinds: &HashMap<&str, &'static str>,
    segment_names: &HashSet<&str>,
    provenance: &[Origin],
) -> (u32, u32) {
    if let Some(&span) = origin_by_name.get(col.label.as_str())
        && (span.0 > 0 || span.1 > 0)
    {
        return span;
    }
    for node in &col.nodes {
        if node_kinds.get(node.as_str()) == Some(&"boundary")
            && let Some(&span) = origin_by_name.get(node.as_str())
            && (span.0 > 0 || span.1 > 0)
        {
            return span;
        }
    }
    let seg_prefix = format!("{}/", col.label);
    for origin in provenance {
        if origin.name.starts_with(&seg_prefix)
            && segment_names.contains(origin.name.as_str())
            && (origin.start > 0 || origin.end > 0)
        {
            return (origin.start, origin.end);
        }
    }
    for node in &col.nodes {
        if let Some(&span) = origin_by_name.get(node.as_str())
            && (span.0 > 0 || span.1 > 0)
        {
            return span;
        }
    }
    (0, 0)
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

/// Computes the default integer-midpoint [`ExtractionPoint`] for `rect` on
/// `layer` in local coordinates.
pub fn midpoint_extraction_point(layer: &str, rect: &Rect) -> ExtractionPoint {
    ExtractionPoint {
        layer: layer.to_string(),
        x_nm: rect.x0 + (rect.x1 - rect.x0) / 2,
        y_nm: rect.y0 + (rect.y1 - rect.y0) / 2,
        weight: 1.0,
        ..Default::default()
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

fn rect_contains_point(rect: &Rect, x: i64, y: i64) -> bool {
    rect.x0 <= x && x <= rect.x1 && rect.y0 <= y && y <= rect.y1
}

/// Classification for a native/row netted shape recorded during finishing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowShapeKind {
    Wire,
    ViaCut,
    ViaPad,
}

/// One resolved child site attribution produced when forwarding a child pin in
/// `pass_pin`, carrying its clipped rectangle and transformed extraction points
/// in parent coordinates.
#[derive(Clone, Debug)]
pub struct ForwardedSite {
    pub child_site_key: String,
    pub rect: Rect,
    pub extraction_points: Vec<ExtractionPoint>,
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
    /// Transformed extraction points preserved for forwarded child/subcell pins
    /// during `pass_pin`, keyed by `(pin_index, child_site_key)`.
    forwarded_extraction_points: HashMap<(u32, String), Vec<ExtractionPoint>>,
    /// Transformed extraction points preserved from flattened subcell
    /// `SiteBacking`s during `merge_flattened_subcell` (`(port, site_key, point)`).
    flattened_extraction_points: Vec<(String, String, ExtractionPoint)>,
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
                    let (start, end) = if col.start > 0 || col.end > 0 {
                        (col.start, col.end)
                    } else {
                        resolve_column_span_from_origins(
                            col,
                            &origin_by_name,
                            &node_kinds,
                            &segment_names,
                            &expanded.provenance,
                        )
                    };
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
    /// `shape_index`, `pin_index`, resolved site attributions, and transformed
    /// extraction points.
    #[allow(clippy::too_many_arguments)]
    pub fn record_forwarded_copy(
        &mut self,
        shape_index: u32,
        pin_index: u32,
        scope: &str,
        instance: &str,
        child_port: &str,
        parent_port: &str,
        layer: &str,
        pin_rect: &Rect,
        sites: &[ForwardedSite],
    ) {
        let contribution_id = self.next_contribution_id();
        let owner_id = format!("{instance}.{child_port}");
        self.run_contributions.push(RunContribution {
            contribution_id,
            run_id: owner_id.clone(),
            scope: scope.to_string(),
            layer: layer.to_string(),
            net: parent_port.to_string(),
            rect: proto_rect(pin_rect),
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
            rect: proto_rect(pin_rect),
            shape_index,
            is_via_cut: false,
            is_via_pad: false,
            ..Default::default()
        });
        if sites.is_empty() {
            self.forwarded_copies.push(ForwardedCopy {
                scope: scope.to_string(),
                instance: instance.to_string(),
                child_port: child_port.to_string(),
                child_site_key: String::new(),
                parent_port: parent_port.to_string(),
                parent_site_key: String::new(),
                layer: layer.to_string(),
                rect: proto_rect(pin_rect),
                pin_index,
                ..Default::default()
            });
            return;
        }
        for site in sites {
            self.forwarded_copies.push(ForwardedCopy {
                scope: scope.to_string(),
                instance: instance.to_string(),
                child_port: child_port.to_string(),
                child_site_key: site.child_site_key.clone(),
                parent_port: parent_port.to_string(),
                parent_site_key: String::new(),
                layer: layer.to_string(),
                rect: proto_rect(&site.rect),
                pin_index,
                ..Default::default()
            });
            if !site.extraction_points.is_empty() {
                self.forwarded_extraction_points
                    .entry((pin_index, site.child_site_key.clone()))
                    .or_default()
                    .extend(site.extraction_points.iter().cloned());
            }
        }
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
    /// netted cut, native via-enclosure pad, or conductor shape not already
    /// covered by lowering, forwarding, or finishing.
    #[allow(clippy::too_many_arguments)]
    pub fn record_row_shape(
        &mut self,
        shape_index: u32,
        scope: &str,
        owner: &str,
        layer: &str,
        net: &str,
        rect: &Rect,
        row_kind: RowShapeKind,
        via_name: &str,
        add_contribution: bool,
        add_ownership: bool,
    ) {
        let (contrib_kind, is_via_cut, is_via_pad) = match row_kind {
            RowShapeKind::ViaCut => (ContributionKind::CONTRIBUTION_VIA_CUT, true, false),
            RowShapeKind::ViaPad => (ContributionKind::CONTRIBUTION_VIA_PAD, false, true),
            RowShapeKind::Wire => (ContributionKind::CONTRIBUTION_WIRE, false, false),
        };
        if add_contribution {
            let contribution_id = self.next_contribution_id();
            self.run_contributions.push(RunContribution {
                contribution_id,
                run_id: if matches!(row_kind, RowShapeKind::Wire) {
                    owner.to_string()
                } else {
                    String::new()
                },
                scope: scope.to_string(),
                layer: layer.to_string(),
                net: net.to_string(),
                rect: proto_rect(rect),
                shape_index,
                kind: EnumValue::from(contrib_kind),
                ..Default::default()
            });
        }
        if add_ownership {
            self.layer_ownership.push(LayerOwnership {
                layer: layer.to_string(),
                net: net.to_string(),
                owner_id: owner.to_string(),
                via_name: if matches!(row_kind, RowShapeKind::ViaCut | RowShapeKind::ViaPad) {
                    via_name.to_string()
                } else {
                    String::new()
                },
                scope: scope.to_string(),
                rect: proto_rect(rect),
                shape_index,
                is_via_cut,
                is_via_pad,
                ..Default::default()
            });
        }
    }

    /// Records a resolved non-subcell child placement.
    pub fn record_placed_instance(&mut self, binding: PlacedInstanceBinding) {
        self.instances.push(binding);
    }

    /// Transforms and merges a flattened subcell's `DrawingBindings` into this
    /// drawing's provenance: transforms all rectangles and extraction points by
    /// `tf`, shifts every `shape_index` by `shape_offset`, rewrites every
    /// `scope` via `scope_rewrite`, namespaces local IDs by `path`, rotates
    /// handle axes on quarter turns, and composes nested
    /// `PlacedInstanceBinding` transforms via `child_tf.checked_then(tf)`.
    ///
    /// Note: `flatten_one` does not append subcell `pins` to the parent's
    /// `cell.pins`, so subcell `forwarded_copies` and `site_backings` are not
    /// copied with invalid `pin_index` values; instead, subcell extraction
    /// points are transformed via [`transform_extraction_point`] and retained so
    /// parent-level `build_site_backings` preserves exact transformed extraction
    /// coordinates rather than recomputing integer midpoints in parent space.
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

        for sb in &sub_bindings.site_backings {
            for ep in &sb.extraction_points {
                let moved_ep = transform_extraction_point(tf, ep).ok_or_else(|| {
                    format!("extraction point overflow flattening subcell {path}")
                })?;
                self.flattened_extraction_points.push((
                    sb.port.clone(),
                    sb.site_key.clone(),
                    moved_ep,
                ));
            }
        }

        Ok(())
    }

    /// Builds `SiteBacking` associations over the finalized `cell.pins` and
    /// `self.run_contributions`, preserving per-site identity (explicit site
    /// keys from `ForwardedCopy`, `""` for a single unnamed pin, or `pin_<i>`
    /// for multi-pin ports without explicit site keys), keeping overlapping
    /// contributions distinct, preserving transformed extraction points, and
    /// sorting canonically by `(port, site_key)`.
    pub fn build_site_backings(&self, cell: &Geometry) -> Vec<SiteBacking> {
        let mut pins_by_port: BTreeMap<&str, Vec<(u32, &str, Rect)>> = BTreeMap::new();
        for (idx, pin) in cell.pins.iter().enumerate() {
            let Ok(pin_idx) = u32::try_from(idx) else {
                continue;
            };
            let rect = cell_tree::rect(pin.rect.as_option());
            pins_by_port.entry(pin.net.as_str()).or_default().push((
                pin_idx,
                pin.layer.as_str(),
                rect,
            ));
        }

        let mut forwarded_by_pin: HashMap<(&str, u32), Vec<&ForwardedCopy>> = HashMap::new();
        for fc in &self.forwarded_copies {
            forwarded_by_pin
                .entry((fc.parent_port.as_str(), fc.pin_index))
                .or_default()
                .push(fc);
        }

        struct RawSlice<'a> {
            pin_order: usize,
            pin_idx: u32,
            layer: &'a str,
            rect: Rect,
            parent_site_key: &'a str,
            child_site_key: &'a str,
            instance: &'a str,
        }

        let mut backings = Vec::new();
        for (port, port_pins) in pins_by_port {
            let mut slices: Vec<RawSlice<'_>> = Vec::new();
            for (pin_order, &(pin_idx, pin_layer, pin_rect)) in port_pins.iter().enumerate() {
                let named_fwds: Vec<&ForwardedCopy> = forwarded_by_pin
                    .get(&(port, pin_idx))
                    .map(|list| {
                        list.iter()
                            .copied()
                            .filter(|fc| {
                                !fc.parent_site_key.is_empty() || !fc.child_site_key.is_empty()
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if !named_fwds.is_empty() {
                    for fc in named_fwds {
                        slices.push(RawSlice {
                            pin_order,
                            pin_idx,
                            layer: fc.layer.as_str(),
                            rect: cell_tree::rect(fc.rect.as_option()),
                            parent_site_key: fc.parent_site_key.as_str(),
                            child_site_key: fc.child_site_key.as_str(),
                            instance: fc.instance.as_str(),
                        });
                    }
                } else {
                    slices.push(RawSlice {
                        pin_order,
                        pin_idx,
                        layer: pin_layer,
                        rect: pin_rect,
                        parent_site_key: "",
                        child_site_key: "",
                        instance: "",
                    });
                }
            }

            let mut child_key_counts: HashMap<&str, usize> = HashMap::new();
            let mut inst_child_key_counts: HashMap<(&str, &str), usize> = HashMap::new();
            for s in &slices {
                if s.parent_site_key.is_empty() && !s.child_site_key.is_empty() {
                    *child_key_counts.entry(s.child_site_key).or_insert(0) += 1;
                    *inst_child_key_counts
                        .entry((s.instance, s.child_site_key))
                        .or_insert(0) += 1;
                }
            }

            let single_unnamed = slices.len() == 1
                && slices[0].parent_site_key.is_empty()
                && slices[0].child_site_key.is_empty();

            let mut grouped: BTreeMap<String, Vec<&RawSlice<'_>>> = BTreeMap::new();
            for s in &slices {
                let key = if !s.parent_site_key.is_empty() {
                    s.parent_site_key.to_string()
                } else if !s.child_site_key.is_empty() {
                    if child_key_counts.get(s.child_site_key).copied().unwrap_or(0) == 1 {
                        s.child_site_key.to_string()
                    } else if !s.instance.is_empty()
                        && inst_child_key_counts
                            .get(&(s.instance, s.child_site_key))
                            .copied()
                            .unwrap_or(0)
                            == 1
                    {
                        format!("{}:{}", s.instance, s.child_site_key)
                    } else {
                        format!("pin_{}:{}", s.pin_order, s.child_site_key)
                    }
                } else if single_unnamed {
                    String::new()
                } else {
                    format!("pin_{}", s.pin_order)
                };
                grouped.entry(key).or_default().push(s);
            }

            for (site_key, site_slices) in grouped {
                let mut pin_indices: Vec<u32> = site_slices.iter().map(|s| s.pin_idx).collect();
                pin_indices.sort_unstable();
                pin_indices.dedup();

                let mut seen_shapes: HashSet<u32> = HashSet::new();
                let mut shape_indices: Vec<u32> = Vec::new();
                let mut seen_contribs: HashSet<&str> = HashSet::new();
                let mut contribution_ids: Vec<String> = Vec::new();

                for rc in &self.run_contributions {
                    if rc.net != port {
                        continue;
                    }
                    let rc_rect = cell_tree::rect(rc.rect.as_option());
                    let overlaps_site = site_slices
                        .iter()
                        .any(|s| s.layer == rc.layer && s.rect.overlaps(&rc_rect));
                    if overlaps_site {
                        if seen_contribs.insert(rc.contribution_id.as_str()) {
                            contribution_ids.push(rc.contribution_id.clone());
                        }
                        if seen_shapes.insert(rc.shape_index) {
                            shape_indices.push(rc.shape_index);
                        }
                    }
                }

                // Include any additional drawn backing shapes on the site's (layer, net).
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
                    if site_slices
                        .iter()
                        .any(|s| s.layer == shape.layer && s.rect.overlaps(&shape_rect))
                    {
                        seen_shapes.insert(shape_idx);
                        shape_indices.push(shape_idx);
                    }
                }

                let mut seen_eps: HashSet<(String, i64, i64, u64)> = HashSet::new();
                let mut extraction_points: Vec<ExtractionPoint> = Vec::new();
                let mut push_ep = |ep: ExtractionPoint| {
                    let key = (ep.layer.clone(), ep.x_nm, ep.y_nm, ep.weight.to_bits());
                    if seen_eps.insert(key) {
                        extraction_points.push(ep);
                    }
                };

                for s in &site_slices {
                    if let Some(preserved) = self
                        .forwarded_extraction_points
                        .get(&(s.pin_idx, s.child_site_key.to_string()))
                        && !preserved.is_empty()
                    {
                        for ep in preserved {
                            push_ep(ep.clone());
                        }
                        continue;
                    }
                    let flattened: Vec<&ExtractionPoint> = self
                        .flattened_extraction_points
                        .iter()
                        .filter(|(fp_port, _, fp_ep)| {
                            fp_port == port
                                && fp_ep.layer == s.layer
                                && rect_contains_point(&s.rect, fp_ep.x_nm, fp_ep.y_nm)
                        })
                        .map(|(_, _, ep)| ep)
                        .collect();
                    if !flattened.is_empty() {
                        for ep in flattened {
                            push_ep(ep.clone());
                        }
                    } else {
                        push_ep(midpoint_extraction_point(s.layer, &s.rect));
                    }
                }

                backings.push(SiteBacking {
                    port: port.to_string(),
                    site_key,
                    pin_indices,
                    shape_indices,
                    contribution_ids,
                    extraction_points,
                    ..Default::default()
                });
            }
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
