// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Public scene data structures emitted by [`super::build`] and
//! [`super::build_mask_scene`], consumed by `json`, `summary`, and `svg`.

use std::collections::BTreeMap;

use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use expansion_rust_proto::ledare::stick::Expanded;
use gds_view::PdkLayers;
use gds_view::lyp::LayerProperties;
use lowering_rust_proto::ledare::lowering::Drawn;
use physical_interface_rust_proto::ledare::{DrawingBindings, InterfaceReport, PhysicalInterface};
use placed_rust_proto::ledare::rows::Rows;
use placement_rust_proto::ledare::rows::Declarations;
use statements_rust_proto::ledare::Statements;

use super::child_boundary::ChildBoundaryScene;
use super::interface::InterfaceScene;
use crate::layers::Palette;
use crate::logical::OrdersHeld;

/// All optional and required inputs to build a routing [`Scene`].
pub struct Inputs<'a> {
    pub title: &'a str,
    pub pdk_name: &'a str,
    pub expanded: &'a Expanded,
    pub rows_initial: &'a Rows,
    pub rows_lowered: Option<&'a Rows>,
    pub drawn: Option<&'a Drawn>,
    pub declarations: Option<&'a Declarations>,
    pub rows_statements: Option<&'a Statements>,
    pub circuit: Option<&'a Package>,
    pub cells: Option<&'a Library>,
    pub source_name: &'a str,
    pub source_text: Option<&'a str>,
    pub pdk_layers: Option<&'a PdkLayers>,
    pub layer_properties: Option<&'a LayerProperties>,
    pub physical_interface: Option<&'a PhysicalInterface>,
    pub drawing_bindings: Option<&'a DrawingBindings>,
    pub interface_report: Option<&'a InterfaceReport>,
    pub child_interfaces: Option<&'a BTreeMap<String, PhysicalInterface>>,
    pub private_subcell: Option<&'a str>,
    pub enclosing_wiring_check: Option<&'a str>,
}

/// Inputs to build a standalone Interface-only (or failed-drawing
/// declaration-only) [`Scene`] without requiring routing IR or GDS.
pub struct InterfaceOnlyInputs<'a> {
    pub title: &'a str,
    pub pdk_name: &'a str,
    pub physical_interface: Option<&'a PhysicalInterface>,
    pub drawing_bindings: Option<&'a DrawingBindings>,
    pub interface_report: Option<&'a InterfaceReport>,
    pub private_subcell: Option<&'a str>,
    pub enclosing_wiring_check: Option<&'a str>,
    pub pdk_layers: Option<&'a PdkLayers>,
    pub layer_properties: Option<&'a LayerProperties>,
}

/// One primitive shape that morphs 1:1 between Logical (`l`) and Proportional
/// (`p`) coordinates.
#[derive(Debug, Clone)]
pub struct MorphRect {
    pub layer: usize,
    pub l: [f64; 4],
    pub p: [f64; 4],
    pub net: Option<usize>,
    pub device: Option<usize>,
    pub entity: Option<usize>,
    pub group: usize,
    pub gds_key: Option<(i32, i32)>,
}

/// One orthogonal-unioned polygon rendered cleanly without interior seams at
/// rest (`t = 0` for Logical or `t = 1` for Proportional).
#[derive(Debug, Clone)]
pub struct UnionPoly {
    pub layer: usize,
    pub loops: Vec<Vec<(f64, f64)>>,
    pub net: Option<usize>,
    pub device: Option<usize>,
    pub entity: Option<usize>,
    pub gds_key: Option<(i32, i32)>,
}

/// Schematic device entry for the **Devices** tab and hover attribution.
#[derive(Debug, Clone)]
pub struct DeviceItem {
    pub name: String,
    pub kind: String,
    pub summary: String,
    pub row: String,
    pub nets: Vec<String>,
    pub mate: String,
    pub matched: bool,
    pub l_box: [f64; 4],
    pub p_box: [f64; 4],
    pub detail: String,
}

/// One physical pin rectangle on a port in `top_geom.pins` (nm coordinates).
#[derive(Debug, Clone, PartialEq)]
pub struct PortPinRect {
    pub layer: String,
    pub rect: [f64; 4],
}

