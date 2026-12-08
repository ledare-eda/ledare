// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Cross-subcell cut-choice check (`check`), called from `draw/lowering.rs`
//! right beside `heads_paired`, before CP-SAT lowering runs
//! (docs/internal/decisions/rows.md).
//!
//! When a placing layout pairs pins of placed cells (subcells or child blocks)
//! via a stick diagram's symmetry statements (`mirror_x`, `mirror_y`,
//! `half_turn`) or a procedural script's `correspondence` / `image`
//! (`Expanded.cell_pin_pairs`), this check compares the **stated** single-cut
//! choices reaching each paired pin inside its placed cell:
//!
//! 1. whole-net statements (`single_cuts` with empty `at`),
//! 2. named gate heads (`single_cuts.at` matching `NamedCut.head == true`),
//! 3. named routing vias (`single_cuts.at` matching `NamedCut.head == false`).
//!
//! Unstated solver outcomes (`single_vias`) and geometry-forced cuts
//! (`sized_cuts`) are not choices and are not compared here; redundant-cuts
//! sign-off handles them.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use buffa::Message;
use cell_rust_proto::ledare::{Geometry, NamedCut};
use cell_tree::Tree;
use circuit_rust_proto::ledare::{Instance, Module, Package, module};
use cut_connections::Index;
use draw_inputs::{Failure, Inputs};
use expansion_rust_proto::ledare::stick::Expanded;
use geometry::{Rect, Transform};
use parameters_rust_proto::ledare::SingleCuts;
use placement_rust_proto::ledare::rows::Placed;
use tech::Tech;

/// Unique identity of a placed cell's `Geometry` tree.
///
/// Two instances of the same child block (such as `XP | XN`, both `cdac`) share
/// one `CellKey::Block`, while each subcell call is its own `CellKey::Subcell`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum CellKey {
    Subcell(String),
    Block(String),
}

/// A `Tree` held either by reference from `Inputs.children` or owned after
/// decoding a subcell's `Library`.
enum HeldTree<'a> {
    Borrowed(&'a Tree),
    Owned(Tree),
}

impl HeldTree<'_> {
    fn tree(&self) -> &Tree {
        match self {
            HeldTree::Borrowed(tree) => tree,
            HeldTree::Owned(tree) => tree,
        }
    }
}

/// A placed cell loaded once per [`CellKey`].
struct LoadedCell<'a> {
    held: HeldTree<'a>,
    /// Module name for a placed child block; `None` for a subcell (whose own
    /// child-block instances live in the placing layout's top module).
    block_module: Option<String>,
    /// Whether any `Geometry` or `SubcellScope` in this cell's tree records
    /// any `single_cuts` statement at all.
    has_single_cuts: bool,
}

/// A placed cell's pin, keyed by its exact contact name in `Placed`.
struct PlacedPin {
    row: String,
    instance: String,
    cell: CellKey,
    is_subcell: bool,
    /// Net name inside the cell (`Geometry.pins[pin_index].net`).
    port: String,
    /// Net name in the placing layout (same as `port` for a subcell, or the
    /// instance's connected outer net for a child block).
    outer_net: String,
    /// Index of this pin in `Geometry.pins`.
    pin_index: usize,
}

/// One drawing scope collected while walking a cell's tree for a net.
struct ScopeInfo<'a> {
    /// Scope path within the placed cell (`""` for the cell's own drawing,
    /// `"inner"` for a flattened nested subcell, `"X1"` or `"X1/inner"` for a
    /// nested placed child block). Matches `NetShape.scope`.
    path: String,
    /// Scope path relative to the owning block (`""` for the block's own
    /// drawing, `"inner"` for a subcell flattened into that block). Used to
    /// format the owning block's `single_cuts.at` syntax.
    block_scope: String,
    /// Net name inside this drawing scope.
    local_net: String,
    /// Transform from this drawing scope's coordinates into the cell's top
    /// frame.
    transform: Transform,
    single_cuts: &'a [SingleCuts],
    named_cuts: &'a [NamedCut],
    procedural: bool,
    /// Whether this scope belongs to a placed child block rather than a
    /// subcell of the placing layout.
    in_block: bool,
    /// Block module name when `in_block` is true.
    block_name: String,
}

/// A flattened shape on the queried net inside a cell's tree.
struct NetShape {
    layer: String,
    rect: Rect,
    scope: String,
    is_cut: bool,
}

/// A whole-net `single_cuts` statement reaching a pin's component.
#[derive(Clone, Debug, PartialEq, Eq)]
struct WholeChoice {
    scope: String,
    local_net: String,
    nets: Vec<String>,
    procedural: bool,
    in_block: bool,
    block_name: String,
}

/// Classification of whole-net coverage over a pin's connected component.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum WholeKind {
    /// No touched scope states its net whole.
    #[default]
    None,
    /// At least one touched scope states its net whole, and every scope that
    /// draws a cut in the pin's connected component states its net whole.
    All,
    /// Some touched scopes state their net whole while other cut-bearing
    /// scopes in the same connected component do not.
    Partial { top: bool, nested: usize },
}

/// One stated single-cut head or routing via reaching a pin's connected
/// component.
#[derive(Clone, Debug, PartialEq, Eq)]
struct NamedChoice {
    scope: String,
    block_scope: String,
    name: String,
    local_net: String,
    nets: Vec<String>,
    layers: BTreeSet<String>,
    procedural: bool,
    in_block: bool,
    block_name: String,
}

