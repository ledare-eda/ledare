// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Private drawing-to-shape provenance collected during drawing and subcell
//! flattening, emitted as `DrawingBindings` (`<stem>_drawing_bindings.binpb`).
//!
//! Provenance is recorded before any shape unioning so overlapping
//! contributions at identical coordinates remain distinct with their exact
//! `shape_index` and `pin_index` into the drawn top cell's `Geometry`.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{Geometry, Rect as ProtoRect, Shape};
use expansion_rust_proto::ledare::stick::{ColumnIndex, Expanded, Origin, authored_connect};
use geometry::Rect;
use graph_rust_proto::ledare::routing::node;
use physical_interface::{FORMAT_VERSION, Region, connect_source_handle};
use physical_interface_rust_proto::ledare::{
    Axis, ConnectForm, ContributionKind, DrawingBindings, FinishingKind, FinishingProvenance,
    FlattenedSubcell, ForwardedCopy, InterfaceIdentity, LayerOwnership, PlacedInstanceBinding,
    RunContribution, SiteBacking, SitePoint, SourceHandle, SourceLocation, TerminalPiece,
};
use placement_rust_proto::ledare::rows::{Declarations, Value, declared_row, value};

pub use physical_interface::drawing_bindings::{
    ForwardedOriginKey, midpoint_site_point, originating_cell_transform,
    originating_cell_transform_in_library, originating_site_point, region_site_point,
    site_representative_point_for_pin, transform_site_point,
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

fn row_name_str(val: Option<&Value>) -> Option<&str> {
    match val?.value.as_ref()? {
        value::Value::Str(s) if !s.is_empty() => Some(s.as_str()),
        _ => None,
    }
}

/// Parses a row declaration's `"file:line"` source string into a
/// [`SourceLocation`], replacing generic/basename tags (such as `"layout"`)
/// with `default_file` when available.
fn parse_row_source(source: &str, default_file: &str) -> Option<SourceLocation> {
    let (raw_file, raw_line) = source.rsplit_once(':')?;
    let line: u32 = raw_line.trim().parse().ok()?;
    if line == 0 {
        return None;
    }
    let file = if !default_file.is_empty()
        && (raw_file.is_empty()
            || raw_file == "layout"
            || Path::new(default_file)
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|base| base == raw_file))
    {
        default_file.to_string()
    } else if !raw_file.is_empty() {
        raw_file.to_string()
    } else {
        default_file.to_string()
    };
    Some(SourceLocation {
        file,
        line,
        column: 1,
        end_line: line,
        end_column: 1,
        ..Default::default()
    })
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

/// Classification for a native/row netted shape recorded during finishing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowShapeKind {
    Wire,
    ViaCut,
    ViaPad,
}

/// One resolved child site attribution produced when forwarding a child or
/// subcell pin in `pass_pin`, carrying its exact clipped region (and bounding
/// box) and transformed geometric representative points in parent coordinates.
#[derive(Clone, Debug)]
pub struct ForwardedSite {
    pub child_site_key: String,
    pub rect: Rect,
    pub region: Option<Region>,
    pub representative_points: Vec<SitePoint>,
    pub child_pin_index: Option<u32>,
}

/// Resolved attribution for a copied child/subcell pin in `pass_pin`: zero or
/// more site-attributed [`ForwardedSite`] slices, plus any transformed
/// geometric representative points preserved for an unattributed copied pin (a
/// physical pin copied from a checked child outside every declared site) so
/// 1 nm parity is kept across rotations and mirrors even when no
/// `ForwardedCopy` is emitted.
#[derive(Clone, Debug, Default)]
pub struct ForwardedPin {
    pub sites: Vec<ForwardedSite>,
    pub unattributed_representative_points: Vec<SitePoint>,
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
    pub flattened_subcells: Vec<FlattenedSubcell>,
    pub unattributed_copied_pins: Vec<u32>,
    /// Transformed geometric representative points preserved for forwarded
    /// child pins during `pass_pin`, keyed by full origin identity
    /// `(pin_index, instance, child_port, child_site_key)`.
    forwarded_representative_points: HashMap<ForwardedOriginKey, Vec<SitePoint>>,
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