/// Declared circuit port entry for the **Ports** tab, in schematic declaration
/// order (invariant under layout mirroring).
#[derive(Debug, Clone)]
pub struct PortItem {
    pub name: String,
    pub role: String,
    pub direction: String,
    pub group: String,
    pub net: Option<usize>,
    /// All pin shapes from `top_geom.pins` on this port, preserving split pins
    /// as separate rectangles; empty when pin geometry is missing.
    pub pins: Vec<PortPinRect>,
}

/// Ordered port group entry for the **Ports** tab, referencing member indices
/// in [`Scene::ports`] in declaration order.
#[derive(Debug, Clone)]
pub struct PortGroupItem {
    pub name: String,
    pub ports: Vec<usize>,
}

/// Net entry for the **Nets** tab.
#[derive(Debug, Clone)]
pub struct NetItem {
    pub name: String,
    pub role: String,
    pub direction: String,
    pub color: String,
    pub mate: String,
    pub rules: Vec<String>,
    pub devices: Vec<String>,
}

/// Visual overlay drawn on canvas when hovering or pinning a statement or
/// interactive entity.
#[derive(Debug, Clone)]
pub enum OverlayKind {
    /// Where a free item may stand, as far as its nearest limits say: in each
    /// direction in which it is free, from one limit to the other; in the
    /// other, its own extent (plus an optional wider envelope across, to the
    /// nearest hard limits that the order reaches, when an immediate limit is
    /// order only).
    RangeBand {
        l: [f64; 4],
        p: [f64; 4],
        axes: RangeAxes,
        hard_l: Option<[f64; 4]>,
        hard_p: Option<[f64; 4]>,
    },
    /// Symmetry axis line (`x0, y0, x1, y1` in L and P) + label.
    Axis {
        l: [f64; 4],
        p: [f64; 4],
        label: String,
    },
    /// Mate connector arc/segment between two mirrored items.
    Mate {
        l: [f64; 4],
        p: [f64; 4],
        label: String,
    },
    /// Hard limit line (a contact, a pin or a row's end across; a row's edge
    /// at a pinned gap up and down; a cell edge that the cell abuts) with
    /// outward diagonal hatch ticks (`side = -1` left/top, `+1` right/bottom).
    HardLimit {
        l: [f64; 4],
        p: [f64; 4],
        label: String,
        horizontal: bool,
        side: i8,
    },
    /// Order-only arrow: an order whose two ends the lowering both places
    /// (an ordered list's, between free peers, or a free item's nearest limit
    /// that still moves).
    OrderArrow {
        l: [f64; 4],
        p: [f64; 4],
        label: String,
        /// The entity of the nearest limit that it points at.
        peer: Option<usize>,
        /// Whether an ordered list's line stands for it where that is drawn.
        listed: bool,
    },
    /// An ordered list of the diagram's, whole, around its items `at`, which the
    /// entity is: one line with a tick at each thing.
    List {
        things: Vec<ListedThing>,
        at: Vec<usize>,
        /// Whether it orders left to right.
        across: bool,
    },
    /// Highlighted bounding box (cleared band, fill exclusion, meet seam,
    /// guard ring, frame boundary, row envelope).
    Band {
        l: [f64; 4],
        p: [f64; 4],
        label: String,
        tone: String,
    },
    /// Point badge (e.g. unpaired pin, via pad side, pin mark).
    Badge {
        l: [f64; 2],
        p: [f64; 2],
        label: String,
        tone: String,
    },
}

/// An item of an [`OverlayKind::List`]: where it stands, in Logical and in
/// Proportional, and of contacts, each of them, which have no entity that lights.
#[derive(Debug, Clone)]
pub struct ListedThing {
    pub contacts: bool,
    pub places: Vec<([f64; 4], [f64; 4])>,
}

/// Statement / constraint / solver choice entry for the **Statements** tab.
#[derive(Debug, Clone)]
pub struct StatementItem {
    pub id: String,
    pub kind: String,
    pub badge: String,
    pub title: String,
    pub source: String,
    pub why: String,
    pub detail: String,
    pub nets: Vec<usize>,
    pub devices: Vec<usize>,
    pub entities: Vec<usize>,
    pub overlays: Vec<OverlayKind>,
}

