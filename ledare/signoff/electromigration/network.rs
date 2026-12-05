// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A net's resistor network, built from a flat cell's shapes and pins, as
//! network.py's `networks` built it (proposals/done/layout_in_rust.md, step 16g):
//! each piece of its metal on each layer meshed on its own edges and its
//! cuts' (`mesh/`), each face between two cells an edge; each cut, or
//! compact array of cuts, a resistor; the nodes where currents enter, the
//! contacts on diffusion, taps and poly by their region and the cells of a
//! capacitor's plates; the cross-sections; and the points where the current
//! leaves at each pin. The cell crosses as plain data (`Cell`), which
//! network.py reads of a flat cell, and the PDK's rules that the network
//! reads (`Rules`); what the Python raised, the build raises as it did
//! (`Raised`), at the same point. A piece of it, with an exit at 0 V, is
//! factored by sign-off's sparse crate (solve.rs).

use std::collections::{BTreeMap, HashMap, HashSet};

use geometry::Rect;

pub(crate) mod diagonal_groups;
pub mod entering;
pub(crate) mod exact;
pub mod figures;
pub(crate) mod footprint;
pub mod measuring;
pub mod mesh;
pub mod solve;
pub mod worst;

pub use mesh::{
    Axis, LayerSections, MOST_CELLS, MOST_DIAGONAL_FACES, MOST_DIAGONAL_STEPS, MOST_DIAGONALS,
    MOST_NET_CELLS, MOST_ORTHO_STEPS, MOST_QUADTREE_NODES, MOST_RAW_DIAGONALS, MOST_SECTION_FACES,
    MOST_TOTAL_CELLS, MOST_TOTAL_DIAGONAL_STEPS, MOST_TOTAL_RAW_DIAGONALS, Mesh, MeshSize,
    RootAnchorOverride, Span, meshed,
};
use mesh::{
    CellCount, DiagonalBudget, DiagonalLimitKind, DiagonalRefusal, MeshError, MeshMemoryError,
    OrthoBudget, PieceMeshCounts, QUADTREE_COARSE_LOG2, RawMesh,
};

/// The bounds of a mesh's cells (`MESH_SIZE` = unit multiplier of each layer's
/// minimum width, `MESH_ASPECT` = 3.0).
pub const MESH_SIZE: MeshSize = MeshSize::UNIT;
pub const MESH_ASPECT: f64 = 3.0;

/// A cut layer's rule as the network reads it: the layers below it and
/// above it, and the spaces between its cuts, alone and in an array.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutRule {
    pub below: Vec<String>,
    pub above: String,
    pub space_nm: i64,
    pub array_space_nm: i64,
}

/// The PDK's rules that the network reads: the wire layers that it meshes,
/// bottom up, poly among them where poly is meshed; the conductors on which
/// a contact is a node of its own (the crate `tech`'s `NODE_LAYERS`); each cut
/// layer's rule; and each layer's least width, 0 for none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules {
    pub wires: Vec<String>,
    pub node_layers: Vec<String>,
    pub cuts: HashMap<String, CutRule>,
    pub min_width_nm: HashMap<String, i64>,
}

/// A layer's or a net's name, shared by every shape and pin that names it,
/// so that a cell of many shapes holds each name once.
pub type Name = std::sync::Arc<str>;

/// A shape of the flat cell: its layer, rectangle and net, "" for none.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub layer: Name,
    pub rect: Rect,
    pub net: Name,
}

/// A pin of the cell: its net, layer and rectangle.
#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub net: Name,
    pub layer: Name,
    pub rect: Rect,
}

/// Where a capacitor's current enters one of its plates, or a device's its
/// poly (shapes.py's `Face`): its region's key, the plate's shape by its
/// index, its layer, and where the current enters.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub key: i64,
    pub plate: usize,
    pub layer: Name,
    pub rect: Rect,
}

/// The flat cell as the network reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub shapes: Vec<Shape>,
    pub pins: Vec<Pin>,
    pub faces: Vec<Face>,
}

/// An amount of a node's share of what enters a region: a contact's cuts,
/// an int, or a plate's area under a cell, an int or a float as the
/// Python's was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Amount {
    Int(i128),
    Float(f64),
}

/// A cut or compact array of cuts: its layer, the conductor below it and,
/// on diffusion or a tap, its implant, where its middle is, and its cuts'
/// shapes, by their indices, of which the caller reads which placed cell
/// draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    pub layer: String,
    pub below: String,
    pub implant: String,
    pub x_nm: f64,
    pub y_nm: f64,
    pub shapes: Vec<usize>,
}

/// A cross-section of a layer's metal: along a grid line or diagonally
/// between two opposing concave corners.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub layer: String,
    pub(crate) span: Span,
    pub(crate) exact_at: Option<mesh::ExactWorldCoord>,
}

impl Section {
    /// Constructs a cross-section with no piece-local exact coordinate override.
    pub fn new(layer: impl Into<String>, span: Span) -> Self {
        Self {
            layer: layer.into(),
            span,
            exact_at: None,
        }
    }

    /// Returns this cross-section's geometric span.
    pub fn span(&self) -> Span {
        self.span
    }

    /// Replaces this cross-section's span and clears any cached exact
    /// longitudinal coordinate so `middle()`, `crosses()`, and wire grouping
    /// remain synchronized.
    pub fn set_span(&mut self, span: Span) {
        self.span = span;
        self.exact_at = None;
    }

    /// The length of the cross-section in nm.
    pub fn length(&self) -> f64 {
        self.span.length()
    }

    /// The midpoint of the cross-section in nm.
    pub fn middle(&self) -> (f64, f64) {
        self.span.middle()
    }
}

/// Where current leaves a net: the nodes held at 0 V, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Exit {
    pub nodes: Vec<i64>,
    pub name: String,
}

/// Length-weighted linear-interpolated potential averages on the fixed low and
/// high exterior boundaries of a diagonal cross-section's overlap box, for
/// mesh-refinement-invariant voltage drop measurement across diagonal poly runs.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionEnds {
    pub section: usize,
    pub low: Vec<(i64, f64)>,
    pub high: Vec<(i64, f64)>,
}

/// A net's resistor network, as network.py's `Network` holds it: its edges
/// from `a` to `b`, the cuts first; each face's layer and geometry; the
/// cross-sections and the signed faces of each (`rows`, `columns`, `signs`);
/// optional physical boundary averages for diagonal cross-sections
/// (`section_ends`); the wire layers' shapes, by their indices; each pin's
/// exits; and the contacts of each region, in the order first found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Network {
    pub net: String,
    pub nodes: usize,
    pub a: Vec<i64>,
    pub b: Vec<i64>,
    pub cuts: Vec<Cut>,
    pub layers: Vec<String>,
    pub face_layer: Vec<i64>,
    pub face_factor: Vec<f64>,
    pub sections: Vec<Section>,
    pub rows: Vec<i64>,
    pub columns: Vec<i64>,
    pub signs: Vec<i8>,
    pub section_ends: Vec<SectionEnds>,
    pub shapes: Vec<(String, Vec<usize>)>,
    pub pins: Vec<[Exit; 3]>,
    pub contacts: Vec<(i64, Vec<(i64, Amount)>)>,
}

impl Network {
    /// The sign (+1 or -1) of the `k`th entry in `(rows, columns)`, defaulting
    /// to +1 where `signs` is left empty in hand-built test networks.
    pub fn sign(&self, k: usize) -> i8 {
        self.signs.get(k).copied().unwrap_or(1)
    }
}

/// What the Python raised, with its words: network.py's
/// `ElectromigrationError`, an `AssertionError`, or what Python's own
/// arithmetic and indexing raised where coordinates past 2^53 nm round
/// a mesh's lines together: an `OverflowError`, a `ValueError`, an
/// `IndexError` or a `ZeroDivisionError`. A `MemoryError` is the crate's
/// own: a count past its bounds, where the Python would have counted on
/// until memory ran out, refused before anything is allocated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Raised {
    Electromigration(String),
    Assertion(String),
    Overflow(String),
    Value(String),
    Index(String),
    ZeroDivision(String),
    Memory(String),
    /// A KeyError of an int key, as a Python dict's lookup raised it.
    Key(i64),
}

/// The words of the OverflowError that the Python's `Rect` raised for an
/// edge past 64 bits (ledare/layout/core_extension.rs).
pub(crate) const PAST_64_BITS: &str =
    "a coordinate past the 64 bits that a Rect or a Transform holds";

/// The size of the squares that the index sorts shapes into, in nm
/// (the old indexing.py's `_BUCKET`).
const BUCKET: i64 = 2000;

/// The most entries of an `Index`, a rectangle's in each square that it
/// overlaps: some 40 times a large block's.
pub const MOST_ENTRIES: usize = 1 << 24;

/// Enriches a `Raised::Memory` error from an `Index::add` call with caller
/// context (`net`, `layer`, shape/cut counts) without allocating on success.
pub(crate) fn map_index_error(context: impl FnOnce() -> String, err: Raised) -> Raised {
    match err {
        Raised::Memory(msg) => Raised::Memory(format!("{}: {msg}", context())),
        other => other,
    }
}

/// the old indexing.py's `Index`: indices by the squares of a grid that their
/// rectangles overlap.
#[derive(Default)]
pub(crate) struct Index {
    buckets: HashMap<(i64, i64), Vec<usize>>,
    entries: usize,
}

/// The squares that `rect` overlaps, columns then rows.
fn squares(rect: &Rect) -> ((i64, i64), (i64, i64)) {
    (
        (rect.x0.div_euclid(BUCKET), rect.x1.div_euclid(BUCKET)),
        (rect.y0.div_euclid(BUCKET), rect.y1.div_euclid(BUCKET)),
    )
}

/// How many squares `rect` overlaps.
fn count(rect: &Rect) -> i128 {
    let ((x0, x1), (y0, y1)) = squares(rect);
    (i128::from(x1) - i128::from(x0) + 1) * (i128::from(y1) - i128::from(y0) + 1)
}

impl Index {
    /// Adds `index` to each square that `rect` overlaps. Raises a
    /// MemoryError where that would make more than `MOST_ENTRIES` entries,
    /// before it adds any, where the old indexing.py would have added them until
    /// memory ran out.
    pub(crate) fn add(&mut self, index: usize, rect: &Rect) -> Result<(), Raised> {
        let needed = count(rect);
        if needed > (MOST_ENTRIES - self.entries) as i128 {
            let total = self.entries as i128 + needed;
            return Err(Raised::Memory(format!(
                "rectangle {rect} spans {needed} index squares ({total} entries, \
                 more than {MOST_ENTRIES} entries)"
            )));
        }
        let ((x0, x1), (y0, y1)) = squares(rect);
        for i in x0..=x1 {
            for j in y0..=y1 {
                self.buckets.entry((i, j)).or_default().push(index);
                self.entries += 1;
            }
        }
        Ok(())
    }

    /// The indices that share a square with `rect`, sorted: of each of its
    /// squares, or, where it overlaps more squares than the index holds,
    /// of each square held within it, the same.
    pub(crate) fn near(&self, rect: &Rect) -> Vec<usize> {
        let ((x0, x1), (y0, y1)) = squares(rect);
        let mut found: Vec<usize> = if count(rect) > self.buckets.len() as i128 {
            (self.buckets.iter())
                .filter(|((i, j), _)| (x0..=x1).contains(i) && (y0..=y1).contains(j))
                .flat_map(|(_, ks)| ks.iter().copied())
                .collect()
        } else {
            (x0..=x1)
                .flat_map(|i| (y0..=y1).map(move |j| (i, j)))
                .filter_map(|square| self.buckets.get(&square))
                .flatten()
                .copied()
                .collect()
        };
        found.sort_unstable();
        found.dedup();
        found
    }
}

/// the old indexing.py's `Sets`: disjoint sets, each represented by its least
/// member.
#[derive(Default)]
pub(crate) struct Sets {
    parent: Vec<usize>,
}

impl Sets {
    pub(crate) fn add(&mut self) -> usize {
        self.parent.push(self.parent.len());
        self.parent.len() - 1
    }

    pub(crate) fn find(&mut self, mut i: usize) -> usize {
        let mut root = i;
        while self.parent[root] != root {
            root = self.parent[root];
        }
        while self.parent[i] != root {
            let next = self.parent[i];
            self.parent[i] = root;
            i = next;
        }
        root
    }

    pub(crate) fn union(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.parent[a.max(b)] = a.min(b);
        }
    }
}

/// shapes.py's `regions`: each diffusion, tap and poly shape with a net, by
/// its index, to its region, the first index of the touching shapes of its
/// net, diffusion and taps together, poly apart (geometry.py's
/// `regions_by`).
pub fn regions(shapes: &[Shape]) -> HashMap<usize, usize> {
    let kind = |layer: &str| match layer {
        "diff" | "tap" => Some("active"),
        "poly" => Some("poly"),
        _ => None,
    };
    let mut keys: Vec<(&str, &str)> = Vec::new();
    let mut by: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
    for (i, s) in shapes.iter().enumerate() {
        if let Some(kind) = kind(&s.layer)
            && !s.net.is_empty()
        {
            let key = (kind, &*s.net);
            if !by.contains_key(&key) {
                keys.push(key);
            }
            by.entry(key).or_default().push(i);
        }
    }
    let mut found = HashMap::new();
    for key in keys {
        let members = &by[&key];
        let rects: Vec<Rect> = members.iter().map(|&i| shapes[i].rect).collect();
        for group in geometry::regions(&rects) {
            for &k in &group {
                found.insert(members[k], members[group[0]]);
            }
        }
    }
    found
}

/// The Python's `f"{value:.{digits}g}"`.
fn general(value: f64, digits: usize) -> String {
    python_format::format_general(value, digits)
}

/// Why `each_network` stopped: the build raised, or the sink did.
#[derive(Debug, PartialEq)]
pub enum Stopped<E> {
    Raised(Raised),
    Sink(E),
}

impl<E> From<Raised> for Stopped<E> {
    fn from(raised: Raised) -> Self {
        Stopped::Raised(raised)
    }
}

/// Cell and diagonal budgets enforced across one cell's nets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetworkBudgets {
    /// Whether nets are streamed one at a time (`true`) or retained
    /// simultaneously (`false`, for collecting APIs `networks` and
    /// `networks_without_sections`).
    pub streaming: bool,
    /// Maximum cells in any single net (equals `total_cells` when collecting).
    pub net_cells: usize,
    /// Maximum cells across all nets of the cell.
    pub total_cells: usize,
    /// Maximum raw diagonal candidates in any single net.
    pub net_raw_diagonals: usize,
    /// Maximum raw diagonal candidates across all nets of the cell.
    pub total_raw_diagonals: usize,
    /// Maximum finalized diagonal cross-sections (per net when streaming,
    /// across the cell when collecting).
    pub diagonals: usize,
    /// Maximum stored diagonal face and boundary-end entries (per net when
    /// streaming, across the cell when collecting).
    pub diagonal_faces: usize,
    /// Maximum diagonal geometry/finalization steps in any single net.
    pub net_diagonal_steps: usize,
    /// Maximum diagonal geometry/finalization steps across all nets of the cell.
    pub total_diagonal_steps: usize,
}

impl NetworkBudgets {
    /// Cumulative caps for collecting APIs (`networks`,
    /// `networks_without_sections`) that hold every net resident simultaneously.
    pub const fn collecting() -> Self {
        Self {
            streaming: false,
            net_cells: MOST_CELLS,
            total_cells: MOST_CELLS,
            net_raw_diagonals: MOST_RAW_DIAGONALS,
            total_raw_diagonals: MOST_RAW_DIAGONALS,
            diagonals: MOST_DIAGONALS,
            diagonal_faces: MOST_DIAGONAL_FACES,
            net_diagonal_steps: MOST_DIAGONAL_STEPS,
            total_diagonal_steps: MOST_DIAGONAL_STEPS,
        }
    }

    /// Separated per-net storage caps and cumulative cell-wide work guards for
    /// streaming callers (`each_network`, `each_network_with_sections`).
    pub const fn streaming() -> Self {
        Self {
            streaming: true,
            net_cells: MOST_NET_CELLS,
            total_cells: MOST_TOTAL_CELLS,
            net_raw_diagonals: MOST_RAW_DIAGONALS,
            total_raw_diagonals: MOST_TOTAL_RAW_DIAGONALS,
            diagonals: MOST_DIAGONALS,
            diagonal_faces: MOST_DIAGONAL_FACES,
            net_diagonal_steps: MOST_DIAGONAL_STEPS,
            total_diagonal_steps: MOST_TOTAL_DIAGONAL_STEPS,
        }
    }
}

const TOP_CONTRIBUTORS: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
struct TopContributor {
    net: String,
    layer: String,
    cells: usize,
}

impl TopContributor {
    fn cmp_rank(
        a_cells: usize,
        a_net: &str,
        a_layer: &str,
        b_cells: usize,
        b_net: &str,
        b_layer: &str,
    ) -> std::cmp::Ordering {
        b_cells
            .cmp(&a_cells)
            .then_with(|| a_net.cmp(b_net))
            .then_with(|| a_layer.cmp(b_layer))
    }
}

/// Cumulative cell-wide usage tracker across a cell's nets.
///
/// Retains only the top [`TOP_CONTRIBUTORS`] completed `(net, layer)` entries
/// so diagnostic memory stays O(1) even across millions of streamed nets.
struct CellBudgets {
    config: NetworkBudgets,
    total_cells_used: usize,
    top_completed: Vec<TopContributor>,
    total_raw_diagonals_used: usize,
    total_steps_used: usize,
    total_diagonals_used: usize,
    total_faces_used: usize,
}

impl CellBudgets {
    fn new(config: NetworkBudgets) -> Self {
        Self {
            config,
            total_cells_used: 0,
            top_completed: Vec::with_capacity(TOP_CONTRIBUTORS + 1),
            total_raw_diagonals_used: 0,
            total_steps_used: 0,
            total_diagonals_used: 0,
            total_faces_used: 0,
        }
    }