/// Stated single-cut choices reaching one pin's electrical connected component.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct PinProfile {
    whole_kind: WholeKind,
    whole: Vec<WholeChoice>,
    heads: Vec<NamedChoice>,
    vias: Vec<NamedChoice>,
    /// Whether the top cell's own drawing is procedural.
    procedural: bool,
}

impl PinProfile {
    /// Whether `self` and `other` make the same stated cut choices.
    fn matches(&self, other: &PinProfile) -> bool {
        self.whole_kind == other.whole_kind
            && layer_multiset(&self.heads) == layer_multiset(&other.heads)
            && layer_multiset(&self.vias) == layer_multiset(&other.vias)
    }
}

/// Sorted multiset of cut-layer sets across named heads or vias.
fn layer_multiset(items: &[NamedChoice]) -> Vec<&BTreeSet<String>> {
    let mut sets: Vec<&BTreeSet<String>> = items.iter().map(|i| &i.layers).collect();
    sets.sort();
    sets
}

/// Cached per-(cell, port) connectivity and stated-choice analysis.
enum NetAnalysis {
    /// No scope connected to `port` states any `single_cuts` on it.
    Empty { procedural: bool },
    /// Per-pin connected-component root set and computed [`PinProfile`],
    /// keyed by `pin_index` in `Geometry.pins`.
    Analyzed(BTreeMap<usize, (BTreeSet<usize>, PinProfile)>),
}

/// Prefix `child` under `parent`, joining with `/` when both are non-empty.
fn within(parent: &str, child: &str) -> String {
    match (parent.is_empty(), child.is_empty()) {
        (true, _) => child.to_string(),
        (_, true) => parent.to_string(),
        (false, false) => format!("{parent}/{child}"),
    }
}

/// Instances of `module`'s netlist, empty for non-netlist modules.
fn netlist_instances(module: &Module) -> &[Instance] {
    match &module.body {
        Some(module::Body::Netlist(netlist)) => &netlist.instances,
        _ => &[],
    }
}

/// Whether any `Geometry` or nested `SubcellScope` in `tree` records any
/// `single_cuts` statement.
fn tree_has_single_cuts(tree: &Tree) -> bool {
    (0..tree.cells().len()).any(|at| {
        let g = tree.geometry(at);
        !g.single_cuts.is_empty() || g.subcells.iter().any(|s| !s.single_cuts.is_empty())
    })
}

/// Disjoint-set union-find, matching `finish/connectivity.rs`.
struct DisjointSets {
    parent: Vec<usize>,
}

impl DisjointSets {
    fn new(count: usize) -> DisjointSets {
        DisjointSets {
            parent: (0..count).collect(),
        }
    }

    fn find(&mut self, i: usize) -> usize {
        let mut root = i;
        while self.parent[root] != root {
            root = self.parent[root];
        }
        let mut at = i;
        while self.parent[at] != root {
            let next = self.parent[at];
            self.parent[at] = root;
            at = next;
        }
        root
    }

    fn union(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.parent[a.max(b)] = a.min(b);
        }
    }
}

/// Refuses any paired cell pins in `expanded.cell_pin_pairs` whose placed cells
/// state unequal single-cut choices (whole-net, named via, or named gate head).
pub(crate) fn check(
    expanded: &Expanded,
    placed: &Placed,
    inputs: &Inputs,
    module: &Module,
) -> Result<(), Failure> {
    if expanded.cell_pin_pairs.is_empty() {
        return Ok(());
    }
    let (cells, pins) = load_placed_pins(placed, inputs, module)?;
    let part_prefix = inputs.part.as_ref().map(|p| p.name.as_str()).unwrap_or("");
    check_loaded(
        &module.name,
        part_prefix,
        &expanded.cell_pin_pairs,
        &cells,
        &pins,
        &inputs.tech,
        &inputs.package,
        module,
    )
}

/// Loaded placed-cell trees and their `Contact.name -> PlacedPin` map.
type LoadedPlaced<'a> = (
    BTreeMap<CellKey, LoadedCell<'a>>,
    BTreeMap<String, PlacedPin>,
);

