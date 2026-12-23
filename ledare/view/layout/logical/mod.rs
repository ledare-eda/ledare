// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Topological logical placement and truthful pre-lowering constraint analysis
//! for the routing view (aligned with `docs/proposals/done/routing_view.md` and the
//! original stick-view mock's freedom/order grammar).
//!
//! Computes:
//! - `across` (X) and `upright` (Y) equivalence classes via union-find;
//! - both `Expanded.frames` (`FrameIndex` for `.stk`) and pure-IR column/lane
//!   discovery (for `.stk.star` procedural layouts);
//! - 3-state column freedom (`Anchored` / `Slot` / `Free`), each free item's
//!   nearest limits on its two sides, a hard limit or order only, and
//!   unordered peer pairs;
//! - symmetric half-DAG longest-path Logical X placement and bottom-aligned
//!   multi-frame Logical Y placement (Y-up, matching silicon orientation) with
//!   row-owned track territory grouping.

use std::collections::{BTreeMap, BTreeSet};

use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::node;
use placed_rust_proto::ledare::rows::{Row, Rows, contact};
use placement_rust_proto::ledare::rows::Declarations;

mod assemble;
mod classify;
mod columns;
mod constraints;
mod heights;
mod order;
mod solve_x;
mod solve_y;
mod tracks;

pub use classify::classify_rows;

/// Logical band kind for a placed row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Transistors,
    Taps,
    Capacitors,
    Resistors,
    Diodes,
    CapacitorUnits,
    Instances,
    Unknown,
}

/// Three-state horizontal freedom of a vertical column (matching `●`, `◐`, `○`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freedom {
    /// Fixed by a row contact, row end, or symmetry axis / image.
    Anchored,
    /// Bounded strictly inside a slot between two fixed contacts (`Via.on`).
    Slot,
    /// Placed by the lowering within its X order / `within` bounds.
    Free,
}

impl Freedom {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Anchored => "anchored",
            Self::Slot => "slot",
            Self::Free => "free",
        }
    }
}

/// What limits a free column, track, or via on one side, by one meaning across
/// and up and down: a hard limit where the thing that the item is ordered
/// against can't move before the lowering places the item (across: a contact,
/// a pin or a row's end, whose x the rows fix; up and down: a row's edge where
/// the layout pins the gap that it bounds); order only where the lowering
/// still chooses both places (a neighbouring column or track, or a row's edge
/// where its gap can still widen); open where nothing is ordered on that side
/// before the cell's edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundKind {
    HardLimit,
    OrderOnly,
    Open,
}

impl BoundKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HardLimit => "hard limit",
            Self::OrderOnly => "order only",
            Self::Open => "open",
        }
    }
}

/// A gap between two neighbouring rows of a frame: its mode as the layout
/// states it in the rows' `stated`, which the lowering reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GapMode {
    /// Pinned where the rows' placement stands it, `placed` nm from the lower
    /// row's envelope's top to the upper's bottom, as the lowering pins it
    /// (and reports it, `GapTaken`), which may be wider than the `stated`
    /// nm, as placement widens a gap for clearance; `stated` none where the
    /// rows state no gaps, and `placed` none where an envelope is missing.
    Pinned {
        placed: Option<i64>,
        stated: Option<i64>,
    },
    /// At least this many nm, which the lowering may widen (`auto` is 0).
    AtLeast(i64),
    /// The rows' statement gives no mode for it.
    Unstated,
}

impl GapMode {
    #[must_use]
    pub const fn is_pinned(self) -> bool {
        matches!(self, Self::Pinned { .. })
    }

    /// The gap's mode as a clause: "is pinned at 160 nm (stated 0 nm)", "can
    /// still widen (auto)".
    #[must_use]
    pub fn clause(self) -> String {
        match self {
            Self::Pinned {
                placed: Some(p),
                stated: Some(s),
            } if p != s => format!("is pinned at {p} nm (stated {s} nm)"),
            Self::Pinned {
                placed: Some(p),
                stated: Some(_),
            } => format!("is pinned at {p} nm"),
            Self::Pinned {
                placed: Some(p),
                stated: None,
            } => format!("is pinned at {p} nm, where the rows stand (they state no gaps)"),
            Self::Pinned { placed: None, .. } => "is pinned".to_owned(),
            Self::AtLeast(0) => "can still widen (auto)".to_owned(),
            Self::AtLeast(nm) => format!("can still widen (at least {nm} nm)"),
            Self::Unstated => "has no mode in the rows' statement".to_owned(),
        }
    }
}

/// Whether the lowering can move a row up or down, as its solve frees the
/// rows' offsets (row_places.rs's `free_rows` and `frames_free`) and pins
/// their gaps (`stated_gaps`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowPlace {
    /// The layout's only row, which the lowering never moves.
    Only,
    /// The row that stays where the rows are placed: the bottom row, or with
    /// frames the first frame's bottom row.
    Stays,
    /// Held to row `by`, which stays, by gaps that are all pinned.
    Held { by: String },
    /// A row of another frame than row `by`'s, which stays: held level with
    /// it by the frames' alignment, with every gap between the two and the
    /// rows that the alignment holds pinned.
    Aligned { by: String },
    /// The lowering can move it, for the reason `why`.
    Moves { why: String },
    /// The view can't tell, for the reason `why`.
    Unknown { why: String },
}

impl RowPlace {
    /// Whether the row's place is fixed before the lowering places the items
    /// ordered against it.
    #[must_use]
    pub const fn is_fixed(&self) -> bool {
        matches!(
            self,
            Self::Only | Self::Stays | Self::Held { .. } | Self::Aligned { .. }
        )
    }
}

/// The gap on one side of a row: the neighbouring row in its frame, and the
/// gap's mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowGap {
    pub row: String,
    pub mode: GapMode,
}

/// One side (left/right or up/down) of a feasible constraint range: the
/// nearest limit on that side in the stated order.
#[derive(Debug, Clone)]
pub struct BoundSide {
    pub kind: BoundKind,
    pub label: String,
    /// What the limit is, for the inspector's sentence: "row `input`, whose
    /// gap to row `pair` can still widen (auto)", "column `c3`, which the
    /// lowering places too", "the cell's left edge".
    pub what: String,
    /// The entity (column, track or row) that the limit is, when it is order
    /// only, which the view marks as the focused item's neighbour.
    pub peer_entity: Option<String>,
    /// Logical coordinate along this axis.
    pub l_coord: f64,
    /// Key used by [`crate::scene`] to look up the matching Proportional coord:
    /// `"cell:lo"`, `"cell:hi"`, `"row:<r>:lo"`, `"row:<r>:hi"`,
    /// `"node:<n>"`, `"track:<t>"`, or `"obj:<o>:L|R"`.
    pub prop_ref: String,
}

impl BoundSide {
    /// The limit on one side as a clause of the inspector's sentence, `side`
    /// as "on the left" or "above" and `stay` as "right of" or "below": "on
    /// the left, hard limit: must stay right of `pair left end`, whose x is
    /// known before the lowering".
    #[must_use]
    pub fn describe(&self, side: &str, stay: &str) -> String {
        match self.kind {
            BoundKind::HardLimit | BoundKind::OrderOnly => format!(
                "{side}, {}: must stay {stay} {}",
                self.kind.as_str(),
                self.what
            ),
            BoundKind::Open => format!("{side}, open to {}", self.what),
        }
    }
}

/// Feasible range along X (columns/vias) or Y (tracks/vias).
#[derive(Debug, Clone)]
pub struct AxisBounds {
    pub lo: BoundSide,
    pub hi: BoundSide,
    pub hard_lo: Option<BoundSide>,
    pub hard_hi: Option<BoundSide>,
}

impl AxisBounds {
    /// The nearest limits across as a sentence's clauses: "on the left, ...;
    /// on the right, ...".
    #[must_use]
    pub fn describe_x(&self) -> String {
        format!(
            "{}; {}",
            self.lo.describe("on the left", "right of"),
            self.hi.describe("on the right", "left of")
        )
    }

    /// The nearest limits up and down as a sentence's clauses: "above, ...;
    /// below, ...".
    #[must_use]
    pub fn describe_y(&self) -> String {
        format!(
            "{}; {}",
            self.hi.describe("above", "below"),
            self.lo.describe("below", "above")
        )
    }
}

/// Logical geometry of one frame.
#[derive(Debug, Clone)]
pub struct LogicalFrame {
    pub name: String,
    pub label: String,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub axis_x: f64,
    pub has_axis: bool,
    pub centre_nm: Option<f64>,
    /// Ordered row names in this frame from top down.
    pub rows_top_down: Vec<String>,
}