    #[cfg(test)]
    fn from_remaining(cells_left: usize, diag: DiagonalBudget) -> Self {
        let mut config = NetworkBudgets::collecting();
        config.net_cells = config.net_cells.max(cells_left);
        config.total_cells = config.total_cells.max(cells_left);
        config.net_raw_diagonals = config.net_raw_diagonals.max(diag.raw_diagonals_left);
        config.total_raw_diagonals = config.total_raw_diagonals.max(diag.raw_diagonals_left);
        config.diagonals = config.diagonals.max(diag.diagonals_left);
        config.diagonal_faces = config.diagonal_faces.max(diag.faces_left);
        config.net_diagonal_steps = config.net_diagonal_steps.max(diag.steps_left);
        config.total_diagonal_steps = config.total_diagonal_steps.max(diag.steps_left);
        Self {
            total_cells_used: config.total_cells - cells_left,
            top_completed: Vec::with_capacity(TOP_CONTRIBUTORS + 1),
            total_raw_diagonals_used: config.total_raw_diagonals - diag.raw_diagonals_left,
            total_steps_used: config.total_diagonal_steps - diag.steps_left,
            total_diagonals_used: config.diagonals - diag.diagonals_left,
            total_faces_used: config.diagonal_faces - diag.faces_left,
            config,
        }
    }

    fn record_completed(&mut self, net: &str, layer: &str, cells: usize) {
        if cells == 0 {
            return;
        }
        if self.top_completed.len() == TOP_CONTRIBUTORS {
            let last = &self.top_completed[TOP_CONTRIBUTORS - 1];
            if TopContributor::cmp_rank(cells, net, layer, last.cells, &last.net, &last.layer)
                != std::cmp::Ordering::Less
            {
                return;
            }
        }
        self.top_completed.push(TopContributor {
            net: net.to_string(),
            layer: layer.to_string(),
            cells,
        });
        self.top_completed.sort_by(|a, b| {
            TopContributor::cmp_rank(a.cells, &a.net, &a.layer, b.cells, &b.net, &b.layer)
        });
        self.top_completed.truncate(TOP_CONTRIBUTORS);
    }

    fn start_net<'cell, 'src>(&'cell mut self, net: &'src str) -> NetBudget<'cell, 'src> {
        let total_raw_left = self.config.total_raw_diagonals - self.total_raw_diagonals_used;
        let total_steps_left = self.config.total_diagonal_steps - self.total_steps_used;
        let (raw_start, diagonals_start, faces_start, steps_start) = if self.config.streaming {
            (
                self.config.net_raw_diagonals.min(total_raw_left),
                self.config.diagonals,
                self.config.diagonal_faces,
                self.config.net_diagonal_steps.min(total_steps_left),
            )
        } else {
            (
                total_raw_left,
                self.config.diagonals - self.total_diagonals_used,
                self.config.diagonal_faces - self.total_faces_used,
                total_steps_left,
            )
        };
        NetBudget {
            cell: self,
            net,
            net_cells_used: 0,
            active_layer: None,
            top_net_layers: Vec::with_capacity(TOP_CONTRIBUTORS + 1),
            raw_start,
            diagonals_start,
            faces_start,
            steps_start,
            diag: DiagonalBudget::with_limits(raw_start, diagonals_start, faces_start, steps_start),
            ortho: OrthoBudget::default(),
        }
    }
}

#[derive(Clone, Copy)]
enum RefusalScope {
    Piece(Rect),
    Layer { bound: Option<Rect>, pieces: usize },
}

impl RefusalScope {
    fn format_loc(
        self,
        shapes: usize,
        cuts: Option<usize>,
        mesh: Option<PieceMeshCounts>,
    ) -> String {
        let cuts_desc = match cuts {
            Some(c) => format!("{c} cuts"),
            None => "cut count unavailable".to_string(),
        };
        let counts = mesh
            .map(|m| format!("; {}", m.format()))
            .unwrap_or_default();
        match self {
            Self::Piece(b) => format!("on piece {b} ({shapes} shapes, {cuts_desc}{counts})"),
            Self::Layer {
                bound: Some(b),
                pieces: 1,
            } => format!("on layer (1 piece {b}; {shapes} shapes, {cuts_desc}{counts})"),
            Self::Layer {
                bound: Some(b),
                pieces,
            } => format!("on layer ({pieces} pieces in {b}; {shapes} shapes, {cuts_desc}{counts})"),
            Self::Layer {
                bound: None,
                pieces,
            } => format!("on layer ({pieces} pieces; {shapes} shapes, {cuts_desc}{counts})"),
        }
    }
}