/// Loads every placed cell's `Tree` once per [`CellKey`] and builds the exact
/// `Contact.name -> PlacedPin` map using the same pin-naming rule as
/// `rows/native.rs::instance_row`.
fn load_placed_pins<'a>(
    placed: &Placed,
    inputs: &'a Inputs,
    module: &Module,
) -> Result<LoadedPlaced<'a>, Failure> {
    let instances_by_name: HashMap<&str, &Instance> = netlist_instances(module)
        .iter()
        .map(|i| (i.name.as_str(), i))
        .collect();
    let Some(rows) = placed.rows.as_option() else {
        return Ok((BTreeMap::new(), BTreeMap::new()));
    };
    let mut cells: BTreeMap<CellKey, LoadedCell<'a>> = BTreeMap::new();
    let mut pin_map: BTreeMap<String, PlacedPin> = BTreeMap::new();
    for (row, extra) in rows.rows.iter().zip(&placed.placed_rows) {
        for at in &extra.placements {
            let subcell = inputs
                .subcells
                .iter()
                .find(|s| s.part.as_option().is_some_and(|p| p.name == at.name));
            let (cell_key, is_subcell, connections): (CellKey, bool, HashMap<&str, &str>) =
                match subcell {
                    Some(subcell) => {
                        let key = CellKey::Subcell(at.name.clone());
                        if !cells.contains_key(&key) {
                            let library = subcell.cells.as_option().cloned().unwrap_or_default();
                            let tree = Tree::read(library.encode_to_vec()).map_err(|e| {
                                Failure::Unread(format!("subcell `{}`'s cells: {e}", at.name))
                            })?;
                            let has_single_cuts = tree_has_single_cuts(&tree);
                            cells.insert(
                                key.clone(),
                                LoadedCell {
                                    held: HeldTree::Owned(tree),
                                    block_module: None,
                                    has_single_cuts,
                                },
                            );
                        }
                        (key, true, HashMap::new())
                    }
                    None => {
                        let Some(&inst) = instances_by_name.get(at.name.as_str()) else {
                            continue;
                        };
                        let key = CellKey::Block(inst.module.clone());
                        if !cells.contains_key(&key) {
                            let Ok(child_idx) = inputs.children.of_module(
                                &at.name,
                                &inst.module,
                                inputs.tech.name(),
                            ) else {
                                continue;
                            };
                            let held = if let Some(tree) = inputs.children.made(child_idx) {
                                HeldTree::Borrowed(tree)
                            } else {
                                let Some(library) = inputs.children.child(child_idx).library()
                                else {
                                    continue;
                                };
                                let tree = Tree::read(library.encode_to_vec()).map_err(|e| {
                                    Failure::Unread(format!("block `{}`'s cells: {e}", inst.module))
                                })?;
                                HeldTree::Owned(tree)
                            };
                            let has_single_cuts = tree_has_single_cuts(held.tree());
                            cells.insert(
                                key.clone(),
                                LoadedCell {
                                    held,
                                    block_module: Some(inst.module.clone()),
                                    has_single_cuts,
                                },
                            );
                        }
                        let conns: HashMap<&str, &str> = inst
                            .connections
                            .iter()
                            .map(|c| (c.port.as_str(), c.net.as_str()))
                            .collect();
                        (key, false, conns)
                    }
                };
            let pins = &cells[&cell_key].held.tree().geometry(0).pins;
            for (k, pin) in pins.iter().enumerate() {
                let of_port: Vec<usize> = (0..pins.len())
                    .filter(|&j| pins[j].net == pin.net)
                    .collect();
                let base = format!("{}.{}.{}", row.name, at.name, pin.net);
                let contact_name = if of_port.len() > 1 {
                    let place = of_port
                        .iter()
                        .position(|&j| j == k)
                        .expect("a pin of its port");
                    format!("{base}.{place}")
                } else {
                    base
                };
                let outer_net = if is_subcell {
                    pin.net.clone()
                } else {
                    connections
                        .get(pin.net.as_str())
                        .map(|n| (*n).to_string())
                        .unwrap_or_else(|| pin.net.clone())
                };
                pin_map.insert(
                    contact_name,
                    PlacedPin {
                        row: row.name.clone(),
                        instance: at.name.clone(),
                        cell: cell_key.clone(),
                        is_subcell,
                        port: pin.net.clone(),
                        outer_net,
                        pin_index: k,
                    },
                );
            }
        }
    }
    Ok((cells, pin_map))
}

/// Core check over already-loaded cells and pin metadata (unit-tested directly
/// without needing a full drawing session).
#[allow(clippy::too_many_arguments)]
fn check_loaded(
    top_name: &str,
    part_prefix: &str,
    pairings: &[expansion_rust_proto::ledare::stick::CellPinPairs],
    cells: &BTreeMap<CellKey, LoadedCell<'_>>,
    pins: &BTreeMap<String, PlacedPin>,
    tech: &Tech,
    package: &Package,
    top_module: &Module,
) -> Result<(), Failure> {
    let blocks: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let mut cache: BTreeMap<(CellKey, String), NetAnalysis> = BTreeMap::new();
    for paired in pairings {
        for pair in &paired.pins {
            if pair.first == pair.second {
                continue;
            }
            let (Some(a), Some(b)) = (pins.get(&pair.first), pins.get(&pair.second)) else {
                continue;
            };
            // Fast path 1: two instances of the same cell at the same port and
            // pin index (e.g. dac_comparator's `XP | XN`, both `cdac`) are
            // guaranteed identical—skip union-find.
            if a.cell == b.cell && a.port == b.port && a.pin_index == b.pin_index {
                continue;
            }
            // Fast path 2: neither cell tree has any `single_cuts` statement.
            if !cells[&a.cell].has_single_cuts && !cells[&b.cell].has_single_cuts {
                continue;
            }
            let key_a = (a.cell.clone(), a.port.clone());
            if !cache.contains_key(&key_a) {
                let analysis = analyze_net(&cells[&a.cell], &a.port, tech, &blocks, top_module)?;
                cache.insert(key_a.clone(), analysis);
            }
            let key_b = (b.cell.clone(), b.port.clone());
            if !cache.contains_key(&key_b) {
                let analysis = analyze_net(&cells[&b.cell], &b.port, tech, &blocks, top_module)?;
                cache.insert(key_b.clone(), analysis);
            }
            // Fast path 3: two pins of the same cell on the same net that
            // belong to the same connected component (or have no `single_cuts`
            // on that net) compare equal without comparing profiles.
            if key_a == key_b {
                match &cache[&key_a] {
                    NetAnalysis::Empty { .. } => continue,
                    NetAnalysis::Analyzed(by_pin) => {
                        let roots_a = by_pin.get(&a.pin_index).map(|(r, _)| r);
                        let roots_b = by_pin.get(&b.pin_index).map(|(r, _)| r);
                        if roots_a == roots_b {
                            continue;
                        }
                    }
                }
            }
            let profile_a = profile_of(&cache[&key_a], a.pin_index);
            let profile_b = profile_of(&cache[&key_b], b.pin_index);
            if profile_a.matches(&profile_b) {
                continue;
            }
            return Err(Failure::Refused(mismatch_words(
                top_name,
                part_prefix,
                &paired.name,
                (a, &profile_a),
                (b, &profile_b),
            )));
        }
    }
    Ok(())
}