/// Logical geometry and constraint metadata of one placed row band.
#[derive(Debug, Clone)]
pub struct LogicalRow {
    pub name: String,
    pub frame: String,
    pub kind: RowKind,
    pub rail: bool,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub pinned: bool,
    pub owned_tracks: Vec<String>,
    /// The gaps to the neighbouring rows of its frame, above and below.
    pub gap_above: Option<RowGap>,
    pub gap_below: Option<RowGap>,
    pub unordered_cols: Vec<String>,
    pub held_by: Vec<String>,
    pub left_open: Vec<String>,
    /// Piecewise-linear `(phys_x_nm, logical_x)` anchors for mapping row shapes.
    pub x_anchors: Vec<(f64, f64)>,
}

/// Row-owned track territory box wrapping a transistor row and its owned tracks.
#[derive(Debug, Clone)]
pub struct RowGroupBox {
    pub row: String,
    pub frame: String,
    pub l: [f64; 4],
}

/// Logical geometry and constraint metadata of one horizontal track / lane.
#[derive(Debug, Clone)]
pub struct LogicalTrack {
    pub label: String,
    pub display: String,
    pub frame: String,
    pub y: f64,
    pub x0: f64,
    pub x1: f64,
    pub nets: Vec<String>,
    pub layers: Vec<String>,
    pub nodes: Vec<String>,
    pub segments: Vec<String>,
    pub wire_count: usize,
    pub owned_by: Option<(String, bool)>, // (row_name, above_row)
    pub pin_anchored: bool,
    pub exported: bool,
    pub y_bounds: Option<AxisBounds>,
    pub held_by: Vec<String>,
    pub left_open: Vec<String>,
}

/// Logical geometry and constraint metadata of one vertical column.
#[derive(Debug, Clone)]
pub struct LogicalColumn {
    pub label: String,
    pub ir_name: String,
    pub frame: String,
    pub net: String,
    pub layer: String,
    pub nodes: Vec<String>,
    pub segments: Vec<String>,
    pub x: f64,
    pub y0: f64,
    pub y1: f64,
    pub anchored: bool,
    pub freedom: Freedom,
    pub exported: bool,
    pub anchor_note: String,
    pub sym_mate: Option<(String, String)>, // (mate_col_label, transform)
    pub x_bounds: Option<AxisBounds>,
    pub unordered_cols: Vec<String>,
    pub held_by: Vec<String>,
    pub left_open: Vec<String>,
}

/// Constraint & freedom analysis for one non-pin routing node (via, junction,
/// or TOP/BOTTOM boundary).
#[derive(Debug, Clone)]
pub struct NodeAnalysis {
    pub free_x: bool,
    pub col_via: bool,
    pub track: Option<String>,
    pub sym_mate: Option<(String, String)>, // (mate_node, transform)
    pub x_bounds: Option<AxisBounds>,
    pub y_bounds: Option<AxisBounds>,
    pub held_by: Vec<String>,
    pub left_open: Vec<String>,
}

/// One placed child boundary feature (a pin's metal or landmark) participating
/// in the parent's logical X and Y solvers.
#[derive(Debug, Clone)]
pub struct ChildFeatureInput {
    /// Stable feature identifier unique within the child instance.
    pub id: String,
    pub port: String,
    pub pin_key: String,
    pub landmark: String,
    /// Transformed bounding box in parent initial-row nm coordinates.
    pub rect_nm: [i64; 4],
    /// Exact quarter-nm coordinate when this feature is a landmark.
    pub landmark_qnm: Option<i64>,
    pub is_vertical_landmark: bool,
    pub is_horizontal_landmark: bool,
    /// Matching parent `Row.contacts` names attaching to this feature.
    pub attached_contacts: Vec<String>,
    pub on_left: bool,
    pub on_right: bool,
    pub on_bottom: bool,
    pub on_top: bool,
    pub spans_x: bool,
    pub spans_y: bool,
}

/// Parent-promised axis coincidence between two lines (`"vertical"` for X
/// equality, `"horizontal"` for Y equality). Treated as a hard equality in
/// Logical placement, whereas incidental equal coordinates may separate.
#[derive(Debug, Clone)]
pub struct PromisedAxisCoincidence {
    pub axis: &'static str,
    /// `"child.<inst>:lm:<name>"`, `"child.<inst>:pin:<port>:<key>"`, or
    /// `"parent:axis"`.
    pub first: String,
    pub second: String,
    pub reason: String,
}

/// Placed child interface boundary supplied to [`place_with_children`].
#[derive(Debug, Clone)]
pub struct ChildPlacementInput {
    pub instance: String,
    pub row: String,
    pub outline_nm: [i64; 4],
    pub features: Vec<ChildFeatureInput>,
    pub promised_axes: Vec<PromisedAxisCoincidence>,
}

/// Geometric relation that the Logical projection could not preserve without
/// distortion or a false join, triggering a physical-scale detail indicator.
#[derive(Debug, Clone, PartialEq)]
pub struct UnpreservedRelation {
    pub kind: String,
    pub label: String,
    pub p_box: [f64; 4],
    pub l_anchor: [f64; 2],
    pub feature_ids: Vec<String>,
}

/// Solved logical coordinates of one placed child interface boundary.
#[derive(Debug, Clone, Default)]
pub struct LogicalChildLayout {
    pub instance: String,
    pub row: String,
    pub l_outline: [f64; 4],
    pub feature_l_box: BTreeMap<String, [f64; 4]>,
    pub v_landmark_lx: BTreeMap<String, f64>,
    pub h_landmark_ly: BTreeMap<String, f64>,
    pub promised_coincident_landmarks: BTreeSet<String>,
    pub unpreserved_relations: Vec<UnpreservedRelation>,
}

/// Complete logical placement & constraint output used by [`crate::scene`].
#[derive(Debug, Clone, Default)]
pub struct LogicalLayout {
    pub frames: Vec<LogicalFrame>,
    pub rows: BTreeMap<String, LogicalRow>,
    pub row_groups: Vec<RowGroupBox>,
    /// Ordered tracks (top-to-bottom within each frame).
    pub track_order: Vec<String>,
    pub tracks: BTreeMap<String, LogicalTrack>,
    /// Ordered columns (left-to-right).
    pub column_order: Vec<String>,
    pub columns: BTreeMap<String, LogicalColumn>,
    /// Contact name (`Row.contacts` or `Row.rail`) -> logical `[x0, y0, x1, y1]`.
    pub contacts: BTreeMap<String, [f64; 4]>,
    /// Graph node name -> logical `(x, y)`.
    pub nodes: BTreeMap<String, (f64, f64)>,
    /// Per-node freedom/bound analysis for vias, junctions, and edge pins.
    pub node_analysis: BTreeMap<String, NodeAnalysis>,
    /// Solved placed child interface boundaries keyed by instance name.
    pub children: BTreeMap<String, LogicalChildLayout>,
    /// Logical cell outline box `[x0, y0, x1, y1]`.
    pub cell_box: [f64; 4],
    /// Overall logical extent `[x0, y0, x1, y1]`.
    pub extent: [f64; 4],
    /// Whether this layout has an X-mirror axis and its logical X coordinate.
    pub axis_x: Option<f64>,
    pub centre_nm: Option<f64>,
    /// Total unordered column pairs (within same frame).
    pub unordered_column_pairs: usize,
    /// The orders across, and up and down, that the Logical placement couldn't
    /// hold, each a sentence (logical/order.rs, logical/heights.rs): a
    /// contradiction in the view's inputs.
    pub order_conflicts: Vec<String>,
    /// A transistor row's adjacent contacts at distinct places, those whose
    /// Logical x reverses the order in which they stand, and the contacts
    /// whose Logical x isn't what their row's mapping gives where they stand.
    pub contact_pairs: usize,
    pub contacts_reversed: usize,
    pub contacts_off_mapping: usize,
    /// The graph's constraints up and down between things of two lines, those
    /// of them between two frames, and of each how many Logical doesn't hold.
    pub heights: OrdersHeld,
    pub heights_between_frames: OrdersHeld,
}

/// How many orders there are, and how many of them Logical doesn't hold.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OrdersHeld {
    pub all: usize,
    pub broken: usize,
}

impl LogicalRow {
    /// Piecewise-linearly maps silicon X (`px_nm`) to Logical X inside this row.
    #[must_use]
    pub fn map_x(&self, px_nm: f64) -> f64 {
        if self.x_anchors.is_empty() {
            return (self.x0 + self.x1) * 0.5;
        }
        if px_nm <= self.x_anchors[0].0 {
            return self.x_anchors[0].1;
        }
        let last = self.x_anchors.len() - 1;
        if px_nm >= self.x_anchors[last].0 {
            return self.x_anchors[last].1;
        }
        for pair in self.x_anchors.windows(2) {
            let (n0, x0) = pair[0];
            let (n1, x1) = pair[1];
            if n0 <= px_nm && px_nm <= n1 {
                let u = if n1 > n0 {
                    (px_nm - n0) / (n1 - n0)
                } else {
                    0.5
                };
                return x0 + u * (x1 - x0);
            }
        }
        self.x_anchors[last].1
    }
}

