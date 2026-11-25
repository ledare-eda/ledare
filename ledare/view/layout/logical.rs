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

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::{
    boundary, correspondence, native_access, node, segment, spatial_order,
};
use placed_rust_proto::ledare::rows::{Row, Rows, contact};
use placement_rust_proto::ledare::rows::{Declarations, declared_row};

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
const ROW_H_MOS: f64 = 52.0;
const ROW_H_MOS_DENSE: f64 = 40.0;
const ROW_H_TAP: f64 = 16.0;
const ROW_H_CAP_SINGLE: f64 = 128.0;
const ROW_H_CAP_UNIT: f64 = 52.0;
const ROW_H_RES: f64 = 72.0;
const ROW_H_DIODE: f64 = 48.0;
const ROW_H_CELL_TOP: f64 = 112.0;
const ROW_H_CELL_BOT: f64 = 96.0;
const TRACK_H: f64 = 17.0;
const TRACK_H_DENSE: f64 = 13.0;
const TRACK_OWNED_H: f64 = 15.0;
const TRACK_OWNED_H_DENSE: f64 = 12.0;
const SOLO_H: f64 = 11.0;
const CHANNEL_GAP: f64 = 10.0;
const CHANNEL_GAP_DENSE: f64 = 6.5;
const GROUP_PAD: f64 = 6.0;
const GROUP_TOP_PAD: f64 = 14.0;
const COL_PITCH: f64 = 24.0;
const CONTACT_PITCH: f64 = 24.0;
const CELL_CONTACT_PITCH: f64 = 28.0;
const CAP_UNIT_PITCH: f64 = 32.0;
const FRAME_SEP: f64 = 46.0;

#[derive(Default)]
struct UnionFind {
    parent: BTreeMap<String, String>,
}