/// Returns the [`PinProfile`] for `pin_index` from a cached [`NetAnalysis`].
fn profile_of(analysis: &NetAnalysis, pin_index: usize) -> PinProfile {
    match analysis {
        NetAnalysis::Empty { procedural } => PinProfile {
            procedural: *procedural,
            ..Default::default()
        },
        NetAnalysis::Analyzed(by_pin) => by_pin
            .get(&pin_index)
            .map(|(_, profile)| profile.clone())
            .unwrap_or_default(),
    }
}

/// Collects shapes and drawing scopes for `local_net` walking `tree` from `at`.
#[allow(clippy::too_many_arguments)]
fn walk_net<'a>(
    tree: &'a Tree,
    at: usize,
    cur_module: Option<&Module>,
    local_net: &str,
    scope_prefix: &str,
    transform: Transform,
    in_block: bool,
    tech: &Tech,
    blocks: &HashMap<&str, &Module>,
    scopes: &mut Vec<ScopeInfo<'a>>,
    shapes: &mut Vec<NetShape>,
) -> Result<(), Failure> {
    let geo: &'a Geometry = tree.geometry(at);
    let block_name = if in_block {
        tree.name(at).to_string()
    } else {
        String::new()
    };
    scopes.push(ScopeInfo {
        path: scope_prefix.to_string(),
        block_scope: String::new(),
        local_net: local_net.to_string(),
        transform,
        single_cuts: &geo.single_cuts,
        named_cuts: &geo.named_cuts,
        procedural: geo.procedural,
        in_block,
        block_name: block_name.clone(),
    });
    for sub in &geo.subcells {
        let sub_t = Transform::checked(sub.x, sub.y, i64::from(sub.rotation), sub.mirror)
            .map_err(|e| Failure::Unread(format!("subcell scope `{}`: {e}", sub.path)))?;
        let composed = sub_t.checked_then(&transform).ok_or_else(|| {
            Failure::Unread(format!("subcell scope `{}`: coordinate overflow", sub.path))
        })?;
        scopes.push(ScopeInfo {
            path: within(scope_prefix, &sub.path),
            block_scope: sub.path.clone(),
            local_net: local_net.to_string(),
            transform: composed,
            single_cuts: &sub.single_cuts,
            named_cuts: &sub.named_cuts,
            procedural: geo.procedural,
            in_block,
            block_name: block_name.clone(),
        });
    }
    let made = &tree.cells()[at];
    for (shape, rect) in geo.shapes.iter().zip(&made.rects) {
        if shape.net != local_net {
            continue;
        }
        let is_cut = tech.is_cut(&shape.layer);
        if !is_cut && !tech.is_conductor(&shape.layer) {
            continue;
        }
        let moved = transform
            .checked_rect(rect)
            .ok_or_else(|| Failure::Unread("shape coordinate overflow".to_string()))?;
        shapes.push(NetShape {
            layer: shape.layer.clone(),
            rect: moved,
            scope: within(scope_prefix, &shape.scope),
            is_cut,
        });
    }
    let Some(cur_module) = cur_module else {
        return Ok(());
    };
    let inst_map: HashMap<&str, &Instance> = netlist_instances(cur_module)
        .iter()
        .map(|i| (i.name.as_str(), i))
        .collect();
    for child in &made.instances {
        let Some(&decl) = inst_map.get(child.name.as_str()) else {
            continue;
        };
        let composed = child
            .transform
            .checked_then(&transform)
            .ok_or_else(|| Failure::Unread("placement coordinate overflow".to_string()))?;
        let child_scope = within(scope_prefix, &child.name);
        let child_module = blocks.get(tree.name(child.cell)).copied();
        let mut seen_ports: BTreeSet<&str> = BTreeSet::new();
        for conn in &decl.connections {
            if conn.net == local_net && seen_ports.insert(conn.port.as_str()) {
                walk_net(
                    tree,
                    child.cell,
                    child_module,
                    &conn.port,
                    &child_scope,
                    composed,
                    true,
                    tech,
                    blocks,
                    scopes,
                    shapes,
                )?;
            }
        }
    }
    Ok(())
}

/// Whether `scope` has any stated `single_cuts` entry on `scope.local_net`
/// (whole-net or naming a via/head whose `named_cuts` record is on `local_net`).
fn scope_states_net(scope: &ScopeInfo<'_>) -> bool {
    for stmt in scope.single_cuts {
        if stmt.at.is_empty() {
            if stmt.nets.iter().any(|n| n == &scope.local_net) {
                return true;
            }
        } else {
            let stated_at: HashSet<&str> = stmt.at.iter().map(String::as_str).collect();
            let head_names: HashSet<&str> = scope
                .named_cuts
                .iter()
                .filter(|nc| nc.head)
                .map(|nc| nc.via.as_str())
                .collect();
            if scope.named_cuts.iter().any(|nc| {
                stated_at.contains(nc.via.as_str())
                    && (nc.head || !head_names.contains(nc.via.as_str()))
                    && nc
                        .cut
                        .as_option()
                        .is_some_and(|cut| cut.net == scope.local_net)
            }) {
                return true;
            }
        }
    }
    false
}