// Logical sizing constants (Y-up grid units, matching stick_scene_v2 proportions).
pub(super) const ROW_H_MOS: f64 = 52.0;
pub(super) const ROW_H_MOS_DENSE: f64 = 40.0;
pub(super) const ROW_H_TAP: f64 = 16.0;
pub(super) const ROW_H_CAP_SINGLE: f64 = 128.0;
pub(super) const ROW_H_CAP_UNIT: f64 = 52.0;
pub(super) const ROW_H_RES: f64 = 72.0;
pub(super) const ROW_H_DIODE: f64 = 48.0;
pub(super) const ROW_H_CELL_TOP: f64 = 112.0;
pub(super) const ROW_H_CELL_BOT: f64 = 96.0;
pub(super) const TRACK_H: f64 = 17.0;
pub(super) const TRACK_H_DENSE: f64 = 13.0;
pub(super) const TRACK_OWNED_H: f64 = 15.0;
pub(super) const TRACK_OWNED_H_DENSE: f64 = 12.0;
pub(super) const SOLO_H: f64 = 11.0;
pub(super) const CHANNEL_GAP: f64 = 10.0;
pub(super) const CHANNEL_GAP_DENSE: f64 = 6.5;
pub(super) const GROUP_PAD: f64 = 6.0;
pub(super) const GROUP_TOP_PAD: f64 = 14.0;
pub(super) const COL_PITCH: f64 = 24.0;
pub(super) const CONTACT_PITCH: f64 = 24.0;
pub(super) const CELL_CONTACT_PITCH: f64 = 28.0;
pub(super) const CHILD_FEATURE_GAP: f64 = 16.0;
pub(super) const CHILD_FEATURE_GAP_Y: f64 = 14.0;
pub(super) const CHILD_EDGE_PAD: f64 = 10.0;
pub(super) const CHILD_SIBLING_GAP: f64 = 14.0;
pub(super) const CAP_UNIT_PITCH: f64 = 32.0;
pub(super) const FRAME_SEP: f64 = 46.0;

#[derive(Default)]
pub(super) struct UnionFind {
    parent: BTreeMap<String, String>,
}

impl UnionFind {
    pub(super) fn find(&mut self, x: &str) -> String {
        let Some(p) = self.parent.get(x).cloned() else {
            self.parent.insert(x.to_owned(), x.to_owned());
            return x.to_owned();
        };
        if p == x {
            return p;
        }
        let root = self.find(&p);
        self.parent.insert(x.to_owned(), root.clone());
        root
    }

    pub(super) fn find_ro(&self, x: &str) -> String {
        let mut cur = x;
        while let Some(p) = self.parent.get(cur) {
            if p == cur {
                return p.clone();
            }
            cur = p;
        }
        x.to_owned()
    }

    pub(super) fn join(&mut self, a: &str, b: &str) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra != rb {
            if ra < rb {
                self.parent.insert(rb, ra);
            } else {
                self.parent.insert(ra, rb);
            }
        }
    }
}

#[derive(Clone)]
pub(super) struct ContactInfo {
    pub(super) name: String,
    pub(super) row: String,
    pub(super) net: String,
    pub(super) kind: Option<contact::Kind>,
    pub(super) rect: [i64; 4],
}

#[derive(Clone)]
pub(super) struct EdgeX {
    pub(super) a: String,
    pub(super) b: String,
    pub(super) gap: f64,
    pub(super) kind: &'static str,
    pub(super) label: String,
}

#[derive(Clone)]
pub(super) struct RawCol {
    pub(super) label: String,
    pub(super) ir_name: String,
    pub(super) frame: String,
    pub(super) net: String,
    pub(super) layer: String,
    pub(super) place: String,
    pub(super) nodes: Vec<String>,
    pub(super) segs: Vec<String>,
}

#[derive(Clone)]
pub(super) struct RawTrack {
    pub(super) name: String,
    pub(super) display: String,
    pub(super) frame: String,
    pub(super) nets: Vec<String>,
    pub(super) layers: Vec<String>,
    pub(super) nodes: Vec<String>,
    pub(super) segs: Vec<String>,
    pub(super) wire_count: usize,
}

/// Read-only indexed inputs shared across every placement phase.
pub(super) struct PlaceInput<'a> {
    pub(super) expanded: &'a Expanded,
    pub(super) graph: &'a graph_rust_proto::ledare::routing::Graph,
    pub(super) rows: &'a Rows,
    pub(super) row_kinds: BTreeMap<String, RowKind>,
    pub(super) row_by_name: BTreeMap<&'a str, &'a Row>,
    pub(super) multi_frame: bool,
    pub(super) frame_order: Vec<(String, String, Vec<String>)>,
    pub(super) row_frame: BTreeMap<String, String>,
    pub(super) contacts_i: BTreeMap<String, ContactInfo>,
    pub(super) row_env_nm: BTreeMap<String, [i64; 4]>,
    pub(super) obj_row: BTreeMap<String, String>,
    pub(super) obj_rect: BTreeMap<String, [i64; 4]>,
    pub(super) node_by_name: BTreeMap<&'a str, &'a node::Kind>,
    pub(super) node_names: Vec<String>,
    pub(super) seg_by_name: BTreeMap<&'a str, &'a graph_rust_proto::ledare::routing::Segment>,
    pub(super) seg_export_net: BTreeMap<String, String>,
    pub(super) pinned_rows: BTreeSet<String>,
    /// Each row's gap to the row above it and to the row below it in its frame.
    pub(super) gap_above: BTreeMap<String, RowGap>,
    pub(super) gap_below: BTreeMap<String, RowGap>,
    /// Whether the lowering can move each row up or down.
    pub(super) row_place: BTreeMap<String, RowPlace>,
    pub(super) has_index: bool,
    pub(super) children: &'a [ChildPlacementInput],
}