/// Interactive hit-testable entity on the canvas (row, column, track, via,
/// free end, edge pin).
#[derive(Debug, Clone)]
pub struct EntityItem {
    pub name: String,
    pub kind: String,
    pub title: String,
    pub source: String,
    pub net: Option<usize>,
    pub device: Option<usize>,
    pub layer: Option<usize>,
    pub anchored: Option<bool>,
    pub freedom: String,
    pub l_box: [f64; 4],
    pub p_box: [f64; 4],
    pub detail: String,
    pub held_by: Vec<String>,
    pub left_open: Vec<String>,
    pub prop_note: String,
    pub mates: Vec<usize>,
    pub nbrs: Vec<usize>,
    pub unord: Vec<usize>,
    /// The other items of the ordered lists that it is in.
    pub listed: Vec<usize>,
    /// Its nearest limits that a list's line stands for, so that only Mask, which
    /// draws no line, lights them as `nbrs`.
    pub mask_nbrs: Vec<usize>,
    pub statements: Vec<usize>,
    pub overlays: Vec<OverlayKind>,
}

/// Screen-space label drawn over the canvas with collision avoidance
/// (devices, dummies, contact net labels).
#[derive(Debug, Clone)]
pub struct LabelItem {
    pub text: String,
    pub kind: String,
    pub l: [f64; 2],
    pub p: [f64; 2],
    pub color: String,
    pub layer: Option<usize>,
    pub net: Option<usize>,
    pub device: Option<usize>,
    pub entity: Option<usize>,
    pub priority: u8,
}

/// Frame outline shown as subtle background context.
#[derive(Debug, Clone)]
pub struct FrameBox {
    pub name: String,
    pub l: [f64; 4],
    pub p: [f64; 4],
    pub l_axis_x: f64,
    pub p_axis_x: f64,
}

/// Row-owned track territory box (`{row} + own tracks`).
#[derive(Debug, Clone)]
pub struct RowGroupItem {
    pub label: String,
    pub l: [f64; 4],
    pub p: [f64; 4],
}

/// Always-visible faint dash-dot symmetry axis line.
#[derive(Debug, Clone)]
pub struct AxisItem {
    pub l: [f64; 4],
    pub p: [f64; 4],
}

/// Top column margin header with 3-state freedom glyph and dotted guide line.
#[derive(Debug, Clone)]
pub struct ColHeaderItem {
    pub entity: usize,
    pub name: String,
    pub pin: bool,
    pub freedom: String,
    pub lx: f64,
    pub px: f64,
    pub l_y0: f64,
    pub l_y1: f64,
    pub p_y0: f64,
    pub p_y1: f64,
    pub net: Option<usize>,
    pub layer: Option<usize>,
}

/// Track margin label (outer left margin for frame 0; halo-stroked inline for
/// interior frames).
#[derive(Debug, Clone)]
pub struct TrackHeaderItem {
    pub entity: usize,
    pub name: String,
    pub pin: bool,
    pub margin: bool,
    pub lx: f64,
    pub ly: f64,
    pub px: f64,
    pub py: f64,
    pub frame_lx: f64,
    pub frame_px: f64,
    pub net: Option<usize>,
}

/// The directions in which a range overlay's item is free: the region is a
/// strip along one, capped at its limits, or a rectangle for both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeAxes {
    Across,
    UpDown,
    Both,
}

/// Row margin label with colored polarity/kind badge, in the right margin for
/// every frame's rows; `lx`/`px` is the right edge of the row's frame, where a
/// leader to the label starts.
#[derive(Debug, Clone)]
pub struct RowHeaderItem {
    pub entity: usize,
    pub name: String,
    pub pin: bool,
    pub badge: String,
    pub badge_kind: String,
    pub lx: f64,
    pub ly: f64,
    pub px: f64,
    pub py: f64,
}

/// Row gap annotation (`↕ auto` / `gap=0.50 µm`) or inter-frame gap badge.
#[derive(Debug, Clone)]
pub struct GapLabelItem {
    pub l_text: String,
    pub p_text: String,
    pub exact: bool,
    pub vertical: bool,
    pub lx: f64,
    pub ly: f64,
    pub px: f64,
    pub py: f64,
}