impl UnionFind {
    fn find(&mut self, x: &str) -> String {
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

    fn find_ro(&self, x: &str) -> String {
        let mut cur = x;
        while let Some(p) = self.parent.get(cur) {
            if p == cur {
                return p.clone();
            }
            cur = p;
        }
        x.to_owned()
    }

    fn join(&mut self, a: &str, b: &str) {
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

/// Infers each row's [`RowKind`] from `declarations` when available, falling
/// back to inspecting the placed `Rows` contacts and rails.
#[must_use]
pub fn classify_rows(
    rows: &Rows,
    declarations: Option<&Declarations>,
) -> BTreeMap<String, RowKind> {
    let mut kinds: BTreeMap<String, RowKind> = BTreeMap::new();
    if let Some(decl) = declarations {
        for frame in &decl.frames {
            for row in &frame.rows {
                match &row.row {
                    Some(declared_row::Row::Transistors(t)) => {
                        kinds.insert(t.name.clone(), RowKind::Transistors);
                    }
                    Some(declared_row::Row::Taps(t)) => {
                        kinds.insert(t.name.clone(), RowKind::Taps);
                    }
                    Some(declared_row::Row::Resistors(r)) => {
                        if let Some(name) = value_str(r.name.as_option()) {
                            kinds.insert(name, RowKind::Resistors);
                        }
                    }
                    Some(declared_row::Row::Capacitors(c)) => {
                        if let Some(name) = value_str(c.name.as_option()) {
                            kinds.insert(name, RowKind::Capacitors);
                        }
                    }
                    Some(declared_row::Row::Diodes(d)) => {
                        if let Some(name) = value_str(d.name.as_option()) {
                            kinds.insert(name, RowKind::Diodes);
                        }
                    }
                    Some(declared_row::Row::CapacitorUnits(cu)) => {
                        if let Some(name) = value_str(cu.name.as_option()) {
                            kinds.insert(name, RowKind::CapacitorUnits);
                        }
                    }
                    Some(declared_row::Row::Instances(inst)) => {
                        if let Some(name) = value_str(inst.name.as_option()) {
                            kinds.insert(name, RowKind::Instances);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    for row in &rows.rows {
        kinds
            .entry(row.name.clone())
            .or_insert_with(|| infer_row_kind(row));
    }
    kinds
}

fn value_str(v: Option<&placement_rust_proto::ledare::rows::Value>) -> Option<String> {
    match v?.value.as_ref()? {
        placement_rust_proto::ledare::rows::value::Value::Str(s) => Some(s.clone()),
        _ => None,
    }
}

fn infer_row_kind(row: &Row) -> RowKind {
    let has_gate = row
        .contacts
        .iter()
        .any(|c| c.kind.as_known() == Some(contact::Kind::GATE));
    let has_sd = row
        .contacts
        .iter()
        .any(|c| c.kind.as_known() == Some(contact::Kind::SD));
    if has_gate || has_sd {
        return RowKind::Transistors;
    }
    if row.rail.is_set() && row.contacts.is_empty() {
        return RowKind::Taps;
    }
    if row
        .contacts
        .iter()
        .any(|c| c.kind.as_known() == Some(contact::Kind::RAIL))
    {
        return RowKind::Instances;
    }
    if row
        .contacts
        .iter()
        .any(|c| c.kind.as_known() == Some(contact::Kind::TERMINAL))
    {
        return RowKind::Capacitors;
    }
    RowKind::Unknown
}

#[derive(Clone)]
struct ContactInfo {
    name: String,
    row: String,
    net: String,
    kind: Option<contact::Kind>,
    rect: [i64; 4],
}

#[derive(Clone)]
struct EdgeX {
    a: String,
    b: String,
    gap: f64,
    kind: &'static str,
    label: String,
}

#[derive(Clone)]
struct RawCol {
    label: String,
    ir_name: String,
    frame: String,
    net: String,
    layer: String,
    place: String,
    nodes: Vec<String>,
    segs: Vec<String>,
}

#[derive(Clone)]
struct RawTrack {
    name: String,
    display: String,
    frame: String,
    nets: Vec<String>,
    layers: Vec<String>,
    nodes: Vec<String>,
    segs: Vec<String>,
    wire_count: usize,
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

    // 1. Equivalence classes: `across` (same X) and `upright` (same Y).
    let mut across = UnionFind::default();
    let mut upright = UnionFind::default();
    for name in &node_names {
        across.find(name);
        upright.find(name);
    }
    for seg in &graph.segments {
        match seg.direction.as_known() {
            Some(segment::Direction::UP | segment::Direction::DOWN) => {
                across.join(&seg.start, &seg.end);
            }
            Some(segment::Direction::LEFT | segment::Direction::RIGHT) => {
                upright.join(&seg.start, &seg.end);
            }
            _ => {}
        }
    }
    for (&name, kind) in &node_by_name {
        if let node::Kind::Via(v) = kind {
            if let Some(at) = &v.at {
                across.join(name, at);
                upright.join(name, at);
            }
            if let Some(on) = v.on.as_option() {
                upright.join(name, &on.first);
                if on.first == on.second {
                    across.join(name, &on.first);
                }
            }
        }
    }

    let has_index = expanded
        .frames
        .iter()
        .any(|f| !f.tracks.is_empty() || !f.columns.is_empty());

    // Infer net for every graph node.
    let mut node_net: BTreeMap<String, String> = BTreeMap::new();
    for (&name, kind) in &node_by_name {
        if let node::Kind::Pin(p) = kind
            && let Some(ci) = contacts_i.get(&p.source)
        {
            node_net.insert(name.to_owned(), ci.net.clone());
        }
    }
    for (sname, enet) in &seg_export_net {
        if let Some(seg) = seg_by_name.get(sname.as_str()) {
            node_net
                .entry(seg.start.clone())
                .or_insert_with(|| enet.clone());
            node_net
                .entry(seg.end.clone())
                .or_insert_with(|| enet.clone());
        }
    }
    if has_index {
        for fr in &expanded.frames {
            for col in &fr.columns {
                for n in &col.nodes {
                    if !col.net.is_empty() {
                        node_net.insert(n.clone(), col.net.clone());
                    }
                }
            }
            for tr in &fr.tracks {
                for w in &tr.wires {
                    for st in &w.stops {
                        if !w.net.is_empty() {
                            node_net.insert(st.clone(), w.net.clone());
                        }
                    }
                }
            }
        }
    }
    let mut adj_net: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for seg in &graph.segments {
        adj_net
            .entry(seg.start.as_str())
            .or_default()
            .push(seg.end.as_str());
        adj_net
            .entry(seg.end.as_str())
            .or_default()
            .push(seg.start.as_str());
    }
    for (&name, kind) in &node_by_name {
        if let node::Kind::Via(v) = kind {
            if let Some(at) = &v.at {
                adj_net.entry(name).or_default().push(at.as_str());
                adj_net.entry(at.as_str()).or_default().push(name);
            }
            if let Some(on) = v.on.as_option() {
                adj_net.entry(name).or_default().push(on.first.as_str());
                adj_net.entry(on.first.as_str()).or_default().push(name);
            }
        }
    }
    let mut queue: VecDeque<String> = node_net.keys().cloned().collect();
    while let Some(u) = queue.pop_front() {
        let net = node_net[&u].clone();
        if let Some(nbrs) = adj_net.get(u.as_str()) {
            for &v in nbrs {
                if !node_net.contains_key(v) {
                    node_net.insert(v.to_owned(), net.clone());
                    queue.push_back(v.to_owned());
                }
            }
        }
    }

    // 2. Pre-lowering X constraints: `fixed_x`, `mates_x`, `centre_nm`, `edges_x`, `slots_x`.
    // fixed_x: place -> (x_nm, reason_kind, description, prop_ref)
    let mut fixed_x: BTreeMap<String, (f64, &'static str, String, String)> = BTreeMap::new();
    for (&name, kind) in &node_by_name {
        if let node::Kind::Pin(p) = kind
            && let Some(ci) = contacts_i.get(&p.source)
        {
            let place = across.find_ro(name);
            if name.ends_with(".left_end") {
                fixed_x.insert(
                    place,
                    (
                        ci.rect[0] as f64,
                        "rows",
                        format!("Left end of `{}`.", ci.name),
                        format!("node:{name}"),
                    ),
                );
            } else if name.ends_with(".right_end") {
                fixed_x.insert(
                    place,
                    (
                        ci.rect[2] as f64,
                        "rows",
                        format!("Right end of `{}`.", ci.name),
                        format!("node:{name}"),
                    ),
                );
            } else if ci.kind != Some(contact::Kind::RAIL) {
                fixed_x.insert(
                    place,
                    (
                        (ci.rect[0] + ci.rect[2]) as f64 * 0.5,
                        "rows",
                        format!("Stands on `{}`, placed by the rows.", ci.name),
                        format!("node:{name}"),
                    ),
                );
            }
        }
    }

    let mut centre_nm: Option<f64> = None;
    let mut mates_x: BTreeMap<String, (String, &'static str)> = BTreeMap::new();
    let mut sym_node_pairs: Vec<(String, String, &'static str)> = Vec::new();
    let mut net_partner: BTreeMap<String, String> = BTreeMap::new();
    let mut corr_names: BTreeSet<String> = BTreeSet::new();

    let contact_rect_for_about = |rname: &str| -> Option<[i64; 4]> {
        if let Some(ci) = contacts_i.get(rname) {
            return Some(ci.rect);
        }
        if let Some(node::Kind::Pin(p)) = node_by_name.get(rname)
            && let Some(ci) = contacts_i.get(&p.source)
        {
            return Some(ci.rect);
        }
        None
    };

    for corr in &graph.correspondences {
        let tr = match corr.transform.as_known() {
            Some(correspondence::Transform::MIRROR_X) => "mirror_x",
            Some(correspondence::Transform::MIRROR_Y) => "mirror_y",
            Some(correspondence::Transform::HALF_TURN) => "half_turn",
            _ => "symmetry",
        };
        if !corr.name.is_empty() {
            corr_names.insert(corr.name.clone());
        }
        if tr != "mirror_y"
            && let Some(about) = corr.about.as_option()
            && let (Some(ca), Some(cb)) = (
                contact_rect_for_about(&about.first),
                contact_rect_for_about(&about.second),
            )
        {
            centre_nm = Some((ca[0] + ca[2] + cb[0] + cb[2]) as f64 * 0.25);
        }
        for pair in &corr.pairs {
            sym_node_pairs.push((pair.first.clone(), pair.second.clone(), tr));
            if let (Some(na), Some(nb)) = (node_net.get(&pair.first), node_net.get(&pair.second))
                && na != nb
            {
                net_partner.entry(na.clone()).or_insert_with(|| nb.clone());
                net_partner.entry(nb.clone()).or_insert_with(|| na.clone());
            }
            if tr != "mirror_y" {
                let pa = across.find_ro(&pair.first);
                let pb = across.find_ro(&pair.second);
                mates_x.entry(pa.clone()).or_insert((pb.clone(), tr));
                mates_x.entry(pb).or_insert((pa, tr));
            }
        }
    }

    // `pins_at` anchors exported vertical runs to fixed coordinates.
    for pin_at in &expanded.pins_at {
        let nm = match pin_at.at.as_option().and_then(|l| l.value.as_ref()) {
            Some(units_rust_proto::ledare::length::Value::Nm(v)) => *v as f64,
            Some(units_rust_proto::ledare::length::Value::Um(v)) => *v * 1000.0,
            None => continue,
        };
        for exp in &graph.exports {
            if exp.net == pin_at.port
                && let Some(seg) = seg_by_name.get(exp.segment.as_str())
            {
                let p = across.find_ro(&seg.start);
                fixed_x.entry(p).or_insert_with(|| {
                    (
                        nm,
                        "stated",
                        format!("Fixed by parameters `pins_at` at {:.3} µm.", nm * 1e-3),
                        format!("node:{}", seg.start),
                    )
                });
            }
        }
    }

    if let Some(cx) = centre_nm {
        let snapshot: Vec<(String, String, &'static str)> = mates_x
            .iter()
            .map(|(p, (q, tr))| (p.clone(), q.clone(), *tr))
            .collect();
        for (p, q, tr) in &snapshot {
            if p == q && !fixed_x.contains_key(p) {
                fixed_x.insert(
                    p.clone(),
                    (
                        cx,
                        "axis",
                        format!("Its own image under `{tr}`: anchored on the symmetry axis."),
                        format!("node:{p}"),
                    ),
                );
            }
        }
        for (p, q, tr) in &snapshot {
            if !fixed_x.contains_key(p)
                && let Some((qx, qk, _, _)) = fixed_x.get(q).cloned()
                && qk != "axis"
            {
                fixed_x.insert(
                    p.clone(),
                    (
                        2.0 * cx - qx,
                        "image",
                        format!("Mirror image under `{tr}` of a row- or parameter-anchored place."),
                        format!("node:{p}"),
                    ),
                );
            }
        }
    }

    let mut min_row_x = f64::INFINITY;
    let mut max_row_x = f64::NEG_INFINITY;
    for env in row_env_nm.values() {
        min_row_x = min_row_x.min(env[0] as f64);
        max_row_x = max_row_x.max(env[2] as f64);
    }
    if !min_row_x.is_finite() {
        min_row_x = -1000.0;
        max_row_x = 1000.0;
    }
    let span_nm = (max_row_x - min_row_x).max(1.0);
    let lo_edge_nm = min_row_x - 0.35 * span_nm;
    let hi_edge_nm = max_row_x + 0.35 * span_nm;
    let apart_nm = 0.022 * (hi_edge_nm - lo_edge_nm);

    let mut edges_x: Vec<EdgeX> = Vec::new();
    let mut ends_nm: BTreeMap<String, f64> = BTreeMap::new();

    for (oname, &rect) in &obj_rect {
        if oname.starts_with("row.") {
            ends_nm.insert(format!("{oname}:L"), rect[0] as f64);
            ends_nm.insert(format!("{oname}:R"), rect[2] as f64);
        }
    }

    let mut ensure_end = |oname: &str, side: usize| -> Option<String> {
        let &rect = obj_rect.get(oname)?;
        let key = format!("{oname}:{}", if side == 0 { 'L' } else { 'R' });
        ends_nm
            .entry(key.clone())
            .or_insert(if side == 0 { rect[0] } else { rect[2] } as f64);
        Some(key)
    };

    let mut reach_x = |item: &str, side: usize| -> Option<String> {
        if obj_rect.contains_key(item) {
            return ensure_end(item, side);
        }
        if let Some(seg) = seg_by_name.get(item) {
            return match seg.direction.as_known() {
                Some(segment::Direction::UP | segment::Direction::DOWN) => {
                    Some(across.find_ro(&seg.start))
                }
                Some(segment::Direction::RIGHT) => {
                    Some(across.find_ro(if side == 0 { &seg.start } else { &seg.end }))
                }
                Some(segment::Direction::LEFT) => {
                    Some(across.find_ro(if side == 0 { &seg.end } else { &seg.start }))
                }
                _ => None,
            };
        }
        node_by_name
            .contains_key(item)
            .then(|| across.find_ro(item))
    };

    for order in &graph.orders {
        if order.direction.as_known() != Some(spatial_order::Direction::LEFT_TO_RIGHT) {
            continue;
        }
        let olbl = if !order.label.is_empty() {
            order.label.clone()
        } else {
            order.name.clone()
        };
        for pair in order.items.windows(2) {
            if let (Some(p), Some(q)) = (reach_x(&pair[0], 1), reach_x(&pair[1], 0))
                && p != q
            {
                edges_x.push(EdgeX {
                    a: p,
                    b: q,
                    gap: apart_nm,
                    kind: "order",
                    label: olbl.clone(),
                });
            }
        }
    }

    for w in &graph.withins {
        let rname = obj_row
            .get(&w.object)
            .map(String::as_str)
            .unwrap_or(w.object.strip_prefix("row.").unwrap_or(&w.object));
        let said = format!("within {rname}'s ends");
        let kl = reach_x(&w.object, 0);
        let p0 = reach_x(&w.item, 0);
        if let (Some(kl), Some(p0)) = (kl, p0)
            && kl != p0
        {
            edges_x.push(EdgeX {
                a: kl,
                b: p0,
                gap: 0.0,
                kind: "within",
                label: said.clone(),
            });
        }
        let p1 = reach_x(&w.item, 1);
        let kr = reach_x(&w.object, 1);
        if let (Some(p1), Some(kr)) = (p1, kr)
            && p1 != kr
        {
            edges_x.push(EdgeX {
                a: p1,
                b: kr,
                gap: 0.0,
                kind: "within",
                label: said,
            });
        }
    }

    for seg in &graph.segments {
        let Some((l, r)) = (match seg.direction.as_known() {
            Some(segment::Direction::RIGHT) => Some((seg.start.as_str(), seg.end.as_str())),
            Some(segment::Direction::LEFT) => Some((seg.end.as_str(), seg.start.as_str())),
            _ => None,
        }) else {
            continue;
        };
        if matches!(node_by_name.get(l), Some(node::Kind::Boundary(_)))
            || matches!(node_by_name.get(r), Some(node::Kind::Boundary(_)))
        {
            continue;
        }
        let pa = across.find_ro(l);
        let pb = across.find_ro(r);
        if pa != pb {
            let loose = matches!(node_by_name.get(l), Some(node::Kind::Junction(_)))
                || matches!(node_by_name.get(r), Some(node::Kind::Junction(_)));
            edges_x.push(EdgeX {
                a: pa,
                b: pb,
                gap: if loose { apart_nm } else { 0.0 },
                kind: "wire",
                label: "wire join order".to_owned(),
            });
        }
    }

    let mut slots_x: BTreeMap<String, (String, String)> = BTreeMap::new();
    for (&name, kind) in &node_by_name {
        if let node::Kind::Via(v) = kind
            && let Some(on) = v.on.as_option()
        {
            let f = across.find_ro(&on.first);
            let s = across.find_ro(&on.second);
            let me = across.find_ro(name);
            if f != s
                && let (Some(ff), Some(fs)) = (fixed_x.get(&f), fixed_x.get(&s))
            {
                let (a, b) = if ff.0 <= fs.0 { (f, s) } else { (s, f) };
                if a != me {
                    edges_x.push(EdgeX {
                        a: a.clone(),
                        b: me.clone(),
                        gap: 0.0,
                        kind: "slot",
                        label: "slot start".to_owned(),
                    });
                }
                if me != b {
                    edges_x.push(EdgeX {
                        a: me.clone(),
                        b: b.clone(),
                        gap: 0.0,
                        kind: "slot",
                        label: "slot end".to_owned(),
                    });
                }
                slots_x.insert(me, (a, b));
            }
        }
        if let node::Kind::Pin(p) = kind
            && let Some(ci) = contacts_i.get(&p.source)
            && ci.kind == Some(contact::Kind::RAIL)
        {
            let me = across.find_ro(name);
            if !fixed_x.contains_key(&me) {
                let kl = format!("{}:L", ci.name);
                let kr = format!("{}:R", ci.name);
                ends_nm.insert(kl.clone(), ci.rect[0] as f64);
                ends_nm.insert(kr.clone(), ci.rect[2] as f64);
                edges_x.push(EdgeX {
                    a: kl,
                    b: me.clone(),
                    gap: 0.0,
                    kind: "rail",
                    label: "rail left end".to_owned(),
                });
                edges_x.push(EdgeX {
                    a: me,
                    b: kr,
                    gap: 0.0,
                    kind: "rail",
                    label: "rail right end".to_owned(),
                });
            }
        }
    }

    // Pre-lowering initial X estimate (`at_nm`) preserving all X constraints.
    let mut all_places: BTreeSet<String> = BTreeSet::new();
    for (&name, kind) in &node_by_name {
        if let node::Kind::Boundary(b) = kind
            && matches!(
                b.side.as_known(),
                Some(boundary::Side::LEFT | boundary::Side::RIGHT)
            )
        {
            continue;
        }
        all_places.insert(across.find_ro(name));
    }
    let free_places: Vec<String> = all_places
        .iter()
        .filter(|p| !fixed_x.contains_key(p.as_str()))
        .cloned()
        .collect();
    let mut at_nm: BTreeMap<String, f64> = fixed_x
        .iter()
        .map(|(k, v)| (k.clone(), v.0))
        .chain(ends_nm.iter().map(|(k, &v)| (k.clone(), v)))
        .collect();
    let mut low_nm: BTreeMap<String, f64> = all_places
        .iter()
        .chain(ends_nm.keys())
        .map(|p| {
            (
                p.clone(),
                at_nm.get(p).copied().unwrap_or(lo_edge_nm + apart_nm),
            )
        })
        .collect();
    let mut high_nm: BTreeMap<String, f64> = all_places
        .iter()
        .chain(ends_nm.keys())
        .map(|p| {
            (
                p.clone(),
                at_nm.get(p).copied().unwrap_or(hi_edge_nm - apart_nm),
            )
        })
        .collect();

    for _ in 0..(free_places.len() + 4).min(64) {
        for e in &edges_x {
            if let (Some(&la), Some(&lb)) = (low_nm.get(&e.a), low_nm.get(&e.b))
                && !at_nm.contains_key(&e.b)
            {
                let nv = lb.max(la + e.gap);
                low_nm.insert(e.b.clone(), nv);
            }
            if let (Some(&ha), Some(&hb)) = (high_nm.get(&e.a), high_nm.get(&e.b))
                && !at_nm.contains_key(&e.a)
            {
                let nv = ha.min(hb - e.gap);
                high_nm.insert(e.a.clone(), nv);
            }
        }
        if let Some(cx) = centre_nm {
            for p in &free_places {
                if let Some((q, _)) = mates_x.get(p)
                    && q != p
                    && let (Some(&ql), Some(&qh)) = (low_nm.get(q), high_nm.get(q))
                {
                    let nl = low_nm[p].max(2.0 * cx - qh);
                    let nh = high_nm[p].min(2.0 * cx - ql);
                    low_nm.insert(p.clone(), nl);
                    high_nm.insert(p.clone(), nh);
                }
            }
        }
    }

    let mut wired_x: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for e in &edges_x {
        if e.kind == "wire" || e.kind == "slot" {
            wired_x.entry(e.a.as_str()).or_default().push(e.b.as_str());
            wired_x.entry(e.b.as_str()).or_default().push(e.a.as_str());
        }
    }
    let mut sorted_free = free_places;
    sorted_free.sort_by(|a, b| low_nm[a].total_cmp(&low_nm[b]).then_with(|| a.cmp(b)));
    for p in &sorted_free {
        if at_nm.contains_key(p) {
            continue;
        }
        let mut floor = low_nm[p];
        for e in &edges_x {
            if e.b == *p
                && let Some(&ax) = at_nm.get(&e.a)
            {
                floor = floor.max(ax + e.gap);
            }
        }
        let roof = floor.max(high_nm[p]);
        let near: Vec<f64> = wired_x
            .get(p.as_str())
            .into_iter()
            .flatten()
            .filter_map(|&q| at_nm.get(q).copied())
            .collect();
        let want = if near.is_empty() {
            (floor + roof) * 0.5
        } else {
            near.iter().sum::<f64>() / near.len() as f64
        };
        let chosen = want.clamp(floor, roof);
        at_nm.insert(p.clone(), chosen);
        if let Some(cx) = centre_nm
            && let Some((q, _)) = mates_x.get(p)
            && !at_nm.contains_key(q)
        {
            at_nm.insert(q.clone(), 2.0 * cx - chosen);
        }
    }

    // 3. Columns (from `Expanded.frames` OR pure-IR vertical run discovery!).
    let mut raw_cols: Vec<RawCol> = Vec::new();
    let mut seg_to_col: BTreeMap<String, String> = BTreeMap::new();
    if has_index {
        for (fidx, fr) in expanded.frames.iter().enumerate() {
            let fname = if multi_frame {
                frame_order
                    .get(fidx)
                    .map(|(k, _, _)| k.clone())
                    .unwrap_or_else(|| fr.name.clone())
            } else {
                String::new()
            };
            for c in &fr.columns {
                let Some(first) = c.nodes.first() else {
                    continue;
                };
                raw_cols.push(RawCol {
                    label: c.label.clone(),
                    ir_name: c.label.clone(),
                    frame: fname.clone(),
                    net: c.net.clone(),
                    layer: c.layer.clone(),
                    place: across.find_ro(first),
                    nodes: c.nodes.clone(),
                    segs: Vec::new(),
                });
            }
        }
        let place_to_idx: BTreeMap<String, usize> = raw_cols
            .iter()
            .enumerate()
            .map(|(i, c)| (c.place.clone(), i))
            .collect();
        for seg in &graph.segments {
            if matches!(
                seg.direction.as_known(),
                Some(segment::Direction::UP | segment::Direction::DOWN)
            ) {
                let pu = across.find_ro(&seg.start);
                if pu == across.find_ro(&seg.end)
                    && upright.find_ro(&seg.start) != upright.find_ro(&seg.end)
                    && let Some(&ci) = place_to_idx.get(&pu)
                {
                    seg_to_col.insert(seg.name.clone(), raw_cols[ci].label.clone());
                    raw_cols[ci].segs.push(seg.name.clone());
                }
            }
        }
    } else {
        // Pure-IR vertical column discovery for `.stk.star` procedural layouts.
        let v_segs: Vec<&graph_rust_proto::ledare::routing::Segment> = graph
            .segments
            .iter()
            .filter(|s| {
                matches!(
                    s.direction.as_known(),
                    Some(segment::Direction::UP | segment::Direction::DOWN)
                )
            })
            .collect();
        let mut v_adj: BTreeMap<&str, Vec<&graph_rust_proto::ledare::routing::Segment>> =
            BTreeMap::new();
        for &s in &v_segs {
            v_adj.entry(s.start.as_str()).or_default().push(s);
            v_adj.entry(s.end.as_str()).or_default().push(s);
        }
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut prelim: Vec<(String, RawCol)> = Vec::new();
        for &s in &v_segs {
            if seen.contains(s.name.as_str()) {
                continue;
            }
            let mut comp_s = Vec::new();
            let mut comp_n: BTreeSet<String> = BTreeSet::new();
            let mut stack = vec![s];
            while let Some(cur) = stack.pop() {
                if !seen.insert(cur.name.as_str()) {
                    continue;
                }
                comp_s.push(cur);
                for end in [cur.start.as_str(), cur.end.as_str()] {
                    if comp_n.insert(end.to_owned())
                        && let Some(nbrs) = v_adj.get(end)
                    {
                        for &nb in nbrs {
                            if !seen.contains(nb.name.as_str()) && nb.layer == cur.layer {
                                stack.push(nb);
                            }
                        }
                    }
                }
            }
            let all_pin_to_rail = comp_s.iter().all(|x| {
                let k1 = pin_contact_kind(&node_by_name, &contacts_i, &x.start);
                let k2 = pin_contact_kind(&node_by_name, &contacts_i, &x.end);
                matches!(node_by_name.get(x.start.as_str()), Some(node::Kind::Pin(_)))
                    && matches!(node_by_name.get(x.end.as_str()), Some(node::Kind::Pin(_)))
                    && (k1 == Some(contact::Kind::RAIL) || k2 == Some(contact::Kind::RAIL))
            });
            let is_single_escape = comp_s.len() == 1
                && !seg_export_net.contains_key(&comp_s[0].name)
                && ((matches!(
                    node_by_name.get(comp_s[0].start.as_str()),
                    Some(node::Kind::Pin(_))
                ) && matches!(
                    node_by_name.get(comp_s[0].end.as_str()),
                    Some(node::Kind::Via(_))
                )) || (matches!(
                    node_by_name.get(comp_s[0].end.as_str()),
                    Some(node::Kind::Pin(_))
                ) && matches!(
                    node_by_name.get(comp_s[0].start.as_str()),
                    Some(node::Kind::Via(_))
                )));
            let is_same_row_strap = comp_s.len() == 1
                && pin_row(&node_by_name, &contacts_i, &comp_s[0].start).is_some()
                && pin_row(&node_by_name, &contacts_i, &comp_s[0].start)
                    == pin_row(&node_by_name, &contacts_i, &comp_s[0].end);
            if all_pin_to_rail || is_single_escape || is_same_row_strap {
                continue;
            }
            let place = across.find_ro(&comp_s[0].start);
            let cnet = node_net
                .get(&comp_s[0].start)
                .or_else(|| node_net.get(&comp_s[0].end))
                .cloned()
                .unwrap_or_default();
            let exp_net = comp_s
                .iter()
                .find_map(|x| seg_export_net.get(&x.name))
                .cloned()
                .unwrap_or_default();
            let clean =
                clean_ir_col_name(&comp_s[0].name, &cnet, &exp_net, &corr_names, &net_partner);
            prelim.push((
                clean,
                RawCol {
                    label: String::new(),
                    ir_name: comp_s[0].name.clone(),
                    frame: String::new(),
                    net: cnet,
                    layer: comp_s[0].layer.clone(),
                    place,
                    nodes: comp_n.into_iter().collect(),
                    segs: comp_s.iter().map(|x| x.name.clone()).collect(),
                },
            ));
        }
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for (lbl, _) in &prelim {
            *counts.entry(lbl.clone()).or_insert(0) += 1;
        }
        let mut used: BTreeSet<String> = BTreeSet::new();
        let axis_val = centre_nm.unwrap_or(0.0);
        for (lbl, mut rc) in prelim {
            let mut candidate = if counts[&lbl] > 1 {
                let side = if at_nm.get(&rc.place).copied().unwrap_or(0.0) < axis_val {
                    "_L"
                } else {
                    "_R"
                };
                format!("{lbl}{side}")
            } else {
                lbl
            };
            let base = candidate.clone();
            let mut k = 2usize;
            while !used.insert(candidate.clone()) {
                candidate = format!("{base}_{k}");
                k += 1;
            }
            rc.label = candidate.clone();
            for sn in &rc.segs {
                seg_to_col.insert(sn.clone(), candidate.clone());
            }
            raw_cols.push(rc);
        }
    }

    let mut col_of_place: BTreeMap<String, usize> = BTreeMap::new();
    for (idx, c) in raw_cols.iter().enumerate() {
        col_of_place.entry(c.place.clone()).or_insert(idx);
    }

    // Exported columns and horizontal tracks.
    let mut exported_cols: BTreeSet<String> = BTreeSet::new();
    let mut exported_h_places: BTreeMap<String, String> = BTreeMap::new();
    for (sname, enet) in &seg_export_net {
        if let Some(cname) = seg_to_col.get(sname) {
            exported_cols.insert(cname.clone());
        } else if let Some(seg) = seg_by_name.get(sname.as_str())
            && matches!(
                seg.direction.as_known(),
                Some(segment::Direction::LEFT | segment::Direction::RIGHT)
            )
        {
            exported_h_places.insert(upright.find_ro(&seg.start), enet.clone());
        }
    }

    // 4. Tracks / Lanes & Per-Frame Logical Y Stacks!
    let mut raw_tracks: Vec<RawTrack> = Vec::new();
    let mut on_track: BTreeMap<String, String> = BTreeMap::new(); // upright_rep -> track_name
    let mut above_map: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut escapes: BTreeMap<(String, String), BTreeSet<bool>> = BTreeMap::new(); // (track, row) -> {up?}
    let mut owned_by: BTreeMap<String, (String, bool)> = BTreeMap::new(); // track -> (row, above?)
    let mut pin_anchored_track: BTreeMap<String, (String, f64)> = BTreeMap::new();
    let mut frame_stacks: BTreeMap<String, Vec<(char, String)>> = BTreeMap::new(); // 'R'=rail, 'r'=row, 't'=track, 's'=solo
    let mut placed_rows_by_frame: BTreeMap<String, Vec<String>> = BTreeMap::new();

    if has_index {
        let mut frame_tracks_map: BTreeMap<String, Vec<String>> = frame_order
            .iter()
            .map(|(k, _, _)| (k.clone(), Vec::new()))
            .collect();
        for (fidx, fr) in expanded.frames.iter().enumerate() {
            let fname = if multi_frame {
                frame_order
                    .get(fidx)
                    .map(|(k, _, _)| k.clone())
                    .unwrap_or_else(|| fr.name.clone())
            } else {
                String::new()
            };
            for t in &fr.tracks {
                let mut tnets = Vec::new();
                let mut tlayers = Vec::new();
                let mut tnodes = Vec::new();
                let mut anchored_pin: Option<(String, f64)> = None;
                for w in &t.wires {
                    if !w.net.is_empty() && !tnets.contains(&w.net) {
                        tnets.push(w.net.clone());
                    }
                    if !w.layer.is_empty() && !tlayers.contains(&w.layer) {
                        tlayers.push(w.layer.clone());
                    }
                    for st in &w.stops {
                        on_track.insert(upright.find_ro(st), t.label.clone());
                        if !tnodes.contains(st) {
                            tnodes.push(st.clone());
                        }
                        if let Some(node::Kind::Pin(p)) = node_by_name.get(st.as_str())
                            && let Some(ci) = contacts_i.get(&p.source)
                            && row_kinds.get(&ci.row) == Some(&RowKind::Instances)
                        {
                            anchored_pin =
                                Some((ci.row.clone(), (ci.rect[1] + ci.rect[3]) as f64 * 0.5));
                        }
                    }
                }
                let node_set: BTreeSet<&str> = tnodes.iter().map(String::as_str).collect();
                let tsegs: Vec<String> = graph
                    .segments
                    .iter()
                    .filter(|s| {
                        matches!(
                            s.direction.as_known(),
                            Some(segment::Direction::LEFT | segment::Direction::RIGHT)
                        ) && (node_set.contains(s.start.as_str())
                            || node_set.contains(s.end.as_str()))
                    })
                    .map(|s| s.name.clone())
                    .collect();
                raw_tracks.push(RawTrack {
                    name: t.label.clone(),
                    display: t.label.clone(),
                    frame: fname.clone(),
                    nets: tnets,
                    layers: tlayers,
                    nodes: tnodes,
                    segs: tsegs,
                    wire_count: t.wires.len(),
                });
                if let Some(ap) = anchored_pin {
                    pin_anchored_track.insert(t.label.clone(), ap);
                } else {
                    frame_tracks_map
                        .entry(fname.clone())
                        .or_default()
                        .push(t.label.clone());
                }
            }
        }

        let line_of_item = |item: &str| -> Option<String> {
            if let Some(r) = obj_row.get(item) {
                return Some(r.clone());
            }
            let target = seg_by_name
                .get(item)
                .map(|s| s.start.as_str())
                .unwrap_or(item);
            if node_by_name.contains_key(target) {
                if let Some(tr) = on_track.get(&upright.find_ro(target)) {
                    return Some(tr.clone());
                }
                if let Some(node::Kind::Pin(p)) = node_by_name.get(target)
                    && let Some(ci) = contacts_i.get(&p.source)
                {
                    return Some(ci.row.clone());
                }
            }
            None
        };

        for order in &graph.orders {
            let dir = order.direction.as_known();
            if !matches!(
                dir,
                Some(
                    spatial_order::Direction::TOP_TO_BOTTOM
                        | spatial_order::Direction::BOTTOM_TO_TOP
                )
            ) {
                continue;
            }
            let olbl = if !order.label.is_empty() {
                order.label.clone()
            } else {
                order.name.clone()
            };
            let items: Vec<&String> = if dir == Some(spatial_order::Direction::TOP_TO_BOTTOM) {
                order.items.iter().collect()
            } else {
                order.items.iter().rev().collect()
            };
            for pair in items.windows(2) {
                if let (Some(u), Some(l)) = (line_of_item(pair[0]), line_of_item(pair[1]))
                    && u != l
                {
                    above_map
                        .entry(u)
                        .or_default()
                        .entry(l)
                        .or_insert(olbl.clone());
                }
            }
        }

        for acc in &graph.accesses {
            if let Some(node::Kind::Pin(p)) = node_by_name.get(acc.pin.as_str())
                && let Some(ci) = contacts_i.get(&p.source)
                && let Some(tr) = on_track.get(&upright.find_ro(&acc.landing))
            {
                let up = acc.side.as_known() == Some(native_access::Side::UP);
                escapes
                    .entry((tr.clone(), ci.row.clone()))
                    .or_default()
                    .insert(up);
            }
        }
        for ((tr, rname), sides) in &escapes {
            let ordered_against = above_map.get(tr).is_some_and(|m| m.contains_key(rname))
                || above_map.get(rname).is_some_and(|m| m.contains_key(tr));
            if !ordered_against {
                owned_by.insert(tr.clone(), (rname.clone(), sides.contains(&true)));
            }
        }

        for (fn_key, _, f_rows) in &frame_order {
            let f_tracks = frame_tracks_map.get(fn_key).cloned().unwrap_or_default();
            let track_at: BTreeMap<&str, usize> = f_tracks
                .iter()
                .enumerate()
                .map(|(i, t)| (t.as_str(), i))
                .collect();
            let mut slot: BTreeMap<String, usize> = BTreeMap::new();
            for rname in f_rows {
                let mut over: Vec<usize> = Vec::new();
                for (&t, &ti) in &track_at {
                    if above_map.get(t).is_some_and(|m| m.contains_key(rname)) {
                        over.push(ti);
                    }
                    if let Some(sides) = escapes.get(&(t.to_owned(), rname.clone()))
                        && sides.contains(&true)
                    {
                        over.push(ti);
                    }
                }
                slot.insert(rname.clone(), over.into_iter().max().map_or(0, |m| m + 1));
            }
            let mut f_rows_ord = f_rows.clone();
            let orig_idx: BTreeMap<&str, usize> = f_rows
                .iter()
                .enumerate()
                .map(|(i, r)| (r.as_str(), i))
                .collect();
            f_rows_ord.sort_by(|a, b| {
                slot[a]
                    .cmp(&slot[b])
                    .then_with(|| {
                        let ya = row_env_nm.get(a).map_or(0, |e| e[1]);
                        let yb = row_env_nm.get(b).map_or(0, |e| e[1]);
                        yb.cmp(&ya)
                    })
                    .then_with(|| orig_idx[a.as_str()].cmp(&orig_idx[b.as_str()]))
            });
            placed_rows_by_frame.insert(fn_key.clone(), f_rows_ord.clone());
            let mut st = Vec::new();
            for i in 0..=f_tracks.len() {
                for rn in &f_rows_ord {
                    if slot[rn] == i {
                        let is_rail = row_kinds.get(rn) == Some(&RowKind::Taps);
                        st.push((if is_rail { 'R' } else { 'r' }, rn.clone()));
                    }
                }
                if i < f_tracks.len() {
                    st.push(('t', f_tracks[i].clone()));
                }
            }
            frame_stacks.insert(fn_key.clone(), st);
        }
    } else {
        // Pure-IR run-based Y-lane derivation for `.stk.star` procedural layouts!
        let mut rows_top_down: Vec<String> = rows.rows.iter().map(|r| r.name.clone()).collect();
        let orig_idx: BTreeMap<String, usize> = rows_top_down
            .iter()
            .enumerate()
            .map(|(i, r)| (r.clone(), i))
            .collect();
        rows_top_down.sort_by(|a, b| {
            let ya = row_env_nm.get(a).map_or(0, |e| e[1]);
            let yb = row_env_nm.get(b).map_or(0, |e| e[1]);
            yb.cmp(&ya).then_with(|| orig_idx[a].cmp(&orig_idx[b]))
        });

        let mut anchored_y: BTreeMap<String, (&'static str, String)> = BTreeMap::new();
        for (&name, kind) in &node_by_name {
            match kind {
                node::Kind::Pin(p) => {
                    if let Some(ci) = contacts_i.get(&p.source) {
                        anchored_y.insert(upright.find_ro(name), ("row", ci.row.clone()));
                    }
                }
                node::Kind::Boundary(b)
                    if matches!(
                        b.side.as_known(),
                        Some(boundary::Side::TOP | boundary::Side::BOTTOM)
                    ) =>
                {
                    let s = if b.side.as_known() == Some(boundary::Side::TOP) {
                        "TOP"
                    } else {
                        "BOTTOM"
                    };
                    anchored_y.insert(upright.find_ro(name), ("edge", s.to_owned()));
                }
                _ => {}
            }
        }

        let mut h_by_u: BTreeMap<String, Vec<&graph_rust_proto::ledare::routing::Segment>> =
            BTreeMap::new();
        for seg in &graph.segments {
            if matches!(
                seg.direction.as_known(),
                Some(segment::Direction::LEFT | segment::Direction::RIGHT)
            ) && !seg.continues
            {
                let u_rep = upright.find_ro(&seg.start);
                if !anchored_y.contains_key(&u_rep) {
                    h_by_u.entry(u_rep).or_default().push(seg);
                }
            }
        }

        let mut floating_u: BTreeSet<String> = h_by_u.keys().cloned().collect();
        for (&name, kind) in &node_by_name {
            if matches!(kind, node::Kind::Via(_) | node::Kind::Junction(_)) {
                let u_rep = upright.find_ro(name);
                if !anchored_y.contains_key(&u_rep) {
                    floating_u.insert(u_rep);
                }
            }
        }

        let mut grp_uf = UnionFind::default();
        for u in &floating_u {
            grp_uf.find(u);
        }
        for corr in &graph.correspondences {
            if corr.transform.as_known() == Some(correspondence::Transform::MIRROR_X) {
                for pr in &corr.pairs {
                    let ua = upright.find_ro(&pr.first);
                    let ub = upright.find_ro(&pr.second);
                    if floating_u.contains(&ua) && floating_u.contains(&ub) {
                        grp_uf.join(&ua, &ub);
                    }
                }
            }
        }

        let mut y_groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut u_to_grp: BTreeMap<String, String> = BTreeMap::new();
        for u in &floating_u {
            let g = grp_uf.find_ro(u);
            u_to_grp.insert(u.clone(), g.clone());
            y_groups.entry(g).or_default().push(u.clone());
        }
        let grp_is_wire: BTreeMap<String, bool> = y_groups
            .iter()
            .map(|(g, us)| (g.clone(), us.iter().any(|u| h_by_u.contains_key(u))))
            .collect();
        let mut grp_nodes: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for name in &node_names {
            let u = upright.find_ro(name);
            if let Some(g) = u_to_grp.get(&u) {
                grp_nodes.entry(g.clone()).or_default().push(name.clone());
            }
        }
        let mut grp_xspan: BTreeMap<String, (f64, f64)> = BTreeMap::new();
        for g in y_groups.keys() {
            let mut x0 = f64::INFINITY;
            let mut x1 = f64::NEG_INFINITY;
            if let Some(ns) = grp_nodes.get(g) {
                for n in ns {
                    if let Some(&x) = at_nm.get(&across.find_ro(n)) {
                        x0 = x0.min(x);
                        x1 = x1.max(x);
                    }
                }
            }
            grp_xspan.insert(
                g.clone(),
                if x0.is_finite() {
                    (x0, x1)
                } else {
                    (lo_edge_nm, hi_edge_nm)
                },
            );
        }

        let y_entity_of = |item: &str| -> Option<String> {
            if let Some(r) = obj_row.get(item) {
                return Some(r.clone());
            }
            let target = seg_by_name
                .get(item)
                .map(|s| s.start.as_str())
                .unwrap_or(item);
            if node_by_name.contains_key(target) {
                let u = upright.find_ro(target);
                if let Some(g) = u_to_grp.get(&u) {
                    return Some(format!("G:{g}"));
                }
                if let Some((kind, r)) = anchored_y.get(&u)
                    && *kind == "row"
                {
                    return Some(r.clone());
                }
            }
            None
        };

        let row_idx_map: BTreeMap<&str, usize> = rows_top_down
            .iter()
            .enumerate()
            .map(|(i, r)| (r.as_str(), i))
            .collect();
        let mut dag_edges: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        let mut explicit_ord: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        let mut grp_accesses: BTreeMap<(String, String), BTreeSet<bool>> = BTreeMap::new();

        for pair in rows_top_down.windows(2) {
            dag_edges
                .entry(pair[0].clone())
                .or_default()
                .insert(pair[1].clone(), "row order".to_owned());
        }
        for order in &graph.orders {
            let dir = order.direction.as_known();
            if !matches!(
                dir,
                Some(
                    spatial_order::Direction::TOP_TO_BOTTOM
                        | spatial_order::Direction::BOTTOM_TO_TOP
                )
            ) {
                continue;
            }
            let olbl = if !order.label.is_empty() {
                order.label.clone()
            } else {
                order.name.clone()
            };
            let items: Vec<&String> = if dir == Some(spatial_order::Direction::TOP_TO_BOTTOM) {
                order.items.iter().collect()
            } else {
                order.items.iter().rev().collect()
            };
            for pair in items.windows(2) {
                if let (Some(u), Some(l)) = (y_entity_of(pair[0]), y_entity_of(pair[1]))
                    && u != l
                {
                    dag_edges
                        .entry(u.clone())
                        .or_default()
                        .entry(l.clone())
                        .or_insert_with(|| olbl.clone());
                    explicit_ord
                        .entry(u)
                        .or_default()
                        .entry(l)
                        .or_insert_with(|| olbl.clone());
                }
            }
        }
        for acc in &graph.accesses {
            if let Some(node::Kind::Pin(p)) = node_by_name.get(acc.pin.as_str())
                && let Some(ci) = contacts_i.get(&p.source)
                && let Some(ge) = y_entity_of(&acc.landing)
                && ge.starts_with("G:")
            {
                let up = acc.side.as_known() == Some(native_access::Side::UP);
                grp_accesses
                    .entry((ge.clone(), ci.row.clone()))
                    .or_default()
                    .insert(up);
                let (u, l) = if up {
                    (ge, ci.row.clone())
                } else {
                    (ci.row.clone(), ge)
                };
                if !can_reach_str(&dag_edges, &l, &u) {
                    dag_edges.entry(u).or_default().entry(l).or_insert_with(|| {
                        if up { "access (up)" } else { "access (down)" }.to_owned()
                    });
                }
            }
        }
        for seg in &graph.segments {
            if !matches!(
                seg.direction.as_known(),
                Some(segment::Direction::UP | segment::Direction::DOWN)
            ) {
                continue;
            }
            if let (Some(ea), Some(eb)) = (y_entity_of(&seg.start), y_entity_of(&seg.end))
                && ea != eb
            {
                let (u, l) = if seg.direction.as_known() == Some(segment::Direction::UP) {
                    (eb, ea)
                } else {
                    (ea, eb)
                };
                if !can_reach_str(&dag_edges, &l, &u) {
                    dag_edges
                        .entry(u)
                        .or_default()
                        .entry(l)
                        .or_insert_with(|| format!("segment {}", seg.name));
                }
            }
        }

        let mut reach_y_cache: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let all_y_keys: Vec<String> = rows_top_down
            .iter()
            .cloned()
            .chain(y_groups.keys().map(|g| format!("G:{g}")))
            .collect();
        for k in &all_y_keys {
            reach_y_cache.insert(k.clone(), reachable_set(&dag_edges, k));
        }

        let mut grp_slot: BTreeMap<String, usize> = BTreeMap::new();
        let mut grp_owned: BTreeMap<String, (String, bool)> = BTreeMap::new();
        for g in y_groups.keys() {
            let ge = format!("G:{g}");
            for ((g_acc, rn), sides) in &grp_accesses {
                if g_acc == &ge
                    && !explicit_ord.get(&ge).is_some_and(|m| m.contains_key(rn))
                    && !explicit_ord.get(rn).is_some_and(|m| m.contains_key(&ge))
                {
                    grp_owned.insert(ge.clone(), (rn.clone(), sides.contains(&true)));
                    break;
                }
            }
            let lo_s = rows_top_down
                .iter()
                .filter(|r| {
                    reach_y_cache
                        .get(r.as_str())
                        .is_some_and(|s| s.contains(&ge))
                })
                .map(|r| row_idx_map[r.as_str()] + 1)
                .max()
                .unwrap_or(0);
            let hi_s = rows_top_down
                .iter()
                .filter(|r| {
                    reach_y_cache
                        .get(&ge)
                        .is_some_and(|s| s.contains(r.as_str()))
                })
                .map(|r| row_idx_map[r.as_str()])
                .min()
                .unwrap_or(rows_top_down.len());
            let chosen = if let Some((rn, above)) = grp_owned.get(&ge) {
                let want = if *above {
                    row_idx_map[rn.as_str()]
                } else {
                    row_idx_map[rn.as_str()] + 1
                };
                want.clamp(lo_s, hi_s.max(lo_s))
            } else {
                lo_s
            };
            grp_slot.insert(ge, chosen);
        }

        placed_rows_by_frame.insert(String::new(), rows_top_down.clone());
        let mut st: Vec<(char, String)> = Vec::new();
        let mut used_lane_names: BTreeSet<String> =
            row_by_name.keys().map(|k| (*k).to_owned()).collect();
        let mut ge_to_lane: BTreeMap<String, String> = BTreeMap::new();

        for s_idx in 0..=rows_top_down.len() {
            let slot_ents: Vec<String> = y_groups
                .keys()
                .map(|g| format!("G:{g}"))
                .filter(|ge| grp_slot.get(ge) == Some(&s_idx))
                .collect();
            let packed = pack_ir_lanes(
                &slot_ents,
                &dag_edges,
                &reach_y_cache,
                &grp_is_wire,
                &grp_xspan,
            );
            for (is_w, mems) in packed {
                let (lname, disp) = make_ir_lane_name(
                    is_w,
                    &mems,
                    &y_groups,
                    &h_by_u,
                    &node_net,
                    &corr_names,
                    &net_partner,
                    &mut used_lane_names,
                );
                for m in &mems {
                    ge_to_lane.insert(m.clone(), lname.clone());
                    for u in &y_groups[&m[2..]] {
                        on_track.insert(u.clone(), lname.clone());
                    }
                }
                if is_w {
                    let mut tnets = Vec::new();
                    let mut tlayers = Vec::new();
                    let mut tnodes = Vec::new();
                    let mut tsegs = Vec::new();
                    for m in &mems {
                        for u in &y_groups[&m[2..]] {
                            if let Some(usegs) = h_by_u.get(u) {
                                for &hs in usegs {
                                    tsegs.push(hs.name.clone());
                                    if !tlayers.contains(&hs.layer) {
                                        tlayers.push(hs.layer.clone());
                                    }
                                    for end in [&hs.start, &hs.end] {
                                        if !tnodes.contains(end) {
                                            tnodes.push(end.clone());
                                        }
                                        if let Some(nt) = node_net.get(end)
                                            && !tnets.contains(nt)
                                        {
                                            tnets.push(nt.clone());
                                        }
                                    }
                                }
                            }
                        }
                    }
                    raw_tracks.push(RawTrack {
                        name: lname.clone(),
                        display: disp,
                        frame: String::new(),
                        nets: tnets,
                        layers: tlayers,
                        nodes: tnodes,
                        segs: tsegs,
                        wire_count: mems.len(),
                    });
                    st.push(('t', lname));
                } else {
                    st.push(('s', lname));
                }
            }
            if s_idx < rows_top_down.len() {
                let rn = &rows_top_down[s_idx];
                let is_rail = row_kinds.get(rn) == Some(&RowKind::Taps);
                st.push((if is_rail { 'R' } else { 'r' }, rn.clone()));
            }
        }
        frame_stacks.insert(String::new(), st);

        let resolve_ent =
            |e: &str| -> String { ge_to_lane.get(e).cloned().unwrap_or_else(|| e.to_owned()) };
        for (u, nbrs) in &explicit_ord {
            let ru = resolve_ent(u);
            for (l, lbl) in nbrs {
                let rl = resolve_ent(l);
                if ru != rl {
                    above_map
                        .entry(ru.clone())
                        .or_default()
                        .entry(rl)
                        .or_insert_with(|| lbl.clone());
                }
            }
        }
        for ((ge, rn), sides) in &grp_accesses {
            let rl = resolve_ent(ge);
            escapes
                .entry((rl, rn.clone()))
                .or_default()
                .extend(sides.iter().copied());
        }
        for (ge, own) in &grp_owned {
            let rl = resolve_ent(ge);
            owned_by.entry(rl).or_insert_with(|| own.clone());
        }
    }

    // Track lookup by name.
    let track_by_name: BTreeMap<String, usize> = raw_tracks
        .iter()
        .enumerate()
        .map(|(i, t)| (t.name.clone(), i))
        .collect();

    // Global ordering index per frame.
    let mut order_of_line: BTreeMap<String, usize> = BTreeMap::new();
    let mut kind_of_line: BTreeMap<String, char> = BTreeMap::new();
    for (fn_key, _, _) in &frame_order {
        if let Some(st) = frame_stacks.get(fn_key) {
            for (i, (k, name)) in st.iter().enumerate() {
                order_of_line.insert(name.clone(), i);
                kind_of_line.insert(name.clone(), *k);
            }
        }
    }
    for (tname, (rname, _)) in &pin_anchored_track {
        order_of_line.insert(tname.clone(), *order_of_line.get(rname).unwrap_or(&0));
        kind_of_line.insert(tname.clone(), 't');
    }

    // 5. Compute Logical Y per frame (top-down height accumulation, then flip
    //    into Y-up world coordinates bottom-aligned at y = 0!).
    let max_tracks_in_frame = frame_stacks
        .values()
        .map(|st| st.iter().filter(|(k, _)| *k == 't').count())
        .max()
        .unwrap_or(0);
    let dense_y = max_tracks_in_frame > 16;
    let track_h = if dense_y { TRACK_H_DENSE } else { TRACK_H };
    let track_owned_h = if dense_y {
        TRACK_OWNED_H_DENSE
    } else {
        TRACK_OWNED_H
    };
    let channel_gap = if dense_y {
        CHANNEL_GAP_DENSE
    } else {
        CHANNEL_GAP
    };

    let owner_of = |k: char, name: &str| -> Option<String> {
        if k == 'r' {
            return Some(name.to_owned());
        }
        if (k == 't' || k == 's')
            && let Some((rn, _)) = owned_by.get(name)
        {
            return Some(rn.clone());
        }
        None
    };

    // Pass 1: top-down distances [top_d, bot_d] per frame.
    let mut frame_local_td: BTreeMap<String, BTreeMap<String, (f64, f64)>> = BTreeMap::new();
    let mut frame_group_td: BTreeMap<String, BTreeMap<String, (f64, f64)>> = BTreeMap::new();
    let mut frame_heights: BTreeMap<String, f64> = BTreeMap::new();

    for (fn_key, _, _) in &frame_order {
        let Some(st) = frame_stacks.get(fn_key) else {
            continue;
        };
        let mut y_c = 0.0_f64;
        let mut lboxes: BTreeMap<String, (f64, f64)> = BTreeMap::new();
        let mut lgroups: BTreeMap<String, (f64, f64)> = BTreeMap::new();
        let mut prev_owner: Option<String> = None;
        let mut prev_kind: Option<char> = None;
        let mut prev_row: Option<String> = None;

        for (idx, (k, name)) in st.iter().enumerate() {
            let own = owner_of(*k, name);
            if idx > 0 {
                let abutting_cells = *k == 'r'
                    && prev_kind == Some('r')
                    && prev_row.as_ref().is_some_and(|pr| {
                        row_kinds.get(name) == Some(&RowKind::Instances)
                            && row_kinds.get(pr) == Some(&RowKind::Instances)
                    });
                if abutting_cells {
                    y_c += 2.0;
                } else if own != prev_owner {
                    if prev_owner.is_some() {
                        y_c += GROUP_PAD;
                    }
                    y_c += channel_gap;
                    if own.is_some() {
                        y_c += GROUP_TOP_PAD;
                    }
                } else if (*k == 't' || *k == 's') && matches!(prev_kind, Some('t' | 's')) {
                    y_c += if dense_y { 2.0 } else { 3.0 };
                } else {
                    y_c += if dense_y { 3.0 } else { 4.0 };
                }
            } else if own.is_some() {
                y_c += GROUP_TOP_PAD;
            }
            let h = match *k {
                'R' => ROW_H_TAP,
                'r' => match row_kinds.get(name).copied().unwrap_or(RowKind::Unknown) {
                    RowKind::CapacitorUnits => ROW_H_CAP_UNIT,
                    RowKind::Capacitors => ROW_H_CAP_SINGLE,
                    RowKind::Resistors => ROW_H_RES,
                    RowKind::Diodes => ROW_H_DIODE,
                    RowKind::Instances => {
                        if idx == 0 {
                            ROW_H_CELL_TOP
                        } else {
                            ROW_H_CELL_BOT
                        }
                    }
                    RowKind::Transistors => {
                        if multi_frame && dense_y {
                            ROW_H_MOS_DENSE
                        } else {
                            ROW_H_MOS
                        }
                    }
                    _ => 42.0,
                },
                's' => SOLO_H,
                _ => {
                    if own.is_some() {
                        track_owned_h
                    } else {
                        track_h
                    }
                }
            };
            lboxes.insert(name.clone(), (y_c, y_c + h));
            if let Some(o) = &own
                && row_kinds.get(o) == Some(&RowKind::Transistors)
            {
                lgroups
                    .entry(o.clone())
                    .and_modify(|g| g.1 = y_c + h + GROUP_PAD)
                    .or_insert((y_c - GROUP_TOP_PAD, y_c + h + GROUP_PAD));
            }
            y_c += h;
            prev_owner = own;
            prev_kind = Some(*k);
            prev_row = if *k == 'r' { Some(name.clone()) } else { None };
        }
        if prev_owner.is_some() {
            y_c += GROUP_PAD;
        }
        frame_local_td.insert(fn_key.clone(), lboxes);
        frame_group_td.insert(fn_key.clone(), lgroups);
        frame_heights.insert(fn_key.clone(), y_c.max(60.0));
    }

    // Expand passive-only frames (e.g. `miller_ota`'s `compensation`) so they
    // align gracefully beside taller transistor frames.
    let max_frame_h = frame_heights.values().copied().fold(120.0_f64, f64::max);
    if multi_frame {
        for (fn_key, _, f_rows) in &frame_order {
            if f_rows.len() == 2
                && row_kinds.get(&f_rows[0]) == Some(&RowKind::Capacitors)
                && frame_heights.get(fn_key).copied().unwrap_or(0.0) < max_frame_h * 0.65
            {
                let cap_h = (max_frame_h * 0.48).max(140.0);
                let res_h = (max_frame_h * 0.22).max(72.0);
                let gap_h = 20.0;
                if let Some(lboxes) = frame_local_td.get_mut(fn_key) {
                    lboxes.insert(f_rows[0].clone(), (0.0, cap_h));
                    lboxes.insert(f_rows[1].clone(), (cap_h + gap_h, cap_h + gap_h + res_h));
                }
                frame_heights.insert(fn_key.clone(), cap_h + gap_h + res_h);
            }
        }
    }

    // Convert top-down [top_d, bot_d] into Y-up [y0, y1] bottom-aligned at y = 0!
    // For a frame of height H, top-down y maps to Y-up = H - y (so bottom = 0, top = H).
    let mut band_y: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    let mut row_group_y: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    let mut frame_y_bounds: BTreeMap<String, (f64, f64)> = BTreeMap::new();
    for (fn_key, _, _) in &frame_order {
        let fh = frame_heights.get(fn_key).copied().unwrap_or(100.0);
        frame_y_bounds.insert(fn_key.clone(), (0.0, fh));
        if let Some(lboxes) = frame_local_td.get(fn_key) {
            for (name, &(td0, td1)) in lboxes {
                band_y.insert(name.clone(), (fh - td1, fh - td0));
            }
        }
        if let Some(lgroups) = frame_group_td.get(fn_key) {
            for (name, &(td0, td1)) in lgroups {
                row_group_y.insert(name.clone(), (fh - td1, fh - td0));
            }
        }
    }

    for (tname, (rname, y_nm)) in &pin_anchored_track {
        let (y0, y1) = band_y.get(rname).copied().unwrap_or((0.0, 40.0));
        let env = row_env_nm.get(rname).copied().unwrap_or([0, 0, 1000, 1000]);
        let cy = if env[3] > env[1] {
            y0 + ((*y_nm - env[1] as f64) / (env[3] - env[1]) as f64) * (y1 - y0)
        } else {
            (y0 + y1) * 0.5
        };
        band_y.insert(tname.clone(), (cy - 4.0, cy + 4.0));
    }

    let y_in_row = |rname: &str, y_nm: f64| -> f64 {
        let (y0, y1) = band_y.get(rname).copied().unwrap_or((0.0, 40.0));
        let env = row_env_nm.get(rname).copied().unwrap_or([0, 0, 1000, 1000]);
        if env[3] > env[1] {
            y0 + ((y_nm - env[1] as f64) / (env[3] - env[1]) as f64) * (y1 - y0)
        } else {
            (y0 + y1) * 0.5
        }
    };

    // 6. True Logical X via symmetric half-DAG longest-path solver!
    let axis_val = centre_nm.unwrap_or(0.0);
    let mut contact_place_key: BTreeMap<String, String> = BTreeMap::new();
    for (&name, kind) in &node_by_name {
        if let node::Kind::Pin(p) = kind
            && let Some(ci) = contacts_i.get(&p.source)
            && ci.kind != Some(contact::Kind::RAIL)
            && !name.ends_with(".left_end")
            && !name.ends_with(".right_end")
        {
            contact_place_key.insert(p.source.clone(), across.find_ro(name));
        }
    }
    for (cname, ci) in &contacts_i {
        if ci.kind == Some(contact::Kind::RAIL) || contact_place_key.contains_key(cname) {
            continue;
        }
        let key = format!("c:{cname}");
        contact_place_key.insert(cname.clone(), key.clone());
        at_nm.insert(key, (ci.rect[0] + ci.rect[2]) as f64 * 0.5);
    }

    let mut all_x_keys: Vec<String> = at_nm.keys().cloned().collect();
    all_x_keys.sort_by(|a, b| at_nm[a].total_cmp(&at_nm[b]).then_with(|| a.cmp(b)));

    let mut sym_key: BTreeMap<String, String> = BTreeMap::new();
    if centre_nm.is_some() {
        for (p, (q, _)) in &mates_x {
            sym_key.insert(p.clone(), q.clone());
        }
        for oname in obj_rect.keys() {
            if oname.starts_with("row.") {
                let kl = format!("{oname}:L");
                let kr = format!("{oname}:R");
                if let (Some(&xl), Some(&xr)) = (at_nm.get(&kl), at_nm.get(&kr))
                    && ((xl + xr) * 0.5 - axis_val).abs() < 10.0
                {
                    sym_key.insert(kl.clone(), kr.clone());
                    sym_key.insert(kr, kl);
                }
            }
        }
        for r in &rows.rows {
            let cxs: Vec<(String, f64)> = r
                .contacts
                .iter()
                .filter_map(|c| {
                    let k = contact_place_key.get(&c.name)?;
                    Some((k.clone(), *at_nm.get(k)?))
                })
                .collect();
            for (k1, x1) in &cxs {
                if sym_key.contains_key(k1) {
                    continue;
                }
                for (k2, x2) in &cxs {
                    if ((x1 + x2) * 0.5 - axis_val).abs() < 10.0 {
                        sym_key.insert(k1.clone(), k2.clone());
                        sym_key.insert(k2.clone(), k1.clone());
                        break;
                    }
                }
            }
        }
    }

    let mut frame_sep_pairs: Vec<(String, String)> = Vec::new();
    if multi_frame {
        for pair in frame_order.windows(2) {
            let ra = pair[0]
                .2
                .iter()
                .map(|rn| format!("row.{rn}:R"))
                .filter(|k| at_nm.contains_key(k))
                .max_by(|a, b| at_nm[a].total_cmp(&at_nm[b]));
            let rb = pair[1]
                .2
                .iter()
                .map(|rn| format!("row.{rn}:L"))
                .filter(|k| at_nm.contains_key(k))
                .min_by(|a, b| at_nm[a].total_cmp(&at_nm[b]));
            if let (Some(ka), Some(kb)) = (ra, rb) {
                frame_sep_pairs.push((ka, kb));
            }
        }
    }

    let mut log_x: BTreeMap<String, f64> = BTreeMap::new();
    let contact_key_set: BTreeSet<&str> = contact_place_key.values().map(String::as_str).collect();
    if centre_nm.is_some() {
        let solve_half = |keys_outward: &[String], sign: f64| -> BTreeMap<String, f64> {
            let idx_h: BTreeMap<&str, usize> = keys_outward
                .iter()
                .enumerate()
                .map(|(i, k)| (k.as_str(), i))
                .collect();
            let mut edges_h: Vec<(usize, usize, f64)> = Vec::new();
            for i in 0..keys_outward.len().saturating_sub(1) {
                edges_h.push((i, i + 1, 0.0));
            }
            let mut h_cols: Vec<usize> = raw_cols
                .iter()
                .filter_map(|c| idx_h.get(c.place.as_str()).copied())
                .collect();
            h_cols.sort_unstable();
            h_cols.dedup();
            for pair in h_cols.windows(2) {
                let a = &keys_outward[pair[0]];
                let b = &keys_outward[pair[1]];
                if (at_nm[a] - at_nm[b]).abs() > 2.0 {
                    edges_h.push((pair[0], pair[1], COL_PITCH));
                }
            }
            for r in &rows.rows {
                let rkind = row_kinds.get(&r.name).copied().unwrap_or(RowKind::Unknown);
                let mut rc: Vec<usize> = r
                    .contacts
                    .iter()
                    .filter_map(|c| {
                        let k = contact_place_key.get(&c.name)?;
                        idx_h.get(k.as_str()).copied()
                    })
                    .collect();
                rc.sort_unstable();
                rc.dedup();
                let pitch = match rkind {
                    RowKind::Instances => CELL_CONTACT_PITCH,
                    RowKind::CapacitorUnits => CAP_UNIT_PITCH,
                    _ => CONTACT_PITCH,
                };
                for pair in rc.windows(2) {
                    let a = &keys_outward[pair[0]];
                    let b = &keys_outward[pair[1]];
                    if (at_nm[a] - at_nm[b]).abs() > 2.0 {
                        edges_h.push((pair[0], pair[1], pitch));
                    }
                }
                let lk = format!("row.{}:L", r.name);
                let rk = format!("row.{}:R", r.name);
                if let (Some(&li), Some(&ri)) = (idx_h.get(lk.as_str()), idx_h.get(rk.as_str()))
                    && li < ri
                {
                    if rkind == RowKind::Capacitors {
                        edges_h.push((li, ri, 132.0));
                    } else if rkind == RowKind::Resistors {
                        edges_h.push((li, ri, 64.0));
                    }
                }
                if let Some(&last_c) = rc.last() {
                    let end_k = format!("row.{}:{}", r.name, if sign > 0.0 { 'R' } else { 'L' });
                    if let Some(&ei) = idx_h.get(end_k.as_str())
                        && last_c < ei
                    {
                        edges_h.push((last_c, ei, 16.0));
                    }
                }
            }
            for e in &edges_x {
                let (u, v) = if sign > 0.0 {
                    (&e.a, &e.b)
                } else {
                    (&e.b, &e.a)
                };
                if let (Some(&ui), Some(&vi)) = (idx_h.get(u.as_str()), idx_h.get(v.as_str()))
                    && ui < vi
                {
                    let g = match e.kind {
                        "wire" => 20.0,
                        "order" => 17.0,
                        "within" => 14.0,
                        _ => 0.0,
                    };
                    if g > 0.0 {
                        edges_h.push((ui, vi, g));
                    }
                }
            }
            for (ka, kb) in &frame_sep_pairs {
                let (u, v) = if sign > 0.0 { (ka, kb) } else { (kb, ka) };
                if let (Some(&ui), Some(&vi)) = (idx_h.get(u.as_str()), idx_h.get(v.as_str()))
                    && ui < vi
                {
                    edges_h.push((ui, vi, FRAME_SEP));
                }
            }
            let mut dist = vec![0.0_f64; keys_outward.len()];
            for (i, k) in keys_outward.iter().enumerate() {
                dist[i] = if (at_nm[k] - axis_val).abs() < 1.0 {
                    0.0
                } else if col_of_place.contains_key(k) || contact_key_set.contains(k.as_str()) {
                    15.0
                } else {
                    10.0
                };
            }
            let mut out_adj: Vec<Vec<(usize, f64)>> = vec![Vec::new(); keys_outward.len()];
            for (u, v, g) in edges_h {
                out_adj[u].push((v, g));
            }
            for u in 0..keys_outward.len() {
                for &(v, g) in &out_adj[u] {
                    if dist[u] + g > dist[v] {
                        dist[v] = dist[u] + g;
                    }
                }
            }
            keys_outward
                .iter()
                .enumerate()
                .map(|(i, k)| (k.clone(), dist[i]))
                .collect()
        };

        let right_keys: Vec<String> = all_x_keys
            .iter()
            .filter(|k| at_nm[*k] >= axis_val - 1.0)
            .cloned()
            .collect();
        let left_keys: Vec<String> = all_x_keys
            .iter()
            .filter(|k| at_nm[*k] <= axis_val + 1.0)
            .rev()
            .cloned()
            .collect();
        let dist_r = solve_half(&right_keys, 1.0);
        let dist_l = solve_half(&left_keys, -1.0);
        for k in &right_keys {
            let v = if let Some(mk) = sym_key.get(k) {
                dist_r[k].max(dist_l.get(mk).copied().unwrap_or(0.0))
            } else {
                dist_r[k]
            };
            log_x.insert(k.clone(), v);
        }
        for k in &left_keys {
            if log_x.contains_key(k) {
                continue;
            }
            let v = if let Some(mk) = sym_key.get(k) {
                dist_l[k].max(dist_r.get(mk).copied().unwrap_or(0.0))
            } else {
                dist_l[k]
            };
            log_x.insert(k.clone(), -v);
        }
    } else {
        let idx_all: BTreeMap<&str, usize> = all_x_keys
            .iter()
            .enumerate()
            .map(|(i, k)| (k.as_str(), i))
            .collect();
        let mut edges_a: Vec<(usize, usize, f64)> = Vec::new();
        for i in 0..all_x_keys.len().saturating_sub(1) {
            edges_a.push((i, i + 1, 0.0));
        }
        let mut all_c: Vec<usize> = raw_cols
            .iter()
            .filter_map(|c| idx_all.get(c.place.as_str()).copied())
            .collect();
        all_c.sort_unstable();
        all_c.dedup();
        for pair in all_c.windows(2) {
            if (at_nm[&all_x_keys[pair[0]]] - at_nm[&all_x_keys[pair[1]]]).abs() > 2.0 {
                edges_a.push((pair[0], pair[1], COL_PITCH));
            }
        }
        for r in &rows.rows {
            let rkind = row_kinds.get(&r.name).copied().unwrap_or(RowKind::Unknown);
            let mut rc: Vec<usize> = r
                .contacts
                .iter()
                .filter_map(|c| {
                    let k = contact_place_key.get(&c.name)?;
                    idx_all.get(k.as_str()).copied()
                })
                .collect();
            rc.sort_unstable();
            rc.dedup();
            let pitch = if rkind == RowKind::CapacitorUnits {
                CAP_UNIT_PITCH
            } else {
                CONTACT_PITCH
            };
            for pair in rc.windows(2) {
                if (at_nm[&all_x_keys[pair[0]]] - at_nm[&all_x_keys[pair[1]]]).abs() > 2.0 {
                    edges_a.push((pair[0], pair[1], pitch));
                }
            }
            let lk = format!("row.{}:L", r.name);
            let rk = format!("row.{}:R", r.name);
            let pad = if rkind == RowKind::CapacitorUnits {
                18.0
            } else {
                16.0
            };
            if let (Some(&li), Some(&first_c)) = (idx_all.get(lk.as_str()), rc.first())
                && li < first_c
            {
                edges_a.push((li, first_c, pad));
            }
            if let (Some(&last_c), Some(&ri)) = (rc.last(), idx_all.get(rk.as_str()))
                && last_c < ri
            {
                edges_a.push((last_c, ri, pad));
            }
        }
        for e in &edges_x {
            if let (Some(&ui), Some(&vi)) = (idx_all.get(e.a.as_str()), idx_all.get(e.b.as_str()))
                && ui < vi
                && (at_nm[&e.a] - at_nm[&e.b]).abs() > 2.0
            {
                let g = match e.kind {
                    "order" => 18.0,
                    "wire" => 17.0,
                    "within" => 14.0,
                    _ => 0.0,
                };
                if g > 0.0 {
                    edges_a.push((ui, vi, g));
                }
            }
        }
        let mut dist = vec![0.0_f64; all_x_keys.len()];
        let mut out_adj: Vec<Vec<(usize, f64)>> = vec![Vec::new(); all_x_keys.len()];
        for (u, v, g) in edges_a {
            out_adj[u].push((v, g));
        }
        for u in 0..all_x_keys.len() {
            for &(v, g) in &out_adj[u] {
                if dist[u] + g > dist[v] {
                    dist[v] = dist[u] + g;
                }
            }
        }
        let mid = dist
            .first()
            .and_then(|lo| dist.last().map(|hi| (lo + hi) * 0.5))
            .unwrap_or(0.0);
        for (i, k) in all_x_keys.iter().enumerate() {
            log_x.insert(k.clone(), dist[i] - mid);
        }
    }

    let x_of = |key: &str| -> f64 { log_x.get(key).copied().unwrap_or(0.0) };

    // Logical cell box covering all rows and columns.
    let mut cell_x0 = f64::INFINITY;
    let mut cell_x1 = f64::NEG_INFINITY;
    let mut cell_y0 = 0.0_f64;
    let mut cell_y1 = f64::NEG_INFINITY;
    for r in &rows.rows {
        let lx0 = x_of(&format!("row.{}:L", r.name));
        let lx1 = x_of(&format!("row.{}:R", r.name));
        cell_x0 = cell_x0.min(lx0);
        cell_x1 = cell_x1.max(lx1);
        if let Some(&(y0, y1)) = band_y.get(&r.name) {
            cell_y0 = cell_y0.min(y0);
            cell_y1 = cell_y1.max(y1);
        }
    }
    for c in &raw_cols {
        let cx = x_of(&c.place);
        cell_x0 = cell_x0.min(cx);
        cell_x1 = cell_x1.max(cx);
    }
    for &(y0, y1) in band_y.values() {
        cell_y0 = cell_y0.min(y0);
        cell_y1 = cell_y1.max(y1);
    }
    if !cell_x0.is_finite() {
        cell_x0 = -100.0;
        cell_x1 = 100.0;
    }
    if !cell_y1.is_finite() {
        cell_y1 = 100.0;
    }
    let cell_box = [cell_x0 - 12.0, cell_y0 - 8.0, cell_x1 + 12.0, cell_y1 + 8.0];

    // 7. Assign logical `(x, y)` to every graph node and contact!
    let mut out = LogicalLayout {
        cell_box,
        axis_x: centre_nm.map(|_| 0.0),
        centre_nm,
        ..Default::default()
    };

    // Row piecewise-linear X anchors & contacts.
    let mut row_anchors: BTreeMap<String, Vec<(f64, f64)>> = BTreeMap::new();
    for r in &rows.rows {
        let env = row_env_nm[&r.name];
        let lx0 = x_of(&format!("row.{}:L", r.name));
        let lx1 = x_of(&format!("row.{}:R", r.name));
        let is_cells = row_kinds.get(&r.name) == Some(&RowKind::Instances);
        let mut pts = vec![(env[0] as f64, lx0), (env[2] as f64, lx1)];
        for c in &r.contacts {
            let Some(ci) = contacts_i.get(&c.name) else {
                continue;
            };
            if is_cells && (ci.rect[2] - ci.rect[0]) * 2 > (env[2] - env[0]) {
                continue;
            }
            if let Some(pk) = contact_place_key.get(&c.name) {
                pts.push(((ci.rect[0] + ci.rect[2]) as f64 * 0.5, x_of(pk)));
            }
        }
        pts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut dedup: Vec<(f64, f64)> = Vec::new();
        for p in pts {
            if dedup.last().is_none_or(|prev| (p.0 - prev.0).abs() > 2.0) {
                dedup.push(p);
            }
        }
        row_anchors.insert(r.name.clone(), dedup);
    }

    let map_x_in_row = |rname: &str, px_nm: f64| -> f64 {
        let Some(anc) = row_anchors.get(rname) else {
            return 0.0;
        };
        if anc.is_empty() {
            return 0.0;
        }
        if px_nm <= anc[0].0 {
            return anc[0].1;
        }
        if px_nm >= anc[anc.len() - 1].0 {
            return anc[anc.len() - 1].1;
        }
        for pair in anc.windows(2) {
            if pair[0].0 <= px_nm && px_nm <= pair[1].0 {
                let u = if pair[1].0 > pair[0].0 {
                    (px_nm - pair[0].0) / (pair[1].0 - pair[0].0)
                } else {
                    0.5
                };
                return pair[0].1 + u * (pair[1].1 - pair[0].1);
            }
        }
        anc[anc.len() - 1].1
    };

    for (cname, ci) in &contacts_i {
        let rkind = row_kinds.get(&ci.row).copied().unwrap_or(RowKind::Unknown);
        let (ry0, ry1) = band_y.get(&ci.row).copied().unwrap_or((0.0, 40.0));
        if ci.kind == Some(contact::Kind::RAIL) && rkind == RowKind::Taps {
            let lx0 = x_of(&format!("row.{}:L", ci.row));
            let lx1 = x_of(&format!("row.{}:R", ci.row));
            let cy = (ry0 + ry1) * 0.5;
            out.contacts
                .insert(cname.clone(), [lx0, cy - 5.0, lx1, cy + 5.0]);
            continue;
        }
        let ly0 = y_in_row(&ci.row, ci.rect[1] as f64);
        let ly1 = y_in_row(&ci.row, ci.rect[3] as f64);
        let env = row_env_nm[&ci.row];
        if rkind == RowKind::Instances && (ci.rect[2] - ci.rect[0]) * 2 > (env[2] - env[0]) {
            let lx0 = map_x_in_row(&ci.row, ci.rect[0] as f64);
            let lx1 = map_x_in_row(&ci.row, ci.rect[2] as f64);
            let cy = (ly0 + ly1) * 0.5;
            let hh = ((ly1 - ly0) * 0.5).max(3.0);
            out.contacts
                .insert(cname.clone(), [lx0, cy - hh, lx1, cy + hh]);
        } else if rkind == RowKind::Capacitors || rkind == RowKind::Resistors {
            let lx0 = map_x_in_row(&ci.row, ci.rect[0] as f64);
            let lx1 = map_x_in_row(&ci.row, ci.rect[2] as f64);
            out.contacts.insert(
                cname.clone(),
                [
                    lx0.min(lx1 - 4.0),
                    ly0.min(ly1 - 4.0),
                    lx1.max(lx0 + 4.0),
                    ly1.max(ly0 + 4.0),
                ],
            );
        } else {
            let cx = contact_place_key
                .get(cname)
                .map(|k| x_of(k))
                .unwrap_or_else(|| map_x_in_row(&ci.row, (ci.rect[0] + ci.rect[2]) as f64 * 0.5));
            let h = (ly1 - ly0).max(5.0);
            let cy = (ly0 + ly1) * 0.5;
            out.contacts.insert(
                cname.clone(),
                [cx - 3.0, cy - h * 0.5, cx + 3.0, cy + h * 0.5],
            );
        }
    }

    // Graph node logical (x, y).
    let node_y_lookup = |name: &str| -> Option<f64> {
        let u = upright.find_ro(name);
        if let Some(tr) = on_track.get(&u)
            && let Some(&(y0, y1)) = band_y.get(tr)
        {
            return Some((y0 + y1) * 0.5);
        }
        if let Some(kind) = node_by_name.get(name) {
            match kind {
                node::Kind::Boundary(b) => match b.side.as_known() {
                    Some(boundary::Side::TOP) => return Some(cell_box[3]),
                    Some(boundary::Side::BOTTOM) => return Some(cell_box[1]),
                    _ => {}
                },
                node::Kind::Pin(p) => {
                    if let Some(ci) = contacts_i.get(&p.source) {
                        let rkind = row_kinds.get(&ci.row).copied().unwrap_or(RowKind::Unknown);
                        if ci.kind == Some(contact::Kind::RAIL)
                            && rkind == RowKind::Taps
                            && let Some(&(y0, y1)) = band_y.get(&ci.row)
                        {
                            return Some((y0 + y1) * 0.5);
                        }
                        return Some(
                            (y_in_row(&ci.row, ci.rect[1] as f64)
                                + y_in_row(&ci.row, ci.rect[3] as f64))
                                * 0.5,
                        );
                    }
                }
                _ => {}
            }
        }
        None
    };

    // Map every upright equivalence class to its logical Y.
    let mut u_to_y: BTreeMap<String, f64> = BTreeMap::new();
    for name in &node_names {
        let u = upright.find_ro(name);
        if !u_to_y.contains_key(&u)
            && let Some(y) = node_y_lookup(name)
        {
            u_to_y.insert(u, y);
        }
    }
    let fallback_y = (cell_box[1] + cell_box[3]) * 0.5;
    for (&name, kind) in &node_by_name {
        let x = match kind {
            node::Kind::Boundary(b) if b.side.as_known() == Some(boundary::Side::LEFT) => {
                cell_box[0]
            }
            node::Kind::Boundary(b) if b.side.as_known() == Some(boundary::Side::RIGHT) => {
                cell_box[2]
            }
            _ => x_of(&across.find_ro(name)),
        };
        let y = node_y_lookup(name)
            .or_else(|| u_to_y.get(&upright.find_ro(name)).copied())
            .unwrap_or(fallback_y);
        out.nodes.insert(name.to_owned(), (x, y));
    }

    // 8. Truthful Constraint Analysis (`after_x`, `beyond_x`, `ordered_x`, bounds!).
    let mut after_x: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for e in &edges_x {
        after_x.entry(e.a.clone()).or_default().insert(e.b.clone());
        if centre_nm.is_some()
            && let (Some(sa), Some(sb)) = (sym_key.get(&e.a), sym_key.get(&e.b))
        {
            after_x.entry(sb.clone()).or_default().insert(sa.clone());
        }
    }
    let mut standing_x: Vec<String> = at_nm
        .keys()
        .filter(|p| fixed_x.contains_key(p.as_str()) || ends_nm.contains_key(p.as_str()))
        .cloned()
        .collect();
    standing_x.sort_by(|a, b| at_nm[a].total_cmp(&at_nm[b]).then_with(|| a.cmp(b)));
    for pair in standing_x.windows(2) {
        after_x
            .entry(pair[0].clone())
            .or_default()
            .insert(pair[1].clone());
    }

    let mut reached_x: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let all_x_nodes: Vec<String> = at_nm.keys().cloned().collect();
    for p in &all_x_nodes {
        reached_x.insert(p.clone(), reachable_set_bt(&after_x, p));
    }

    let ordered_x = |p: &str, q: &str| -> bool {
        if p == q {
            return true;
        }
        if reached_x.get(p).is_some_and(|s| s.contains(q))
            || reached_x.get(q).is_some_and(|s| s.contains(p))
        {
            return true;
        }
        if centre_nm.is_some()
            && mates_x.contains_key(p)
            && mates_x.contains_key(q)
            && let (Some(&xp), Some(&xq)) = (at_nm.get(p), at_nm.get(q))
            && (xp - axis_val) * (xq - axis_val) < 0.0
        {
            return true;
        }
        false
    };

    let is_hard_x = |p: &str| -> bool { fixed_x.contains_key(p) || ends_nm.contains_key(p) };

    let place_label = |p: &str| -> String {
        if let Some(&ci) = col_of_place.get(p) {
            return raw_cols[ci].label.clone();
        }
        if let Some(stem) = p.strip_suffix(":L").or_else(|| p.strip_suffix(":R")) {
            let side = if p.ends_with(":L") { "left" } else { "right" };
            let r = obj_row
                .get(stem)
                .map(String::as_str)
                .unwrap_or_else(|| stem.split('.').next().unwrap_or(stem));
            return format!("{r} {side} end");
        }
        for (&n, kind) in &node_by_name {
            if across.find_ro(n) == p
                && let node::Kind::Pin(pin) = kind
                && contacts_i.contains_key(&pin.source)
            {
                return pin.source.clone();
            }
        }
        p.to_owned()
    };

    let place_prop_ref = |p: &str| -> String {
        if ends_nm.contains_key(p) {
            return format!("obj:{p}");
        }
        for n in &node_names {
            if across.find_ro(n) == p {
                return format!("node:{n}");
            }
        }
        format!("node:{p}")
    };

    let analyze_x_bounds = |p: &str| -> Option<AxisBounds> {
        if fixed_x.contains_key(p) {
            return None;
        }
        let mut preds: Vec<String> = Vec::new();
        let mut succs: Vec<String> = Vec::new();
        for e in &edges_x {
            if e.b == p && at_nm.contains_key(&e.a) {
                preds.push(e.a.clone());
            }
            if e.a == p && at_nm.contains_key(&e.b) {
                succs.push(e.b.clone());
            }
        }
        if centre_nm.is_some()
            && let Some((q, _)) = mates_x.get(p)
            && q != p
        {
            for e in &edges_x {
                if e.a == *q
                    && let Some(sb) = sym_key.get(&e.b)
                    && at_nm.contains_key(sb)
                {
                    preds.push(sb.clone());
                }
                if e.b == *q
                    && let Some(sa) = sym_key.get(&e.a)
                    && at_nm.contains_key(sa)
                {
                    succs.push(sa.clone());
                }
            }
        }

        let lo = if let Some(best_a) = preds.iter().max_by(|a, b| {
            at_nm[*a]
                .total_cmp(&at_nm[*b])
                .then_with(|| is_hard_x(a).cmp(&is_hard_x(b)))
        }) {
            let hard = is_hard_x(best_a);
            BoundSide {
                kind: if hard {
                    BoundKind::Hard
                } else {
                    BoundKind::Free
                },
                label: place_label(best_a),
                peer_entity: if !hard {
                    col_of_place.get(best_a).map(|&i| raw_cols[i].label.clone())
                } else {
                    None
                },
                l_coord: x_of(best_a),
                prop_ref: place_prop_ref(best_a),
            }
        } else {
            BoundSide {
                kind: BoundKind::None,
                label: "cell edge".to_owned(),
                peer_entity: None,
                l_coord: cell_box[0],
                prop_ref: "cell:x0".to_owned(),
            }
        };

        let hi = if let Some(best_b) = succs.iter().min_by(|a, b| {
            at_nm[*a]
                .total_cmp(&at_nm[*b])
                .then_with(|| is_hard_x(b).cmp(&is_hard_x(a)))
        }) {
            let hard = is_hard_x(best_b);
            BoundSide {
                kind: if hard {
                    BoundKind::Hard
                } else {
                    BoundKind::Free
                },
                label: place_label(best_b),
                peer_entity: if !hard {
                    col_of_place.get(best_b).map(|&i| raw_cols[i].label.clone())
                } else {
                    None
                },
                l_coord: x_of(best_b),
                prop_ref: place_prop_ref(best_b),
            }
        } else {
            BoundSide {
                kind: BoundKind::None,
                label: "cell edge".to_owned(),
                peer_entity: None,
                l_coord: cell_box[2],
                prop_ref: "cell:x1".to_owned(),
            }
        };

        let hard_lo = all_x_nodes
            .iter()
            .filter(|q| is_hard_x(q) && reached_x.get(q.as_str()).is_some_and(|s| s.contains(p)))
            .max_by(|a, b| at_nm[*a].total_cmp(&at_nm[*b]))
            .map(|q| BoundSide {
                kind: BoundKind::Hard,
                label: place_label(q),
                peer_entity: None,
                l_coord: x_of(q),
                prop_ref: place_prop_ref(q),
            });
        let hard_hi = reached_x
            .get(p)
            .into_iter()
            .flatten()
            .filter(|q| is_hard_x(q) && at_nm.contains_key(q.as_str()))
            .min_by(|a, b| at_nm[*a].total_cmp(&at_nm[*b]))
            .map(|q| BoundSide {
                kind: BoundKind::Hard,
                label: place_label(q),
                peer_entity: None,
                l_coord: x_of(q),
                prop_ref: place_prop_ref(q),
            });

        Some(AxisBounds {
            lo,
            hi,
            hard_lo,
            hard_hi,
        })
    };

    let analyze_y_bounds = |tname: &str| -> AxisBounds {
        let t_frame = track_by_name
            .get(tname)
            .map(|&i| raw_tracks[i].frame.as_str())
            .unwrap_or("");
        let mut ups: Vec<(usize, &str, bool)> = Vec::new();
        let mut dns: Vec<(usize, &str, bool)> = Vec::new();
        for (u, below) in &above_map {
            if below.contains_key(tname)
                && let Some(&oi) = order_of_line.get(u)
            {
                let u_frame = row_frame
                    .get(u)
                    .map(String::as_str)
                    .or_else(|| track_by_name.get(u).map(|&i| raw_tracks[i].frame.as_str()))
                    .unwrap_or("");
                if multi_frame && u_frame != t_frame {
                    continue;
                }
                let is_hard = !matches!(kind_of_line.get(u), Some('t' | 's'));
                ups.push((oi, u.as_str(), is_hard));
            }
        }
        if let Some(below) = above_map.get(tname) {
            for l in below.keys() {
                if let Some(&oi) = order_of_line.get(l) {
                    let l_frame = row_frame
                        .get(l)
                        .map(String::as_str)
                        .or_else(|| track_by_name.get(l).map(|&i| raw_tracks[i].frame.as_str()))
                        .unwrap_or("");
                    if multi_frame && l_frame != t_frame {
                        continue;
                    }
                    let is_hard = !matches!(kind_of_line.get(l), Some('t' | 's'));
                    dns.push((oi, l.as_str(), is_hard));
                }
            }
        }
        // Note: in Y-up coordinates, `hi` is visually ABOVE (larger Y) and `lo` is BELOW (smaller Y).
        let hi = if let Some(&(_, u, is_hard)) = ups.iter().max_by_key(|x| x.0) {
            let (by0, by1) = band_y.get(u).copied().unwrap_or((cell_box[3], cell_box[3]));
            BoundSide {
                kind: if is_hard {
                    BoundKind::Hard
                } else {
                    BoundKind::Free
                },
                label: track_by_name
                    .get(u)
                    .map(|&i| raw_tracks[i].display.clone())
                    .unwrap_or_else(|| u.to_owned()),
                peer_entity: if !is_hard && track_by_name.contains_key(u) {
                    Some(u.to_owned())
                } else {
                    None
                },
                l_coord: if is_hard { by0 } else { (by0 + by1) * 0.5 },
                prop_ref: if is_hard {
                    format!("row:{u}:y0")
                } else {
                    format!("track:{u}")
                },
            }
        } else {
            BoundSide {
                kind: BoundKind::None,
                label: "top edge".to_owned(),
                peer_entity: None,
                l_coord: cell_box[3],
                prop_ref: "cell:y1".to_owned(),
            }
        };
        let lo = if let Some(&(_, l, is_hard)) = dns.iter().min_by_key(|x| x.0) {
            let (by0, by1) = band_y.get(l).copied().unwrap_or((cell_box[1], cell_box[1]));
            BoundSide {
                kind: if is_hard {
                    BoundKind::Hard
                } else {
                    BoundKind::Free
                },
                label: track_by_name
                    .get(l)
                    .map(|&i| raw_tracks[i].display.clone())
                    .unwrap_or_else(|| l.to_owned()),
                peer_entity: if !is_hard && track_by_name.contains_key(l) {
                    Some(l.to_owned())
                } else {
                    None
                },
                l_coord: if is_hard { by1 } else { (by0 + by1) * 0.5 },
                prop_ref: if is_hard {
                    format!("row:{l}:y1")
                } else {
                    format!("track:{l}")
                },
            }
        } else {
            BoundSide {
                kind: BoundKind::None,
                label: "bottom edge".to_owned(),
                peer_entity: None,
                l_coord: cell_box[1],
                prop_ref: "cell:y0".to_owned(),
            }
        };
        AxisBounds {
            lo,
            hi,
            hard_lo: None,
            hard_hi: None,
        }
    };

    // 9. Populate Frames, Rows, RowGroups, Tracks, Columns, and NodeAnalysis!
    for (fidx, (fn_key, fn_label, _)) in frame_order.iter().enumerate() {
        let f_rows_ord = placed_rows_by_frame
            .get(fn_key)
            .cloned()
            .unwrap_or_default();
        let mut fx0 = f64::INFINITY;
        let mut fx1 = f64::NEG_INFINITY;
        for rn in &f_rows_ord {
            fx0 = fx0.min(x_of(&format!("row.{rn}:L")));
            fx1 = fx1.max(x_of(&format!("row.{rn}:R")));
        }
        for c in &raw_cols {
            if c.frame == *fn_key {
                let cx = x_of(&c.place);
                fx0 = fx0.min(cx - 8.0);
                fx1 = fx1.max(cx + 8.0);
            }
        }
        if !fx0.is_finite() {
            fx0 = cell_box[0];
            fx1 = cell_box[2];
        }
        let (fy0, fy1) = frame_y_bounds.get(fn_key).copied().unwrap_or((0.0, 100.0));
        out.frames.push(LogicalFrame {
            name: fn_key.clone(),
            label: fn_label.clone(),
            x0: fx0 - 6.0,
            y0: fy0 - 4.0,
            x1: fx1 + 6.0,
            y1: fy1 + 4.0,
            axis_x: if fidx == 0 && centre_nm.is_some() {
                0.0
            } else {
                (fx0 + fx1) * 0.5
            },
            has_axis: fidx == 0 && centre_nm.is_some(),
            centre_nm: if fidx == 0 { centre_nm } else { None },
            rows_top_down: f_rows_ord,
        });
    }

    // Columns (sorted left-to-right by logical X).
    let mut col_indices: Vec<usize> = (0..raw_cols.len()).collect();
    col_indices.sort_by(|&a, &b| {
        x_of(&raw_cols[a].place)
            .total_cmp(&x_of(&raw_cols[b].place))
            .then_with(|| raw_cols[a].label.cmp(&raw_cols[b].label))
    });

    let mut unordered_pair_count = 0usize;
    for &idx in &col_indices {
        let rc = &raw_cols[idx];
        let lx = x_of(&rc.place);
        let mut cy0 = f64::INFINITY;
        let mut cy1 = f64::NEG_INFINITY;
        for n in &rc.nodes {
            if let Some(&(_, ny)) = out.nodes.get(n) {
                cy0 = cy0.min(ny);
                cy1 = cy1.max(ny);
            }
        }
        if !cy0.is_finite() {
            cy0 = cell_box[1];
            cy1 = cell_box[3];
        }
        let freedom = if fixed_x.contains_key(&rc.place) {
            Freedom::Anchored
        } else if slots_x.contains_key(&rc.place) {
            Freedom::Slot
        } else {
            Freedom::Free
        };
        let mut held_by = Vec::new();
        let mut left_open = Vec::new();
        if rc.ir_name != rc.label {
            held_by.push(format!("IR run `{}` ({} segs).", rc.ir_name, rc.segs.len()));
        }
        if multi_frame && !rc.frame.is_empty() {
            held_by.push(format!("Frame `{}`.", rc.frame));
        }
        let anchor_note = if let Some((_, _, desc, _)) = fixed_x.get(&rc.place) {
            held_by.push(desc.clone());
            desc.clone()
        } else if let Some((a, b)) = slots_x.get(&rc.place) {
            let note = format!(
                "Lands in slot between `{}` and `{}`.",
                place_label(a),
                place_label(b)
            );
            held_by.push(note.clone());
            note
        } else {
            "Free within column order.".to_owned()
        };

        let mut withins_lbl: Vec<String> = Vec::new();
        let mut orders_lbl: Vec<String> = Vec::new();
        for e in &edges_x {
            if e.a == rc.place || e.b == rc.place {
                if e.kind == "within" && !withins_lbl.contains(&e.label) {
                    withins_lbl.push(e.label.clone());
                } else if e.kind == "order" && !e.label.is_empty() && !orders_lbl.contains(&e.label)
                {
                    orders_lbl.push(e.label.clone());
                }
            }
        }
        if !withins_lbl.is_empty() {
            held_by.push(format!("Points stand {}.", withins_lbl.join(", ")));
        }
        if !orders_lbl.is_empty() {
            let head: Vec<&str> = orders_lbl.iter().take(4).map(String::as_str).collect();
            let extra = if orders_lbl.len() > 4 {
                format!(" (+{} more)", orders_lbl.len() - 4)
            } else {
                String::new()
            };
            held_by.push(format!("Ordered by {}{extra}.", head.join(", ")));
        }

        let mut sym_mate: Option<(String, String)> = None;
        if let Some((mp, mtr)) = mates_x.get(&rc.place)
            && mp != &rc.place
            && let Some(&mi) = col_of_place.get(mp)
        {
            let mname = raw_cols[mi].label.clone();
            held_by.push(format!(
                "Symmetry mate of `{mname}` under `{mtr}`: one coordinate places both."
            ));
            sym_mate = Some((mname, (*mtr).to_owned()));
        }

        let x_bounds = analyze_x_bounds(&rc.place);
        if let Some(xb) = &x_bounds {
            let side_desc = |side: &str, bs: &BoundSide| -> String {
                match bs.kind {
                    BoundKind::Hard => format!("hard anchor on {side} (`{}`)", bs.label),
                    BoundKind::Free => format!("coupled free neighbor on {side} (`{}`)", bs.label),
                    BoundKind::None => format!("open to {side} edge"),
                }
            };
            left_open.push(format!(
                "X chosen by lowering: {}; {}.",
                side_desc("left", &xb.lo),
                side_desc("right", &xb.hi)
            ));
        }

        let mut unord_cols: Vec<String> = Vec::new();
        for &oi in &col_indices {
            if oi == idx {
                continue;
            }
            let oc = &raw_cols[oi];
            if oc.frame == rc.frame && !ordered_x(&rc.place, &oc.place) {
                unord_cols.push(oc.label.clone());
                if idx < oi {
                    unordered_pair_count += 1;
                }
            }
        }
        if !unord_cols.is_empty() {
            let head: Vec<&str> = unord_cols.iter().take(6).map(String::as_str).collect();
            let extra = if unord_cols.len() > 6 {
                format!(" (+{} more)", unord_cols.len() - 6)
            } else {
                String::new()
            };
            left_open.push(format!(
                "Unordered against {}{extra}: may stand on either side or at the same X.",
                head.join(", ")
            ));
        }
        if held_by.is_empty() {
            held_by.push("No direct X anchor.".to_owned());
        }

        out.column_order.push(rc.label.clone());
        out.columns.insert(
            rc.label.clone(),
            LogicalColumn {
                label: rc.label.clone(),
                ir_name: rc.ir_name.clone(),
                frame: rc.frame.clone(),
                net: rc.net.clone(),
                layer: rc.layer.clone(),
                nodes: rc.nodes.clone(),
                segments: rc.segs.clone(),
                x: lx,
                y0: cy0,
                y1: cy1,
                anchored: freedom == Freedom::Anchored,
                freedom,
                exported: exported_cols.contains(&rc.label),
                anchor_note,
                sym_mate,
                x_bounds,
                unordered_cols: unord_cols,
                held_by,
                left_open,
            },
        );
    }
    out.unordered_column_pairs = unordered_pair_count;

    // Tracks.
    for rt in &raw_tracks {
        let (ty0, ty1) = band_y
            .get(&rt.name)
            .copied()
            .unwrap_or((fallback_y - 4.0, fallback_y + 4.0));
        let ly = (ty0 + ty1) * 0.5;
        let mut lx0 = f64::INFINITY;
        let mut lx1 = f64::NEG_INFINITY;
        for n in &rt.nodes {
            if let Some(&(nx, _)) = out.nodes.get(n) {
                lx0 = lx0.min(nx);
                lx1 = lx1.max(nx);
            }
        }
        if !lx0.is_finite() {
            lx0 = cell_box[0];
            lx1 = cell_box[2];
        }
        let pin_anc = pin_anchored_track.contains_key(&rt.name);
        let own = owned_by.get(&rt.name).cloned();
        let exported = rt
            .nodes
            .iter()
            .any(|n| exported_h_places.contains_key(&upright.find_ro(n)));
        let y_bounds = (!pin_anc).then(|| analyze_y_bounds(&rt.name));
        let mut held_by = Vec::new();
        let mut left_open = Vec::new();
        if let Some((rn, _)) = pin_anchored_track.get(&rt.name) {
            held_by.push(format!(
                "Pin-anchored: extends child cell pin inside `{rn}` horizontally."
            ));
            left_open.push("Y fixed by the placed child cell's pin height.".to_owned());
        } else {
            if let Some((rn, above)) = &own {
                held_by.push(format!(
                    "Row-owned ({} `{rn}`): contacts escape to it, and it may lie over `{rn}`.",
                    if *above { "above" } else { "below" }
                ));
            } else {
                held_by.push("Channel lane: kept outside rows.".to_owned());
            }
            if let Some(yb) = &y_bounds {
                for (side_lbl, inf) in [("Above bound", &yb.hi), ("Below bound", &yb.lo)] {
                    match inf.kind {
                        BoundKind::Hard => {
                            held_by.push(format!("{side_lbl}: hard anchor `{}`.", inf.label));
                        }
                        BoundKind::Free => {
                            held_by.push(format!(
                                "{side_lbl}: ordered against free lane `{}` (moves together).",
                                inf.label
                            ));
                        }
                        BoundKind::None => {}
                    }
                }
            }
            if rt.wire_count > 1 {
                left_open.push(format!(
                    "Holds {} horizontal runs ({}); Y chosen by lowering.",
                    rt.wire_count,
                    rt.nets.join(", ")
                ));
            } else {
                left_open.push("Y chosen by lowering within its channel/row bounds.".to_owned());
            }
        }
        out.track_order.push(rt.name.clone());
        out.tracks.insert(
            rt.name.clone(),
            LogicalTrack {
                label: rt.name.clone(),
                display: rt.display.clone(),
                frame: rt.frame.clone(),
                y: ly,
                x0: lx0,
                x1: lx1,
                nets: rt.nets.clone(),
                layers: rt.layers.clone(),
                nodes: rt.nodes.clone(),
                segments: rt.segs.clone(),
                wire_count: rt.wire_count,
                owned_by: own,
                pin_anchored: pin_anc,
                exported,
                y_bounds,
                held_by,
                left_open,
            },
        );
    }

    // Rows & row-owned track territory boxes.
    for r in &rows.rows {
        let rname = &r.name;
        let fkey = row_frame.get(rname).cloned().unwrap_or_default();
        let kind = row_kinds.get(rname).copied().unwrap_or(RowKind::Unknown);
        let lx0 = x_of(&format!("row.{rname}:L"));
        let lx1 = x_of(&format!("row.{rname}:R"));
        let (ly0, ly1) = band_y.get(rname).copied().unwrap_or((0.0, 40.0));
        let own_tracks: Vec<String> = owned_by
            .iter()
            .filter(|(t, (rn, _))| rn == rname && track_by_name.contains_key(*t))
            .map(|(t, _)| t.clone())
            .collect();
        if !own_tracks.is_empty()
            && kind == RowKind::Transistors
            && let Some(&(gy0, gy1)) = row_group_y.get(rname)
        {
            out.row_groups.push(RowGroupBox {
                row: rname.clone(),
                frame: fkey.clone(),
                l: [lx0 - 6.0, gy0, lx1 + 6.0, gy1],
            });
        }

        let mut held_by = Vec::new();
        let mut left_open = Vec::new();
        let mut within_cols = Vec::new();
        let mut left_cols = Vec::new();
        let mut right_cols = Vec::new();
        let mut unord_cols = Vec::new();
        let kl = format!("row.{rname}:L");
        let kr = format!("row.{rname}:R");
        if ends_nm.contains_key(&kl) && ends_nm.contains_key(&kr) {
            for c in &raw_cols {
                if multi_frame && c.frame != fkey {
                    continue;
                }
                let p = &c.place;
                if reached_x.get(p).is_some_and(|s| s.contains(&kl)) {
                    left_cols.push(c.label.clone());
                } else if reached_x.get(&kr).is_some_and(|s| s.contains(p)) {
                    right_cols.push(c.label.clone());
                } else if reached_x.get(&kl).is_some_and(|s| s.contains(p))
                    && reached_x.get(p).is_some_and(|s| s.contains(&kr))
                {
                    within_cols.push(c.label.clone());
                } else {
                    unord_cols.push(c.label.clone());
                }
            }
        }
        if multi_frame && !fkey.is_empty() {
            held_by.push(format!("In frame `{fkey}`."));
        }
        if !within_cols.is_empty() {
            held_by.push(format!("Within ends: {}.", within_cols.join(", ")));
        }
        if !left_cols.is_empty() {
            held_by.push(format!("Left of row: {}.", left_cols.join(", ")));
        }
        if !right_cols.is_empty() {
            held_by.push(format!("Right of row: {}.", right_cols.join(", ")));
        }
        if !own_tracks.is_empty() {
            held_by.push(format!(
                "Owns tracks allowed over row: {}.",
                own_tracks.join(", ")
            ));
        }
        if !unord_cols.is_empty() {
            let head: Vec<&str> = unord_cols.iter().take(6).map(String::as_str).collect();
            let extra = if unord_cols.len() > 6 {
                format!(" (+{} more)", unord_cols.len() - 6)
            } else {
                String::new()
            };
            left_open.push(format!(
                "No X order against columns: {}{extra}.",
                head.join(", ")
            ));
        }

        out.rows.insert(
            rname.clone(),
            LogicalRow {
                name: rname.clone(),
                frame: fkey,
                kind,
                rail: kind == RowKind::Taps,
                x0: lx0,
                y0: ly0,
                x1: lx1,
                y1: ly1,
                pinned: pinned_rows.contains(rname),
                owned_tracks: own_tracks,
                unordered_cols: unord_cols,
                held_by,
                left_open,
                x_anchors: row_anchors.remove(rname).unwrap_or_default(),
            },
        );
    }

    // Per-node constraint analysis for Vias, Junctions, and TOP/BOTTOM boundaries.
    let mut node_in_col: BTreeSet<&str> = BTreeSet::new();
    for c in &raw_cols {
        for n in &c.nodes {
            node_in_col.insert(n.as_str());
        }
    }
    let mut sym_mate_by_node: BTreeMap<&str, (String, &'static str)> = BTreeMap::new();
    for (a, b, tr) in &sym_node_pairs {
        if a != b {
            sym_mate_by_node
                .entry(a.as_str())
                .or_insert_with(|| (b.clone(), *tr));
            sym_mate_by_node
                .entry(b.as_str())
                .or_insert_with(|| (a.clone(), *tr));
        }
    }

    for (&name, kind) in &node_by_name {
        if matches!(kind, node::Kind::Pin(_)) {
            continue;
        }
        if let node::Kind::Boundary(b) = kind
            && matches!(
                b.side.as_known(),
                Some(boundary::Side::LEFT | boundary::Side::RIGHT)
            )
        {
            continue;
        }
        let place = across.find_ro(name);
        let free_x = !fixed_x.contains_key(&place);
        let tr = on_track.get(&upright.find_ro(name)).cloned();
        let mut held_by = Vec::new();
        let mut left_open = Vec::new();
        let x_bounds = if let Some((_, _, desc, _)) = fixed_x.get(&place) {
            held_by.push(format!("Across: {desc}"));
            None
        } else {
            let xb = analyze_x_bounds(&place);
            if let Some(b) = &xb {
                left_open.push(format!(
                    "Across: free between `{}` ({}) and `{}` ({}).",
                    b.lo.label,
                    b.lo.kind.as_str(),
                    b.hi.label,
                    b.hi.kind.as_str()
                ));
            }
            xb
        };
        let y_bounds = if let Some(tname) = &tr
            && !pin_anchored_track.contains_key(tname)
        {
            let yb = analyze_y_bounds(tname);
            let disp = track_by_name
                .get(tname)
                .map(|&i| raw_tracks[i].display.as_str())
                .unwrap_or(tname.as_str());
            if let Some((rn, _)) = owned_by.get(tname) {
                held_by.push(format!("Up/down: on `{disp}` (may lie over `{rn}`)."));
            } else {
                held_by.push(format!("Up/down: on `{disp}`."));
            }
            left_open.push(format!(
                "Height: between `{}` ({}) and `{}` ({}).",
                yb.hi.label,
                yb.hi.kind.as_str(),
                yb.lo.label,
                yb.lo.kind.as_str()
            ));
            Some(yb)
        } else if let node::Kind::Boundary(b) = kind {
            let side = match b.side.as_known() {
                Some(boundary::Side::TOP) => "top",
                Some(boundary::Side::BOTTOM) => "bottom",
                _ => "cell",
            };
            held_by.push(format!("At the cell's `{side}` edge."));
            None
        } else {
            held_by.push("Up/down: anchored on row/rail/child-pin metal.".to_owned());
            None
        };
        let sym_mate = sym_mate_by_node.get(name).map(|(m, tr)| {
            held_by.push(format!("Image of `{m}` under `{tr}`."));
            (m.clone(), (*tr).to_owned())
        });
        out.node_analysis.insert(
            name.to_owned(),
            NodeAnalysis {
                free_x,
                col_via: node_in_col.contains(name),
                track: tr,
                sym_mate,
                x_bounds,
                y_bounds,
                held_by,
                left_open,
            },
        );
    }

    let mut ex0 = cell_box[0];
    let mut ey0 = cell_box[1];
    let mut ex1 = cell_box[2];
    let mut ey1 = cell_box[3];
    for &(nx, ny) in out.nodes.values() {
        ex0 = ex0.min(nx - 10.0);
        ex1 = ex1.max(nx + 10.0);
        ey0 = ey0.min(ny - 10.0);
        ey1 = ey1.max(ny + 10.0);
    }
    out.extent = [ex0 - 16.0, ey0 - 16.0, ex1 + 16.0, ey1 + 16.0];
    out
}

fn node_kind_name(kind: &node::Kind) -> &str {
    match kind {
        node::Kind::Pin(p) => &p.name,
        node::Kind::Via(v) => &v.name,
        node::Kind::Junction(j) => &j.name,
        node::Kind::Boundary(b) => &b.name,
    }
}

fn pin_contact_kind(
    nodes: &BTreeMap<&str, &node::Kind>,
    contacts: &BTreeMap<String, ContactInfo>,
    name: &str,
) -> Option<contact::Kind> {
    if let Some(node::Kind::Pin(p)) = nodes.get(name) {
        return contacts.get(&p.source).and_then(|c| c.kind);
    }
    None
}

fn pin_row<'a>(
    nodes: &BTreeMap<&str, &node::Kind>,
    contacts: &'a BTreeMap<String, ContactInfo>,
    name: &str,
) -> Option<&'a str> {
    if let Some(node::Kind::Pin(p)) = nodes.get(name) {
        return contacts.get(&p.source).map(|c| c.row.as_str());
    }
    None
}

fn strip_corr_prefix<'a>(name: &'a str, corr_names: &BTreeSet<String>) -> &'a str {
    if let Some((head, rest)) = name.split_once('.')
        && corr_names.contains(head)
    {
        return rest;
    }
    name
}

fn clean_ir_col_name(
    ir_name: &str,
    cnet: &str,
    exp_net: &str,
    corr_names: &BTreeSet<String>,
    net_partner: &BTreeMap<String, String>,
) -> String {
    let mut stem = strip_corr_prefix(ir_name, corr_names).to_owned();
    if let Some((prefix, tail)) = stem.rsplit_once('.')
        && tail.bytes().all(|b| b.is_ascii_digit())
    {
        stem = prefix.to_owned();
    }
    if let Some(stripped) = stem.strip_suffix("_column") {
        stem = stripped.to_owned();
    }
    if !exp_net.is_empty()
        && (stem == exp_net
            || stem.starts_with(&format!("{exp_net}_"))
            || net_partner
                .get(cnet)
                .is_some_and(|p| stem.starts_with(&format!("{p}_"))))
    {
        return exp_net.to_owned();
    }
    if let Some(partner) = net_partner.get(cnet)
        && (stem == *partner
            || stem.starts_with(&format!("{partner}_"))
            || stem.starts_with(&format!("{partner}.")))
    {
        stem = format!("{cnet}{}", &stem[partner.len()..]);
    }
    if let Some(stripped) = stem.strip_suffix("_lower") {
        stem = stripped.to_owned();
    }
    stem = stem.replace("feedback_spine", "fb");
    if !cnet.is_empty() && !stem.starts_with(cnet) {
        stem = format!("{cnet}.{stem}");
    }
    stem
}

fn can_reach_str(edges: &BTreeMap<String, BTreeMap<String, String>>, src: &str, dst: &str) -> bool {
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut todo = vec![src];
    while let Some(cur) = todo.pop() {
        if cur == dst {
            return true;
        }
        if let Some(nbrs) = edges.get(cur) {
            for nxt in nbrs.keys() {
                if seen.insert(nxt.as_str()) {
                    todo.push(nxt.as_str());
                }
            }
        }
    }
    false
}

fn reachable_set(
    edges: &BTreeMap<String, BTreeMap<String, String>>,
    start: &str,
) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut todo = vec![start];
    while let Some(cur) = todo.pop() {
        if let Some(nbrs) = edges.get(cur) {
            for nxt in nbrs.keys() {
                if seen.insert(nxt.clone()) {
                    todo.push(nxt.as_str());
                }
            }
        }
    }
    seen
}

fn reachable_set_bt(edges: &BTreeMap<String, BTreeSet<String>>, start: &str) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut todo = vec![start];
    while let Some(cur) = todo.pop() {
        if let Some(nbrs) = edges.get(cur) {
            for nxt in nbrs {
                if seen.insert(nxt.clone()) {
                    todo.push(nxt.as_str());
                }
            }
        }
    }
    seen
}

fn pack_ir_lanes(
    slot_ents: &[String],
    dag_edges: &BTreeMap<String, BTreeMap<String, String>>,
    reach_y: &BTreeMap<String, BTreeSet<String>>,
    grp_is_wire: &BTreeMap<String, bool>,
    grp_xspan: &BTreeMap<String, (f64, f64)>,
) -> Vec<(bool, Vec<String>)> {
    if slot_ents.is_empty() {
        return Vec::new();
    }
    let s_set: BTreeSet<&str> = slot_ents.iter().map(String::as_str).collect();
    let mut indeg: BTreeMap<&str, usize> = slot_ents.iter().map(|e| (e.as_str(), 0)).collect();
    let mut sub_adj: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for u in slot_ents {
        if let Some(nbrs) = dag_edges.get(u) {
            for v in nbrs.keys() {
                if s_set.contains(v.as_str()) {
                    sub_adj.entry(u.as_str()).or_default().push(v.as_str());
                    *indeg.entry(v.as_str()).or_insert(0) += 1;
                }
            }
        }
    }
    let mut lvl: BTreeMap<&str, usize> = slot_ents.iter().map(|e| (e.as_str(), 0)).collect();
    let mut q: VecDeque<&str> = slot_ents
        .iter()
        .filter(|e| indeg[e.as_str()] == 0)
        .map(String::as_str)
        .collect();
    let mut topo = Vec::new();
    while let Some(u) = q.pop_front() {
        topo.push(u);
        if let Some(nbrs) = sub_adj.get(u) {
            for &v in nbrs {
                let nv = lvl[v].max(lvl[u] + 1);
                lvl.insert(v, nv);
                let d = indeg.get_mut(v).unwrap();
                *d -= 1;
                if *d == 0 {
                    q.push_back(v);
                }
            }
        }
    }
    for e in slot_ents {
        if !topo.contains(&e.as_str()) {
            topo.push(e.as_str());
        }
    }
    topo.sort_by(|&a, &b| {
        let ga = &a[2..];
        let gb = &b[2..];
        lvl[a]
            .cmp(&lvl[b])
            .then_with(|| (!grp_is_wire[ga]).cmp(&(!grp_is_wire[gb])))
            .then_with(|| grp_xspan[ga].0.total_cmp(&grp_xspan[gb].0))
            .then_with(|| a.cmp(b))
    });

    let mut packed: Vec<(bool, usize, Vec<String>)> = Vec::new();
    for e in topo {
        let g = &e[2..];
        let is_w = grp_is_wire[g];
        let elvl = lvl[e];
        let span = grp_xspan[g];
        let mut placed = false;
        for (pw, plvl, members) in &mut packed {
            if *pw != is_w || *plvl != elvl {
                continue;
            }
            let ok = members.iter().all(|m| {
                let ms = grp_xspan[&m[2..]];
                let disjoint = span.1 + 5.0 < ms.0 || ms.1 + 5.0 < span.0;
                disjoint
                    && !reach_y.get(m).is_some_and(|s| s.contains(e))
                    && !reach_y.get(e).is_some_and(|s| s.contains(m))
            });
            if ok {
                members.push(e.to_owned());
                placed = true;
                break;
            }
        }
        if !placed {
            packed.push((is_w, elvl, vec![e.to_owned()]));
        }
    }
    packed.into_iter().map(|(w, _, m)| (w, m)).collect()
}

#[allow(clippy::too_many_arguments)]
fn make_ir_lane_name(
    is_w: bool,
    mems: &[String],
    y_groups: &BTreeMap<String, Vec<String>>,
    h_by_u: &BTreeMap<String, Vec<&graph_rust_proto::ledare::routing::Segment>>,
    node_net: &BTreeMap<String, String>,
    corr_names: &BTreeSet<String>,
    net_partner: &BTreeMap<String, String>,
    used: &mut BTreeSet<String>,
) -> (String, String) {
    if !is_w {
        let raw = strip_corr_prefix(&mems[0][2..], corr_names).replace(".via", "");
        let base = format!("via_{raw}");
        let mut name = base.clone();
        let mut k = 2usize;
        while !used.insert(name.clone()) {
            name = format!("{base}_{k}");
            k += 1;
        }
        return (name.clone(), name);
    }

    let mut wnets: Vec<String> = Vec::new();
    let mut stems: Vec<String> = Vec::new();
    for m in mems {
        for u in &y_groups[&m[2..]] {
            if let Some(usegs) = h_by_u.get(u) {
                for &s in usegs {
                    if let Some(nt) = node_net.get(&s.start).or_else(|| node_net.get(&s.end))
                        && !wnets.contains(nt)
                    {
                        wnets.push(nt.clone());
                    }
                    let mut st = strip_corr_prefix(&s.name, corr_names).to_owned();
                    for suf in [".feed", "_feed", "_wire"] {
                        if let Some(x) = st.strip_suffix(suf) {
                            st = x.to_owned();
                        }
                    }
                    if let Some((head, tail)) = st.rsplit_once('.')
                        && (tail.starts_with("bus") || tail.starts_with("track"))
                    {
                        st = head.strip_suffix(".collect").unwrap_or(head).to_owned();
                    }
                    if !stems.contains(&st) {
                        stems.push(st);
                    }
                }
            }
        }
    }

    let mut disp = if stems.len() == 1 {
        let st = &stems[0];
        if wnets.len() == 2 && net_partner.get(&wnets[0]) == Some(&wnets[1]) {
            let (a, b) = (&wnets[0], &wnets[1]);
            if let Some(rest) = st.strip_prefix(&format!("{a}_")) {
                format!("{a}/{b} · {rest}")
            } else if let Some(rest) = st.strip_prefix(&format!("{b}_")) {
                format!("{b}/{a} · {rest}")
            } else {
                format!("{a}/{b}")
            }
        } else {
            st.replace(".shield.upper", ".sh.up")
                .replace(".shield.lower", ".sh.lo")
        }
    } else if !stems.is_empty() {
        stems
            .iter()
            .take(2)
            .map(|s| s.replace("feedback_", "fb_").replace("outer_", "out_"))
            .collect::<Vec<_>>()
            .join(" / ")
    } else if !wnets.is_empty() {
        wnets.join("/")
    } else {
        "lane".to_owned()
    };

    if disp.chars().count() > 20 {
        let truncated: String = disp.chars().take(19).collect();
        disp = format!("{truncated}…");
    }
    let mut internal = disp.clone();
    let mut k = 2usize;
    while !used.insert(internal.clone()) {
        internal = format!("{disp}#{k}");
        k += 1;
    }
    (internal, disp)
}