impl<'a> PlaceInput<'a> {
    fn new(
        expanded: &'a Expanded,
        graph: &'a graph_rust_proto::ledare::routing::Graph,
        rows: &'a Rows,
        declarations: Option<&Declarations>,
        children: &'a [ChildPlacementInput],
    ) -> Self {
        let row_kinds = classify_rows(rows, declarations);
        let row_by_name: BTreeMap<&str, &Row> =
            rows.rows.iter().map(|r| (r.name.as_str(), r)).collect();

        // Multi-frame discovery from `Rows.frames` (or single default frame `""`).
        let multi_frame = rows.frames.len() > 1;
        let frame_order: Vec<(String, String, Vec<String>)> = if !rows.frames.is_empty() {
            rows.frames
                .iter()
                .enumerate()
                .map(|(idx, f)| {
                    let label = expanded
                        .frames
                        .get(idx)
                        .map(|ef| {
                            if !ef.label.is_empty() {
                                ef.label.clone()
                            } else {
                                f.name.clone()
                            }
                        })
                        .unwrap_or_else(|| f.name.clone());
                    let key = if multi_frame {
                        f.name.clone()
                    } else {
                        String::new()
                    };
                    (key, label, f.rows.clone())
                })
                .collect()
        } else {
            let label = expanded
                .frames
                .first()
                .map(|ef| {
                    if !ef.label.is_empty() {
                        ef.label.clone()
                    } else {
                        ef.name.clone()
                    }
                })
                .unwrap_or_default();
            let row_names: Vec<String> = rows.rows.iter().map(|r| r.name.clone()).collect();
            vec![(String::new(), label, row_names)]
        };

        let mut row_frame: BTreeMap<String, String> = BTreeMap::new();
        for (fkey, _, rnames) in &frame_order {
            for rn in rnames {
                row_frame.insert(rn.clone(), fkey.clone());
            }
        }
        for r in &rows.rows {
            row_frame.entry(r.name.clone()).or_default();
        }

        // Build contact and row-object maps from placed `Rows`.
        let mut contacts_i: BTreeMap<String, ContactInfo> = BTreeMap::new();
        let mut row_env_nm: BTreeMap<String, [i64; 4]> = BTreeMap::new();
        for r in &rows.rows {
            let env = r
                .envelope
                .as_option()
                .map(|e| [e.x0, e.y0, e.x1, e.y1])
                .unwrap_or([0, 0, 1000, 1000]);
            row_env_nm.insert(r.name.clone(), env);
            for c in &r.contacts {
                if let Some(sh) = c.shape.as_option()
                    && let Some(rect) = sh.rect.as_option()
                {
                    contacts_i.insert(
                        c.name.clone(),
                        ContactInfo {
                            name: c.name.clone(),
                            row: r.name.clone(),
                            net: sh.net.clone(),
                            kind: c.kind.as_known(),
                            rect: [rect.x0, rect.y0, rect.x1, rect.y1],
                        },
                    );
                }
            }
            if let Some(rail) = r.rail.as_option()
                && let Some(sh) = rail.shape.as_option()
                && let Some(rect) = sh.rect.as_option()
            {
                contacts_i.insert(
                    rail.name.clone(),
                    ContactInfo {
                        name: rail.name.clone(),
                        row: r.name.clone(),
                        net: sh.net.clone(),
                        kind: Some(contact::Kind::RAIL),
                        rect: [rect.x0, rect.y0, rect.x1, rect.y1],
                    },
                );
            }
        }

        let mut obj_row: BTreeMap<String, String> = BTreeMap::new();
        let mut obj_rect: BTreeMap<String, [i64; 4]> = BTreeMap::new();
        for obj in &rows.objects {
            if !obj.row.is_empty() {
                obj_row.insert(obj.name.clone(), obj.row.clone());
            }
            if let Some(rect) = obj.rect.as_option() {
                obj_rect.insert(obj.name.clone(), [rect.x0, rect.y0, rect.x1, rect.y1]);
            }
        }
        for anchor in &rows.anchors {
            if !anchor.row.is_empty() {
                obj_row
                    .entry(anchor.name.clone())
                    .or_insert_with(|| anchor.row.clone());
            }
        }
        for (rname, &env) in &row_env_nm {
            let key = format!("row.{rname}");
            obj_row.entry(key.clone()).or_insert_with(|| rname.clone());
            obj_rect.entry(key).or_insert(env);
        }

        // Index graph nodes & segments.
        let mut node_by_name: BTreeMap<&str, &node::Kind> = BTreeMap::new();
        let mut node_names: Vec<String> = Vec::with_capacity(graph.nodes.len());
        for n in &graph.nodes {
            if let Some(kind) = &n.kind {
                let name = node_kind_name(kind);
                node_by_name.insert(name, kind);
                node_names.push(name.to_owned());
            }
        }
        let seg_by_name: BTreeMap<&str, &graph_rust_proto::ledare::routing::Segment> = graph
            .segments
            .iter()
            .map(|s| (s.name.as_str(), s))
            .collect();
        let mut seg_export_net: BTreeMap<String, String> = BTreeMap::new();
        let mut pinned_rows: BTreeSet<String> = BTreeSet::new();
        for exp in &graph.exports {
            if seg_by_name.contains_key(exp.segment.as_str()) {
                seg_export_net.insert(exp.segment.clone(), exp.net.clone());
            } else if let Some(node::Kind::Pin(p)) = node_by_name.get(exp.segment.as_str())
                && let Some(ci) = contacts_i.get(&p.source)
            {
                pinned_rows.insert(ci.row.clone());
            }
        }
        let (gap_above, gap_below) = row_gaps(rows);
        let row_place = row_places(rows, &gap_below);
        let has_index = expanded
            .frames
            .iter()
            .any(|f| !f.tracks.is_empty() || !f.columns.is_empty());
        Self {
            expanded,
            graph,
            rows,
            row_kinds,
            row_by_name,
            multi_frame,
            frame_order,
            row_frame,
            contacts_i,
            row_env_nm,
            obj_row,
            obj_rect,
            node_by_name,
            node_names,
            seg_by_name,
            seg_export_net,
            pinned_rows,
            gap_above,
            gap_below,
            row_place,
            has_index,
            children,
        }
    }
}

/// Each row's gaps to its neighbours in its frame, above and below, as the
/// lowering reads the rows' statement (row_places.rs's `gaps_taken`): the
/// neighbours are each two rows in turn of one frame (`Rows.rows`' order, top
/// to bottom), the k-th such pair's gap is `stated[k]`, and where `stated` is
/// empty every gap is pinned where the rows stand.
fn row_gaps(rows: &Rows) -> (BTreeMap<String, RowGap>, BTreeMap<String, RowGap>) {
    use placed_rust_proto::ledare::rows::gap::Gap;
    let mut above = BTreeMap::new();
    let mut below = BTreeMap::new();
    let pairs = rows.rows.windows(2).filter(|p| p[0].frame == p[1].frame);
    for (k, pair) in pairs.enumerate() {
        let (upper, lower) = (&pair[0], &pair[1]);
        let placed = match (upper.envelope.as_option(), lower.envelope.as_option()) {
            (Some(u), Some(l)) => Some(u.y0 - l.y1),
            _ => None,
        };
        let mode = if rows.stated.is_empty() {
            GapMode::Pinned {
                placed,
                stated: None,
            }
        } else {
            match rows.stated.get(k).and_then(|g| g.gap.as_ref()) {
                Some(Gap::Nm(nm)) => GapMode::Pinned {
                    placed,
                    stated: Some(*nm),
                },
                Some(Gap::AtLeast(nm)) => GapMode::AtLeast(*nm),
                None => GapMode::Unstated,
            }
        };
        below.insert(
            upper.name.clone(),
            RowGap {
                row: lower.name.clone(),
                mode,
            },
        );
        above.insert(
            lower.name.clone(),
            RowGap {
                row: upper.name.clone(),
                mode,
            },
        );
    }
    (above, below)
}

/// For each frame `k >= 1`, the alignment link `(reference, own_row, ref_row)`
/// tying frame `k`'s `own_row` to its parent frame `reference`'s `ref_row` in
/// the spanning tree rooted at frame `0`, indexed by `k - 1`. None where the
/// alignment can't be read, which the lowering refuses.
fn align_links(rows: &Rows) -> Option<Vec<(usize, usize, usize)>> {
    use placed_rust_proto::ledare::rows::align;
    let stated = rows.align.as_option()?.align.as_ref()?;
    if rows.frames.is_empty() {
        return Some(Vec::new());
    }
    let frame_rows: Vec<Vec<usize>> = rows
        .frames
        .iter()
        .map(|frame| {
            rows.rows
                .iter()
                .enumerate()
                .filter(|(_, r)| r.frame == frame.name)
                .map(|(i, _)| i)
                .collect()
        })
        .collect();
    if frame_rows.iter().any(Vec::is_empty) {
        return None;
    }
    match stated {
        align::Align::Side(side) => {
            let pick = |indices: &[usize]| -> Option<usize> {
                match side.as_known()? {
                    align::Side::TOP => indices.first().copied(),
                    align::Side::BOTTOM => indices.last().copied(),
                    _ => None,
                }
            };
            let first = pick(&frame_rows[0])?;
            let mut out = Vec::with_capacity(rows.frames.len().saturating_sub(1));
            for indices in &frame_rows[1..] {
                out.push((0, pick(indices)?, first));
            }
            Some(out)
        }
        align::Align::Rows(named) => {
            let find = |k: usize| -> Option<usize> {
                let name = named.rows.get(k)?;
                frame_rows[k]
                    .iter()
                    .copied()
                    .find(|&i| &rows.rows[i].name == name)
            };
            let first = find(0)?;
            let mut out = Vec::with_capacity(rows.frames.len().saturating_sub(1));
            for k in 1..rows.frames.len() {
                out.push((0, find(k)?, first));
            }
            Some(out)
        }
        align::Align::Links(links) => {
            if links.links.len() + 1 != rows.frames.len() {
                return None;
            }
            let mut ordered: Vec<Option<(usize, usize, usize)>> = vec![None; links.links.len()];
            for link in &links.links {
                let frame = usize::try_from(link.frame).ok()?;
                let reference = usize::try_from(link.reference).ok()?;
                if frame == 0
                    || frame >= rows.frames.len()
                    || reference >= rows.frames.len()
                    || reference == frame
                {
                    return None;
                }
                if ordered[frame - 1].is_some() {
                    return None;
                }
                let own_row = frame_rows[frame]
                    .iter()
                    .copied()
                    .find(|&i| rows.rows[i].name == link.row)?;
                let ref_row = frame_rows[reference]
                    .iter()
                    .copied()
                    .find(|&i| rows.rows[i].name == link.ref_row)?;
                ordered[frame - 1] = Some((reference, own_row, ref_row));
            }
            let resolved: Vec<(usize, usize, usize)> =
                ordered.into_iter().collect::<Option<_>>()?;
            // Reject cycles so the walk to frame 0 always terminates.
            for start in 1..rows.frames.len() {
                let mut cur = start;
                let mut steps = 0;
                while cur != 0 {
                    steps += 1;
                    if steps >= rows.frames.len() {
                        return None;
                    }
                    cur = resolved[cur - 1].0;
                }
            }
            Some(resolved)
        }
    }
}