        if let Some(authored) = expanded.authored_interface.as_option() {
            let mut push_authored = |handle: String, kind: &str, start: u32, end: u32| {
                if handle.is_empty() || (start == 0 && end == 0) {
                    return;
                }
                if seen.insert((handle.clone(), kind.to_string())) {
                    self.source_handles.push(SourceHandle {
                        handle,
                        kind: kind.to_string(),
                        scope: String::new(),
                        location: MessageField::some(line_index.location(&file, start, end)),
                        along_handle: String::new(),
                        orientation: EnumValue::from(Axis::AXIS_UNSPECIFIED),
                        ..Default::default()
                    });
                }
            };
            if authored.explicit_interface {
                push_authored(
                    "interface".to_string(),
                    "interface",
                    authored.start,
                    authored.end,
                );
            }
            for ap in &authored.ports {
                let port_kind = if ap.whole_forward.is_set() {
                    "forward"
                } else {
                    "port"
                };
                push_authored(ap.name.clone(), port_kind, ap.start, ap.end);
                for site in &ap.sites {
                    let site_handle = if site.key.is_empty() {
                        ap.name.clone()
                    } else {
                        format!("{}:{}", ap.name, site.key)
                    };
                    let (start, end) = if site.start > 0 || site.end > 0 {
                        (site.start, site.end)
                    } else {
                        (ap.start, ap.end)
                    };
                    push_authored(site_handle, "site", start, end);
                }
            }
            let active_site_keys_by_port: HashMap<&str, Vec<String>> = authored
                .ports
                .iter()
                .map(|ap| {
                    let keys = ap
                        .sites
                        .iter()
                        .filter(|s| !s.optional_site)
                        .map(|s| s.key.clone())
                        .collect();
                    (ap.name.as_str(), keys)
                })
                .collect();
            for ac in &authored.connects {
                let handle = match &ac.kind {
                    Some(authored_connect::Kind::AllOf(keys)) => connect_source_handle(
                        &ac.port,
                        ConnectForm::CONNECT_FORM_ALL_OF,
                        &keys.keys,
                    ),
                    Some(authored_connect::Kind::AnyOf(keys)) => connect_source_handle(
                        &ac.port,
                        ConnectForm::CONNECT_FORM_ANY_OF,
                        &keys.keys,
                    ),
                    Some(authored_connect::Kind::AllSites(true)) => {
                        let keys = active_site_keys_by_port
                            .get(ac.port.as_str())
                            .map(Vec::as_slice)
                            .unwrap_or(&[]);
                        connect_source_handle(&ac.port, ConnectForm::CONNECT_FORM_ALL_OF, keys)
                    }
                    _ => ac.port.clone(),
                };
                push_authored(handle, "connect", ac.start, ac.end);
            }
            for lm in &authored.landmarks {
                push_authored(lm.name.clone(), "landmark", lm.start, lm.end);
            }
            for c in &authored.continuables {
                let h = if c.site_key.is_empty() {
                    c.port.clone()
                } else {
                    format!("{}:{}", c.port, c.site_key)
                };
                push_authored(h, "continuable", c.start, c.end);
            }
            for r in &authored.reaches {
                let h = if r.site_key.is_empty() {
                    r.port.clone()
                } else {
                    format!("{}:{}", r.port, r.site_key)
                };
                push_authored(h, "reaches", r.start, r.end);
            }
            for la in &authored.line_positions {
                let h = if !la.guaranteed_landmark.is_empty() {
                    la.guaranteed_landmark.clone()
                } else {
                    la.label.clone()
                };
                push_authored(h, "line_at", la.start, la.end);
            }
        }
    }

    /// Records source locations for declared placed child instances, named rows,
    /// schematic devices, and tap rows from `declarations` using each row's
    /// `file:line` source.
    ///
    /// Row names are recorded under `kind = "row"` and schematic device names
    /// under `kind = "device"` so a row named identically to another schematic
    /// device never collides in `DrawingBindings.source_handles`.
    pub fn record_row_declaration_handles(
        &mut self,
        declarations: &Declarations,
        source_path: &Path,
    ) {
        let default_file = source_path.to_string_lossy().into_owned();
        let mut seen: HashSet<(String, String)> = self
            .source_handles
            .iter()
            .map(|h| (h.handle.clone(), h.kind.clone()))
            .collect();
        let mut push_loc = |handle: &str, kind: &str, source: Option<&str>| {
            if handle.is_empty() || handle == "-" {
                return;
            }
            let Some(loc) = source.and_then(|s| parse_row_source(s, &default_file)) else {
                return;
            };
            if seen.insert((handle.to_string(), kind.to_string())) {
                self.source_handles.push(SourceHandle {
                    handle: handle.to_string(),
                    kind: kind.to_string(),
                    scope: String::new(),
                    location: MessageField::some(loc),
                    along_handle: String::new(),
                    orientation: EnumValue::from(Axis::AXIS_UNSPECIFIED),
                    ..Default::default()
                });
            }
        };

        for frame in &declarations.frames {
            for row in &frame.rows {
                match &row.row {
                    Some(declared_row::Row::Instances(insts)) => {
                        let src = insts.source.as_deref();
                        if let Some(row_name) = row_name_str(insts.name.as_option()) {
                            push_loc(row_name, "row", src);
                        }
                        for name in &insts.left {
                            push_loc(name, "instance", src);
                        }
                        if let Some(right) = insts.right.as_option() {
                            for name in &right.names {
                                push_loc(name, "instance", src);
                            }
                        }
                    }
                    Some(declared_row::Row::Transistors(t)) => {
                        let src = t.source.as_deref();
                        push_loc(&t.name, "row", src);
                        for name in &t.left {
                            push_loc(name, "device", src);
                        }
                        if let Some(right) = t.right.as_option() {
                            for name in &right.names {
                                push_loc(name, "device", src);
                            }
                        }
                    }
                    Some(declared_row::Row::Taps(t)) => {
                        let src = t.source.as_deref();
                        push_loc(&t.name, "row", src);
                    }
                    Some(declared_row::Row::Resistors(r)) => {
                        let src = r.source.as_deref();
                        if let Some(row_name) = row_name_str(r.name.as_option()) {
                            push_loc(row_name, "row", src);
                        }
                        for name in &r.left {
                            push_loc(name, "device", src);
                        }
                        if let Some(right) = r.right.as_option() {
                            for name in &right.names {
                                push_loc(name, "device", src);
                            }
                        }
                    }
                    Some(declared_row::Row::Capacitors(c)) => {
                        let src = c.source.as_deref();
                        if let Some(row_name) = row_name_str(c.name.as_option()) {
                            push_loc(row_name, "row", src);
                        }
                        for name in &c.names {
                            push_loc(name, "device", src);
                        }
                    }
                    Some(declared_row::Row::Diodes(d)) => {
                        let src = d.source.as_deref();
                        if let Some(row_name) = row_name_str(d.name.as_option()) {
                            push_loc(row_name, "row", src);
                        }
                        for name in &d.names {
                            push_loc(name, "device", src);
                        }
                    }
                    Some(declared_row::Row::CapacitorUnits(cu)) => {
                        let src = cu.source.as_deref();
                        if let Some(row_name) = row_name_str(cu.name.as_option()) {
                            push_loc(row_name, "row", src);
                        }
                        for name in &cu.places {
                            push_loc(name, "device", src);
                        }
                        if let Some(right) = cu.right.as_option() {
                            for name in &right.names {
                                push_loc(name, "device", src);
                            }
                        }
                    }
                    Some(declared_row::Row::Other(_)) | None => {}
                }
            }
        }
    }

    /// Records a single pre-union lowered shape pushed at `shape_index`,
    /// preserving distinct contributions even when shapes overlap at identical
    /// coordinates and recording the ordered contributing routing-graph segment
    /// handles for lowered wire runs.
    #[allow(clippy::too_many_arguments)]
    pub fn record_lowered_shape(
        &mut self,
        shape_index: u32,
        shape: &Shape,
        owner: &str,
        run_id: Option<&str>,
        segment_handles: &[String],
        is_cut: bool,
        is_via_owner: bool,
    ) {
        let (kind, resolved_run_id, resolved_segments, is_via_cut, is_via_pad, via_name) = if is_cut
        {
            (
                ContributionKind::CONTRIBUTION_VIA_CUT,
                String::new(),
                Vec::new(),
                true,
                false,
                owner.to_string(),
            )
        } else if let Some(run) = run_id {
            let mut segs: Vec<String> = Vec::new();
            for s in segment_handles {
                if !s.is_empty() && !segs.contains(s) {
                    segs.push(s.clone());
                }
            }
            if segs.is_empty() && !run.is_empty() {
                segs.push(run.to_string());
            }
            (
                ContributionKind::CONTRIBUTION_WIRE,
                run.to_string(),
                segs,
                false,
                false,
                String::new(),
            )
        } else if is_via_owner {
            (
                ContributionKind::CONTRIBUTION_VIA_PAD,
                String::new(),
                Vec::new(),
                false,
                true,
                owner.to_string(),
            )
        } else if owner.starts_with('$') {
            (
                ContributionKind::CONTRIBUTION_NOTCH_FILL,
                String::new(),
                Vec::new(),
                false,
                false,
                String::new(),
            )
        } else {
            // Non-run lowered conductors (such as junction copper-group covers
            // like `a_reach.turn`) do not belong to any routing run in
            // `Drawn.runs`. Preserve their junction ownership in
            // `LayerOwnership.owner_id` without inventing a run ID or segment
            // handle.
            (
                ContributionKind::CONTRIBUTION_WIRE,
                String::new(),
                Vec::new(),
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
            segment_handles: resolved_segments,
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
        self.record_forwarded_pin(
            shape_index,
            pin_index,
            scope,
            instance,
            child_port,
            parent_port,
            layer,
            pin_rect,
            sites,
            &[],
        );
    }

    /// Like [`Self::record_forwarded_copy`], also preserving transformed
    /// geometric representative points when `sites` is empty (a physical pin
    /// copied from a checked child outside every declared site).
    #[allow(clippy::too_many_arguments)]
    pub fn record_forwarded_pin(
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
        unattributed_representative_points: &[SitePoint],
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
            self.unattributed_copied_pins.push(pin_index);
            if !unattributed_representative_points.is_empty() {
                self.forwarded_representative_points
                    .entry((pin_index, String::new(), String::new(), String::new()))
                    .or_default()
                    .extend(unattributed_representative_points.iter().cloned());
            }
            return;
        }
        for site in sites {
            let region_proto = site
                .region
                .as_ref()
                .filter(|r| !r.is_empty())
                .map(Region::to_proto)
                .or_else(|| Region::from_rects([site.rect]).ok().map(|r| r.to_proto()));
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
                region: region_proto.map_or_else(MessageField::none, MessageField::some),
                child_pin_index: site.child_pin_index,
                ..Default::default()
            });
            if !site.representative_points.is_empty() {
                self.forwarded_representative_points
                    .entry((
                        pin_index,
                        instance.to_string(),
                        child_port.to_string(),
                        site.child_site_key.clone(),
                    ))
                    .or_default()
                    .extend(site.representative_points.iter().cloned());
            }
        }
    }

    /// Resolves `(owner_id, contribution_id)` for an existing cell-0 shape
    /// `shape_index` from recorded contributions, layer ownership, or terminal
    /// pieces so post-lowering finishing strips carry their originating
    /// conductor's identity and construction history.
    pub fn origin_of_shape(&self, shape_index: u32) -> (Option<String>, Option<String>) {
        let contrib = self
            .run_contributions
            .iter()
            .find(|rc| rc.shape_index == shape_index);
        let contrib_id = contrib.map(|rc| rc.contribution_id.clone());
        let owner = contrib
            .filter(|rc| !rc.run_id.is_empty())
            .map(|rc| rc.run_id.clone())
            .or_else(|| {
                self.layer_ownership
                    .iter()
                    .find(|lo| lo.shape_index == shape_index && !lo.owner_id.is_empty())
                    .map(|lo| lo.owner_id.clone())
            })
            .or_else(|| {
                self.terminal_pieces
                    .iter()
                    .find(|tp| tp.shape_index == shape_index && !tp.owner.is_empty())
                    .map(|tp| tp.owner.clone())
            });
        (owner, contrib_id)
    }

    /// Resolves `origin_contribution_id` and non-generic `owner_id` (plus
    /// matching `RunContribution.run_id` and `LayerOwnership.owner_id`) for
    /// finishing strips whose originating conductors (such as native row shapes)
    /// were recorded after `relax`, prior to any subcell flattening or
    /// namespacing.
    pub fn resolve_finishing_origins(&mut self) {
        let mut shape_origin: HashMap<u32, (String, String)> = HashMap::new();
        for rc in &self.run_contributions {
            shape_origin
                .entry(rc.shape_index)
                .or_insert_with(|| (rc.contribution_id.clone(), rc.run_id.clone()));
        }
        for lo in &self.layer_ownership {
            if !lo.owner_id.is_empty() {
                let entry = shape_origin
                    .entry(lo.shape_index)
                    .or_insert_with(|| (String::new(), String::new()));
                if entry.1.is_empty() {
                    entry.1 = lo.owner_id.clone();
                }
            }
        }
        for tp in &self.terminal_pieces {
            if !tp.owner.is_empty() {
                let entry = shape_origin
                    .entry(tp.shape_index)
                    .or_insert_with(|| (String::new(), String::new()));
                if entry.1.is_empty() {
                    entry.1 = tp.owner.clone();
                }
            }
        }

        let is_fallback_owner = |owner: &str, reason: &str| -> bool {
            owner.is_empty()
                || owner == reason
                || owner.rsplit('/').next().is_some_and(|tail| tail == reason)
        };

        let mut owner_updates: HashMap<u32, String> = HashMap::new();
        for fp in &mut self.finishing_provenance {
            let Some(orig_idx) = fp.origin_shape_index else {
                continue;
            };
            let Some((cid, orig_owner)) = shape_origin.get(&orig_idx).cloned() else {
                continue;
            };
            let had_empty_cid = fp.origin_contribution_id.is_empty();
            if had_empty_cid && !cid.is_empty() {
                fp.origin_contribution_id = cid;
            }
            let generic_owner = is_fallback_owner(&fp.owner_id, &fp.reason)
                || (had_empty_cid
                    && !fp.net.is_empty()
                    && fp.owner_id.ends_with(&format!(".{}", fp.net)));
            if generic_owner
                && !orig_owner.is_empty()
                && !is_fallback_owner(&orig_owner, &fp.reason)
            {
                fp.owner_id = orig_owner.clone();
                owner_updates.insert(fp.shape_index, orig_owner.clone());
                if let Some((_, entry_owner)) = shape_origin.get_mut(&fp.shape_index) {
                    *entry_owner = orig_owner;
                }
            }
        }
        if !owner_updates.is_empty() {
            for rc in &mut self.run_contributions {
                if let Some(new_owner) = owner_updates.get(&rc.shape_index) {
                    rc.run_id = new_owner.clone();
                }
            }
            for lo in &mut self.layer_ownership {
                if let Some(new_owner) = owner_updates.get(&lo.shape_index) {
                    lo.owner_id = new_owner.clone();
                }
            }
        }
    }

    /// Records a post-lowering finishing shape added during `relax` (relaxed
    /// line-width strip, relaxed enclosure / end pad, notch fill, or gate end
    /// cap), preserving its originating conductor's shape index, contribution
    /// ID, and owner identity.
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
        origin_shape_index: Option<u32>,
        origin_contribution_id: Option<&str>,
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
            origin_shape_index,
            origin_contribution_id: origin_contribution_id.unwrap_or_default().to_string(),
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

    /// Records a device/row terminal shape classified by `DeviceTerminalMatcher`,
    /// together with its sorted unique logical endpoint identities.
    #[allow(clippy::too_many_arguments)]
    pub fn record_terminal_piece(
        &mut self,
        shape_index: u32,
        scope: &str,
        owner: &str,
        fallback_owner: bool,
        terminal: &str,
        layer: &str,
        net: &str,
        rect: &Rect,
        endpoints: Vec<String>,
        add_contribution: bool,
    ) {
        let piece_id = self.next_piece_id();
        self.terminal_pieces.push(TerminalPiece {
            piece_id,
            scope: scope.to_string(),
            owner: owner.to_string(),
            fallback_owner,
            terminal: terminal.to_string(),
            layer: layer.to_string(),
            net: net.to_string(),
            rect: proto_rect(rect),
            shape_index,
            endpoints,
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

    /// Records pure geometry-only metadata for a subcell flattened during
    /// `flatten_one`, allowing subcell provenance to be merged cleanly in a
    /// separate post-draw step without coupling ancestor `draw` actions to
    /// subcell `DrawingBindings`.
    pub fn record_flattened_subcell(&mut self, flat: FlattenedSubcell) {
        self.flattened_subcells.push(flat);
    }

    /// Builds `SiteBacking` associations over the finalized `cell.pins` and
    /// `self.run_contributions` via the shared `physical_interface`
    /// implementation.
    pub fn build_site_backings(&self, cell: &Geometry) -> Vec<SiteBacking> {
        physical_interface::drawing_bindings::build_site_backings(
            cell,
            &self.forwarded_copies,
            &self.run_contributions,
            &self.forwarded_representative_points,
        )
    }

    /// Materializes a finalized (or local pre-merge when `flattened_subcells`
    /// is non-empty) [`DrawingBindings`] message for `(top_cell, pdk)` against
    /// `cell`.
    pub fn to_drawing_bindings(
        &self,
        top_cell: &str,
        pdk: &str,
        cell: &Geometry,
    ) -> DrawingBindings {
        let mut unattributed_copied_pins = self.unattributed_copied_pins.clone();
        unattributed_copied_pins.sort_unstable();
        unattributed_copied_pins.dedup();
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
            flattened_subcells: self.flattened_subcells.clone(),
            unattributed_copied_pins,
            ..Default::default()
        }
    }
}