/// Active cell and diagonal budget state for the single net currently being
/// meshed and built.
struct NetBudget<'cell, 'src> {
    cell: &'cell mut CellBudgets,
    net: &'src str,
    net_cells_used: usize,
    active_layer: Option<(&'src str, usize)>,
    top_net_layers: Vec<(&'src str, usize)>,
    raw_start: usize,
    diagonals_start: usize,
    faces_start: usize,
    steps_start: usize,
    diag: DiagonalBudget,
    ortho: OrthoBudget,
}

impl<'src> NetBudget<'_, 'src> {
    fn most_cells(&self) -> usize {
        let total_left = self.cell.config.total_cells - self.cell.total_cells_used;
        let net_left = if self.cell.config.streaming {
            self.cell.config.net_cells - self.net_cells_used
        } else {
            total_left
        };
        net_left.min(total_left)
    }

    fn flush_active_layer(&mut self) {
        let Some((layer, cells)) = self.active_layer.take() else {
            return;
        };
        if cells == 0 {
            return;
        }
        self.top_net_layers.push((layer, cells));
        self.top_net_layers
            .sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        self.top_net_layers.truncate(TOP_CONTRIBUTORS);
    }

    fn record_piece_cells(&mut self, layer: &'src str, count: usize) {
        self.net_cells_used += count;
        self.cell.total_cells_used += count;
        match self.active_layer {
            Some((active, ref mut total)) if active == layer => {
                *total += count;
            }
            _ => {
                self.flush_active_layer();
                debug_assert!(self.top_net_layers.iter().all(|(l, _)| *l != layer));
                self.active_layer = Some((layer, count));
            }
        }
    }

    fn finish(mut self) {
        self.flush_active_layer();
        for (layer, cells) in self.top_net_layers {
            self.cell.record_completed(self.net, layer, cells);
        }
        let raw_spent = self.raw_start - self.diag.raw_diagonals_left;
        let steps_spent = self.steps_start - self.diag.steps_left;
        self.cell.total_raw_diagonals_used += raw_spent;
        self.cell.total_steps_used += steps_spent;
        if !self.cell.config.streaming {
            self.cell.total_diagonals_used += self.diagonals_start - self.diag.diagonals_left;
            self.cell.total_faces_used += self.faces_start - self.diag.faces_left;
        }
    }

    /// Formats the top 3 `(net, layer)` contributors by cell count
    /// (descending cell count, then `(net, layer)` ascending tie-break),
    /// combining the bounded completed-net top-3, the current net's top-3
    /// completed layers, and the offending piece's counted cells in O(1) memory.
    fn top_contributors(
        &self,
        offending_net: &str,
        offending_layer: &str,
        counted: CellCount,
    ) -> String {
        struct Entry<'a> {
            net: &'a str,
            layer: &'a str,
            cells: u128,
            partial: bool,
            overflow: bool,
        }
        let mut entries: Vec<Entry<'_>> = Vec::with_capacity(TOP_CONTRIBUTORS * 2 + 2);
        for c in &self.cell.top_completed {
            if c.cells > 0 {
                entries.push(Entry {
                    net: &c.net,
                    layer: &c.layer,
                    cells: c.cells as u128,
                    partial: false,
                    overflow: false,
                });
            }
        }
        for &(layer, cells) in &self.top_net_layers {
            if cells > 0 {
                entries.push(Entry {
                    net: self.net,
                    layer,
                    cells: cells as u128,
                    partial: false,
                    overflow: false,
                });
            }
        }
        let mut existing = 0u128;
        if let Some((layer, cells)) = self.active_layer {
            if self.net == offending_net && layer == offending_layer {
                existing = cells as u128;
            } else if cells > 0 {
                entries.push(Entry {
                    net: self.net,
                    layer,
                    cells: cells as u128,
                    partial: false,
                    overflow: false,
                });
            }
        }
        if let Some(piece_cells) = counted.to_u128_bounded() {
            entries.push(Entry {
                net: offending_net,
                layer: offending_layer,
                cells: existing.saturating_add(piece_cells),
                partial: true,
                overflow: false,
            });
        } else {
            entries.push(Entry {
                net: offending_net,
                layer: offending_layer,
                cells: u128::MAX,
                partial: true,
                overflow: true,
            });
        }
        entries.sort_by(|a, b| {
            b.overflow
                .cmp(&a.overflow)
                .then_with(|| b.cells.cmp(&a.cells))
                .then_with(|| a.net.cmp(b.net))
                .then_with(|| a.layer.cmp(b.layer))
        });
        entries
            .into_iter()
            .take(TOP_CONTRIBUTORS)
            .map(|e| {
                if e.overflow {
                    format!("({}, {}): overflow cells", e.net, e.layer)
                } else if e.partial {
                    format!("({}, {}): >={} cells", e.net, e.layer, e.cells)
                } else {
                    format!("({}, {}): {} cells", e.net, e.layer, e.cells)
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    #[allow(clippy::too_many_arguments)]
    fn format_cells_refusal(
        &self,
        net: &str,
        layer: &str,
        bound: Rect,
        shapes: usize,
        cuts: usize,
        enforced_most: usize,
        counted: CellCount,
        leaves: usize,
    ) -> String {
        let config = self.cell.config;
        let total_used = self.cell.total_cells_used;
        let total_left = config.total_cells - total_used;
        let leaf_detail = if leaves > 0 {
            format!("across {leaves} leaves")
        } else {
            "pre-allocation strip bound".to_string()
        };
        let piece_desc = format!(
            "on piece {bound} ({shapes} shapes, {cuts} cuts; at least {} cells {leaf_detail})",
            counted.format(),
        );
        if enforced_most < self.most_cells() {
            return format!(
                "net {net}, layer {layer}: per-piece mesh limit of {enforced_most} cells \
                 exceeded {piece_desc}"
            );
        }
        let total_needed = counted.add_usize(total_used).format();
        if !config.streaming {
            if !counted.exceeds_usize(total_left) {
                return format!(
                    "net {net}, layer {layer}: per-piece mesh limit of {enforced_most} cells \
                     exceeded {piece_desc}"
                );
            }
            let top = self.top_contributors(net, layer, counted);
            return format!(
                "net {net}, layer {layer}: the meshes of a cell's nets exceed {} cells \
                 (at least {total_needed} total cells across cell, {total_used} already allocated) \
                 {piece_desc}; top (net, layer) contributors: {top}",
                config.total_cells,
            );
        }
        let net_used = self.net_cells_used;
        let net_left = config.net_cells - net_used;
        let net_needed = counted.add_usize(net_used).format();
        let exceeded_net = counted.exceeds_usize(net_left);
        let exceeded_total = counted.exceeds_usize(total_left);
        match (exceeded_net, exceeded_total) {
            (true, false) => format!(
                "net {net}, layer {layer}: per-net mesh limit of {} cells exceeded \
                 (at least {net_needed} cells in net, {net_used} already allocated) {piece_desc}",
                config.net_cells,
            ),
            (false, true) => {
                let top = self.top_contributors(net, layer, counted);
                format!(
                    "net {net}, layer {layer}: cumulative cell-wide mesh limit of {} cells \
                     exceeded (at least {total_needed} total cells across cell, {total_used} \
                     already allocated; {net_used} in net) {piece_desc}; top (net, layer) \
                     contributors: {top}",
                    config.total_cells,
                )
            }
            (true, true) => {
                let top = self.top_contributors(net, layer, counted);
                format!(
                    "net {net}, layer {layer}: per-net mesh limit of {} cells (at least \
                     {net_needed} in net, {net_used} already allocated) and cumulative cell-wide \
                     limit of {} cells (at least {total_needed} across cell, {total_used} \
                     already allocated) exceeded {piece_desc}; top (net, layer) contributors: {top}",
                    config.net_cells, config.total_cells,
                )
            }
            (false, false) => format!(
                "net {net}, layer {layer}: per-piece mesh limit of {enforced_most} cells \
                 exceeded {piece_desc}"
            ),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn format_diagonal_refusal(
        &self,
        net: &str,
        layer: &str,
        scope: RefusalScope,
        shapes: usize,
        cuts: Option<usize>,
        mesh: Option<PieceMeshCounts>,
        refusal: DiagonalRefusal,
    ) -> String {
        let config = self.cell.config;
        let loc = scope.format_loc(shapes, cuts, mesh);
        match refusal.kind {
            DiagonalLimitKind::Steps => {
                let net_spent = self.steps_start - self.diag.steps_left;
                let net_needed = net_spent.saturating_add(refusal.needed);
                let cell_needed = self.cell.total_steps_used.saturating_add(net_needed);
                if !config.streaming {
                    format!(
                        "net {net}, layer {layer}: cumulative diagonal limit of {} steps \
                         exceeded (at least {cell_needed} steps across cell, {net_needed} in net) \
                         {loc}",
                        config.total_diagonal_steps,
                    )
                } else {
                    let exceeded_net = net_needed > config.net_diagonal_steps;
                    let exceeded_total = cell_needed > config.total_diagonal_steps;
                    match (exceeded_net, exceeded_total) {
                        (true, false) => format!(
                            "net {net}, layer {layer}: per-net diagonal limit of {} steps \
                             exceeded (at least {net_needed} steps in net) {loc}",
                            config.net_diagonal_steps,
                        ),
                        (false, true) => format!(
                            "net {net}, layer {layer}: cumulative cell-wide diagonal limit of {} \
                             steps exceeded (at least {cell_needed} steps across cell, \
                             {net_needed} in net) {loc}",
                            config.total_diagonal_steps,
                        ),
                        _ => format!(
                            "net {net}, layer {layer}: per-net ({}) and cumulative cell-wide ({}) \
                             diagonal step limits exceeded (at least {net_needed} steps in net, \
                             {cell_needed} across cell) {loc}",
                            config.net_diagonal_steps, config.total_diagonal_steps,
                        ),
                    }
                }
            }
            DiagonalLimitKind::RawDiagonals => {
                let net_spent = self.raw_start - self.diag.raw_diagonals_left;
                let net_needed = net_spent.saturating_add(refusal.needed);
                let cell_needed = self
                    .cell
                    .total_raw_diagonals_used
                    .saturating_add(net_needed);
                if !config.streaming {
                    format!(
                        "net {net}, layer {layer}: cumulative limit of {} diagonal cross-section \
                         candidates exceeded (at least {cell_needed} candidates across cell, \
                         {net_needed} in net) {loc}",
                        config.total_raw_diagonals,
                    )
                } else {
                    let exceeded_net = net_needed > config.net_raw_diagonals;
                    let exceeded_total = cell_needed > config.total_raw_diagonals;
                    match (exceeded_net, exceeded_total) {
                        (true, false) => format!(
                            "net {net}, layer {layer}: per-net limit of {} diagonal cross-section \
                             candidates exceeded (at least {net_needed} candidates in net) {loc}",
                            config.net_raw_diagonals,
                        ),
                        (false, true) => format!(
                            "net {net}, layer {layer}: cumulative cell-wide limit of {} diagonal \
                             cross-section candidates exceeded (at least {cell_needed} candidates \
                             across cell, {net_needed} in net) {loc}",
                            config.total_raw_diagonals,
                        ),
                        _ => format!(
                            "net {net}, layer {layer}: per-net ({}) and cumulative cell-wide ({}) \
                             diagonal cross-section candidates limits exceeded (at least \
                             {net_needed} in net, {cell_needed} across cell) {loc}",
                            config.net_raw_diagonals, config.total_raw_diagonals,
                        ),
                    }
                }
            }
            DiagonalLimitKind::Diagonals => {
                let net_spent = self.diagonals_start - self.diag.diagonals_left;
                let net_needed = net_spent.saturating_add(refusal.needed);
                if !config.streaming {
                    let cell_needed = self.cell.total_diagonals_used.saturating_add(net_needed);
                    format!(
                        "net {net}, layer {layer}: cumulative limit of {} diagonal cross-sections \
                         exceeded (at least {cell_needed} diagonal cross-sections across cell, \
                         {net_needed} in net) {loc}",
                        config.diagonals,
                    )
                } else {
                    format!(
                        "net {net}, layer {layer}: per-net limit of {} diagonal cross-sections \
                         exceeded (at least {net_needed} diagonal cross-sections in net) {loc}",
                        config.diagonals,
                    )
                }
            }
            DiagonalLimitKind::Faces => {
                let net_spent = self.faces_start - self.diag.faces_left;
                let net_needed = net_spent.saturating_add(refusal.needed);
                if !config.streaming {
                    let cell_needed = self.cell.total_faces_used.saturating_add(net_needed);
                    format!(
                        "net {net}, layer {layer}: cumulative limit of {} diagonal cross-section \
                         face entries exceeded (at least {cell_needed} face entries across cell, \
                         {net_needed} in net) {loc}",
                        config.diagonal_faces,
                    )
                } else {
                    format!(
                        "net {net}, layer {layer}: per-net limit of {} diagonal cross-section \
                         face entries exceeded (at least {net_needed} face entries in net) {loc}",
                        config.diagonal_faces,
                    )
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn map_diagonal_error(
        &mut self,
        net: &str,
        layer: &str,
        scope: RefusalScope,
        shapes: usize,
        cuts: Option<usize>,
        mesh: Option<PieceMeshCounts>,
        err: Raised,
    ) -> Raised {
        match err {
            Raised::Memory(msg) => {
                if let Some(refusal) = self.diag.exceeded.take() {
                    Raised::Memory(
                        self.format_diagonal_refusal(
                            net, layer, scope, shapes, cuts, mesh, refusal,
                        ),
                    )
                } else {
                    let loc = scope.format_loc(shapes, cuts, mesh);
                    Raised::Memory(format!("net {net}, layer {layer}: {msg} {loc}"))
                }
            }
            other => other,
        }
    }
}

/// Each net's network, by net, sorted, of the flat cell `cell`, its metal
/// meshed within the bounds `size` and `aspect`, its faces where a
/// capacitor's or a device's current enters; given `nets`, only theirs
/// (network.py's `networks`). Raises as the Python did.
pub fn networks(
    cell: &Cell,
    rules: &Rules,
    size: MeshSize,
    aspect: f64,
    nets: Option<&HashSet<String>>,
) -> Result<Vec<Network>, Raised> {
    let mut found = Vec::new();
    let sink = |network| {
        found.push(network);
        Ok::<(), std::convert::Infallible>(())
    };
    each_network_with_budgets(
        cell,
        rules,
        size,
        aspect,
        nets,
        LayerSections::CurrentDensity(1.0),
        None,
        NetworkBudgets::collecting(),
        sink,
    )
    .map_err(|stopped| match stopped {
        Stopped::Raised(raised) => raised,
        Stopped::Sink(never) => match never {},
    })?;
    Ok(found)
}

/// As [`networks`], skipping electromigration cross-sections (`sections`,
/// `rows`, `columns`, `signs`, and `section_ends` are left empty) for callers
/// such as matching's `same_wiring` that only need the resistor graph,
/// contacts, and pins. All other fields are bit-for-bit identical to
/// [`networks`].
pub fn networks_without_sections(
    cell: &Cell,
    rules: &Rules,
    size: MeshSize,
    aspect: f64,
    nets: Option<&HashSet<String>>,
) -> Result<Vec<Network>, Raised> {
    networks_without_sections_with_anchor(cell, rules, size, aspect, nets, None)
}

/// As [`networks_without_sections`], optionally overriding the piece-local
/// quadtree root anchor for discretization anchor-shift measurements.
pub fn networks_without_sections_with_anchor(
    cell: &Cell,
    rules: &Rules,
    size: MeshSize,
    aspect: f64,
    nets: Option<&HashSet<String>>,
    anchor: Option<RootAnchorOverride>,
) -> Result<Vec<Network>, Raised> {
    let mut found = Vec::new();
    let sink = |network| {
        found.push(network);
        Ok::<(), std::convert::Infallible>(())
    };
    each_network_with_budgets_and_anchor(
        cell,
        rules,
        size,
        aspect,
        nets,
        LayerSections::None,
        None,
        NetworkBudgets::collecting(),
        anchor,
        MOST_ENTRIES,
        sink,
    )
    .map_err(|stopped| match stopped {
        Stopped::Raised(raised) => raised,
        Stopped::Sink(never) => match never {},
    })?;
    Ok(found)
}

/// `networks`, each network given to `sink` as soon as it is built, so
/// that a caller that converts it needn't hold every net's at once; it
/// stops at the first that the build raises or `sink` refuses.
pub fn each_network<E>(
    cell: &Cell,
    rules: &Rules,
    size: MeshSize,
    aspect: f64,
    nets: Option<&HashSet<String>>,
    sink: impl FnMut(Network) -> Result<(), E>,
) -> Result<(), Stopped<E>> {
    each_network_with_sections(
        cell,
        rules,
        size,
        aspect,
        nets,
        LayerSections::CurrentDensity(1.0),
        None,
        sink,
    )
}

/// `each_network` with per-layer cross-section policies (`default_sections`
/// overridden by `overrides` per wire layer): e.g. switching electromigration
/// inflates multi-section cutsets per wire layer, while poly checks restrict
/// cross-sections to `poly` with `LayerSections::KeepAllDiagonals` so metal
/// layers stay resistor-graph-only and `narrow_poly` retains every poly
/// diagonal boundary potential sample.
#[allow(clippy::too_many_arguments)]
pub fn each_network_with_sections<E>(
    cell: &Cell,
    rules: &Rules,
    size: MeshSize,
    aspect: f64,
    nets: Option<&HashSet<String>>,
    default_sections: LayerSections,
    overrides: Option<&HashMap<String, LayerSections>>,
    sink: impl FnMut(Network) -> Result<(), E>,
) -> Result<(), Stopped<E>> {
    each_network_with_budgets(
        cell,
        rules,
        size,
        aspect,
        nets,
        default_sections,
        overrides,
        NetworkBudgets::streaming(),
        sink,
    )
}

/// As [`each_network_with_sections`], with explicit cell and diagonal budgets
/// (collecting vs. streaming, or tight test bounds).
#[allow(clippy::too_many_arguments)]
pub fn each_network_with_budgets<E>(
    cell: &Cell,
    rules: &Rules,
    size: MeshSize,
    aspect: f64,
    nets: Option<&HashSet<String>>,
    default_sections: LayerSections,
    overrides: Option<&HashMap<String, LayerSections>>,
    budgets: NetworkBudgets,
    sink: impl FnMut(Network) -> Result<(), E>,
) -> Result<(), Stopped<E>> {
    each_network_with_budgets_and_anchor(
        cell,
        rules,
        size,
        aspect,
        nets,
        default_sections,
        overrides,
        budgets,
        None,
        MOST_ENTRIES,
        sink,
    )
}

#[cfg(test)]
pub(crate) fn networks_with_face_contact_limit(
    cell: &Cell,
    rules: &Rules,
    size: MeshSize,
    aspect: f64,
    face_contact_limit: usize,
) -> Result<Vec<Network>, Raised> {
    let mut found = Vec::new();
    let sink = |network| {
        found.push(network);
        Ok::<(), std::convert::Infallible>(())
    };
    each_network_with_budgets_and_anchor(
        cell,
        rules,
        size,
        aspect,
        None,
        LayerSections::CurrentDensity(1.0),
        None,
        NetworkBudgets::collecting(),
        None,
        face_contact_limit,
        sink,
    )
    .map_err(|stopped| match stopped {
        Stopped::Raised(raised) => raised,
        Stopped::Sink(never) => match never {},
    })?;
    Ok(found)
}

#[allow(clippy::too_many_arguments)]
fn each_network_with_budgets_and_anchor<E>(
    cell: &Cell,
    rules: &Rules,
    size: MeshSize,
    aspect: f64,
    nets: Option<&HashSet<String>>,
    default_sections: LayerSections,
    overrides: Option<&HashMap<String, LayerSections>>,
    budgets: NetworkBudgets,
    anchor: Option<RootAnchorOverride>,
    face_contact_limit: usize,
    mut sink: impl FnMut(Network) -> Result<(), E>,
) -> Result<(), Stopped<E>> {
    let region_of = regions(&cell.shapes);
    // The shapes of each net to build, by net, each net's in the cell's
    // order: one sorted index rather than a map of a list for each net, so
    // that a cell of many nets holds 8 bytes a shape.
    let shapes = &cell.shapes;
    let net_of = |k: usize| &*shapes[k].net;
    let mut by_net: Vec<usize> = (0..cell.shapes.len())
        .filter(|&k| {
            let net = &cell.shapes[k].net;
            !net.is_empty() && nets.is_none_or(|nets| nets.contains(&**net))
        })
        .collect();
    by_net.sort_by(|&a, &b| net_of(a).cmp(net_of(b)));
    let mut implants = Index::default();
    for (k, s) in cell.shapes.iter().enumerate() {
        if (&*s.layer == "nplus" || &*s.layer == "pplus") && s.net.is_empty() {
            implants.add(k, &s.rect).map_err(|err| {
                map_index_error(
                    || {
                        let count = cell
                            .shapes
                            .iter()
                            .filter(|sh| sh.layer == s.layer && sh.net.is_empty())
                            .count();
                        format!("implant layer {} ({count} shapes, 0 cuts)", s.layer)
                    },
                    err,
                )
            })?;
        }
    }
    // The pins and the faces by net, each in the cell's order, as network.py
    // grouped them once: sorted alike, each net's a run.
    let mut pins: Vec<&Pin> = cell.pins.iter().collect();
    pins.sort_by_key(|pin| &*pin.net);
    let mut faces: Vec<&Face> = cell.faces.iter().collect();
    faces.sort_by_key(|face| &*cell.shapes[face.plate].net);
    let (mut pins, mut faces) = (pins.as_slice(), faces.as_slice());
    let mut cell_budgets = CellBudgets::new(budgets);
    for members in by_net.chunk_by(|&a, &b| net_of(a) == net_of(b)) {
        let net = net_of(members[0]);
        let ours = runs(&mut pins, net, |pin| &*pin.net);
        let faced = runs(&mut faces, net, |face| &*cell.shapes[face.plate].net);
        let mut net_budget = cell_budgets.start_net(net);
        let mut builder = Builder::new_with_budget_and_anchor(
            net,
            cell,
            members.to_vec(),
            &region_of,
            ours,
            rules,
            &implants,
            size,
            aspect,
            faced,
            default_sections,
            overrides,
            anchor,
            &mut net_budget,
        )?;
        builder.face_visit_limit = face_contact_limit;
        builder.face_contact_limit = face_contact_limit;
        let built = builder.build_with_budget(&mut net_budget)?;
        net_budget.finish();
        sink(built).map_err(Stopped::Sink)?;
    }
    Ok(())
}

/// The run of `sorted`, sorted by `net_of`, that is `net`'s, taken off its
/// front with those of the nets before it.
fn runs<'a, T>(sorted: &mut &[&'a T], net: &str, net_of: impl Fn(&'a T) -> &'a str) -> Vec<&'a T> {
    let start = sorted.partition_point(|item| net_of(*item) < net);
    let end = sorted.partition_point(|item| net_of(*item) <= net);
    let found = sorted[start..end].to_vec();
    *sorted = &sorted[end..];
    found
}

#[derive(Clone, Copy)]
struct PieceMeta {
    bound: Rect,
    shapes: usize,
    cuts: usize,
}

#[derive(Default)]
struct LayerMeta {
    pieces: Vec<PieceMeta>,
    distinct_cuts: usize,
}

fn layer_summary(meta: &LayerMeta) -> (Option<Rect>, usize, usize) {
    let bound = Rect::bounding(meta.pieces.iter().map(|p| p.bound));
    let shapes = meta.pieces.iter().map(|p| p.shapes).sum();
    (bound, shapes, meta.distinct_cuts)
}

fn layer_mesh_counts(pieces: &[(RawMesh, usize)]) -> Option<PieceMeshCounts> {
    match pieces {
        [] => None,
        [(raw, _)] => Some(PieceMeshCounts::from_mesh(&raw.mesh, raw.leaves)),
        many => Some(PieceMeshCounts {
            cells: many.iter().map(|(raw, _)| raw.mesh.cells.len()).sum(),
            leaves: many.iter().map(|(raw, _)| raw.leaves).sum(),
        }),
    }
}

struct Builder<'a> {
    net: &'a str,
    shapes: &'a [Shape],
    members: Vec<usize>,
    region_of: &'a HashMap<usize, usize>,
    pins: Vec<&'a Pin>,
    rules: &'a Rules,
    implants: &'a Index,
    faces: Vec<&'a Face>,
    /// Owning piece indices on `faces[fi].layer` for each `fi` whose face
    /// overlaps at least one drawn shape, recorded during per-layer drawn-shape
    /// BVH feature assignment.
    face_pieces: HashMap<usize, Vec<usize>>,
    /// Pin indices `pi` whose `pins[pi].rect` overlaps at least one drawn shape
    /// on `pins[pi].layer`, recorded during per-layer drawn-shape BVH assignment.
    pin_has_under: HashSet<usize>,
    /// Owning piece indices on `pins[pi].layer` for each of `pins[pi]`'s three
    /// exits, recorded during per-layer drawn-shape BVH feature assignment.
    pin_exit_pieces: HashMap<usize, [Vec<usize>; 3]>,
    node_layers: Vec<&'a str>,
    /// The wire layers' member shapes, by layer in the order first found.
    rects: Vec<(&'a str, Vec<usize>)>,
    nodes: Sets,
    /// Each wire layer's meshes, with the node of each one's first cell,
    /// and the pieces by where they are.
    meshes: BTreeMap<&'a str, Vec<(RawMesh, usize)>>,
    /// Per-layer piece metadata and deduplicated cut count for diagnostics.
    layer_meta: HashMap<&'a str, LayerMeta>,
    places: HashMap<&'a str, Index>,
    /// Planned cut arrays computed once in exact `by_layer` / cluster order
    /// before meshing, recording which sides were accepted for footprinting.
    /// `None` when bounded pre-mesh cut planning exceeded its spatial visit
    /// budget, deferring the refusal to `Builder::cuts()` so fast mesh
    /// refusals still run first.
    planned_cuts: Option<Vec<footprint::PlannedCutArray<'a>>>,
    /// Deferred spatial-budget refusal message when `planned_cuts` is `None`.
    plan_cuts_refusal: Option<String>,
    cuts: Vec<Cut>,
    ends: Vec<(usize, usize)>,
    contacts: Vec<(i64, Vec<(usize, Amount)>)>,
    /// Each region's place in `contacts`.
    contact_at: HashMap<i64, usize>,
    /// Each wire layer's pin exit nodes paired with their exact doubled
    /// integer coordinates `(2 * x, 2 * y)`.
    pin_points: HashMap<String, Vec<PinPoint>>,
    /// Each wire layer's cut/via attachment nodes (on either side of a cut).
    cut_nodes: HashMap<String, Vec<usize>>,
    /// Each wire layer's `Face`-contacted cell nodes.
    face_nodes: HashMap<String, Vec<usize>>,
    default_sections: LayerSections,
    section_overrides: Option<&'a HashMap<String, LayerSections>>,
    anchor_override: Option<RootAnchorOverride>,
    face_visit_limit: usize,
    face_contact_limit: usize,
    cut_visit_limit: usize,
    cut_contact_limit: usize,
}

type PinPoint = (usize, (i128, i128));
type PinExit = ((f64, f64), (i128, i128), &'static str);
type WeightedEnd = Vec<(i64, f64)>;

/// A pin's three exit points: `(rounded_xy, exact_doubled_xy, name)`, matching
/// `Builder::pin`'s exact order and floating-point arithmetic.
fn pin_exits(r: &Rect) -> [PinExit; 3] {
    let x2 = i128::from(r.x0) + i128::from(r.x1);
    let y2 = i128::from(r.y0) + i128::from(r.y1);
    let x = x2 as f64 / 2.0;
    let y = y2 as f64 / 2.0;
    let (w, h) = r.spans();
    let half2 = w.min(h);
    let half = half2 as f64 / 2.0;
    let ends = if w >= h {
        [
            (
                (r.x0 as f64 + half, y),
                (2 * i128::from(r.x0) + half2, y2),
                "left end",
            ),
            (
                (r.x1 as f64 - half, y),
                (2 * i128::from(r.x1) - half2, y2),
                "right end",
            ),
        ]
    } else {
        [
            (
                (x, r.y0 as f64 + half),
                (x2, 2 * i128::from(r.y0) + half2),
                "lower end",
            ),
            (
                (x, r.y1 as f64 - half),
                (x2, 2 * i128::from(r.y1) - half2),
                "upper end",
            ),
        ]
    };
    [((x, y), (x2, y2), "middle"), ends[0], ends[1]]
}

fn layer_section_mode(
    default_sections: LayerSections,
    overrides: Option<&HashMap<String, LayerSections>>,
    layer: &str,
) -> LayerSections {
    overrides
        .and_then(|map| map.get(layer).copied())
        .unwrap_or(default_sections)
}

struct IndexedMembers<'a> {
    node_layers: Vec<&'a str>,
    rects: Vec<(&'a str, Vec<usize>)>,
}

/// Validates the per-layer shape index entry cap and builds the non-wire node
/// layers and wire-layer member lists in the order first encountered.
fn index_members<'a>(
    net: &str,
    shapes: &'a [Shape],
    members: &[usize],
    rules: &'a Rules,
) -> Result<IndexedMembers<'a>, Raised> {
    let mut index: HashMap<&'a str, Index> = HashMap::new();
    for &k in members {
        let layer = &*shapes[k].layer;
        index
            .entry(layer)
            .or_default()
            .add(k, &shapes[k].rect)
            .map_err(|err| {
                map_index_error(
                    || {
                        let layer_shapes = members
                            .iter()
                            .filter(|&&m| &*shapes[m].layer == layer)
                            .count();
                        let layer_cuts = if rules.cuts.contains_key(layer) {
                            layer_shapes
                        } else {
                            members
                                .iter()
                                .filter(|&&m| {
                                    rules.cuts.get(&*shapes[m].layer).is_some_and(|c| {
                                        c.above == layer || c.below.iter().any(|b| b == layer)
                                    })
                                })
                                .count()
                        };
                        format!(
                            "net {net}, layer {layer} ({layer_shapes} shapes, {layer_cuts} cuts)"
                        )
                    },
                    err,
                )
            })?;
    }
    drop(index);
    let wires: HashSet<&str> = rules.wires.iter().map(String::as_str).collect();
    let node_layers: Vec<&'a str> = (rules.node_layers.iter())
        .map(String::as_str)
        .filter(|layer| !wires.contains(layer))
        .collect();
    let mut rects: Vec<(&'a str, Vec<usize>)> = Vec::new();
    let mut rects_at: HashMap<&'a str, usize> = HashMap::new();
    for &k in members {
        let layer = &*shapes[k].layer;
        if wires.contains(layer) {
            let at = *rects_at.entry(layer).or_insert_with(|| {
                rects.push((layer, Vec::new()));
                rects.len() - 1
            });
            rects[at].1.push(k);
        }
    }
    Ok(IndexedMembers { node_layers, rects })
}

struct LayerFeatures<'a> {
    faces: HashMap<&'a str, Vec<usize>>,
    pins: HashMap<&'a str, Vec<usize>>,
}

/// Pre-checks both the per-layer assignment visit minima (`>= 1` visit per
/// non-empty face and `>= 3 + [non-empty rect]` visits per pin on each
/// populated wire layer) and the net-wide attachment minima (`>= 1` visit per
/// face in `Builder::faces` and `>= 3` visits per populated-layer pin in
/// `Builder::pins`) before allocating per-layer feature tables, meshes, or
/// owner maps.
fn check_layer_feature_visit_minima(
    net: &str,
    wire_layers: &[(&str, Vec<usize>)],
    faces: &[&Face],
    pins: &[&Pin],
    limit: usize,
) -> Result<(), Raised> {
    if faces.is_empty() && pins.is_empty() {
        return Ok(());
    }
    let mut populated_pins = 0usize;
    let mut overflow_pin_layer: Option<&str> = None;
    let max_net_pins = limit / 3;
    if !wire_layers.is_empty() {
        let mut counts: HashMap<&str, (usize, usize, usize, usize)> =
            HashMap::with_capacity(wire_layers.len());
        for (layer, ks) in wire_layers {
            counts.insert(layer, (ks.len(), 0, 0, 0));
        }
        for &f in faces {
            if let Some(entry) = counts.get_mut(&*f.layer) {
                entry.1 += 1;
                if f.rect.x0 < f.rect.x1 && f.rect.y0 < f.rect.y1 {
                    entry.3 = entry.3.saturating_add(1);
                }
            }
        }
        for &p in pins {
            if let Some(entry) = counts.get_mut(&*p.layer) {
                entry.2 += 1;
                if populated_pins == max_net_pins && overflow_pin_layer.is_none() {
                    overflow_pin_layer = Some(&*p.layer);
                }
                populated_pins = populated_pins.saturating_add(1);
                let rect_visit = usize::from(p.rect.x0 < p.rect.x1 && p.rect.y0 < p.rect.y1);
                entry.3 = entry.3.saturating_add(rect_visit + 3);
            }
        }
        for (layer, _) in wire_layers {
            let (shape_count, face_count, pin_count, min_visits) = counts[layer];
            let bvh_cost = if face_count > 0 || pin_count > 0 {
                exact::symmetric_bvh_build_steps(shape_count)
            } else {
                0
            };
            if bvh_cost.saturating_add(min_visits) > limit {
                if pin_count > 0 {
                    return Err(Raised::Memory(format!(
                        "net {net}, layer {layer} ({shape_count} shapes, {pin_count} pins, piece-pin \
                         assignment): too many spatial visits (more than {limit} visits)",
                    )));
                }
                return Err(Raised::Memory(format!(
                    "net {net}, layer {layer} ({shape_count} shapes, {face_count} faces, piece-face \
                     assignment): too many spatial visits (more than {limit} visits)",
                )));
            }
        }
    }
    if faces.len() > limit {
        return Err(Raised::Memory(format!(
            "net {net}, layer {} ({} faces, source attachment): too many spatial visits (more \
             than {limit} visits)",
            faces[limit].layer,
            faces.len(),
        )));
    }
    if populated_pins.saturating_mul(3) > limit {
        let pin_layer = overflow_pin_layer.unwrap_or_else(|| wire_layers[0].0);
        return Err(Raised::Memory(format!(
            "net {net}, layer {pin_layer} ({} pins, pin attachment): too many spatial visits \
             (more than {limit} visits)",
            pins.len(),
        )));
    }
    Ok(())
}

/// Groups indices of `Face`s and `Pin`s lying on populated wire layers
/// unconditionally (independent of `LayerSections`) so sectionless and
/// sectioned builds produce identical meshes, cells, faces, contacts, and pins.
fn group_layer_features<'a>(
    wire_layers: &[(&'a str, Vec<usize>)],
    faces: &[&'a Face],
    pins: &[&'a Pin],
) -> LayerFeatures<'a> {
    let populated: HashSet<&str> = wire_layers.iter().map(|(l, _)| *l).collect();
    let mut by_face: HashMap<&'a str, Vec<usize>> = HashMap::new();
    let mut by_pin: HashMap<&'a str, Vec<usize>> = HashMap::new();
    for (fi, &f) in faces.iter().enumerate() {
        if populated.contains(&*f.layer) {
            by_face.entry(&*f.layer).or_default().push(fi);
        }
    }
    for (pi, &p) in pins.iter().enumerate() {
        if populated.contains(&*p.layer) {
            by_pin.entry(&*p.layer).or_default().push(pi);
        }
    }
    LayerFeatures {
        faces: by_face,
        pins: by_pin,
    }
}

#[derive(Clone, Copy)]
struct MeshConfig {
    size: MeshSize,
    aspect: f64,
}

enum PlanCutsOutcome<'a> {
    Planned(Vec<footprint::PlannedCutArray<'a>>),
    BudgetExceeded(String),
}

struct GroupedCuts<'a> {
    by_layer: BTreeMap<(String, String), Vec<usize>>,
    below_info: HashMap<usize, (Option<usize>, &'a str)>,
}

fn map_piece_mesh_error<'a>(
    net: &str,
    layer: &'a str,
    budget: &mut NetBudget<'_, 'a>,
    err: MeshError,
) -> Raised {
    match err {
        MeshError::Raised(raised) => raised,
        MeshError::Memory(mem) => match mem {
            MeshMemoryError::QuadtreeNodes { .. }
            | MeshMemoryError::RefinementWork { .. }
            | MeshMemoryError::FeatureWork { .. }
            | MeshMemoryError::BoundaryIndexSlots { .. }
            | MeshMemoryError::ClipWork { .. } => Raised::Memory(format!(
                "net {net}, layer {layer}: {}",
                mem.format_standalone()
            )),
            MeshMemoryError::Cells {
                most,
                counted,
                leaves,
                bound,
                shapes,
                cuts,
            } => Raised::Memory(
                budget.format_cells_refusal(net, layer, bound, shapes, cuts, most, counted, leaves),
            ),
            MeshMemoryError::Diagonal {
                message,
                bound,
                shapes,
                cuts,
                mesh,
            } => budget.map_diagonal_error(
                net,
                layer,
                RefusalScope::Piece(bound),
                shapes,
                Some(cuts),
                mesh,
                Raised::Memory(message),
            ),
        },
    }
}

fn add_piece_place(
    places: &mut Index,
    net: &str,
    layer: &str,
    piece_idx: usize,
    meta: &PieceMeta,
    mesh: &Mesh,
    leaves: usize,
) -> Result<(), Raised> {
    places.add(piece_idx, &meta.bound).map_err(|err| {
        map_index_error(
            || {
                format!(
                    "net {net}, layer {layer}, piece {} ({} shapes, {} cuts; {}, piece index)",
                    meta.bound,
                    meta.shapes,
                    meta.cuts,
                    PieceMeshCounts::from_mesh(mesh, leaves).format(),
                )
            },
            err,
        )
    })
}

struct PieceCutCollector<'a> {
    net: &'a str,
    layer: &'a str,
    shape_count: usize,
    total_joining_cuts: usize,
    cut_bvh: footprint::RectBvh,
    node_stamped: Vec<usize>,
    visits_left: usize,
    pairs_left: usize,
    max_visits: usize,
    max_pairs: usize,
}

impl<'a> PieceCutCollector<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        net: &'a str,
        layer: &'a str,
        shape_count: usize,
        total_joining_cuts: usize,
        item_count: usize,
        cut_items: impl Iterator<Item = (Rect, usize)>,
        max_visits: usize,
        max_pairs: usize,
    ) -> Result<Self, Raised> {
        let build_cost = exact::symmetric_bvh_build_steps(item_count);
        if build_cost > max_visits {
            return Err(Raised::Memory(format!(
                "net {net}, layer {layer} ({shape_count} shapes, {total_joining_cuts} \
                 cuts, piece-cut overlaps): too many spatial visits (more than \
                 {max_visits} visits)"
            )));
        }
        let mut items = Vec::with_capacity(item_count);
        items.extend(cut_items);
        debug_assert_eq!(items.len(), item_count);
        let cut_bvh = footprint::RectBvh::build(items);
        let node_stamped = vec![0usize; cut_bvh.node_count()];
        Ok(Self {
            net,
            layer,
            shape_count,
            total_joining_cuts,
            cut_bvh,
            node_stamped,
            visits_left: max_visits - build_cost,
            pairs_left: max_pairs,
            max_visits,
            max_pairs,
        })
    }

    fn collect_piece(&mut self, piece: &[Rect], stamp: usize) -> Result<Vec<usize>, Raised> {
        Builder::collect_single_piece_cuts_with_limits(
            self.net,
            self.layer,
            self.shape_count,
            self.total_joining_cuts,
            &self.cut_bvh,
            piece,
            stamp,
            &mut self.node_stamped,
            &mut self.visits_left,
            &mut self.pairs_left,
            self.max_visits,
            self.max_pairs,
        )
    }
}

struct AssignedLayerFeatures {
    faces_by_piece: Vec<Vec<Rect>>,
    pins_by_piece: Vec<Vec<(i128, i128)>>,
}

#[allow(clippy::too_many_arguments)]
fn build_layer_assign_bvh(
    net: &str,
    layer: &str,
    piece_rects: &[Rect],
    shape_to_piece: &[usize],
    face_count: usize,
    pin_count: usize,
    visits_left: &mut usize,
    visit_limit: usize,
) -> Result<mesh::WorldRectBvh, Raised> {
    let build_cost = exact::symmetric_bvh_build_steps(piece_rects.len());
    if build_cost > *visits_left {
        let kind = if pin_count > 0 {
            format!("{pin_count} pins, piece-pin assignment")
        } else {
            format!("{face_count} faces, piece-face assignment")
        };
        return Err(Raised::Memory(format!(
            "net {net}, layer {layer} ({} shapes, {kind}): too many spatial visits \
             (more than {visit_limit} visits)",
            piece_rects.len(),
        )));
    }
    *visits_left -= build_cost;
    Ok(mesh::WorldRectBvh::build(
        piece_rects
            .iter()
            .copied()
            .enumerate()
            .map(|(si, r)| (r, shape_to_piece[si]))
            .collect(),
    ))
}

#[allow(clippy::too_many_arguments)]
fn assign_layer_features_to_pieces(
    net: &str,
    layer: &str,
    piece_count: usize,
    piece_rects: &[Rect],
    shape_to_piece: &[usize],
    faces: &[&Face],
    pins: &[&Pin],
    layer_faces: &[usize],
    layer_pins: &[usize],
    visit_limit: usize,
    face_pieces: &mut HashMap<usize, Vec<usize>>,
    pin_has_under: &mut HashSet<usize>,
    pin_exit_pieces: &mut HashMap<usize, [Vec<usize>; 3]>,
) -> Result<AssignedLayerFeatures, Raised> {
    if layer_faces.is_empty() && layer_pins.is_empty() {
        return Ok(AssignedLayerFeatures {
            faces_by_piece: vec![Vec::new(); piece_count],
            pins_by_piece: vec![Vec::new(); piece_count],
        });
    }
    let shape_count = piece_rects.len();
    let mut visits_left = visit_limit;
    let mut pairs_left = MOST_ENTRIES;
    let layer_shape_bvh = build_layer_assign_bvh(
        net,
        layer,
        piece_rects,
        shape_to_piece,
        layer_faces.len(),
        layer_pins.len(),
        &mut visits_left,
        visit_limit,
    )?;
    let mut faces_by_piece: Vec<Vec<Rect>> = vec![Vec::new(); piece_count];
    let mut pins_by_piece: Vec<Vec<(i128, i128)>> = vec![Vec::new(); piece_count];
    let mut tag_stamped = vec![0usize; piece_count];
    let mut hit_pieces = Vec::new();
    let mut stamp = 0usize;

    for &fi in layer_faces {
        let face = faces[fi].rect;
        stamp += 1;
        hit_pieces.clear();
        layer_shape_bvh
            .collect_distinct_tags_overlapping_budgeted(
                &face,
                stamp,
                &mut tag_stamped,
                &mut visits_left,
                &mut pairs_left,
                &mut hit_pieces,
            )
            .map_err(|err| match err {
                footprint::OverlapBudgetExceeded::Visits => Raised::Memory(format!(
                    "net {net}, layer {layer} ({shape_count} shapes, {} faces, piece-face \
                     assignment): too many spatial visits (more than {visit_limit} visits)",
                    layer_faces.len(),
                )),
                footprint::OverlapBudgetExceeded::Pairs => Raised::Memory(format!(
                    "net {net}, layer {layer} ({shape_count} shapes, {} faces, piece-face \
                     assignment): too many piece-face overlaps (more than {MOST_ENTRIES} entries)",
                    layer_faces.len(),
                )),
            })?;
        if !hit_pieces.is_empty() {
            hit_pieces.sort_unstable();
            for &g_idx in &hit_pieces {
                faces_by_piece[g_idx].push(face);
            }
            face_pieces.insert(fi, hit_pieces.clone());
        }
    }

    for &pi in layer_pins {
        let pin_rect = pins[pi].rect;
        if layer_shape_bvh
            .any_overlapping_budgeted(&pin_rect, &mut visits_left)
            .map_err(|_| {
                Raised::Memory(format!(
                    "net {net}, layer {layer} ({shape_count} shapes, {} pins, piece-pin \
                     assignment): too many spatial visits (more than {visit_limit} visits)",
                    layer_pins.len(),
                ))
            })?
        {
            pin_has_under.insert(pi);
        }
    }

    let exit_count = layer_pins.len().saturating_mul(3);
    for &pi in layer_pins {
        let mut exits: [Vec<usize>; 3] = Default::default();
        let mut any_hit = false;
        for (ei, (_, (x2, y2), _)) in pin_exits(&pins[pi].rect).into_iter().enumerate() {
            stamp += 1;
            hit_pieces.clear();
            layer_shape_bvh
                .collect_distinct_tags_closed_containing_doubled_budgeted(
                    x2,
                    y2,
                    stamp,
                    &mut tag_stamped,
                    &mut visits_left,
                    &mut pairs_left,
                    &mut hit_pieces,
                )
                .map_err(|err| match err {
                    footprint::OverlapBudgetExceeded::Visits => Raised::Memory(format!(
                        "net {net}, layer {layer} ({shape_count} shapes, {exit_count} pin exits, \
                         piece-pin assignment): too many spatial visits (more than {visit_limit} \
                         visits)",
                    )),
                    footprint::OverlapBudgetExceeded::Pairs => Raised::Memory(format!(
                        "net {net}, layer {layer} ({shape_count} shapes, {exit_count} pin exits, \
                         piece-pin assignment): too many piece-pin hits (more than {MOST_ENTRIES} \
                         entries)",
                    )),
                })?;
            if !hit_pieces.is_empty() {
                hit_pieces.sort_unstable();
                for &g_idx in &hit_pieces {
                    pins_by_piece[g_idx].push((x2, y2));
                }
                exits[ei].clone_from(&hit_pieces);
                any_hit = true;
            }
        }
        if any_hit {
            pin_exit_pieces.insert(pi, exits);
        }
    }

    Ok(AssignedLayerFeatures {
        faces_by_piece,
        pins_by_piece,
    })
}

fn candidate_eval_bvh_cost(piece_shapes: usize, pin_count: usize, obstacle_count: usize) -> usize {
    let pin_exit_count = pin_count.saturating_mul(3);
    exact::symmetric_bvh_build_steps(piece_shapes)
        .saturating_add(exact::symmetric_bvh_build_steps(pin_exit_count))
        .saturating_add(exact::symmetric_bvh_build_steps(obstacle_count))
}

struct LayerFootprintEvaluation {
    shape_to_candidate: HashMap<usize, usize>,
    candidate_accepted: Vec<bool>,
    accepted_by_piece: Vec<Vec<usize>>,
}

struct CutAttachBudget {
    visit_limit: usize,
    contact_limit: usize,
    visits_left: usize,
    contacts_left: usize,
}

enum CutAttachFail<'a> {
    Raised(Raised),
    Visits {
        layer: &'a str,
        cuts: usize,
    },
    Pairs {
        layer: &'a str,
        cuts: usize,
        check_above: bool,
        shapes_if_check_above: Vec<usize>,
    },
}

impl<'a> Builder<'a> {
    fn layer_sections(&self, layer: &str) -> LayerSections {
        layer_section_mode(self.default_sections, self.section_overrides, layer)
    }

    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    fn new(
        net: &'a str,
        cell: &'a Cell,
        members: Vec<usize>,
        region_of: &'a HashMap<usize, usize>,
        pins: Vec<&'a Pin>,
        rules: &'a Rules,
        implants: &'a Index,
        size: MeshSize,
        aspect: f64,
        faces: Vec<&'a Face>,
        default_sections: LayerSections,
        section_overrides: Option<&'a HashMap<String, LayerSections>>,
        cells_left: &mut usize,
        diagonal_budget: &mut DiagonalBudget,
    ) -> Result<Builder<'a>, Raised> {
        Self::new_with_plan_visits(
            net,
            cell,
            members,
            region_of,
            pins,
            rules,
            implants,
            size,
            aspect,
            faces,
            default_sections,
            section_overrides,
            cells_left,
            diagonal_budget,
            MOST_ENTRIES,
        )
    }

    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    fn new_with_plan_visits(
        net: &'a str,
        cell: &'a Cell,
        members: Vec<usize>,
        region_of: &'a HashMap<usize, usize>,
        pins: Vec<&'a Pin>,
        rules: &'a Rules,
        implants: &'a Index,
        size: MeshSize,
        aspect: f64,
        faces: Vec<&'a Face>,
        default_sections: LayerSections,
        section_overrides: Option<&'a HashMap<String, LayerSections>>,
        cells_left: &mut usize,
        diagonal_budget: &mut DiagonalBudget,
        plan_visit_budget: usize,
    ) -> Result<Builder<'a>, Raised> {
        let mut cell_budgets = CellBudgets::from_remaining(*cells_left, *diagonal_budget);
        let mut net_budget = cell_budgets.start_net(net);
        let res = Self::new_with_budget_and_plan_visits(
            net,
            cell,
            members,
            region_of,
            pins,
            rules,
            implants,
            size,
            aspect,
            faces,
            default_sections,
            section_overrides,
            None,
            &mut net_budget,
            plan_visit_budget,
        );
        *cells_left = net_budget.most_cells();
        *diagonal_budget = net_budget.diag;
        res
    }

    #[allow(clippy::too_many_arguments)]
    fn new_with_budget_and_anchor(
        net: &'a str,
        cell: &'a Cell,
        members: Vec<usize>,
        region_of: &'a HashMap<usize, usize>,
        pins: Vec<&'a Pin>,
        rules: &'a Rules,
        implants: &'a Index,
        size: MeshSize,
        aspect: f64,
        faces: Vec<&'a Face>,
        default_sections: LayerSections,
        section_overrides: Option<&'a HashMap<String, LayerSections>>,
        anchor: Option<RootAnchorOverride>,
        budget: &mut NetBudget<'_, 'a>,
    ) -> Result<Builder<'a>, Raised> {
        Self::new_with_budget_and_plan_visits(
            net,
            cell,
            members,
            region_of,
            pins,
            rules,
            implants,
            size,
            aspect,
            faces,
            default_sections,
            section_overrides,
            anchor,
            budget,
            MOST_ENTRIES,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn new_with_budget_and_plan_visits(
        net: &'a str,
        cell: &'a Cell,
        members: Vec<usize>,
        region_of: &'a HashMap<usize, usize>,
        pins: Vec<&'a Pin>,
        rules: &'a Rules,
        implants: &'a Index,
        size: MeshSize,
        aspect: f64,
        faces: Vec<&'a Face>,
        default_sections: LayerSections,
        section_overrides: Option<&'a HashMap<String, LayerSections>>,
        anchor_override: Option<RootAnchorOverride>,
        budget: &mut NetBudget<'_, 'a>,
        plan_visit_budget: usize,
    ) -> Result<Builder<'a>, Raised> {
        let shapes = &cell.shapes;
        let indexed = index_members(net, shapes, &members, rules)?;
        check_layer_feature_visit_minima(net, &indexed.rects, &faces, &pins, MOST_ENTRIES)?;
        let features = group_layer_features(&indexed.rects, &faces, &pins);
        let mut builder = Builder {
            net,
            shapes,
            members,
            region_of,
            pins,
            rules,
            implants,
            face_pieces: HashMap::new(),
            pin_has_under: HashSet::new(),
            pin_exit_pieces: HashMap::new(),
            faces,
            node_layers: indexed.node_layers,
            rects: Vec::new(),
            nodes: Sets::default(),
            meshes: BTreeMap::new(),
            layer_meta: HashMap::new(),
            places: HashMap::new(),
            planned_cuts: None,
            plan_cuts_refusal: None,
            cuts: Vec::new(),
            ends: Vec::new(),
            contacts: Vec::new(),
            contact_at: HashMap::new(),
            pin_points: HashMap::new(),
            cut_nodes: HashMap::new(),
            face_nodes: HashMap::new(),
            default_sections,
            section_overrides,
            anchor_override,
            face_visit_limit: MOST_ENTRIES,
            face_contact_limit: MOST_ENTRIES,
            cut_visit_limit: MOST_ENTRIES,
            cut_contact_limit: MOST_ENTRIES,
        };
        match builder.plan_cuts_with_budget(plan_visit_budget)? {
            PlanCutsOutcome::Planned(planned) => builder.planned_cuts = Some(planned),
            PlanCutsOutcome::BudgetExceeded(msg) => builder.plan_cuts_refusal = Some(msg),
        }
        let mut sorted = indexed.rects.clone();
        sorted.sort_by(|a, b| a.0.cmp(b.0));
        let config = MeshConfig { size, aspect };
        for (layer, ks) in &sorted {
            builder.mesh_layer(layer, ks, &features, config, budget)?;
        }
        builder.rects = indexed.rects;
        Ok(builder)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn collect_single_piece_cuts_with_limits(
        net: &str,
        layer: &str,
        shape_count: usize,
        total_joining_cuts: usize,
        cut_bvh: &footprint::RectBvh,
        piece: &[Rect],
        stamp: usize,
        node_stamped: &mut [usize],
        visits_left: &mut usize,
        pairs_left: &mut usize,
        max_visits: usize,
        max_pairs: usize,
    ) -> Result<Vec<usize>, Raised> {
        let mut under = Vec::new();
        for rect in piece {
            match cut_bvh.collect_overlapping_items_stamped_budgeted(
                rect,
                stamp,
                node_stamped,
                visits_left,
                pairs_left,
                &mut under,
            ) {
                Ok(()) => {}
                Err(footprint::OverlapBudgetExceeded::Visits) => {
                    return Err(Raised::Memory(format!(
                        "net {net}, layer {layer} ({shape_count} shapes, {total_joining_cuts} \
                         cuts, piece-cut overlaps): too many spatial visits (more than \
                         {max_visits} visits)"
                    )));
                }
                Err(footprint::OverlapBudgetExceeded::Pairs) => {
                    return Err(Raised::Memory(format!(
                        "net {net}, layer {layer} ({shape_count} shapes, {total_joining_cuts} \
                         cuts, piece-cut overlaps): too many piece-cut overlaps (more than \
                         {max_pairs} entries)"
                    )));
                }
            }
        }
        under.sort_unstable();
        Ok(under)
    }

    #[allow(clippy::too_many_arguments)]
    fn record_meshed_piece(
        &mut self,
        layer: &'a str,
        raw: RawMesh,
        meta: PieceMeta,
        budget: &mut NetBudget<'_, 'a>,
        layer_piece_meta: &mut Vec<PieceMeta>,
        layer_meshes: &mut Vec<(RawMesh, usize)>,
    ) -> Result<(), Raised> {
        budget.record_piece_cells(layer, raw.mesh.cells.len());
        if raw.mesh.cells.is_empty() {
            return Err(Raised::Index("list index out of range".to_string()));
        }
        let first = self.nodes.parent.len();
        for _ in &raw.mesh.cells {
            self.nodes.add();
        }
        let places = self.places.entry(layer).or_default();
        add_piece_place(
            places,
            self.net,
            layer,
            layer_meshes.len(),
            &meta,
            &raw.mesh,
            raw.leaves,
        )?;
        layer_piece_meta.push(meta);
        layer_meshes.push((raw, first));
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn build_piece_union_and_size(
        &self,
        layer: &'a str,
        piece: &[Rect],
        bound: Rect,
        cuts_len: usize,
        configured_min_width_nm: i64,
        config: MeshConfig,
        layer_sections: LayerSections,
        budget: &mut NetBudget<'_, 'a>,
    ) -> Result<(mesh::PieceUnion, Option<mesh::Dyadic>), Raised> {
        let charge_union = layer_sections.has_sections() || budget.cell.config.streaming;
        let mut local_diag = DiagonalBudget::default();
        let union_budget = if charge_union {
            &mut budget.diag
        } else {
            &mut local_diag
        };
        let union = mesh::build_piece_union(piece, union_budget).map_err(|err| {
            budget.map_diagonal_error(
                self.net,
                layer,
                RefusalScope::Piece(bound),
                piece.len(),
                Some(cuts_len),
                None,
                err,
            )
        })?;
        let cell_size = if union.h_strips.is_empty() {
            config.size.into_dyadic()?
        } else {
            let least = if configured_min_width_nm != 0 {
                i128::from(configured_min_width_nm)
            } else {
                union.least_piece
            };
            config.size.scale_nm(least)?
        };
        Ok((union, cell_size))
    }

    #[allow(clippy::too_many_arguments)]
    fn mesh_one_piece_from_union(
        &self,
        union: &mesh::PieceUnion,
        shapes_count: usize,
        cell_size: Option<mesh::Dyadic>,
        cuts: &[Rect],
        piece_faces: &[Rect],
        piece_pins: &[(i128, i128)],
        config: MeshConfig,
        layer_sections: LayerSections,
        budget: &mut NetBudget<'_, 'a>,
    ) -> Result<RawMesh, mesh::MeshError> {
        let most = budget.most_cells();
        mesh::meshed_raw_from_union(
            union,
            shapes_count,
            cell_size,
            config.aspect,
            cuts,
            piece_faces,
            piece_pins,
            most,
            layer_sections,
            QUADTREE_COARSE_LOG2,
            self.anchor_override,
            false,
            &mut budget.diag,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn mesh_one_piece(
        &self,
        layer: &'a str,
        piece: &[Rect],
        bound: Rect,
        cuts: &[Rect],
        piece_faces: &[Rect],
        piece_pins: &[(i128, i128)],
        configured_min_width_nm: i64,
        config: MeshConfig,
        layer_sections: LayerSections,
        budget: &mut NetBudget<'_, 'a>,
    ) -> Result<RawMesh, Raised> {
        let (union, cell_size) = self.build_piece_union_and_size(
            layer,
            piece,
            bound,
            cuts.len(),
            configured_min_width_nm,
            config,
            layer_sections,
            budget,
        )?;
        self.mesh_one_piece_from_union(
            &union,
            piece.len(),
            cell_size,
            cuts,
            piece_faces,
            piece_pins,
            config,
            layer_sections,
            budget,
        )
        .map_err(|err| map_piece_mesh_error(self.net, layer, budget, err))
    }

    #[allow(clippy::too_many_arguments)]
    fn evaluate_layer_footprint_candidates(
        &self,
        piece_count: usize,
        candidate_arrays: &[usize],
        joining_indices: &[usize],
        layer_pin_bvh: &footprint::ExactPointBvh,
        layer_shape_bvh: &footprint::RectBvh,
        shape_to_piece: &[usize],
        mut eval_visit_budget: usize,
    ) -> LayerFootprintEvaluation {
        let planned_slice = self.planned_cuts.as_deref().unwrap_or(&[]);
        let mut shape_to_candidate: HashMap<usize, usize> = HashMap::new();
        for (cid, &pi) in candidate_arrays.iter().enumerate() {
            for &k in &planned_slice[pi].shapes {
                shape_to_candidate.insert(k, cid);
            }
        }
        let mut obstacle_items: Vec<(Rect, usize, usize)> = Vec::with_capacity(
            candidate_arrays.len()
                + joining_indices
                    .len()
                    .saturating_sub(shape_to_candidate.len()),
        );
        for (cid, &pi) in candidate_arrays.iter().enumerate() {
            obstacle_items.push((planned_slice[pi].bound, cid, cid));
        }
        for &k in joining_indices {
            if !shape_to_candidate.contains_key(&k) {
                obstacle_items.push((self.shapes[k].rect, usize::MAX, usize::MAX));
            }
        }
        debug_assert_eq!(
            obstacle_items.len(),
            candidate_arrays.len().saturating_add(
                joining_indices
                    .len()
                    .saturating_sub(shape_to_candidate.len())
            )
        );
        let obstacle_bvh = footprint::RectBvh::build_tagged(obstacle_items);

        let mut eval_sweep_budget =
            eval_visit_budget.saturating_mul(footprint::BVH_BUILD_WORK_PER_VISIT);
        let mut candidate_accepted = vec![false; candidate_arrays.len()];
        let mut accepted_by_piece: Vec<Vec<usize>> = vec![Vec::new(); piece_count];
        let mut cut_rects_buf: Vec<Rect> = Vec::new();
        for (cid, &pi) in candidate_arrays.iter().enumerate() {
            let planned = &planned_slice[pi];
            let bound = planned.bound;
            match layer_pin_bvh.any_in_closed_rect_budgeted(&bound, &mut eval_visit_budget) {
                Ok(true) => continue,
                Ok(false) => {}
                Err(()) => break,
            }
            match obstacle_bvh.any_overlapping_budgeted(
                &bound,
                &mut eval_visit_budget,
                |tag| tag == cid,
                |_, owner, _| owner != cid,
            ) {
                Ok(true) => continue,
                Ok(false) => {}
                Err(()) => break,
            }
            let g_idx = match footprint::single_piece_containment_budgeted(
                bound,
                layer_shape_bvh,
                shape_to_piece,
                &mut eval_visit_budget,
                &mut eval_sweep_budget,
            ) {
                Ok(Some(idx)) => idx,
                Ok(None) => continue,
                Err(()) => break,
            };
            eval_sweep_budget = eval_sweep_budget
                .min(eval_visit_budget.saturating_mul(footprint::BVH_BUILD_WORK_PER_VISIT));
            let cover_cost = footprint::union_area_sweep_steps(planned.shapes.len());
            if eval_visit_budget == 0 || cover_cost > eval_sweep_budget {
                break;
            }
            eval_sweep_budget -= cover_cost;
            cut_rects_buf.clear();
            cut_rects_buf.extend(planned.shapes.iter().map(|&k| self.shapes[k].rect));
            if !footprint::distance_cover(bound, &cut_rects_buf, planned.gap) {
                continue;
            }
            candidate_accepted[cid] = true;
            accepted_by_piece[g_idx].push(cid);
        }

        LayerFootprintEvaluation {
            shape_to_candidate,
            candidate_accepted,
            accepted_by_piece,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn mesh_layer_raw(
        &mut self,
        layer: &'a str,
        piece_rects: &[Rect],
        groups: Vec<Vec<usize>>,
        joining_indices: &[usize],
        assigned: &AssignedLayerFeatures,
        configured_min_width_nm: i64,
        config: MeshConfig,
        layer_sections: LayerSections,
        budget: &mut NetBudget<'_, 'a>,
    ) -> Result<(), Raised> {
        let mut collector = PieceCutCollector::new(
            self.net,
            layer,
            piece_rects.len(),
            joining_indices.len(),
            joining_indices.len(),
            joining_indices
                .iter()
                .enumerate()
                .map(|(ji, &k)| (self.shapes[k].rect, ji)),
            MOST_ENTRIES,
            MOST_ENTRIES,
        )?;
        let mut seen_cuts = vec![false; joining_indices.len()];
        let mut layer_meshes = Vec::new();
        let mut layer_piece_meta = Vec::new();
        for (g_idx, group) in groups.into_iter().enumerate() {
            let piece: Vec<Rect> = group.iter().map(|&k| piece_rects[k]).collect();
            let under = collector.collect_piece(&piece, g_idx + 1)?;
            for &ji in &under {
                seen_cuts[ji] = true;
            }
            let cuts: Vec<Rect> = under
                .iter()
                .map(|&ji| self.shapes[joining_indices[ji]].rect)
                .collect();
            let bound = Rect::bounding(piece.iter().copied()).expect("a piece has shapes");

            let raw = self.mesh_one_piece(
                layer,
                &piece,
                bound,
                &cuts,
                &assigned.faces_by_piece[g_idx],
                &assigned.pins_by_piece[g_idx],
                configured_min_width_nm,
                config,
                layer_sections,
                budget,
            )?;
            let meta = PieceMeta {
                bound,
                shapes: piece.len(),
                cuts: cuts.len(),
            };
            self.record_meshed_piece(
                layer,
                raw,
                meta,
                budget,
                &mut layer_piece_meta,
                &mut layer_meshes,
            )?;
        }
        self.meshes.insert(layer, layer_meshes);
        let distinct_cuts = seen_cuts.into_iter().filter(|&seen| seen).count();
        self.layer_meta.insert(
            layer,
            LayerMeta {
                pieces: layer_piece_meta,
                distinct_cuts,
            },
        );
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn mesh_piece_with_candidates(
        &mut self,
        layer: &'a str,
        piece: &[Rect],
        bound: Rect,
        base_under: Vec<usize>,
        piece_accepted: &[usize],
        candidate_arrays: &[usize],
        joining_indices: &[usize],
        joining_pos: &HashMap<usize, usize>,
        piece_faces: &[Rect],
        piece_pins: &[(i128, i128)],
        configured_min_width_nm: i64,
        config: MeshConfig,
        layer_sections: LayerSections,
        seen_raw_cuts: &mut [bool],
        accepted_footprints_total: &mut usize,
        budget: &mut NetBudget<'_, 'a>,
    ) -> Result<(RawMesh, usize), Raised> {
        if piece_accepted.is_empty() {
            for &ji in &base_under {
                seen_raw_cuts[ji] = true;
            }
            let raw_cuts: Vec<Rect> = base_under
                .iter()
                .map(|&ji| self.shapes[joining_indices[ji]].rect)
                .collect();
            let raw = self.mesh_one_piece(
                layer,
                piece,
                bound,
                &raw_cuts,
                piece_faces,
                piece_pins,
                configured_min_width_nm,
                config,
                layer_sections,
                budget,
            )?;
            return Ok((raw, raw_cuts.len()));
        }

        let planned_slice = self.planned_cuts.as_deref().unwrap_or(&[]);
        let mut fp_cuts: Vec<Rect> = Vec::with_capacity(base_under.len() + piece_accepted.len());
        fp_cuts.extend(
            base_under
                .iter()
                .map(|&ji| self.shapes[joining_indices[ji]].rect),
        );
        fp_cuts.extend(
            piece_accepted
                .iter()
                .map(|&cid| planned_slice[candidate_arrays[cid]].bound),
        );
        // Build the piece union once and reuse it across compact-cut and
        // raw-cut fallback attempts so diagonal work is never charged twice.
        let (union, cell_size) = self.build_piece_union_and_size(
            layer,
            piece,
            bound,
            fp_cuts.len(),
            configured_min_width_nm,
            config,
            layer_sections,
            budget,
        )?;
        match self.mesh_one_piece_from_union(
            &union,
            piece.len(),
            cell_size,
            &fp_cuts,
            piece_faces,
            piece_pins,
            config,
            layer_sections,
            budget,
        ) {
            Ok(raw) => {
                if let Some(planned_mut) = self.planned_cuts.as_mut() {
                    for &cid in piece_accepted {
                        planned_mut[candidate_arrays[cid]].mark_footprinted_on(layer);
                    }
                }
                for &ji in &base_under {
                    seen_raw_cuts[ji] = true;
                }
                *accepted_footprints_total += piece_accepted.len();
                return Ok((raw, fp_cuts.len()));
            }
            Err(err @ mesh::MeshError::Memory(mesh::MeshMemoryError::Diagonal { .. })) => {
                // Diagonal discovery depends only on `union` (not cuts) and
                // already spent `budget.diag`; propagate without retrying.
                return Err(map_piece_mesh_error(self.net, layer, budget, err));
            }
            Err(_) => {}
        }

        let mut raw_under = base_under;
        let planned_slice = self.planned_cuts.as_deref().unwrap_or(&[]);
        for &cid in piece_accepted {
            for &k in &planned_slice[candidate_arrays[cid]].shapes {
                if let Some(&ji) = joining_pos.get(&k) {
                    raw_under.push(ji);
                }
            }
        }
        raw_under.sort_unstable();
        raw_under.dedup();
        for &ji in &raw_under {
            seen_raw_cuts[ji] = true;
        }
        let raw_cuts: Vec<Rect> = raw_under
            .iter()
            .map(|&ji| self.shapes[joining_indices[ji]].rect)
            .collect();
        let raw = self
            .mesh_one_piece_from_union(
                &union,
                piece.len(),
                cell_size,
                &raw_cuts,
                piece_faces,
                piece_pins,
                config,
                layer_sections,
                budget,
            )
            .map_err(|err| map_piece_mesh_error(self.net, layer, budget, err))?;
        Ok((raw, raw_cuts.len()))
    }

    #[allow(clippy::too_many_arguments)]
    fn mesh_layer_with_candidates(
        &mut self,
        layer: &'a str,
        piece_rects: &[Rect],
        groups: Vec<Vec<usize>>,
        candidate_arrays: &[usize],
        joining_indices: &[usize],
        assigned: &AssignedLayerFeatures,
        layer_pin_bvh: &footprint::ExactPointBvh,
        layer_shape_bvh: &footprint::RectBvh,
        shape_to_piece: &[usize],
        configured_min_width_nm: i64,
        config: MeshConfig,
        layer_sections: LayerSections,
        eval_visit_budget: usize,
        budget: &mut NetBudget<'_, 'a>,
    ) -> Result<(), Raised> {
        let eval = self.evaluate_layer_footprint_candidates(
            groups.len(),
            candidate_arrays,
            joining_indices,
            layer_pin_bvh,
            layer_shape_bvh,
            shape_to_piece,
            eval_visit_budget,
        );
        let is_non_accepted = |k: usize| {
            !eval
                .shape_to_candidate
                .get(&k)
                .is_some_and(|&cid| eval.candidate_accepted[cid])
        };
        let non_accepted_count = joining_indices
            .iter()
            .filter(|&&k| is_non_accepted(k))
            .count();
        let mut collector = PieceCutCollector::new(
            self.net,
            layer,
            piece_rects.len(),
            joining_indices.len(),
            non_accepted_count,
            joining_indices
                .iter()
                .enumerate()
                .filter_map(|(ji, &k)| is_non_accepted(k).then_some((self.shapes[k].rect, ji))),
            MOST_ENTRIES,
            MOST_ENTRIES,
        )?;
        let joining_pos: HashMap<usize, usize> = joining_indices
            .iter()
            .enumerate()
            .map(|(ji, &k)| (k, ji))
            .collect();
        let mut layer_meshes = Vec::new();
        let mut layer_piece_meta = Vec::new();
        let mut seen_raw_cuts = vec![false; joining_indices.len()];
        let mut accepted_footprints_total = 0usize;

        for (g_idx, group) in groups.into_iter().enumerate() {
            let piece: Vec<Rect> = group.iter().map(|&k| piece_rects[k]).collect();
            let base_under = collector.collect_piece(&piece, g_idx + 1)?;
            let bound = Rect::bounding(piece.iter().copied()).expect("a piece has shapes");

            let (raw, piece_cut_count) = self.mesh_piece_with_candidates(
                layer,
                &piece,
                bound,
                base_under,
                &eval.accepted_by_piece[g_idx],
                candidate_arrays,
                joining_indices,
                &joining_pos,
                &assigned.faces_by_piece[g_idx],
                &assigned.pins_by_piece[g_idx],
                configured_min_width_nm,
                config,
                layer_sections,
                &mut seen_raw_cuts,
                &mut accepted_footprints_total,
                budget,
            )?;
            let meta = PieceMeta {
                bound,
                shapes: piece.len(),
                cuts: piece_cut_count,
            };
            self.record_meshed_piece(
                layer,
                raw,
                meta,
                budget,
                &mut layer_piece_meta,
                &mut layer_meshes,
            )?;
        }

        self.meshes.insert(layer, layer_meshes);
        let distinct_cuts =
            seen_raw_cuts.into_iter().filter(|&seen| seen).count() + accepted_footprints_total;
        self.layer_meta.insert(
            layer,
            LayerMeta {
                pieces: layer_piece_meta,
                distinct_cuts,
            },
        );
        Ok(())
    }

    fn mesh_layer(
        &mut self,
        layer: &'a str,
        ks: &[usize],
        features: &LayerFeatures<'a>,
        config: MeshConfig,
        budget: &mut NetBudget<'_, 'a>,
    ) -> Result<(), Raised> {
        let piece_rects: Vec<Rect> = ks.iter().map(|&k| self.shapes[k].rect).collect();
        let layer_sections = self.layer_sections(layer);
        let groups = geometry::regions(&piece_rects);
        let joining_indices = self.joining_indices(layer);
        let configured = self.rules.min_width_nm.get(layer).copied().unwrap_or(0);
        let planned_slice = self.planned_cuts.as_deref().unwrap_or(&[]);
        let candidate_arrays: Vec<usize> = (0..planned_slice.len())
            .filter(|&pi| {
                planned_slice[pi].attaches_to(layer) && planned_slice[pi].shapes.len() >= 2
            })
            .collect();
        let layer_faces = features.faces.get(layer).map(Vec::as_slice).unwrap_or(&[]);
        let layer_pins = features.pins.get(layer).map(Vec::as_slice).unwrap_or(&[]);

        let need_assign = !layer_faces.is_empty() || !layer_pins.is_empty();
        let need_shape_map = !candidate_arrays.is_empty() || need_assign;
        let shape_to_piece = if need_shape_map {
            let mut stp = vec![0usize; piece_rects.len()];
            for (g_idx, group) in groups.iter().enumerate() {
                for &si in group {
                    stp[si] = g_idx;
                }
            }
            stp
        } else {
            Vec::new()
        };
        let assigned = assign_layer_features_to_pieces(
            self.net,
            layer,
            groups.len(),
            &piece_rects,
            &shape_to_piece,
            &self.faces,
            &self.pins,
            layer_faces,
            layer_pins,
            MOST_ENTRIES,
            &mut self.face_pieces,
            &mut self.pin_has_under,
            &mut self.pin_exit_pieces,
        )?;
        let eval_bvh_cost = if candidate_arrays.is_empty() {
            0
        } else {
            let candidate_cut_shapes: usize = candidate_arrays
                .iter()
                .map(|&pi| planned_slice[pi].shapes.len())
                .sum();
            let obstacle_count = candidate_arrays
                .len()
                .saturating_add(joining_indices.len().saturating_sub(candidate_cut_shapes));
            candidate_eval_bvh_cost(piece_rects.len(), layer_pins.len(), obstacle_count)
        };
        if candidate_arrays.is_empty() || eval_bvh_cost > MOST_ENTRIES {
            return self.mesh_layer_raw(
                layer,
                &piece_rects,
                groups,
                &joining_indices,
                &assigned,
                configured,
                config,
                layer_sections,
                budget,
            );
        }

        let eval_visit_budget = MOST_ENTRIES - eval_bvh_cost;
        let layer_shape_bvh = footprint::RectBvh::build_tagged(
            piece_rects
                .iter()
                .copied()
                .enumerate()
                .map(|(si, r)| (r, si, shape_to_piece[si]))
                .collect(),
        );
        let layer_pin_coords: Vec<(i128, i128)> = layer_pins
            .iter()
            .flat_map(|&pi| {
                pin_exits(&self.pins[pi].rect)
                    .into_iter()
                    .map(|(_, exact, _)| exact)
            })
            .collect();
        let layer_pin_bvh = footprint::ExactPointBvh::build(&layer_pin_coords);
        self.mesh_layer_with_candidates(
            layer,
            &piece_rects,
            groups,
            &candidate_arrays,
            &joining_indices,
            &assigned,
            &layer_pin_bvh,
            &layer_shape_bvh,
            &shape_to_piece,
            configured,
            config,
            layer_sections,
            eval_visit_budget,
            budget,
        )
    }

    /// `_joining`: indices of the net's raw cut shapes that join wire layer
    /// `layer` to another (including unattached raw cuts and cuts attached to a
    /// different `below` layer).
    fn joining_indices(&self, layer: &str) -> Vec<usize> {
        (self.members.iter())
            .copied()
            .filter(|&k| {
                let Some(cut) = self.rules.cuts.get(&*self.shapes[k].layer) else {
                    return false;
                };
                layer == cut.above || cut.below.iter().any(|b| b == layer)
            })
            .collect()
    }

    fn joined(&mut self, nodes: &[usize]) -> Option<usize> {
        let (&first, rest) = nodes.split_first()?;
        for &node in rest {
            self.nodes.union(first, node);
        }
        Some(first)
    }

    /// Indices of wire layer `layer`'s pieces whose bounding box strictly
    /// overlaps `rect` (filtering out unrelated bucket neighbors so cut
    /// attachment visits remain invariant to grid-bucket alignment and `D_4`).
    fn near_piece_indices(&self, layer: &str, rect: &Rect) -> Vec<usize> {
        let Some(meshes) = self.meshes.get(layer) else {
            return Vec::new();
        };
        if meshes.is_empty() {
            return Vec::new();
        }
        let Some(places) = self.places.get(layer) else {
            return Vec::new();
        };
        let Some(meta) = self.layer_meta.get(layer) else {
            return Vec::new();
        };
        places
            .near(rect)
            .into_iter()
            .filter(|&k| meta.pieces[k].bound.overlaps(rect))
            .collect()
    }

    /// Piece-local exact doubled-integer lookup of the cells of `owners` on
    /// `layer` whose closed rectangles hold `(x2 / 2, y2 / 2)`, preserving
    /// translation invariance past `2^52 nm` and raising `Overflow` when
    /// `floor(coord) + 1` exceeds `i64`, while charging BVH traversal against
    /// `visits_left`.
    #[allow(clippy::too_many_arguments)]
    fn at_exact_in_pieces(
        &self,
        layer: &str,
        owners: &[usize],
        x2: i128,
        y2: i128,
        pin_count: usize,
        limit: usize,
        visits_left: &mut usize,
    ) -> Result<Vec<usize>, Raised> {
        let (fx, fy) = (x2.div_euclid(2), y2.div_euclid(2));
        for nm in [fx, fy, fx + 1, fy + 1] {
            i64::try_from(nm).map_err(|_| {
                Raised::Overflow(format!("{nm}: an edge past the 64 bits that a Rect holds"))
            })?;
        }
        let step_cost = owners.len().max(1);
        if step_cost > *visits_left {
            *visits_left = 0;
            return Err(Raised::Memory(format!(
                "net {}, layer {layer} ({pin_count} pins, pin attachment): too many spatial \
                 visits (more than {limit} visits)",
                self.net,
            )));
        }
        *visits_left -= step_cost;
        let Some(meshes) = self.meshes.get(layer) else {
            return Ok(Vec::new());
        };
        let mut nodes = Vec::new();
        for &idx in owners {
            let (raw, first) = &meshes[idx];
            let cells = raw.mesh.at_exact_budgeted(x2, y2, visits_left).map_err(|()| {
                Raised::Memory(format!(
                    "net {}, layer {layer} ({pin_count} pins, pin attachment): too many spatial \
                     visits (more than {limit} visits)",
                    self.net,
                ))
            })?;
            for k in cells {
                nodes.push(first + k);
            }
        }
        Ok(nodes)
    }

    #[allow(clippy::too_many_arguments)]
    fn point_exact_in_pieces(
        &mut self,
        layer: &str,
        owners: &[usize],
        x2: i128,
        y2: i128,
        pin_count: usize,
        limit: usize,
        visits_left: &mut usize,
    ) -> Result<Option<usize>, Raised> {
        let nodes =
            self.at_exact_in_pieces(layer, owners, x2, y2, pin_count, limit, visits_left)?;
        Ok(self.joined(&nodes))
    }

    fn implant(&self, k: usize) -> Result<String, Raised> {
        let rect = &self.shapes[k].rect;
        let mut found: Vec<&str> = (self.implants.near(rect).into_iter())
            .filter(|&j| self.shapes[j].rect.overlaps(rect))
            .map(|j| &*self.shapes[j].layer)
            .collect();
        found.sort_unstable();
        found.dedup();
        if found.len() != 1 {
            let named = if found.is_empty() {
                "no implant".to_string()
            } else {
                found.join(" and ")
            };
            return Err(Raised::Electromigration(format!(
                "the contact of {} at {rect} is on diffusion with {named}, not one",
                self.net
            )));
        }
        Ok(found[0].to_string())
    }

    fn cut_planning_budget_error(
        &self,
        layer: &str,
        cuts: usize,
        max_visits: usize,
    ) -> PlanCutsOutcome<'a> {
        PlanCutsOutcome::BudgetExceeded(format!(
            "net {}, layer {layer} (0 shapes, {cuts} cuts, cut planning): too many spatial \
             visits (more than {max_visits} visits)",
            self.net,
        ))
    }

    fn cut_planning_build_work_error(
        &self,
        layer: &str,
        cuts: usize,
        max_build_work: usize,
    ) -> PlanCutsOutcome<'a> {
        PlanCutsOutcome::BudgetExceeded(format!(
            "net {}, layer {layer} (0 shapes, {cuts} cuts, cut planning): too much BVH build \
             work (more than {max_build_work} steps)",
            self.net,
        ))
    }

    fn group_cuts_by_layer(
        &self,
        cut_members: &[usize],
        layer_bvhs: &HashMap<&'a str, footprint::RectBvh>,
        visit_budget: &mut usize,
    ) -> Result<GroupedCuts<'a>, &'a str> {
        let mut by_layer: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
        let mut below_info: HashMap<usize, (Option<usize>, &'a str)> = HashMap::new();
        for &k in cut_members {
            let layer: &'a str = &self.shapes[k].layer;
            let cut = &self.rules.cuts[layer];
            let rect = self.shapes[k].rect;
            let Some(above_bvh) = layer_bvhs.get(cut.above.as_str()) else {
                continue;
            };
            let has_above = above_bvh
                .any_overlapping_budgeted(&rect, visit_budget, |_| false, |_, _, _| true)
                .map_err(|()| layer)?;
            if !has_above {
                continue;
            }
            let mut below_found: Option<(Option<usize>, &'a str)> = None;
            for b in &cut.below {
                let b_str: &'a str = b.as_str();
                if !self.node_layers.contains(&b_str) {
                    continue;
                }
                let Some(bvh) = layer_bvhs.get(b_str) else {
                    continue;
                };
                if let Some(j) = bvh
                    .min_overlapping_item_budgeted(&rect, visit_budget)
                    .map_err(|()| layer)?
                {
                    below_found = Some((Some(self.region_of[&j]), b_str));
                    break;
                }
            }
            if below_found.is_none() {
                for b in &cut.below {
                    let b_str: &'a str = b.as_str();
                    if self.node_layers.contains(&b_str) {
                        continue;
                    }
                    let Some(bvh) = layer_bvhs.get(b_str) else {
                        continue;
                    };
                    if bvh
                        .any_overlapping_budgeted(&rect, visit_budget, |_| false, |_, _, _| true)
                        .map_err(|()| layer)?
                    {
                        below_found = Some((None, b_str));
                        break;
                    }
                }
            }
            let Some((below_region, below_layer)) = below_found else {
                continue;
            };
            below_info.insert(k, (below_region, below_layer));
            let key = match below_region {
                Some(region) => format!("region {region}"),
                None => below_layer.to_string(),
            };
            by_layer
                .entry((layer.to_string(), key))
                .or_default()
                .push(k);
        }
        Ok(GroupedCuts {
            by_layer,
            below_info,
        })
    }

    fn compact_cut_cluster(
        &self,
        cluster: Vec<usize>,
        cut: &CutRule,
        layer_bvhs: &HashMap<&'a str, footprint::RectBvh>,
        visit_budget: &mut usize,
    ) -> Result<Vec<Vec<usize>>, ()> {
        if cluster.len() <= 1 {
            return Ok(vec![cluster]);
        }
        let bound =
            Rect::bounding(cluster.iter().map(|&k| self.shapes[k].rect)).expect("cluster cuts");
        let (w, h) = bound.spans();
        let need = w.max(h) as u64;
        for &k in &cluster {
            let cut_rect = self.shapes[k].rect;
            for layer_name in cut
                .below
                .iter()
                .map(String::as_str)
                .chain(std::iter::once(cut.above.as_str()))
            {
                let Some(bvh) = layer_bvhs.get(layer_name) else {
                    continue;
                };
                if bvh.any_overlapping_with_min_span_budgeted(&cut_rect, need, visit_budget)? {
                    return Ok(vec![cluster]);
                }
            }
        }
        Ok(cluster.into_iter().map(|k| vec![k]).collect())
    }

    /// Runs cut grouping (`by_layer`), `checked_grown` + dual-tree BVH
    /// clustering, and compaction once before meshing under a hard spatial
    /// visit budget, recording `Vec<PlannedCutArray>` in exact `by_layer` /
    /// cluster order without changing attachment order.
    ///
    /// If `max_visits` is exhausted before meshing, returns
    /// `PlanCutsOutcome::BudgetExceeded` so `Builder::new_with_budget` can
    /// proceed directly to raw meshing (letting fast mesh refusals such as
    /// `MOST_LINES` run first) and defer the spatial-budget refusal until
    /// `Builder::cuts()`.
    fn plan_cuts_with_budget(&self, max_visits: usize) -> Result<PlanCutsOutcome<'a>, Raised> {
        let mut cut_members: Vec<usize> = Vec::new();
        let mut needed_layers: HashSet<&'a str> = HashSet::new();
        for &k in &self.members {
            let layer = &*self.shapes[k].layer;
            if let Some(cut) = self.rules.cuts.get(layer) {
                cut_members.push(k);
                needed_layers.insert(cut.above.as_str());
                for b in &cut.below {
                    needed_layers.insert(b.as_str());
                }
            }
        }
        if cut_members.is_empty() {
            return Ok(PlanCutsOutcome::Planned(Vec::new()));
        }

        let max_build_work = max_visits.saturating_mul(footprint::BVH_BUILD_WORK_PER_VISIT);
        let mut build_work_budget = max_build_work;
        let mut visit_budget = max_visits;
        let mut layer_counts: HashMap<&'a str, usize> = HashMap::new();
        for &k in &self.members {
            let layer = &*self.shapes[k].layer;
            if needed_layers.contains(layer) {
                *layer_counts.entry(layer).or_default() += 1;
            }
        }
        let layer_bvh_cost = layer_counts.values().fold(0usize, |acc, &n| {
            acc.saturating_add(exact::symmetric_bvh_build_steps(n))
        });
        if layer_bvh_cost > build_work_budget {
            let first_cut_layer = cut_members
                .iter()
                .map(|&k| &*self.shapes[k].layer)
                .min()
                .expect("cut_members is non-empty");
            return Ok(self.cut_planning_build_work_error(
                first_cut_layer,
                cut_members.len(),
                max_build_work,
            ));
        }
        build_work_budget -= layer_bvh_cost;

        let mut layer_items: HashMap<&'a str, Vec<(Rect, usize, usize)>> = HashMap::new();
        for &k in &self.members {
            let layer = &*self.shapes[k].layer;
            if needed_layers.contains(layer) {
                layer_items
                    .entry(layer)
                    .or_default()
                    .push((self.shapes[k].rect, k, 0));
            }
        }
        let layer_bvhs: HashMap<&'a str, footprint::RectBvh> = layer_items
            .into_iter()
            .map(|(layer, items)| (layer, footprint::RectBvh::build_tagged(items)))
            .collect();
        let GroupedCuts {
            by_layer,
            below_info,
        } = match self.group_cuts_by_layer(&cut_members, &layer_bvhs, &mut visit_budget) {
            Ok(grouped) => grouped,
            Err(layer) => {
                return Ok(self.cut_planning_budget_error(layer, cut_members.len(), max_visits));
            }
        };

        let mut planned_cuts = Vec::new();
        for ((layer, _), ks) in by_layer {
            let cut = &self.rules.cuts[&layer];
            let gap = cut.space_nm.max(cut.array_space_nm);
            let mut arrays = match footprint::cluster_indexed_rects_within_gap_with_work_budget(
                ks.len(),
                |i| self.shapes[ks[i]].rect,
                gap,
                &mut visit_budget,
                &mut build_work_budget,
            )? {
                Ok(arrays) => arrays,
                Err(footprint::ClusterBudgetExceeded::Visits) => {
                    return Ok(self.cut_planning_budget_error(&layer, ks.len(), max_visits));
                }
                Err(footprint::ClusterBudgetExceeded::BuildWork) => {
                    return Ok(self.cut_planning_build_work_error(
                        &layer,
                        ks.len(),
                        max_build_work,
                    ));
                }
            };
            let mut clusters: Vec<Vec<usize>> = Vec::new();
            let mut cluster_of: HashMap<usize, usize> = HashMap::new();
            for (pos, &k) in ks.iter().enumerate() {
                let root = arrays.find(pos);
                let at = *cluster_of.entry(root).or_insert_with(|| {
                    clusters.push(Vec::new());
                    clusters.len() - 1
                });
                clusters[at].push(k);
            }
            let above_layer: &'a str = cut.above.as_str();
            for cluster in clusters {
                let Ok(arrays_out) =
                    self.compact_cut_cluster(cluster, cut, &layer_bvhs, &mut visit_budget)
                else {
                    return Ok(self.cut_planning_budget_error(&layer, ks.len(), max_visits));
                };
                for array in arrays_out {
                    let first = array[0];
                    let cut_layer: &'a str = &self.shapes[first].layer;
                    let (below_region, below_layer) = below_info[&first];
                    let bound =
                        Rect::bounding(array.iter().map(|&k| self.shapes[k].rect)).expect("cuts");
                    planned_cuts.push(footprint::PlannedCutArray {
                        cut_layer,
                        below_layer,
                        above_layer,
                        below_region,
                        shapes: array,
                        bound,
                        gap,
                        footprinted_below: false,
                        footprinted_above: false,
                    });
                }
            }
        }
        Ok(PlanCutsOutcome::Planned(planned_cuts))
    }

    fn count_under_visits(
        &self,
        layer: &str,
        rect: &Rect,
        pieces: &[usize],
        visits_left: &mut usize,
    ) -> bool {
        let Some(meshes) = self.meshes.get(layer) else {
            return true;
        };
        for &idx in pieces {
            if !meshes[idx]
                .0
                .mesh
                .count_over_visits_budgeted(rect, visits_left)
            {
                return false;
            }
        }
        true
    }

    fn dedup_side_rects(
        &self,
        layer: &'a str,
        array: &[usize],
        cut_count: usize,
        visits_left: &mut usize,
    ) -> Result<Vec<Rect>, CutAttachFail<'a>> {
        if array.len() <= 1 {
            return Ok(array.iter().map(|&k| self.shapes[k].rect).collect());
        }
        let dedup_cost = array
            .len()
            .saturating_add(exact::sort_step_cost(array.len()));
        if dedup_cost > *visits_left {
            *visits_left = 0;
            return Err(CutAttachFail::Visits {
                layer,
                cuts: cut_count,
            });
        }
        *visits_left -= dedup_cost;
        let mut unique_rects: Vec<Rect> = array.iter().map(|&k| self.shapes[k].rect).collect();
        unique_rects.sort_unstable_by_key(|r| (r.x0, r.y0, r.x1, r.y1));
        unique_rects.dedup();
        Ok(unique_rects)
    }

    fn count_rect_under_visits(&self, layer: &str, rect: &Rect, visits_left: &mut usize) -> bool {
        let pieces = self.near_piece_indices(layer, rect);
        let step_cost = pieces.len().max(1);
        if step_cost > *visits_left {
            *visits_left = 0;
            return false;
        }
        *visits_left -= step_cost;
        self.count_under_visits(layer, rect, &pieces, visits_left)
    }

    fn count_side_visits(
        &self,
        layer: &'a str,
        array: &[usize],
        footprint: Option<Rect>,
        cut_count: usize,
        visits_left: &mut usize,
    ) -> bool {
        if let Some(bound) = footprint {
            return self.count_rect_under_visits(layer, &bound, visits_left);
        }
        let Ok(unique_rects) = self.dedup_side_rects(layer, array, cut_count, visits_left) else {
            return false;
        };
        unique_rects
            .iter()
            .all(|r| self.count_rect_under_visits(layer, r, visits_left))
    }

    fn join_under_budgeted(
        &mut self,
        layer: &'a str,
        rect: &Rect,
        cut_count: usize,
        root: &mut Option<usize>,
        budget: &mut CutAttachBudget,
    ) -> Result<(), CutAttachFail<'a>> {
        let pieces = self.near_piece_indices(layer, rect);
        let step_cost = pieces.len().max(1);
        if step_cost > budget.visits_left {
            budget.visits_left = 0;
            return Err(CutAttachFail::Visits {
                layer,
                cuts: cut_count,
            });
        }
        budget.visits_left -= step_cost;
        for (pi, &idx) in pieces.iter().enumerate() {
            let (first, res) = {
                let (raw, first) = &self.meshes[layer][idx];
                (
                    *first,
                    raw.mesh.over_unordered_budgeted(
                        rect,
                        &mut budget.visits_left,
                        &mut budget.contacts_left,
                    ),
                )
            };
            match res {
                Ok(cells) => {
                    for k in cells {
                        let node = first + k;
                        match *root {
                            None => *root = Some(node),
                            Some(r) => {
                                self.nodes.union(r, node);
                                *root = Some(r.min(node));
                            }
                        }
                    }
                }
                Err(footprint::OverlapBudgetExceeded::Visits) => {
                    return Err(CutAttachFail::Visits {
                        layer,
                        cuts: cut_count,
                    });
                }
                Err(footprint::OverlapBudgetExceeded::Pairs) => {
                    if !self.count_under_visits(
                        layer,
                        rect,
                        &pieces[pi + 1..],
                        &mut budget.visits_left,
                    ) {
                        return Err(CutAttachFail::Visits {
                            layer,
                            cuts: cut_count,
                        });
                    }
                    return Err(CutAttachFail::Pairs {
                        layer,
                        cuts: cut_count,
                        check_above: false,
                        shapes_if_check_above: Vec::new(),
                    });
                }
            }
        }
        Ok(())
    }

    fn side_planned_budgeted(
        &mut self,
        layer: &'a str,
        array: &[usize],
        footprint: Option<Rect>,
        cut_count: usize,
        budget: &mut CutAttachBudget,
    ) -> Result<usize, CutAttachFail<'a>> {
        let mut root = None;
        if let Some(bound) = footprint {
            self.join_under_budgeted(layer, &bound, cut_count, &mut root, budget)?;
        } else {
            let unique_rects =
                self.dedup_side_rects(layer, array, cut_count, &mut budget.visits_left)?;
            for (ri, r) in unique_rects.iter().enumerate() {
                match self.join_under_budgeted(layer, r, cut_count, &mut root, budget) {
                    Ok(()) => {}
                    Err(CutAttachFail::Pairs { layer, cuts, .. }) => {
                        for rem in &unique_rects[ri + 1..] {
                            if !self.count_rect_under_visits(layer, rem, &mut budget.visits_left) {
                                return Err(CutAttachFail::Visits { layer, cuts });
                            }
                        }
                        return Err(CutAttachFail::Pairs {
                            layer,
                            cuts,
                            check_above: false,
                            shapes_if_check_above: Vec::new(),
                        });
                    }
                    Err(other) => return Err(other),
                }
            }
        }
        root.ok_or_else(|| {
            CutAttachFail::Raised(Raised::Assertion(format!(
                "{}'s cuts at {} are on no {layer}",
                self.net, self.shapes[array[0]].rect
            )))
        })
    }

    #[cfg(test)]
    fn side(&mut self, layer: &'a str, array: &[usize]) -> Result<usize, Raised> {
        let mut budget = CutAttachBudget {
            visit_limit: self.cut_visit_limit,
            contact_limit: self.cut_contact_limit,
            visits_left: self.cut_visit_limit,
            contacts_left: self.cut_contact_limit,
        };
        self.side_planned_budgeted(layer, array, None, array.len(), &mut budget)
            .map_err(|fail| self.format_cut_attach_error(fail, &budget))
    }

    fn format_cut_attach_error(&self, fail: CutAttachFail<'a>, budget: &CutAttachBudget) -> Raised {
        match fail {
            CutAttachFail::Raised(err) => err,
            CutAttachFail::Visits { layer, cuts } => Raised::Memory(format!(
                "net {}, layer {layer} ({cuts} cuts, cut attachment): too many spatial visits \
                 (more than {} visits)",
                self.net, budget.visit_limit
            )),
            CutAttachFail::Pairs { layer, cuts, .. } => Raised::Memory(format!(
                "net {}, layer {layer} ({cuts} cuts, cut attachment): too many cut-cell contacts \
                 (more than {} entries)",
                self.net, budget.contact_limit
            )),
        }
    }

    fn finish_remaining_cut_visits(
        &self,
        pending_above: Option<(&'a str, &[usize], Option<Rect>)>,
        remaining: impl Iterator<Item = footprint::PlannedCutArray<'a>>,
        total_cuts: usize,
        visits_left: &mut usize,
    ) -> Option<&'a str> {
        if let Some((above_layer, above_shapes, above_footprint)) = pending_above
            && !self.count_side_visits(
                above_layer,
                above_shapes,
                above_footprint,
                total_cuts,
                visits_left,
            )
        {
            return Some(above_layer);
        }
        for rem in remaining {
            if rem.below_region.is_none()
                && !self.count_side_visits(
                    rem.below_layer,
                    &rem.shapes,
                    rem.footprinted_below.then_some(rem.bound),
                    total_cuts,
                    visits_left,
                )
            {
                return Some(rem.below_layer);
            }
            if !self.count_side_visits(
                rem.above_layer,
                &rem.shapes,
                rem.footprinted_above.then_some(rem.bound),
                total_cuts,
                visits_left,
            ) {
                return Some(rem.above_layer);
            }
        }
        None
    }

    fn cuts(&mut self) -> Result<(), Raised> {
        let Some(planned_cuts) = self.planned_cuts.take() else {
            let msg = self.plan_cuts_refusal.take().unwrap_or_else(|| {
                format!(
                    "net {}: cut planning spatial visit limit exceeded",
                    self.net
                )
            });
            return Err(Raised::Memory(msg));
        };
        let total_cuts: usize = planned_cuts.iter().map(|p| p.shapes.len()).sum();
        let mut budget = CutAttachBudget {
            visit_limit: self.cut_visit_limit,
            contact_limit: self.cut_contact_limit,
            visits_left: self.cut_visit_limit,
            contacts_left: self.cut_contact_limit,
        };
        let mut iter = planned_cuts.into_iter();
        while let Some(planned) = iter.next() {
            let above_layer = planned.above_layer;
            let above_fp = planned.footprinted_above.then_some(planned.bound);
            match self.attach_planned_budgeted(planned, total_cuts, &mut budget) {
                Ok(()) => {}
                Err(CutAttachFail::Pairs {
                    layer,
                    cuts,
                    check_above,
                    shapes_if_check_above,
                }) => {
                    if let Some(visit_layer) = self.finish_remaining_cut_visits(
                        check_above.then_some((above_layer, &shapes_if_check_above, above_fp)),
                        iter,
                        total_cuts,
                        &mut budget.visits_left,
                    ) {
                        return Err(self.format_cut_attach_error(
                            CutAttachFail::Visits {
                                layer: visit_layer,
                                cuts,
                            },
                            &budget,
                        ));
                    }
                    return Err(self.format_cut_attach_error(
                        CutAttachFail::Pairs {
                            layer,
                            cuts,
                            check_above: false,
                            shapes_if_check_above: Vec::new(),
                        },
                        &budget,
                    ));
                }
                Err(fail) => return Err(self.format_cut_attach_error(fail, &budget)),
            }
        }
        Ok(())
    }

    fn contact(&mut self, key: i64, node: usize, amount: Amount) {
        let at = match self.contact_at.get(&key) {
            Some(&at) => at,
            None => {
                self.contact_at.insert(key, self.contacts.len());
                self.contacts.push((key, Vec::new()));
                self.contacts.len() - 1
            }
        };
        self.contacts[at].1.push((node, amount));
    }

    fn attach_planned_budgeted(
        &mut self,
        planned: footprint::PlannedCutArray<'a>,
        total_cuts: usize,
        budget: &mut CutAttachBudget,
    ) -> Result<(), CutAttachFail<'a>> {
        let first = planned.shapes[0];
        let mut implant = String::new();
        let below = match planned.below_region {
            Some(region) => {
                let node = self.nodes.add();
                self.contact(
                    region as i64,
                    node,
                    Amount::Int(planned.shapes.len() as i128),
                );
                if planned.below_layer != "poly" {
                    implant = self.implant(first).map_err(CutAttachFail::Raised)?;
                }
                node
            }
            None => match self.side_planned_budgeted(
                planned.below_layer,
                &planned.shapes,
                planned.footprinted_below.then_some(planned.bound),
                total_cuts,
                budget,
            ) {
                Ok(node) => node,
                Err(CutAttachFail::Pairs { layer, cuts, .. }) => {
                    return Err(CutAttachFail::Pairs {
                        layer,
                        cuts,
                        check_above: true,
                        shapes_if_check_above: planned.shapes,
                    });
                }
                Err(other) => return Err(other),
            },
        };
        let above = self.side_planned_budgeted(
            planned.above_layer,
            &planned.shapes,
            planned.footprinted_above.then_some(planned.bound),
            total_cuts,
            budget,
        )?;
        if self.layer_sections(planned.below_layer).has_sections()
            && self.meshes.contains_key(planned.below_layer)
        {
            self.cut_nodes
                .entry(planned.below_layer.to_string())
                .or_default()
                .push(below);
        }
        if self.layer_sections(planned.above_layer).has_sections() {
            self.cut_nodes
                .entry(planned.above_layer.to_string())
                .or_default()
                .push(above);
        }
        let bound = planned.bound;
        self.ends.push((below, above));
        self.cuts.push(Cut {
            layer: planned.cut_layer.to_string(),
            below: planned.below_layer.to_string(),
            implant,
            x_nm: (i128::from(bound.x0) + i128::from(bound.x1)) as f64 / 2.0,
            y_nm: (i128::from(bound.y0) + i128::from(bound.y1)) as f64 / 2.0,
            shapes: planned.shapes,
        });
        Ok(())
    }

    /// `_faces`: the cells of each plate's mesh over where the current
    /// enters it, each weighted by its exact piece-local overlap area (invariant
    /// to world translation even past `2^52 nm`), bounded by
    /// `face_contact_limit` on both spatial visits and emitted contacts, and
    /// recording `Face`-touched nodes for final-root section collapse and
    /// diagonal pruning.
    fn faces(&mut self) -> Result<(), Raised> {
        if self.faces.is_empty() {
            return Ok(());
        }
        let visit_limit = self.face_visit_limit;
        let contact_limit = self.face_contact_limit;
        let mut visits_left = visit_limit;
        let mut contacts_left = contact_limit;
        let faces = self.faces.clone();
        let face_pieces = std::mem::take(&mut self.face_pieces);
        for (fi, face) in faces.iter().enumerate() {
            let r = face.rect;
            let mut found = Vec::new();
            let layer: &str = &face.layer;
            let owners = face_pieces.get(&fi).map(Vec::as_slice).unwrap_or(&[]);
            let step_cost = owners.len().max(1);
            if step_cost > visits_left {
                return Err(Raised::Memory(format!(
                    "net {}, layer {} ({} faces, source attachment): too many spatial \
                     visits (more than {visit_limit} visits)",
                    self.net,
                    face.layer,
                    faces.len(),
                )));
            }
            visits_left -= step_cost;
            if let Some(meshes) = self.meshes.get(layer) {
                for &idx in owners {
                    let (raw, first) = &meshes[idx];
                    let cells = raw
                        .mesh
                        .over_budgeted(&r, &mut visits_left, &mut contacts_left)
                        .map_err(|err| match err {
                            footprint::OverlapBudgetExceeded::Visits => Raised::Memory(format!(
                                "net {}, layer {} ({} faces, source attachment): too many spatial \
                                 visits (more than {visit_limit} visits)",
                                self.net,
                                face.layer,
                                faces.len(),
                            )),
                            footprint::OverlapBudgetExceeded::Pairs => Raised::Memory(format!(
                                "net {}, layer {} ({} faces, source attachment): too many \
                                 face-cell contacts (more than {contact_limit} entries)",
                                self.net,
                                face.layer,
                                faces.len(),
                            )),
                        })?;
                    for k in cells {
                        let area = raw.mesh.local_overlap_area(k, &r);
                        found.push((first + k, area));
                    }
                }
            }
            let record_face_nodes = self.layer_sections(&face.layer).has_sections();
            for (node, area) in found {
                if record_face_nodes {
                    self.face_nodes
                        .entry(face.layer.to_string())
                        .or_default()
                        .push(node);
                }
                self.contact(face.key, node, area);
            }
        }
        Ok(())
    }

    fn pins(&mut self) -> Result<Vec<[Exit; 3]>, Raised> {
        if self.pins.is_empty() {
            return Ok(Vec::new());
        }
        let limit = self.face_visit_limit;
        let mut visits_left = limit;
        let pins = self.pins.clone();
        let pin_has_under = std::mem::take(&mut self.pin_has_under);
        let pin_exit_pieces = std::mem::take(&mut self.pin_exit_pieces);
        let empty_exits: [Vec<usize>; 3] = Default::default();
        let mut exits = Vec::with_capacity(pins.len());
        for (pi, pin) in pins.iter().enumerate() {
            let exit_pieces = pin_exit_pieces.get(&pi).unwrap_or(&empty_exits);
            exits.push(self.pin(
                pin,
                pin_has_under.contains(&pi),
                exit_pieces,
                pins.len(),
                limit,
                &mut visits_left,
            )?);
        }
        Ok(exits)
    }

    fn pin(
        &mut self,
        pin: &Pin,
        has_under: bool,
        exit_pieces: &[Vec<usize>; 3],
        pin_count: usize,
        limit: usize,
        visits_left: &mut usize,
    ) -> Result<[Exit; 3], Raised> {
        let r = &pin.rect;
        let place = format!("pin {} {r}", pin.layer);
        if !has_under {
            return Err(Raised::Electromigration(format!(
                "the {place} of {} has no {} of its net under it",
                self.net, pin.layer
            )));
        }
        let mut found = Vec::new();
        for (ei, ((px, py), exact, name)) in pin_exits(r).into_iter().enumerate() {
            let Some(node) = self.point_exact_in_pieces(
                &pin.layer,
                &exit_pieces[ei],
                exact.0,
                exact.1,
                pin_count,
                limit,
                visits_left,
            )?
            else {
                return Err(Raised::Electromigration(format!(
                    "the {place} of {}: its {name}, at ({}, {}) um, where the check has the \
                     current leave it, is over none of its net's {}",
                    self.net,
                    general(px / 1000.0, 4),
                    general(py / 1000.0, 4),
                    pin.layer
                )));
            };
            if self.layer_sections(&pin.layer).has_sections() {
                self.pin_points
                    .entry(pin.layer.to_string())
                    .or_default()
                    .push((node, exact));
            }
            found.push(Exit {
                nodes: vec![node as i64],
                name: format!("{place} alone, at its {name}"),
            });
        }
        let [middle, low, high]: [Exit; 3] = found.try_into().expect("three exits");
        Ok([middle, low, high])
    }

    #[allow(clippy::too_many_arguments)]
    fn assemble_layer(
        &mut self,
        layer: &str,
        pieces: &[(RawMesh, usize)],
        meta: &LayerMeta,
        inputs: &LayerBuildInputs,
        numbers: &mut NodeNumbers,
        graph: &mut AssembledGraph,
        budget: &mut NetBudget<'_, '_>,
    ) -> Result<(), Raised> {
        graph.layers.push(layer.to_string());
        let layer_index = graph.layers.len() as i64 - 1;
        let layer_sections = self.layer_sections(layer);
        let with_layer_sections = layer_sections.has_sections();
        let configured_min_width_nm = self.rules.min_width_nm.get(layer).copied().unwrap_or(0);
        let layer_has_diags = pieces.iter().any(|(raw, _)| !raw.diagonals.is_empty());
        let layer_ctx = prepare_layer_sections_ctx(
            layer,
            self.net,
            layer_sections,
            with_layer_sections,
            layer_has_diags,
            inputs,
            &mut self.nodes,
            &mut budget.ortho,
            &mut budget.diag,
        )
        .map_err(|err| {
            let (bound, shapes, cuts) = layer_summary(meta);
            budget.map_diagonal_error(
                self.net,
                layer,
                RefusalScope::Layer {
                    bound,
                    pieces: pieces.len(),
                },
                shapes,
                Some(cuts),
                layer_mesh_counts(pieces),
                err,
            )
        })?;
        let mut found: Vec<BuiltSection> = Vec::new();
        for (idx, (raw, first)) in pieces.iter().enumerate() {
            let mesh = &raw.mesh;
            let offset = graph.face_layer.len();
            graph
                .face_layer
                .extend(std::iter::repeat_n(layer_index, mesh.a.len()));
            graph.factors.extend(&mesh.factor);
            for &k in &mesh.a {
                graph.a.push(numbers.number(&mut self.nodes, first + k));
            }
            for &k in &mesh.b {
                graph.b.push(numbers.number(&mut self.nodes, first + k));
            }
            if !with_layer_sections {
                continue;
            }
            let piece = meta.pieces[idx];
            let poly_min_width_nm = (layer == "poly").then_some(if configured_min_width_nm > 0 {
                configured_min_width_nm as f64
            } else {
                raw.least_piece as f64
            });
            found.extend(
                finalize_piece_sections(
                    raw,
                    *first,
                    offset,
                    &layer_ctx,
                    poly_min_width_nm,
                    &mut self.nodes,
                    numbers,
                    &mut budget.ortho,
                    &mut budget.diag,
                )
                .map_err(|err| {
                    budget.map_diagonal_error(
                        self.net,
                        layer,
                        RefusalScope::Piece(piece.bound),
                        piece.shapes,
                        Some(piece.cuts),
                        Some(PieceMeshCounts::from_mesh(mesh, raw.leaves)),
                        err,
                    )
                })?,
            );
        }
        if with_layer_sections {
            graph
                .sections
                .append_layer(layer, found, &mut budget.diag)
                .map_err(|err| {
                    let (bound, shapes, cuts) = layer_summary(meta);
                    budget.map_diagonal_error(
                        self.net,
                        layer,
                        RefusalScope::Layer {
                            bound,
                            pieces: pieces.len(),
                        },
                        shapes,
                        Some(cuts),
                        layer_mesh_counts(pieces),
                        err,
                    )
                })?;
        }
        Ok(())
    }

    #[cfg(test)]
    fn build(self, diagonal_budget: &mut DiagonalBudget) -> Result<Network, Raised> {
        let mut cell_budgets = CellBudgets::from_remaining(MOST_CELLS, *diagonal_budget);
        let mut net_budget = cell_budgets.start_net(self.net);
        let res = self.build_with_budget(&mut net_budget);
        *diagonal_budget = net_budget.diag;
        res
    }

    fn build_with_budget(mut self, budget: &mut NetBudget<'_, '_>) -> Result<Network, Raised> {
        self.cuts()?;
        self.faces()?;
        let exits = self.pins()?;
        let mut numbers = NodeNumbers::default();
        let ends = std::mem::take(&mut self.ends);
        let mut graph = AssembledGraph::with_cut_ends(&mut self.nodes, &mut numbers, ends);
        let meshes = std::mem::take(&mut self.meshes);
        let layer_meta = std::mem::take(&mut self.layer_meta);
        let empty_meta = LayerMeta::default();
        let inputs = LayerBuildInputs {
            pin_points: std::mem::take(&mut self.pin_points),
            cut_nodes: std::mem::take(&mut self.cut_nodes),
            face_nodes: std::mem::take(&mut self.face_nodes),
        };
        for (layer, pieces) in &meshes {
            let meta = layer_meta.get(layer).unwrap_or(&empty_meta);
            self.assemble_layer(
                layer,
                pieces,
                meta,
                &inputs,
                &mut numbers,
                &mut graph,
                budget,
            )?;
        }
        let pins = finalize_pins(&mut self.nodes, &mut numbers, exits);
        let contacts = finalize_contacts(
            &mut self.nodes,
            &mut numbers,
            std::mem::take(&mut self.contacts),
        );
        Ok(Network {
            net: self.net.to_string(),
            nodes: numbers.len(),
            a: graph.a,
            b: graph.b,
            cuts: self.cuts,
            layers: graph.layers,
            face_layer: graph.face_layer,
            face_factor: graph.factors,
            sections: graph.sections.sections,
            rows: graph.sections.rows,
            columns: graph.sections.columns,
            signs: graph.sections.signs,
            section_ends: graph.sections.section_ends,
            shapes: (self.rects.into_iter())
                .map(|(layer, ks)| (layer.to_string(), ks))
                .collect(),
            pins,
            contacts,
        })
    }
}

/// Assigns contiguous integer node IDs to union-find roots in first-seen order.
#[derive(Default)]
struct NodeNumbers {
    by_root: HashMap<usize, i64>,
}

impl NodeNumbers {
    fn number(&mut self, nodes: &mut Sets, node: usize) -> i64 {
        let root = nodes.find(node);
        let next = self.by_root.len() as i64;
        *self.by_root.entry(root).or_insert(next)
    }

    fn len(&self) -> usize {
        self.by_root.len()
    }
}

struct BuiltSection {
    span: Span,
    exact_at: Option<mesh::ExactWorldCoord>,
    faces: Vec<(usize, i8)>,
    ends: Option<(WeightedEnd, WeightedEnd)>,
}

#[derive(Default)]
struct AssembledSections {
    sections: Vec<Section>,
    rows: Vec<i64>,
    columns: Vec<i64>,
    signs: Vec<i8>,
    section_ends: Vec<SectionEnds>,
}

impl AssembledSections {
    /// Orders one wire layer's orthogonal and diagonal sections and appends
    /// their sparse face incidence rows and optional diagonal boundary ends.
    fn append_layer(
        &mut self,
        layer: &str,
        found: Vec<BuiltSection>,
        diagonal_budget: &mut DiagonalBudget,
    ) -> Result<(), Raised> {
        let diag_count = found
            .iter()
            .filter(|item| matches!(item.span, Span::Diagonal { .. }))
            .count();
        if diag_count > 0 {
            diagonal_budget
                .take_steps(diag_count.saturating_add(exact::sort_step_cost(diag_count)))?;
        }
        // Orthogonal sections always precede diagonal sections under
        // `cmp_span_with_exact`; keep orthogonal sorting untouched while
        // budgeting all diagonal section ordering across pieces.
        let mut ortho = Vec::with_capacity(found.len() - diag_count);
        let mut diags = Vec::with_capacity(diag_count);
        for item in found {
            if matches!(item.span, Span::Diagonal { .. }) {
                diags.push(item);
            } else {
                ortho.push(item);
            }
        }
        ortho.sort_by(|x, y| mesh::cmp_span_with_exact(x.span, x.exact_at, y.span, y.exact_at));
        if diags.len() > 1 {
            diags.sort_by(|a, b| a.span.cmp_key(b.span));
        }
        for item in ortho.into_iter().chain(diags) {
            let section = self.sections.len();
            self.rows
                .extend(std::iter::repeat_n(section as i64, item.faces.len()));
            self.columns
                .extend(item.faces.iter().map(|&(f, _)| f as i64));
            self.signs.extend(item.faces.iter().map(|&(_, sign)| sign));
            if let Some((low, high)) = item.ends {
                self.section_ends.push(SectionEnds { section, low, high });
            }
            self.sections.push(Section {
                layer: layer.to_string(),
                span: item.span,
                exact_at: item.exact_at,
            });
        }
        Ok(())
    }
}

#[derive(Default)]
struct AssembledGraph {
    a: Vec<i64>,
    b: Vec<i64>,
    layers: Vec<String>,
    face_layer: Vec<i64>,
    factors: Vec<f64>,
    sections: AssembledSections,
}

impl AssembledGraph {
    fn with_cut_ends(
        nodes: &mut Sets,
        numbers: &mut NodeNumbers,
        ends: Vec<(usize, usize)>,
    ) -> Self {
        let a: Vec<i64> = ends
            .iter()
            .map(|&(below, _)| numbers.number(nodes, below))
            .collect();
        let b: Vec<i64> = ends
            .iter()
            .map(|&(_, above)| numbers.number(nodes, above))
            .collect();
        Self {
            a,
            b,
            ..Self::default()
        }
    }
}

struct LayerBuildInputs {
    pin_points: HashMap<String, Vec<PinPoint>>,
    cut_nodes: HashMap<String, Vec<usize>>,
    face_nodes: HashMap<String, Vec<usize>>,
}

struct LayerSectionsContext<'b> {
    layer: &'b str,
    net: &'b str,
    layer_sections: LayerSections,
    pins_by_root: HashMap<usize, Vec<(i128, i128)>>,
    cut_roots: HashSet<usize>,
    face_roots: HashSet<usize>,
}

/// Resolves pin, cut, and `Face` union-find roots for one wire layer's
/// post-cut orthogonal and diagonal cross-section finalization.
#[allow(clippy::too_many_arguments)]
fn prepare_layer_sections_ctx<'b>(
    layer: &'b str,
    net: &'b str,
    layer_sections: LayerSections,
    with_layer_sections: bool,
    layer_has_diags: bool,
    inputs: &LayerBuildInputs,
    nodes: &mut Sets,
    ortho_budget: &mut OrthoBudget,
    diag_budget: &mut DiagonalBudget,
) -> Result<LayerSectionsContext<'b>, Raised> {
    let mut pins_by_root: HashMap<usize, Vec<(i128, i128)>> = HashMap::new();
    let mut cut_roots: HashSet<usize> = HashSet::new();
    let mut face_roots: HashSet<usize> = HashSet::new();
    if with_layer_sections {
        if let Some(layer_pins) = inputs.pin_points.get(layer) {
            if layer_has_diags {
                diag_budget.take_steps(layer_pins.len())?;
            } else {
                ortho_budget.take_steps(layer_pins.len())?;
            }
            for &(node, pt) in layer_pins {
                let root = nodes.find(node);
                pins_by_root.entry(root).or_default().push(pt);
            }
        }
        if let Some(layer_cuts) = inputs.cut_nodes.get(layer) {
            if layer_has_diags {
                diag_budget.take_steps(layer_cuts.len())?;
            } else {
                ortho_budget.take_steps(layer_cuts.len())?;
            }
            for &node in layer_cuts {
                cut_roots.insert(nodes.find(node));
            }
        }
        if let Some(layer_faces) = inputs.face_nodes.get(layer) {
            if layer_has_diags {
                diag_budget.take_steps(layer_faces.len())?;
            } else {
                ortho_budget.take_steps(layer_faces.len())?;
            }
            for &node in layer_faces {
                face_roots.insert(nodes.find(node));
            }
        }
    }
    Ok(LayerSectionsContext {
        layer,
        net,
        layer_sections,
        pins_by_root,
        cut_roots,
        face_roots,
    })
}

fn section_end_remap_cost(n: usize) -> usize {
    n.saturating_add(exact::sort_step_cost(n))
}

fn map_section_end(
    nodes: &mut Sets,
    numbers: &mut NodeNumbers,
    end: Vec<(i64, f64)>,
) -> WeightedEnd {
    let mut mapped: Vec<(i64, f64)> = end
        .into_iter()
        .map(|(root, w)| (numbers.number(nodes, root as usize), w))
        .collect();
    mapped.sort_unstable_by_key(|&(n, _)| n);
    mapped
}

fn charge_piece_section_end_remapping(
    finalized: &mesh::FinalizedSections,
    ortho_budget: &mut OrthoBudget,
    diag_budget: &mut DiagonalBudget,
) -> Result<(), Raised> {
    let ortho_end_steps: usize =
        finalized
            .ortho
            .iter()
            .fold(0usize, |acc, item| match &item.ends {
                Some((low, high)) if !low.is_empty() && !high.is_empty() => acc
                    .saturating_add(section_end_remap_cost(low.len()))
                    .saturating_add(section_end_remap_cost(high.len())),
                _ => acc,
            });
    let diag_end_steps: usize = finalized.diagonals.iter().fold(0usize, |acc, item| {
        if item.low_end.is_empty() && item.high_end.is_empty() {
            acc
        } else {
            acc.saturating_add(section_end_remap_cost(item.low_end.len()))
                .saturating_add(section_end_remap_cost(item.high_end.len()))
        }
    });
    ortho_budget.take_steps(ortho_end_steps)?;
    diag_budget.take_steps(diag_end_steps)?;
    Ok(())
}

/// Extracts final-root orthogonal cross-sections (with coboundary completion
/// and fixed-offset `poly` sampling) and finalizes diagonal cross-sections for
/// one meshed piece, mapping optional `SectionEnds` to final node IDs.
#[allow(clippy::too_many_arguments)]
fn finalize_piece_sections(
    raw: &RawMesh,
    first: usize,
    offset: usize,
    ctx: &LayerSectionsContext<'_>,
    poly_min_width_nm: Option<f64>,
    nodes: &mut Sets,
    numbers: &mut NodeNumbers,
    ortho_budget: &mut OrthoBudget,
    diag_budget: &mut DiagonalBudget,
) -> Result<Vec<BuiltSection>, Raised> {
    let finalized = raw.finalize_sections(
        ctx.layer,
        ctx.net,
        first,
        &mut |n| nodes.find(n),
        &ctx.cut_roots,
        &ctx.pins_by_root,
        &ctx.face_roots,
        ctx.layer_sections,
        poly_min_width_nm,
        ortho_budget,
        diag_budget,
    )?;
    charge_piece_section_end_remapping(&finalized, ortho_budget, diag_budget)?;
    let mut found = Vec::with_capacity(finalized.ortho.len() + finalized.diagonals.len());
    for item in finalized.ortho {
        let ends = match item.ends {
            Some((low, high)) if !low.is_empty() && !high.is_empty() => Some((
                map_section_end(nodes, numbers, low),
                map_section_end(nodes, numbers, high),
            )),
            _ => None,
        };
        found.push(BuiltSection {
            span: item.run.span,
            exact_at: item.run.exact_at,
            faces: item
                .run
                .faces
                .into_iter()
                .map(|(f, sign)| (offset + f, sign))
                .collect(),
            ends,
        });
    }
    for item in finalized.diagonals {
        let ends = if item.low_end.is_empty() && item.high_end.is_empty() {
            None
        } else {
            let low = map_section_end(nodes, numbers, item.low_end);
            let high = map_section_end(nodes, numbers, item.high_end);
            Some((low, high))
        };
        found.push(BuiltSection {
            span: item.run.span,
            exact_at: item.run.exact_at,
            faces: item
                .run
                .faces
                .into_iter()
                .map(|(f, sign)| (offset + f, sign))
                .collect(),
            ends,
        });
    }
    Ok(found)
}

fn finalize_pins(
    nodes: &mut Sets,
    numbers: &mut NodeNumbers,
    exits: Vec<[Exit; 3]>,
) -> Vec<[Exit; 3]> {
    exits
        .into_iter()
        .map(|exits| {
            exits.map(|e| Exit {
                nodes: e
                    .nodes
                    .iter()
                    .map(|&n| numbers.number(nodes, n as usize))
                    .collect(),
                name: e.name,
            })
        })
        .collect()
}

fn finalize_contacts(
    nodes: &mut Sets,
    numbers: &mut NodeNumbers,
    contacts: Vec<(i64, Vec<(usize, Amount)>)>,
) -> Vec<(i64, Vec<(i64, Amount)>)> {
    contacts
        .into_iter()
        .map(|(region, found)| {
            let found = found
                .into_iter()
                .map(|(node, amount)| (numbers.number(nodes, node), amount))
                .collect();
            (region, found)
        })
        .collect()
}

#[cfg(test)]
#[path = "network_tests.rs"]
mod tests;