/// What the gaps between rows `a` and `b` of one frame make of the two, each
/// two neighbours between them in turn: the first that can still widen
/// (`open`), and the first whose mode the view can't read, or that leads
/// nowhere (`unknown`); neither where every gap between them is pinned, or
/// the two are one row.
fn between(
    rows: &Rows,
    gap_below: &BTreeMap<String, RowGap>,
    a: usize,
    b: usize,
) -> (Option<String>, Option<String>) {
    let (upper, lower) = (a.min(b), a.max(b));
    let end = rows.rows[lower].name.as_str();
    let mut at = rows.rows[upper].name.as_str();
    let mut open = None;
    let mut unknown = None;
    let mut seen = BTreeSet::new();
    while at != end {
        if !seen.insert(at) {
            unknown.get_or_insert_with(|| format!("its gaps don't lead down to row `{end}`"));
            break;
        }
        let Some(g) = gap_below.get(at) else {
            unknown
                .get_or_insert_with(|| format!("no gap leads from row `{at}` down to row `{end}`"));
            break;
        };
        match g.mode {
            GapMode::Pinned { .. } => {}
            GapMode::AtLeast(_) => {
                open.get_or_insert_with(|| {
                    format!("the gap from row `{at}` to row `{}` can still widen", g.row)
                });
            }
            GapMode::Unstated => {
                unknown.get_or_insert_with(|| {
                    format!(
                        "the gap from row `{at}` to row `{}` has no stated mode",
                        g.row
                    )
                });
            }
        }
        at = &g.row;
    }
    (open, unknown)
}

/// Whether the lowering can move each row up or down, from what the
/// lowering's solve reads (row_places.rs's `free_rows`, `frames_free`,
/// `stated_gaps` and `frame_rows`): it moves no row of one row, and of more,
/// every row but the one that stays, the bottom row, or where frames stand
/// side by side the first frame's bottom row. What holds another row to that
/// one holds it in place too: within a frame, gaps that are all pinned;
/// between frames, the alignment, which keeps each frame's aligned row level
/// with the first frame's, so that a row is held where every gap is pinned
/// from it to its frame's aligned row, and from the first frame's aligned
/// row to the row that stays. One gap on that way that can still widen lets
/// the lowering move the row. The view's rows are the native rows that the
/// lowering is given (layout.bzl gives the drawing and the view the same
/// `rows`).
fn row_places(rows: &Rows, gap_below: &BTreeMap<String, RowGap>) -> BTreeMap<String, RowPlace> {
    let mut out = BTreeMap::new();
    if rows.rows.len() == 1 {
        out.insert(rows.rows[0].name.clone(), RowPlace::Only);
        return out;
    }
    let stays = if rows.frames.is_empty() {
        rows.rows.len().checked_sub(1)
    } else {
        let first = &rows.frames[0].name;
        rows.rows.iter().rposition(|r| &r.frame == first)
    };
    let Some(stays) = stays else {
        for r in &rows.rows {
            out.insert(
                r.name.clone(),
                RowPlace::Unknown {
                    why: "the first frame holds no row, which the lowering refuses".to_owned(),
                },
            );
        }
        return out;
    };
    let by = &rows.rows[stays].name;
    let links = align_links(rows);
    for (i, r) in rows.rows.iter().enumerate() {
        let same_frame = rows.frames.is_empty() || r.frame == rows.rows[stays].frame;
        let place = if i == stays {
            RowPlace::Stays
        } else if same_frame {
            match between(rows, gap_below, i, stays) {
                (Some(why), _) => RowPlace::Moves { why },
                (None, Some(why)) => RowPlace::Unknown { why },
                (None, None) => RowPlace::Held { by: by.clone() },
            }
        } else {
            // Walk the alignment link chain from this frame back to frame 0,
            // checking gaps along each frame segment to `stays`.
            let frame = rows.frames.iter().position(|f| f.name == r.frame);
            match (&links, frame) {
                (Some(links), Some(k)) if k > 0 => {
                    let mut cur_frame = k;
                    let mut cur_row = i;
                    let mut open: Option<(String, usize, usize)> = None;
                    let mut unknown: Option<String> = None;
                    let mut last_link = None;
                    while cur_frame > 0 {
                        let (reference, own_row, ref_row) = links[cur_frame - 1];
                        let (o, u) = between(rows, gap_below, cur_row, own_row);
                        if open.is_none()
                            && let Some(why) = o
                        {
                            open = Some((why, own_row, ref_row));
                        }
                        if unknown.is_none() {
                            unknown = u;
                        }
                        last_link = Some((own_row, ref_row));
                        cur_frame = reference;
                        cur_row = ref_row;
                    }
                    let (o, u) = between(rows, gap_below, cur_row, stays);
                    if open.is_none()
                        && let Some(why) = o
                        && let Some((own_row, ref_row)) = last_link
                    {
                        open = Some((why, own_row, ref_row));
                    }
                    if unknown.is_none() {
                        unknown = u;
                    }
                    match (open, unknown) {
                        (Some((why, own_row, ref_row)), _) => RowPlace::Moves {
                            why: format!(
                                "{why}, and the frames' alignment holds only row `{}` level with \
                                 row `{}`",
                                rows.rows[own_row].name, rows.rows[ref_row].name
                            ),
                        },
                        (None, Some(why)) => RowPlace::Unknown { why },
                        (None, None) => RowPlace::Aligned { by: by.clone() },
                    }
                }
                _ => RowPlace::Unknown {
                    why: "the frames' alignment, which ties its frame's rows to the first \
                          frame's, can't be read"
                        .to_owned(),
                },
            }
        };
        out.insert(r.name.clone(), place);
    }
    out
}

/// Computes the complete logical placement and constraint/freedom analysis of
/// `expanded` on `rows`.
#[must_use]
pub fn place(
    expanded: &Expanded,
    rows: &Rows,
    declarations: Option<&Declarations>,
) -> LogicalLayout {
    place_with_children(expanded, rows, declarations, &[])
}

/// Computes the complete logical placement and constraint/freedom analysis of
/// `expanded` on `rows`, with placed child interface boundaries (`children`)
/// participating directly in the parent's logical X and Y coordinates.
#[must_use]
pub fn place_with_children(
    expanded: &Expanded,
    rows: &Rows,
    declarations: Option<&Declarations>,
    children: &[ChildPlacementInput],
) -> LogicalLayout {
    let graph = expanded.graph.as_option().cloned().unwrap_or_default();
    let input = PlaceInput::new(expanded, &graph, rows, declarations, children);
    let eq = constraints::build_equivalences(&input);
    let mut xcon = constraints::collect_x_constraints(&input, &eq);
    let cols = columns::discover(&input, &eq, &xcon);
    let tracks = tracks::discover(&input, &eq, &xcon);
    let mut x = solve_x::solve(&input, &eq, &mut xcon, &cols);
    let (own, stacks, room) = solve_y::solve(&input, &tracks);
    let relations = heights::Relations::new(&input, &eq, &tracks);
    let across = |place: &str| x.across(&input, &eq, place);
    let y = heights::place(&input, &tracks, &relations, &stacks, room, &own, &across);
    x.reach(&y);
    let (mut out, row_anchors) =
        solve_x::assign_nodes_and_contacts(&input, &eq, &xcon, &tracks, &y, &x);
    let analysis = constraints::analyze(&xcon, &x);
    assemble::populate(
        &input,
        &eq,
        &xcon,
        &cols,
        &tracks,
        &y,
        &x,
        &analysis,
        row_anchors,
        &mut out,
    );
    out.order_conflicts.clone_from(&x.conflicts);
    (out.heights, out.heights_between_frames) = heights::held(&input, &relations, &y);
    out.order_conflicts.extend(y.conflicts);
    out
}

pub(super) fn node_kind_name(kind: &node::Kind) -> &str {
    match kind {
        node::Kind::Pin(p) => &p.name,
        node::Kind::Via(v) => &v.name,
        node::Kind::Junction(j) => &j.name,
        node::Kind::Boundary(b) => &b.name,
    }
}

pub(super) fn pin_contact_kind(
    nodes: &BTreeMap<&str, &node::Kind>,
    contacts: &BTreeMap<String, ContactInfo>,
    name: &str,
) -> Option<contact::Kind> {
    if let Some(node::Kind::Pin(p)) = nodes.get(name) {
        return contacts.get(&p.source).and_then(|c| c.kind);
    }
    None
}