/// Computes connected components and stated [`PinProfile`]s for all pins on
/// `port` in `cell`.
fn analyze_net(
    cell: &LoadedCell<'_>,
    port: &str,
    tech: &Tech,
    blocks: &HashMap<&str, &Module>,
    top_module: &Module,
) -> Result<NetAnalysis, Failure> {
    let tree = cell.held.tree();
    let root_geo = tree.geometry(0);
    let procedural = root_geo.procedural;
    let in_block = cell.block_module.is_some();
    let cur_module = match &cell.block_module {
        Some(name) => blocks.get(name.as_str()).copied(),
        None => Some(top_module),
    };
    let mut scopes = Vec::new();
    let mut shapes = Vec::new();
    walk_net(
        tree,
        0,
        cur_module,
        port,
        "",
        Transform {
            x: 0,
            y: 0,
            rotation: 0,
            mirror: false,
        },
        in_block,
        tech,
        blocks,
        &mut scopes,
        &mut shapes,
    )?;
    // Skip union-find entirely when no scope on this net states any single cuts.
    if !scopes.iter().any(scope_states_net) {
        return Ok(NetAnalysis::Empty { procedural });
    }
    // Separate conductors and cuts for spatial union-find, matching
    // `finish/connectivity.rs::check`.
    let mut conductors: Vec<usize> = Vec::new();
    let mut cuts: Vec<usize> = Vec::new();
    for (idx, s) in shapes.iter().enumerate() {
        if s.is_cut {
            cuts.push(idx);
        } else {
            conductors.push(idx);
        }
    }
    let mut sets = DisjointSets::new(shapes.len());
    let mut by_layer: HashMap<&str, (Vec<usize>, Vec<Rect>)> = HashMap::new();
    for &idx in &conductors {
        let entry = by_layer.entry(shapes[idx].layer.as_str()).or_default();
        entry.0.push(idx);
        entry.1.push(shapes[idx].rect);
    }
    let layer_index: HashMap<&str, (Vec<usize>, Index)> = by_layer
        .into_iter()
        .map(|(layer, (indices, rects))| (layer, (indices, Index::new(&rects))))
        .collect();
    for &i in &conductors {
        let s = &shapes[i];
        if let Some((indices, index)) = layer_index.get(s.layer.as_str()) {
            for k in index.near(&s.rect) {
                let j = indices[k];
                if j > i && s.rect.touches(&shapes[j].rect) {
                    sets.union(i, j);
                }
            }
        }
    }
    for &i in &cuts {
        let cut = &shapes[i];
        let connected = tech
            .connects(&cut.layer)
            .map_err(|e| Failure::Refused(e.to_string()))?;
        for layer in connected {
            if let Some((indices, index)) = layer_index.get(layer) {
                for k in index.near(&cut.rect) {
                    let j = indices[k];
                    if cut.rect.overlaps(&shapes[j].rect) {
                        sets.union(i, j);
                    }
                }
            }
        }
    }
    // Group shapes by union-find root.
    let mut root_shapes: HashMap<usize, Vec<usize>> = HashMap::new();
    for idx in 0..shapes.len() {
        root_shapes.entry(sets.find(idx)).or_default().push(idx);
    }
    // Build a profile for each pin on `port`.
    let mut analyzed: BTreeMap<usize, (BTreeSet<usize>, PinProfile)> = BTreeMap::new();
    for (pin_idx, pin) in root_geo.pins.iter().enumerate() {
        if pin.net != port {
            continue;
        }
        let pin_rect = cell_tree::rect(pin.rect.as_option());
        let mut roots: BTreeSet<usize> = BTreeSet::new();
        if let Some((indices, index)) = layer_index.get(pin.layer.as_str()) {
            for k in index.near(&pin_rect) {
                let j = indices[k];
                if pin_rect.overlaps(&shapes[j].rect) {
                    roots.insert(sets.find(j));
                }
            }
        }
        let mut touched_scopes: BTreeSet<String> = BTreeSet::new();
        touched_scopes.insert(pin.scope.clone());
        let mut cut_bearing_scopes: BTreeSet<String> = BTreeSet::new();
        let mut comp_cuts: BTreeSet<(String, Rect)> = BTreeSet::new();
        for &root in &roots {
            if let Some(members) = root_shapes.get(&root) {
                for &idx in members {
                    let s = &shapes[idx];
                    touched_scopes.insert(s.scope.clone());
                    if s.is_cut {
                        cut_bearing_scopes.insert(s.scope.clone());
                        comp_cuts.insert((s.layer.clone(), s.rect));
                    }
                }
            }
        }
        let profile = build_profile(
            &scopes,
            &touched_scopes,
            &cut_bearing_scopes,
            &comp_cuts,
            procedural,
        )?;
        analyzed.insert(pin_idx, (roots, profile));
    }
    Ok(NetAnalysis::Analyzed(analyzed))
}

