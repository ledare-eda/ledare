//! Topological logical placement and truthful pre-lowering constraint analysis
//! for the routing view (aligned with `docs/proposals/routing_view.md` and the
//! original stick-view mock's freedom/order grammar).
//!
//! Computes:
//! - `across` (X) and `upright` (Y) equivalence classes via union-find;
//! - both `Expanded.frames` (`FrameIndex` for `.stk`) and pure-IR column/lane
//!   discovery (for `.stk.star` procedural layouts);
//! - 3-state column freedom (`Anchored` / `Slot` / `Free`), hard-anchor vs.
//!   coupled-free-neighbor bounds, and unordered peer pairs;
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
    /// Fixed by a row contact, row end, `pins_at`, or symmetry axis / image.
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

/// Kind of bound on one side of a free column, track, or via.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundKind {
    Hard,
    Free,
    None,
}

impl BoundKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hard => "hard",
            Self::Free => "free",
            Self::None => "none",
        }
    }
}

/// One side (left/right or up/down) of a feasible constraint range.
#[derive(Debug, Clone)]
pub struct BoundSide {
    pub kind: BoundKind,
    pub label: String,
    /// Entity name (column or track) when `kind == BoundKind::Free`, for
    /// coupled-free-neighbor highlighting.
    pub peer_entity: Option<String>,
    /// Logical coordinate along this axis.
    pub l_coord: f64,
    /// Key used by [`crate::scene`] to look up the matching Proportional coord:
    /// `"cell:lo"`, `"cell:hi"`, `"row:<r>:lo"`, `"row:<r>:hi"`,
    /// `"node:<n>"`, `"track:<t>"`, or `"obj:<o>:L|R"`.
    pub prop_ref: String,
}

/// Feasible range along X (columns/vias) or Y (tracks/vias).
#[derive(Debug, Clone)]
pub struct AxisBounds {
    pub lo: BoundSide,
    pub hi: BoundSide,
    pub hard_lo: Option<BoundSide>,
    pub hard_hi: Option<BoundSide>,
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
    /// Logical cell outline box `[x0, y0, x1, y1]`.
    pub cell_box: [f64; 4],
    /// Overall logical extent `[x0, y0, x1, y1]`.
    pub extent: [f64; 4],
    /// Whether this layout has an X-mirror axis and its logical X coordinate.
    pub axis_x: Option<f64>,
    pub centre_nm: Option<f64>,
    /// Total unordered column pairs (within same frame).
    pub unordered_column_pairs: usize,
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
    pub(super) has_index: bool,
}

impl<'a> PlaceInput<'a> {
    fn new(
        expanded: &'a Expanded,
        graph: &'a graph_rust_proto::ledare::routing::Graph,
        rows: &'a Rows,
        declarations: Option<&Declarations>,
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
            has_index,
        }
    }
}

/// Computes the complete logical placement and constraint/freedom analysis of
/// `expanded` on `rows`.
#[must_use]
pub fn place(
    expanded: &Expanded,
    rows: &Rows,
    declarations: Option<&Declarations>,
) -> LogicalLayout {
    let graph = expanded.graph.as_option().cloned().unwrap_or_default();
    let input = PlaceInput::new(expanded, &graph, rows, declarations);
    let eq = constraints::build_equivalences(&input);
    let mut xcon = constraints::collect_x_constraints(&input, &eq);
    let cols = columns::discover(&input, &eq, &xcon);
    let tracks = tracks::discover(&input, &eq, &xcon);
    let y = solve_y::solve(&input, &tracks);
    let x = solve_x::solve(&input, &eq, &mut xcon, &cols, &y);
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