pub(super) fn pin_row<'a>(
    nodes: &BTreeMap<&str, &node::Kind>,
    contacts: &'a BTreeMap<String, ContactInfo>,
    name: &str,
) -> Option<&'a str> {
    if let Some(node::Kind::Pin(p)) = nodes.get(name) {
        return contacts.get(&p.source).map(|c| c.row.as_str());
    }
    None
}

#[cfg(test)]
mod tests {
    use buffa::{EnumValue, MessageField};
    use cell_rust_proto::ledare::{Rect, Shape};
    use expansion_rust_proto::ledare::stick::{Expanded, FrameIndex, TrackIndex, WireIndex};
    use graph_rust_proto::ledare::routing::{
        Graph, NativeAccess, Node, Pin, Segment, SpatialOrder, Via, native_access, node, segment,
        spatial_order,
    };
    use placed_rust_proto::ledare::rows::{Align, Contact, Gap, Row, Rows, align, gap};

    use super::{BoundKind, GapMode, LogicalLayout, RowPlace, place, row_gaps, row_places};

    /// Track `t` ordered between rows `upper` (2000..3200 nm) and `lower`
    /// (0..1200 nm), whose gap the rows state as `stated`.
    fn between_two_rows(stated: Option<gap::Gap>) -> LogicalLayout {
        between_two_rows_ordered(stated, &["row.upper", "v", "row.lower"])
    }