/// Extracts stated single-cut choices (whole-net, named heads, named vias)
/// reaching a pin's connected component.
fn build_profile(
    scopes: &[ScopeInfo<'_>],
    touched_scopes: &BTreeSet<String>,
    cut_bearing_scopes: &BTreeSet<String>,
    comp_cuts: &BTreeSet<(String, Rect)>,
    procedural: bool,
) -> Result<PinProfile, Failure> {
    let mut whole: Vec<WholeChoice> = Vec::new();
    let mut whole_scopes: BTreeSet<String> = BTreeSet::new();
    for sc in scopes {
        if !touched_scopes.contains(&sc.path) {
            continue;
        }
        if let Some(stmt) = sc
            .single_cuts
            .iter()
            .find(|s| s.at.is_empty() && s.nets.iter().any(|n| n == &sc.local_net))
            && whole_scopes.insert(sc.path.clone())
        {
            whole.push(WholeChoice {
                scope: sc.path.clone(),
                local_net: sc.local_net.clone(),
                nets: stmt.nets.clone(),
                procedural: sc.procedural,
                in_block: sc.in_block,
                block_name: sc.block_name.clone(),
            });
        }
    }
    let whole_kind = if whole.is_empty() {
        WholeKind::None
    } else if cut_bearing_scopes.iter().all(|s| whole_scopes.contains(s)) {
        WholeKind::All
    } else {
        let top = whole_scopes.contains("");
        let nested = whole_scopes.iter().filter(|s| !s.is_empty()).count();
        WholeKind::Partial { top, nested }
    };
    let mut heads_map: BTreeMap<(String, String), NamedChoice> = BTreeMap::new();
    let mut vias_map: BTreeMap<(String, String), NamedChoice> = BTreeMap::new();
    for sc in scopes {
        if !touched_scopes.contains(&sc.path) || whole_scopes.contains(&sc.path) {
            continue;
        }
        let mut stated_at: HashMap<&str, &SingleCuts> = HashMap::new();
        for stmt in sc.single_cuts.iter().filter(|s| !s.at.is_empty()) {
            for entry in &stmt.at {
                stated_at.entry(entry.as_str()).or_insert(stmt);
            }
        }
        if stated_at.is_empty() {
            continue;
        }
        // A name of `at` that is a head's names its head records alone, never
        // a via of the same name (matching `signoff/cells/cells.rs`).
        let head_names: HashSet<&str> = sc
            .named_cuts
            .iter()
            .filter(|nc| nc.head)
            .map(|nc| nc.via.as_str())
            .collect();
        for nc in sc.named_cuts {
            let Some(&stmt) = stated_at.get(nc.via.as_str()) else {
                continue;
            };
            if !nc.head && head_names.contains(nc.via.as_str()) {
                continue;
            }
            let Some(cut) = nc.cut.as_option() else {
                continue;
            };
            if cut.net != sc.local_net {
                continue;
            }
            let moved = sc
                .transform
                .checked_rect(&cell_tree::rect(cut.rect.as_option()))
                .ok_or_else(|| Failure::Unread("named cut coordinate overflow".to_string()))?;
            if !comp_cuts.contains(&(cut.layer.clone(), moved)) {
                continue;
            }
            let target = if nc.head {
                &mut heads_map
            } else {
                &mut vias_map
            };
            let entry = target
                .entry((sc.path.clone(), nc.via.clone()))
                .or_insert_with(|| NamedChoice {
                    scope: sc.path.clone(),
                    block_scope: sc.block_scope.clone(),
                    name: nc.via.clone(),
                    local_net: sc.local_net.clone(),
                    nets: stmt.nets.clone(),
                    layers: BTreeSet::new(),
                    procedural: sc.procedural,
                    in_block: sc.in_block,
                    block_name: sc.block_name.clone(),
                });
            entry.layers.insert(cut.layer.clone());
        }
    }
    Ok(PinProfile {
        whole_kind,
        whole,
        heads: heads_map.into_values().collect(),
        vias: vias_map.into_values().collect(),
        procedural,
    })
}

/// Formats a list of nets as `["a", "b"]`.
fn format_nets(nets: &[String]) -> String {
    let items: Vec<String> = nets.iter().map(|n| format!("{n:?}")).collect();
    format!("[{}]", items.join(", "))
}

/// Formats a cut-layer set as `"contact"` or `"via1, via2"`.
fn format_layers(layers: &BTreeSet<String>) -> String {
    layers.iter().cloned().collect::<Vec<_>>().join(", ")
}

/// How a placed cell pin is identified in the mismatch header.
fn pin_header(pin: &PlacedPin) -> String {
    let kind = if pin.is_subcell { "subcell" } else { "block" };
    if pin.port == pin.outer_net {
        format!(
            "`{}`'s pin of {:?} (in {kind} `{}`)",
            pin.row, pin.outer_net, pin.instance
        )
    } else {
        format!(
            "`{}`'s pin of {:?} (port {:?} of {kind} `{}`)",
            pin.row, pin.outer_net, pin.port, pin.instance
        )
    }
}

/// The `at` entry string for a procedural named choice as the author writes it.
fn procedural_at_entry(part_prefix: &str, pin: &PlacedPin, item: &NamedChoice) -> String {
    let local = within(&item.block_scope, &item.name);
    if !item.in_block && pin.is_subcell {
        within(&within(part_prefix, &pin.instance), &local)
    } else {
        local
    }
}

/// Quotes a whole-net statement in its layout's own authoring syntax.
fn quote_whole(choice: &WholeChoice) -> String {
    let nets = format_nets(&choice.nets);
    if choice.procedural {
        if choice.in_block {
            format!(
                "block `{}`'s parameters' `single_cuts {{ nets: {nets} }}`",
                choice.block_name
            )
        } else {
            format!("the parameters' `single_cuts {{ nets: {nets} }}`")
        }
    } else {
        format!("`single_cuts({nets})`")
    }
}

/// Quotes a named head or via statement in its layout's own authoring syntax.
fn quote_named(part_prefix: &str, pin: &PlacedPin, item: &NamedChoice, head: bool) -> String {
    let shown = within(&item.scope, &item.name);
    let layers = format_layers(&item.layers);
    if item.procedural {
        let nets = format_nets(&item.nets);
        let at = procedural_at_entry(part_prefix, pin, item);
        if item.in_block {
            format!(
                "`{shown}` ({layers}), from block `{}`'s parameters' `single_cuts {{ nets: \
                 {nets}, at: [{at:?}] }}`",
                item.block_name
            )
        } else {
            format!(
                "`{shown}` ({layers}), from the parameters' `single_cuts {{ nets: {nets}, at: \
                 [{at:?}] }}`"
            )
        }
    } else if head {
        format!("`{shown}` ({layers}), from a `gate` join's `head_cuts = \"one\"`")
    } else {
        format!("`{shown}` ({layers}), from a join's `cuts = \"one\"`")
    }
}

/// Describes one side's stated cut choices in bullet form.
fn describe_side(part_prefix: &str, pin: &PlacedPin, profile: &PinProfile) -> String {
    let mut clauses: Vec<String> = Vec::new();
    if !profile.whole.is_empty() {
        let listed: Vec<String> = profile
            .whole
            .iter()
            .map(|w| {
                let quoted = quote_whole(w);
                if w.scope.is_empty() {
                    quoted
                } else {
                    format!("{quoted} (in `{}`)", within(&pin.instance, &w.scope))
                }
            })
            .collect();
        match profile.whole_kind {
            WholeKind::All => clauses.push(format!("is stated whole by {}", listed.join(", "))),
            WholeKind::Partial { .. } => {
                clauses.push(format!("is stated whole in part by {}", listed.join(", ")))
            }
            WholeKind::None => {}
        }
    }
    let mut named_parts: Vec<String> = Vec::new();
    if !profile.heads.is_empty() {
        let n = profile.heads.len();
        let listed: Vec<String> = profile
            .heads
            .iter()
            .map(|h| quote_named(part_prefix, pin, h, true))
            .collect();
        named_parts.push(format!(
            "{n} single-cut head{}: {}",
            if n == 1 { "" } else { "s" },
            listed.join("; ")
        ));
    }
    if !profile.vias.is_empty() {
        let n = profile.vias.len();
        let listed: Vec<String> = profile
            .vias
            .iter()
            .map(|v| quote_named(part_prefix, pin, v, false))
            .collect();
        named_parts.push(format!(
            "{n} single-cut via{}: {}",
            if n == 1 { "" } else { "s" },
            listed.join("; ")
        ));
    }
    if !named_parts.is_empty() {
        clauses.push(format!("has {}", named_parts.join(", and ")));
    }
    let body = if clauses.is_empty() {
        "has no statement of single cuts".to_string()
    } else {
        clauses.join(", and ")
    };
    format!("  - in `{}`, {:?} {body}", pin.instance, pin.port)
}

/// Actionable advice telling the designer what to write in their layout's own
/// syntax to make the two sides agree.
fn fix_advice(
    part_prefix: &str,
    (a, pa): (&PlacedPin, &PinProfile),
    (b, pb): (&PlacedPin, &PinProfile),
) -> String {
    // 1. Whole-net differences (one whole vs none, whole vs named, or partial).
    if pa.whole_kind != pb.whole_kind {
        let one_whole_other_none = |whole_pin: &PlacedPin,
                                    whole_p: &PinProfile,
                                    none_pin: &PlacedPin,
                                    none_p: &PinProfile|
         -> Option<String> {
            if whole_p.whole_kind == WholeKind::All
                && none_p.whole_kind == WholeKind::None
                && none_p.heads.is_empty()
                && none_p.vias.is_empty()
            {
                let add = if none_p.procedural {
                    if none_pin.is_subcell {
                        format!(
                            "add {:?} to the parameters' `single_cuts {{ nets: [...] }}` \
                             (without `at`)",
                            none_pin.port
                        )
                    } else {
                        format!(
                            "add `single_cuts {{ nets: [{:?}] }}` to `{}`'s parameters",
                            none_pin.port, none_pin.instance
                        )
                    }
                } else {
                    format!(
                        "add `single_cuts([{:?}])` to `{}`",
                        none_pin.port, none_pin.instance
                    )
                };
                let remove = match whole_p.whole.first() {
                    Some(w) if w.procedural && w.in_block => format!(
                        "remove {:?} from block `{}`'s parameters' `single_cuts {{ nets: [...] }}`",
                        w.local_net, w.block_name
                    ),
                    Some(w) if w.procedural => format!(
                        "remove {:?} from the parameters' `single_cuts {{ nets: [...] }}`",
                        w.local_net
                    ),
                    Some(w) => format!(
                        "remove `single_cuts({})` from `{}`",
                        format_nets(&w.nets),
                        within(&whole_pin.instance, &w.scope)
                    ),
                    None => format!(
                        "remove the whole-net statement from `{}`",
                        whole_pin.instance
                    ),
                };
                return Some(format!(
                    "Mirror images keep their cuts alike: {add}, or {remove}."
                ));
            }
            None
        };
        if let Some(msg) =
            one_whole_other_none(a, pa, b, pb).or_else(|| one_whole_other_none(b, pb, a, pa))
        {
            return msg;
        }
        // Mixed whole-net vs named items, or partial nested whole-net.
        if !pa.procedural && !pb.procedural {
            return format!(
                "Mirror images keep their cuts alike: state both nets whole \
                 (`single_cuts([{:?}])` in `{}` and `single_cuts([{:?}])` in `{}`), or state \
                 matching joins (`cuts = \"one\"` or `head_cuts = \"one\"`) on both.",
                a.port, a.instance, b.port, b.instance
            );
        }
        if pa.procedural && pb.procedural && a.is_subcell && b.is_subcell {
            return format!(
                "Mirror images keep their cuts alike: state both nets whole in the parameters' \
                 `single_cuts {{ nets: [{:?}, {:?}] }}` (without `at`), or name matching items \
                 in `single_cuts {{ nets: [...], at: [...] }}` on both.",
                a.port, b.port
            );
        }
        return "Mirror images keep their cuts alike: state both nets whole, or state matching \
                items on both."
            .to_string();
    }
    // 2. Named head differences.
    if layer_multiset(&pa.heads) != layer_multiset(&pb.heads) {
        let ((more_pin, more_p), (less_pin, less_p)) = if pa.heads.len() >= pb.heads.len() {
            ((a, pa), (b, pb))
        } else {
            ((b, pb), (a, pa))
        };
        let add = if less_p.procedural {
            if less_pin.is_subcell {
                let at_hint = format!("{}/<head>", within(part_prefix, &less_pin.instance));
                format!(
                    "add the matching head of {:?} to the parameters' `single_cuts {{ nets: \
                     [{:?}], at: [{at_hint:?}] }}`",
                    less_pin.port, less_pin.port
                )
            } else {
                format!(
                    "add the matching head of {:?} to `{}`'s parameters' `single_cuts {{ nets: \
                     [{:?}], at: [\"<head>\"] }}`",
                    less_pin.port, less_pin.instance, less_pin.port
                )
            }
        } else {
            format!(
                "write `head_cuts = \"one\"` on the matching `gate` join of {:?} in `{}`",
                less_pin.port, less_pin.instance
            )
        };
        let remove = match more_p.heads.first() {
            Some(h) if h.procedural && h.in_block => {
                let at = procedural_at_entry(part_prefix, more_pin, h);
                format!(
                    "remove {at:?} from block `{}`'s parameters' `single_cuts` `at`",
                    h.block_name
                )
            }
            Some(h) if h.procedural => {
                let at = procedural_at_entry(part_prefix, more_pin, h);
                format!("remove {at:?} from the parameters' `single_cuts` `at`")
            }
            Some(h) => format!(
                "remove `head_cuts = \"one\"` from the `gate` join in `{}`",
                within(&more_pin.instance, &h.scope)
            ),
            None => format!("remove `head_cuts = \"one\"` from `{}`", more_pin.instance),
        };
        return format!("Mirror images keep their cuts alike: {add}, or {remove}.");
    }
    // 3. Named via differences.
    let ((more_pin, more_p), (less_pin, less_p)) = if pa.vias.len() >= pb.vias.len() {
        ((a, pa), (b, pb))
    } else {
        ((b, pb), (a, pa))
    };
    let layers_hint = more_p
        .vias
        .first()
        .map(|v| format!(" (on {})", format_layers(&v.layers)))
        .unwrap_or_default();
    let add = if less_p.procedural {
        if less_pin.is_subcell {
            let at_hint = format!("{}/<via>", within(part_prefix, &less_pin.instance));
            format!(
                "add the matching via of {:?} to the parameters' `single_cuts {{ nets: [{:?}], \
                 at: [{at_hint:?}] }}`{layers_hint}",
                less_pin.port, less_pin.port
            )
        } else {
            format!(
                "add the matching via of {:?} to `{}`'s parameters' `single_cuts {{ nets: [{:?}], \
                 at: [\"<via>\"] }}`{layers_hint}",
                less_pin.port, less_pin.instance, less_pin.port
            )
        }
    } else {
        format!(
            "write `cuts = \"one\"` on the matching join of {:?} in `{}`{layers_hint}",
            less_pin.port, less_pin.instance
        )
    };
    let remove = match more_p.vias.first() {
        Some(v) if v.procedural && v.in_block => {
            let at = procedural_at_entry(part_prefix, more_pin, v);
            format!(
                "remove {at:?} from block `{}`'s parameters' `single_cuts` `at`",
                v.block_name
            )
        }
        Some(v) if v.procedural => {
            let at = procedural_at_entry(part_prefix, more_pin, v);
            format!("remove {at:?} from the parameters' `single_cuts` `at`")
        }
        Some(v) => format!(
            "remove `cuts = \"one\"` from the join in `{}`",
            within(&more_pin.instance, &v.scope)
        ),
        None => format!("remove `cuts = \"one\"` from `{}`", more_pin.instance),
    };
    format!("Mirror images keep their cuts alike: {add}, or {remove}.")
}

/// Formats the complete refusal message for two paired cell pins with unequal
/// stated cut choices.
fn mismatch_words(
    top_name: &str,
    part_prefix: &str,
    pairing_name: &str,
    first: (&PlacedPin, &PinProfile),
    second: (&PlacedPin, &PinProfile),
) -> String {
    let header = format!(
        "{top_name}: `{pairing_name}` pairs {} and {} as mirror images, whose cut choices differ:",
        pin_header(first.0),
        pin_header(second.0)
    );
    let side_a = describe_side(part_prefix, first.0, first.1);
    let side_b = describe_side(part_prefix, second.0, second.1);
    let advice = fix_advice(part_prefix, first, second);
    format!("{header}\n{side_a};\n{side_b}.\n{advice}")
}

#[cfg(test)]
#[path = "cell_cuts_tests.rs"]
mod tests;