/// Static calm informative via, free-end, or edge-triangle glyph.
#[derive(Debug, Clone)]
pub struct ViaGlyphItem {
    pub entity: usize,
    pub kind: String,
    pub free_x: bool,
    pub col_via: bool,
    pub way: String,
    pub no_end_pad: bool,
    pub lx: f64,
    pub ly: f64,
    pub px: f64,
    pub py: f64,
    pub net: Option<usize>,
}

/// Aggregate structural, freedom, and solver-choice counters for static agent
/// summaries ([`crate::summary`]).
#[derive(Debug, Clone, Default)]
pub struct SummaryStats {
    pub row_count: usize,
    pub track_count: usize,
    pub anchored_columns: usize,
    pub slot_columns: usize,
    pub free_columns: usize,
    pub via_count: usize,
    pub segment_count: usize,
    pub unordered_pairs: usize,
    pub unpaired_pins: usize,
    pub rooms_decided: usize,
    pub cuts_kept: usize,
    pub open_orders_taken: usize,
    pub sides_taken: usize,
    pub end_rooms_count: usize,
    pub no_cut_notes: Vec<String>,
    /// The orders across that Logical couldn't hold (logical/order.rs).
    pub order_conflicts: Vec<String>,
    /// The rows' contacts as Logical keeps them (`LogicalLayout`'s): adjacent
    /// pairs, those reversed, and contacts off their row's mapping.
    pub contact_pairs: usize,
    pub contacts_reversed: usize,
    pub contacts_off_mapping: usize,
    /// The orders up and down in Logical, and those between two frames
    /// (`LogicalLayout::heights`).
    pub heights: OrdersHeld,
    pub heights_between_frames: OrdersHeld,
}

/// Placed child-cell instance in the top cell's frame, carried into the view's
/// JSON so a host page's focus call can map cell-local boxes (`cellBoxes`) to
/// every placement of a cell and resolve instance paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceItem {
    pub path: String,
    pub cell: String,
    pub x: i64,
    pub y: i64,
    pub rotation: i32,
    pub mirror: bool,
}

/// Complete serializable scene for `ledare/view/layout/js/`.
#[derive(Debug, Clone)]
pub struct Scene {
    pub title: String,
    pub pdk: String,
    pub top_cell: String,
    pub has_interface: bool,
    pub has_logical: bool,
    pub has_proportional: bool,
    pub has_finished_mask: bool,
    pub unit_um_per_nm: f64,
    pub l_extent: [f64; 4],
    pub p_extent: [f64; 4],
    pub cell_l: [f64; 4],
    pub cell_p: [f64; 4],
    pub palette: Palette,
    pub interface: Option<InterfaceScene>,
    pub child_boundaries: Vec<ChildBoundaryScene>,
    pub frames: Vec<FrameBox>,
    pub row_groups: Vec<RowGroupItem>,
    pub axes: Vec<AxisItem>,
    pub col_headers: Vec<ColHeaderItem>,
    pub track_headers: Vec<TrackHeaderItem>,
    pub row_headers: Vec<RowHeaderItem>,
    pub gap_labels: Vec<GapLabelItem>,
    pub vias: Vec<ViaGlyphItem>,
    pub morph_rects: Vec<MorphRect>,
    pub l_polys: Vec<UnionPoly>,
    pub p_polys: Vec<UnionPoly>,
    pub l_merged: Vec<UnionPoly>,
    pub p_merged: Vec<UnionPoly>,
    pub mask_polys: Vec<UnionPoly>,
    pub devices: Vec<DeviceItem>,
    pub nets: Vec<NetItem>,
    pub ports: Vec<PortItem>,
    pub port_groups: Vec<PortGroupItem>,
    pub instances: Vec<InstanceItem>,
    pub statements: Vec<StatementItem>,
    pub entities: Vec<EntityItem>,
    pub labels: Vec<LabelItem>,
    /// What limits the items that the lowering places, for the plain-text
    /// summary: each row's gaps, then each track's nearest limits above and
    /// below, as the inspector says them.
    pub limits: Vec<String>,
    pub stats: SummaryStats,
}

/// Builds the complete [`Scene`] from `inputs`.
/// Raw physical Mask highlight shape before orthogonal unioning.
#[derive(Debug, Clone)]
pub(super) struct MaskRawShape {
    pub(super) layer: String,
    pub(super) rect: [f64; 4],
    pub(super) net: Option<usize>,
    pub(super) device: Option<usize>,
}