    /// Track `t`, through via `v`, ordered by `items` against rows `upper` and
    /// `lower`, whose gap the rows state as `stated`.
    fn between_two_rows_ordered(stated: Option<gap::Gap>, items: &[&str]) -> LogicalLayout {
        let row = |name: &str, y0: i64| Row {
            name: name.to_owned(),
            envelope: MessageField::some(Rect {
                x0: 0,
                y0,
                x1: 1000,
                y1: y0 + 1200,
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut rows = Rows::default();
        rows.rows.push(row("upper", 2000));
        rows.rows.push(row("lower", 0));
        if let Some(g) = stated {
            rows.stated.push(Gap {
                gap: Some(g),
                ..Default::default()
            });
        }
        let mut graph = Graph::default();
        graph.nodes.push(Node {
            kind: Some(node::Kind::Via(Box::new(Via {
                name: "v".to_owned(),
                bottom: "m1".to_owned(),
                top: "m2".to_owned(),
                ..Default::default()
            }))),
            ..Default::default()
        });
        graph.orders.push(SpatialOrder {
            name: "o".to_owned(),
            direction: EnumValue::from(spatial_order::Direction::TOP_TO_BOTTOM),
            items: items.iter().map(|&i| i.to_owned()).collect(),
            ..Default::default()
        });
        let expanded = Expanded {
            graph: MessageField::some(graph),
            frames: vec![FrameIndex {
                tracks: vec![TrackIndex {
                    label: "t".to_owned(),
                    wires: vec![WireIndex {
                        name: "t.a".to_owned(),
                        net: "a".to_owned(),
                        layer: "m2".to_owned(),
                        stops: vec!["v".to_owned()],
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        place(&expanded, &rows, None)
    }

    /// Rows `upper`, `tie` and `lower` with track `t_top` above them and
    /// `t_bottom` below, as a diagram's expansion orders them: each track
    /// against its nearest row alone.
    #[test]
    fn a_row_under_another_row_stands_below_the_track_above_them() {
        let rows = stack(&[("upper", ""), ("tie", ""), ("lower", "")], &[], &[]);
        let mut graph = Graph::default();
        let mut tracks = Vec::new();
        for (label, via) in [("t_top", "a"), ("t_bottom", "b")] {
            graph.nodes.push(Node {
                kind: Some(node::Kind::Via(Box::new(Via {
                    name: via.to_owned(),
                    bottom: "m1".to_owned(),
                    top: "m2".to_owned(),
                    ..Default::default()
                }))),
                ..Default::default()
            });
            tracks.push(TrackIndex {
                label: label.to_owned(),
                wires: vec![WireIndex {
                    name: format!("{label}.w"),
                    net: via.to_owned(),
                    layer: "m2".to_owned(),
                    stops: vec![via.to_owned()],
                    ..Default::default()
                }],
                ..Default::default()
            });
        }
        for items in [["a", "row.upper"], ["row.lower", "b"]] {
            graph.orders.push(SpatialOrder {
                name: items.join("/"),
                direction: EnumValue::from(spatial_order::Direction::TOP_TO_BOTTOM),
                items: items.iter().map(|&i| i.to_owned()).collect(),
                ..Default::default()
            });
        }
        let expanded = Expanded {
            graph: MessageField::some(graph),
            frames: vec![FrameIndex {
                tracks,
                ..Default::default()
            }],
            ..Default::default()
        };
        let out = place(&expanded, &rows, None);
        let height = |name: &str| match out.rows.get(name) {
            Some(row) => f64::midpoint(row.y0, row.y1),
            None => out.tracks[name].y,
        };
        let lines = ["t_top", "upper", "tie", "lower", "t_bottom"];
        assert!(
            lines.windows(2).all(|w| height(w[0]) > height(w[1])),
            "{:?}",
            lines.map(|l| (l, height(l)))
        );
    }

    /// A script's view, which has no index of tracks: `rows`, each its name, its
    /// frame, its left end and its bottom, 1000 nm wide and 1200 nm high, and
    /// horizontal wires `lanes`, each from via `<lane>0` to `<lane>1`, or a via
    /// `<lane>0` alone where the name starts with `via`, with `orders` from the
    /// top down. Each of `escapes` joins a lane to a contact of a row under it.
    pub(super) fn script(
        rows: &[(&str, &str, i64, i64)],
        lanes: &[&str],
        orders: &[[&str; 2]],
        escapes: &[(&str, &str)],
    ) -> LogicalLayout {
        let mut placed = Rows::default();
        for &(name, frame, x0, y0) in rows {
            placed.rows.push(Row {
                name: name.to_owned(),
                frame: frame.to_owned(),
                envelope: MessageField::some(Rect {
                    x0,
                    y0,
                    x1: x0 + 1000,
                    y1: y0 + 1200,
                    ..Default::default()
                }),
                ..Default::default()
            });
            match placed.frames.iter_mut().find(|f| f.name == frame) {
                Some(f) => f.rows.push(name.to_owned()),
                None => placed.frames.push(placed_rust_proto::ledare::rows::Frame {
                    name: frame.to_owned(),
                    rows: vec![name.to_owned()],
                    ..Default::default()
                }),
            }
        }
        let mut graph = Graph::default();
        for &lane in lanes {
            let ends: &[&str] = if lane.starts_with("via") {
                &["0"]
            } else {
                &["0", "1"]
            };
            for end in ends {
                graph.nodes.push(Node {
                    kind: Some(node::Kind::Via(Box::new(Via {
                        name: format!("{lane}{end}"),
                        bottom: "m1".to_owned(),
                        top: "m2".to_owned(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                });
            }
            if ends.len() == 1 {
                continue;
            }
            graph.segments.push(Segment {
                name: lane.to_owned(),
                start: format!("{lane}0"),
                end: format!("{lane}1"),
                layer: "m2".to_owned(),
                direction: EnumValue::from(segment::Direction::RIGHT),
                ..Default::default()
            });
        }
        for items in orders {
            graph.orders.push(SpatialOrder {
                name: items.join("/"),
                direction: EnumValue::from(spatial_order::Direction::TOP_TO_BOTTOM),
                items: items.iter().map(|&i| i.to_owned()).collect(),
                ..Default::default()
            });
        }
        for &(lane, row) in escapes {
            let at = placed.rows.iter_mut().find(|r| r.name == row).expect(row);
            let contact = format!("{row}.{lane}");
            at.contacts.push(Contact {
                name: contact.clone(),
                shape: MessageField::some(Shape {
                    rect: at.envelope.clone(),
                    ..Default::default()
                }),
                ..Default::default()
            });
            graph.nodes.push(Node {
                kind: Some(node::Kind::Pin(Box::new(Pin {
                    name: format!("{contact}.pin"),
                    source: contact.clone(),
                    ..Default::default()
                }))),
                ..Default::default()
            });
            graph.accesses.push(NativeAccess {
                name: format!("{contact}.access"),
                pin: format!("{contact}.pin"),
                landing: format!("{lane}0"),
                side: EnumValue::from(native_access::Side::UP),
                ..Default::default()
            });
        }
        let expanded = Expanded {
            graph: MessageField::some(graph),
            ..Default::default()
        };
        place(&expanded, &placed, None)
    }

    /// The height in Logical of row `name`, or of the lane that node `<name>0`
    /// is on.
    fn height(out: &LogicalLayout, name: &str) -> f64 {
        match out.rows.get(name) {
            Some(row) => f64::midpoint(row.y0, row.y1),
            None => out.nodes[&format!("{name}0")].1,
        }
    }

    pub(super) fn assert_from_the_top_down(out: &LogicalLayout, lines: &[&str]) {
        let heights: Vec<f64> = lines.iter().map(|l| height(out, l)).collect();
        assert!(
            heights.windows(2).all(|w| w[0] > w[1]),
            "{lines:?}: {heights:?}"
        );
    }

    /// Nothing says on which side of `rail` lane `p` stands, so it stands by the
    /// row that it is ordered against, and above lane `q`, which it is above too.
    #[test]
    fn a_scripts_lane_with_no_row_above_it_stands_right_over_the_row_below_it() {
        let rows = [
            ("rail", "", 0, 4000),
            ("pair", "", 0, 2000),
            ("load", "", 0, 0),
        ];
        let out = script(&rows, &["p"], &[["p", "row.pair"]], &[]);
        assert_from_the_top_down(&out, &["rail", "p", "pair", "load"]);
        let out = script(
            &rows,
            &["p", "q"],
            &[["p", "row.load"], ["p", "q"], ["row.rail", "q"]],
            &[],
        );
        assert_from_the_top_down(&out, &["rail", "p", "q", "pair", "load"]);
        // Lane `w`, which no row bounds, doesn't take `p` up with it.
        let out = script(&rows, &["p", "w"], &[["p", "row.pair"], ["p", "w"]], &[]);
        assert_from_the_top_down(&out, &["rail", "p", "pair", "load"]);
        assert_from_the_top_down(&out, &["p", "w"]);
    }

    #[test]
    fn a_script_stacks_each_of_its_frames_apart() {
        let out = script(
            &[
                ("a_top", "a", 0, 2000),
                ("a_bottom", "a", 0, 0),
                ("b_top", "b", 5000, 2000),
                ("b_bottom", "b", 5000, 0),
            ],
            &["p", "q"],
            &[
                ["row.a_top", "p"],
                ["p", "row.a_bottom"],
                ["row.b_top", "q"],
                ["q", "row.b_bottom"],
            ],
            &[],
        );
        assert_from_the_top_down(&out, &["a_top", "p", "a_bottom"]);
        assert_from_the_top_down(&out, &["b_top", "q", "b_bottom"]);
        let frames: Vec<(&str, usize)> = out
            .frames
            .iter()
            .map(|f| (f.name.as_str(), f.rows_top_down.len()))
            .collect();
        assert_eq!(frames, [("a", 2), ("b", 2)]);
        let lane_frames: std::collections::BTreeSet<&str> =
            out.tracks.values().map(|t| t.frame.as_str()).collect();
        assert_eq!(lane_frames.into_iter().collect::<Vec<_>>(), ["a", "b"]);
    }

    /// Lane `v`, which stands above no row, below lane `u`, which `low` takes
    /// from above.
    #[test]
    fn a_scripts_lane_stands_below_a_rows_own_lane_that_stands_above_it() {
        let out = script(
            &[
                ("top", "", 0, 4000),
                ("mid", "", 0, 2000),
                ("low", "", 0, 0),
            ],
            &["u", "v"],
            &[["row.top", "v"], ["u", "v"]],
            &[("u", "low")],
        );
        assert_from_the_top_down(&out, &["top", "mid", "u", "v", "low"]);
    }

    /// Lane `q` stands above `p` through a row of the other frame alone.
    #[test]
    fn a_scripts_lanes_keep_an_order_through_another_frame() {
        let out = script(
            &[
                ("a_top", "a", 0, 2000),
                ("a_bottom", "a", 0, 0),
                ("b_mid", "b", 5000, 1000),
            ],
            &["p", "q"],
            &[
                ["row.a_top", "p"],
                ["p", "row.a_bottom"],
                ["row.a_top", "q"],
                ["q", "row.a_bottom"],
                ["q", "row.b_mid"],
                ["row.b_mid", "p"],
            ],
            &[],
        );
        assert_from_the_top_down(&out, &["a_top", "q", "p", "a_bottom"]);
    }

    /// In a frame of several, via `via_v` stands between row `a_top` and lane `p`.
    #[test]
    fn a_lane_of_points_is_a_scripts_nearest_limit_in_a_frame_of_several() {
        let out = script(
            &[
                ("a_top", "a", 0, 2000),
                ("a_bottom", "a", 0, 0),
                ("b_top", "b", 5000, 2000),
            ],
            &["p", "via_v"],
            &[
                ["row.a_top", "via_v0"],
                ["row.a_top", "p"],
                ["via_v0", "p"],
                ["p", "row.a_bottom"],
            ],
            &[],
        );
        assert_from_the_top_down(&out, &["a_top", "via_v", "p", "a_bottom"]);
        let limits = out.tracks["p"].y_bounds.as_ref().expect("bounds");
        assert!(limits.hi.what.contains("via_v0"), "{}", limits.hi.what);
    }

    #[test]
    fn a_rows_edge_at_a_pinned_gap_is_a_hard_limit() {
        let out = between_two_rows(Some(gap::Gap::Nm(800)));
        let yb = out.tracks["t"].y_bounds.as_ref().expect("bounds");
        assert_eq!(yb.hi.kind, BoundKind::HardLimit);
        assert_eq!(yb.lo.kind, BoundKind::HardLimit);
        assert_eq!(yb.hi.peer_entity, None);
        assert_eq!(
            yb.hi.what,
            "row `upper`, whose gap to row `lower` is pinned at 800 nm"
        );
        assert_eq!(yb.hi.prop_ref, "row:upper:y0");
        assert_eq!(yb.lo.prop_ref, "row:lower:y1");
        assert!(
            out.tracks["t"].left_open[0].contains(
                "above, hard limit: must stay below row `upper`, whose gap to row `lower` is \
                 pinned at 800 nm"
            ),
            "{:?}",
            out.tracks["t"].left_open
        );
    }

    #[test]
    fn a_rows_edge_at_a_gap_that_can_widen_is_order_only() {
        for (stated, clause) in [
            (gap::Gap::AtLeast(0), "can still widen (auto)"),
            (gap::Gap::AtLeast(300), "can still widen (at least 300 nm)"),
        ] {
            let out = between_two_rows(Some(stated));
            let yb = out.tracks["t"].y_bounds.as_ref().expect("bounds");
            assert_eq!(yb.hi.kind, BoundKind::OrderOnly);
            assert_eq!(yb.lo.kind, BoundKind::OrderOnly);
            // The row is the neighbour that the view marks, as a track is.
            assert_eq!(yb.hi.peer_entity.as_deref(), Some("upper"));
            assert_eq!(yb.lo.peer_entity.as_deref(), Some("lower"));
            assert_eq!(
                yb.lo.what,
                format!("row `lower`, whose gap to row `upper` {clause}")
            );
            // The limit is still the row's edge, not its middle.
            assert_eq!(yb.hi.prop_ref, "row:upper:y0");
        }
    }

    #[test]
    fn rows_that_state_no_gaps_pin_each_where_they_stand() {
        // As the lowering reads an empty `stated` (row_places.rs, `gaps_taken`).
        let out = between_two_rows(None);
        let yb = out.tracks["t"].y_bounds.as_ref().expect("bounds");
        assert_eq!(yb.hi.kind, BoundKind::HardLimit);
        assert_eq!(
            out.rows["upper"].gap_below.as_ref().map(|g| g.mode),
            Some(GapMode::Pinned {
                placed: Some(800),
                stated: None
            })
        );
    }

    #[test]
    fn a_row_says_what_its_gaps_are() {
        let out = between_two_rows(Some(gap::Gap::AtLeast(0)));
        assert_eq!(out.rows["upper"].gap_above, None);
        assert_eq!(
            out.rows["upper"].left_open,
            vec![
                "No row of its frame stands above it; its gap below, to row `lower`, can still \
                 widen (auto)."
                    .to_owned()
            ]
        );
        let pinned = between_two_rows(Some(gap::Gap::Nm(800)));
        assert!(
            pinned.rows["lower"].held_by.contains(
                &"Its gap above, to row `upper`, is pinned at 800 nm; no row of its frame \
                  stands below it."
                    .to_owned()
            ),
            "{:?}",
            pinned.rows["lower"].held_by
        );
    }

    /// Rows `(name, frame)` 1200 nm high, each 2000 nm above the next of its
    /// frame, with the gaps `stated` and the frames `frames`.
    fn stack(rows: &[(&str, &str)], stated: &[gap::Gap], frames: &[&str]) -> Rows {
        let mut out = Rows::default();
        let n = rows.len() as i64;
        for (i, &(name, frame)) in rows.iter().enumerate() {
            let y0 = (n - 1 - i as i64) * 2000;
            out.rows.push(Row {
                name: name.to_owned(),
                frame: frame.to_owned(),
                envelope: MessageField::some(Rect {
                    x0: 0,
                    y0,
                    x1: 1000,
                    y1: y0 + 1200,
                    ..Default::default()
                }),
                ..Default::default()
            });
        }
        for g in stated {
            out.stated.push(Gap {
                gap: Some(g.clone()),
                ..Default::default()
            });
        }
        for &f in frames {
            out.frames.push(placed_rust_proto::ledare::rows::Frame {
                name: f.to_owned(),
                ..Default::default()
            });
        }
        out
    }

    fn places(rows: &Rows) -> std::collections::BTreeMap<String, RowPlace> {
        let (_, below) = row_gaps(rows);
        row_places(rows, &below)
    }

    #[test]
    fn a_pinned_gap_is_given_as_placed_beside_its_statement() {
        let rows = stack(&[("a", ""), ("b", "")], &[gap::Gap::Nm(0)], &[]);
        let (_, below) = row_gaps(&rows);
        let mode = below["a"].mode;
        assert_eq!(
            mode,
            GapMode::Pinned {
                placed: Some(800),
                stated: Some(0)
            }
        );
        assert_eq!(mode.clause(), "is pinned at 800 nm (stated 0 nm)");
        let same = stack(&[("a", ""), ("b", "")], &[gap::Gap::Nm(800)], &[]);
        assert_eq!(row_gaps(&same).1["a"].mode.clause(), "is pinned at 800 nm");
        // No figure where the placed distance can't be read.
        let unknown = GapMode::Pinned {
            placed: None,
            stated: Some(0),
        };
        assert_eq!(unknown.clause(), "is pinned");
    }

    #[test]
    fn the_lowering_moves_every_row_but_the_bottom_one_unless_pinned_gaps_hold_it() {
        assert_eq!(places(&stack(&[("r", "")], &[], &[]))["r"], RowPlace::Only);
        let open = places(&stack(
            &[("a", ""), ("b", ""), ("c", "")],
            &[gap::Gap::Nm(800), gap::Gap::AtLeast(0)],
            &[],
        ));
        assert_eq!(open["c"], RowPlace::Stays);
        assert!(matches!(open["b"], RowPlace::Moves { .. }));
        // `a` is pinned to `b`, which moves.
        assert!(matches!(open["a"], RowPlace::Moves { .. }));
        let pinned = places(&stack(
            &[("a", ""), ("b", ""), ("c", "")],
            &[gap::Gap::Nm(800), gap::Gap::Nm(800)],
            &[],
        ));
        assert_eq!(pinned["a"], RowPlace::Held { by: "c".to_owned() });
        // Rows that state no gaps are pinned where they stand.
        let unstated = places(&stack(&[("a", ""), ("b", "")], &[], &[]));
        assert!(unstated["a"].is_fixed());
    }

    /// `rows` with its frames aligned at `side`.
    fn aligned_at(mut rows: Rows, side: align::Side) -> Rows {
        rows.align = MessageField::some(Align {
            align: Some(align::Align::Side(EnumValue::from(side))),
            ..Default::default()
        });
        rows
    }

    #[test]
    fn with_frames_the_alignment_holds_a_frames_rows_to_the_first_frames() {
        // Frames `f` (a over b) and `g` (c over d), every gap pinned.
        let pinned = stack(
            &[("a", "f"), ("b", "f"), ("c", "g"), ("d", "g")],
            &[gap::Gap::Nm(800), gap::Gap::Nm(800)],
            &["f", "g"],
        );
        let by_b = RowPlace::Aligned { by: "b".to_owned() };
        for side in [align::Side::BOTTOM, align::Side::TOP] {
            let p = places(&aligned_at(pinned.clone(), side));
            assert_eq!(p["b"], RowPlace::Stays);
            assert_eq!(p["a"], RowPlace::Held { by: "b".to_owned() });
            // The second frame's aligned row is level with the first's, and
            // pinned gaps join the rest: no row of it can move.
            assert_eq!(p["c"], by_b, "{side:?}");
            assert_eq!(p["d"], by_b, "{side:?}");
        }
        // Each frame one row, aligned at their bottoms: the second frame's
        // row is level with the row that stays.
        let one_each = aligned_at(
            stack(&[("a", "f"), ("b", "g")], &[], &["f", "g"]),
            align::Side::BOTTOM,
        );
        let p = places(&one_each);
        assert_eq!(p["a"], RowPlace::Stays);
        assert_eq!(p["b"], RowPlace::Aligned { by: "a".to_owned() });
        // The alignment by the rows that it names, one in each frame.
        let mut named = pinned.clone();
        named.align = MessageField::some(Align {
            align: Some(align::Align::Rows(Box::new(align::Named {
                rows: vec!["a".to_owned(), "d".to_owned()],
                ..Default::default()
            }))),
            ..Default::default()
        });
        assert_eq!(places(&named)["c"], by_b);
    }

    #[test]
    fn a_gap_that_can_widen_on_the_way_to_the_row_that_stays_frees_a_frames_row() {
        // The second frame's gap can widen: aligned at their bottoms, its
        // bottom row is held and its top row moves; aligned at their tops,
        // the reverse.
        let own_open = stack(
            &[("a", "f"), ("b", "f"), ("c", "g"), ("d", "g")],
            &[gap::Gap::Nm(800), gap::Gap::AtLeast(0)],
            &["f", "g"],
        );
        let bottom = places(&aligned_at(own_open.clone(), align::Side::BOTTOM));
        assert!(bottom["d"].is_fixed());
        assert!(matches!(bottom["c"], RowPlace::Moves { .. }));
        let top = places(&aligned_at(own_open, align::Side::TOP));
        assert!(top["c"].is_fixed());
        assert!(matches!(top["d"], RowPlace::Moves { .. }));
        // The first frame's gap can widen: aligned at their tops, the
        // second frame's rows move with the first frame's top row, though
        // their own gap is pinned; aligned at their bottoms, they are held.
        let first_open = stack(
            &[("a", "f"), ("b", "f"), ("c", "g"), ("d", "g")],
            &[gap::Gap::AtLeast(0), gap::Gap::Nm(800)],
            &["f", "g"],
        );
        let top = places(&aligned_at(first_open.clone(), align::Side::TOP));
        assert!(matches!(top["a"], RowPlace::Moves { .. }));
        assert!(matches!(top["c"], RowPlace::Moves { .. }));
        assert!(matches!(top["d"], RowPlace::Moves { .. }));
        let bottom = places(&aligned_at(first_open, align::Side::BOTTOM));
        assert!(bottom["c"].is_fixed());
        assert!(bottom["d"].is_fixed());
    }

    #[test]
    fn frames_whose_alignment_cant_be_read_leave_the_view_unable_to_tell() {
        // No alignment, which the lowering refuses: never a guessed place.
        let p = places(&stack(
            &[("a", "f"), ("b", "f"), ("c", "g"), ("d", "g")],
            &[gap::Gap::Nm(800), gap::Gap::Nm(800)],
            &["f", "g"],
        ));
        assert_eq!(p["b"], RowPlace::Stays);
        assert!(p["a"].is_fixed());
        assert!(matches!(p["c"], RowPlace::Unknown { .. }));
        assert!(matches!(p["d"], RowPlace::Unknown { .. }));
        assert!(!p["c"].is_fixed());
    }

    #[test]
    fn a_rows_outward_edge_is_a_hard_limit_where_the_row_cant_move() {
        // A track below the bottom row, which stays.
        let out =
            between_two_rows_ordered(Some(gap::Gap::AtLeast(0)), &["row.upper", "row.lower", "v"]);
        let yb = out.tracks["t"].y_bounds.as_ref().expect("bounds");
        assert_eq!(yb.hi.kind, BoundKind::HardLimit);
        assert_eq!(
            yb.hi.what,
            "row `lower`, the bottom row of its frame, which stays where the rows are placed"
        );
        // A track above the top row, which an open gap frees.
        let out =
            between_two_rows_ordered(Some(gap::Gap::AtLeast(0)), &["v", "row.upper", "row.lower"]);
        let yb = out.tracks["t"].y_bounds.as_ref().expect("bounds");
        assert_eq!(yb.lo.kind, BoundKind::OrderOnly);
        assert_eq!(yb.lo.peer_entity.as_deref(), Some("upper"));
        // ... and which a pinned one holds to the bottom row.
        let out =
            between_two_rows_ordered(Some(gap::Gap::Nm(800)), &["v", "row.upper", "row.lower"]);
        let yb = out.tracks["t"].y_bounds.as_ref().expect("bounds");
        assert_eq!(yb.lo.kind, BoundKind::HardLimit);
    }
}
