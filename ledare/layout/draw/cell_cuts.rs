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
//! Unstated solver outcomes and geometry-forced cuts (`sized_cuts`) are not
//! choices and are not compared here; redundant-cuts sign-off handles them.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use buffa::Message;
use cell_rust_proto::ledare::{Geometry, NamedCut, Shape as ProtoShape, SizedCut};
use cell_tree::Tree;
use circuit_rust_proto::ledare::{Instance, Module, Package, module};
use connectivity::components;
use draw_inputs::{Failure, Inputs};
use expansion_rust_proto::ledare::stick::{CellPinPairs, Expanded};
use geometry::{Rect, Transform};
use parameters_rust_proto::ledare::SingleCuts;
use physical_interface::Region;
use physical_interface_rust_proto::ledare::PhysicalInterface;
use placement_rust_proto::ledare::rows::Placed;
use spacing::Shape as SpacingShape;
use tech::Tech;

/// Unique identity of a placed cell's `Geometry` tree.
///
/// Two instances of the same child block (such as `XP | XN`, both `cdac`) share
/// one `CellKey::Block`, while each subcell call is its own `CellKey::Subcell`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum CellKey {
    Subcell(String),
    #[cfg(test)]
    Block(String),
    /// A specific resolved child layout entry from `Inputs.children`, keeping
    /// distinct variants of the same child module separate.
    Child(usize),
}

/// Identifies one drawing scope and net inside a placed cell: `(scope_path,
/// local_net)`. Keying by both scope path and local net preserves individual
/// port cut choices when a wrapper ties two ports of one child block together.
type ScopeKey = (String, String);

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
    /// Published checked physical interface for this cell, when present.
    interface: Option<&'a PhysicalInterface>,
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
    /// Net name inside the cell (`Geometry.pins[pin_index].net` or checked
    /// interface port name).
    port: String,
    /// Net name in the placing layout (same as `port` for a subcell, or the
    /// instance's connected outer net for a child block).
    outer_net: String,
    /// Index of this pin in `Geometry.pins` when `site_key` is `None`.
    pin_index: usize,
    /// Checked physical-interface site key (`Some("")` for a single unnamed
    /// checked site, `Some(key)` for a named site, `None` for legacy
    /// `Geometry.pins` contacts).
    site_key: Option<String>,
}

/// One drawing scope collected while walking a cell's tree for a net.
struct ScopeInfo<'a> {
    /// Scope path within the placed cell (`""` for the cell's own drawing,
    /// `"inner"` for a flattened nested subcell, `"X1"` or `"X1/inner"` for a
    /// nested placed child block).
    path: String,
    /// Scope path relative to the owning block (`""` for the block's own
    /// drawing, `"inner"` for a subcell flattened into that block).
    block_scope: String,
    /// Net name inside this drawing scope.
    local_net: String,
    /// Transform from this drawing scope's coordinates into the cell's top
    /// frame.
    transform: Transform,
    single_cuts: &'a [SingleCuts],
    named_cuts: &'a [NamedCut],
    sized_cuts: &'a [SizedCut],
    procedural: bool,
    /// Non-empty when this scope belongs to a placed child block rather than a
    /// subcell of the placing layout.
    block_name: String,
}

impl ScopeInfo<'_> {
    fn key(&self) -> ScopeKey {
        (self.path.clone(), self.local_net.clone())
    }
}

/// A flattened shape on the queried net inside a cell's tree.
struct NetShape {
    layer: String,
    rect: Rect,
    scope: ScopeKey,
    is_cut: bool,
}

/// A whole-net `single_cuts` statement reaching a pin's component.
#[derive(Clone, Debug, PartialEq, Eq)]
struct WholeChoice {
    scope: String,
    local_net: String,
    nets: Vec<String>,
    layers: BTreeSet<String>,
    procedural: bool,
    block_name: String,
}

/// Classification of whole-net coverage over a pin's connected component.
///
/// Partial coverage compares the sorted multisets of cut-layer sets of both
/// covered and uncovered cut-bearing `(scope, local_net)` drawings so two
/// wrappers covering different layers (e.g. `contact` vs `via`) never compare
/// equal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum WholeCoverage {
    /// No touched `(scope, local_net)` states its net whole.
    #[default]
    None,
    /// At least one touched `(scope, local_net)` states its net whole, and
    /// every cut-bearing `(scope, local_net)` in the component states its net
    /// whole.
    All,
    /// Some touched `(scope, local_net)` drawings state their net whole while
    /// other cut-bearing `(scope, local_net)` drawings in the same component
    /// do not.
    Partial {
        top_covered: bool,
        covered_layers: Vec<BTreeSet<String>>,
        uncovered_layers: Vec<BTreeSet<String>>,
    },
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
    block_name: String,
}

/// Stated single-cut choices reaching one pin's electrical connected component.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct PinProfile {
    whole_coverage: WholeCoverage,
    whole: Vec<WholeChoice>,
    heads: Vec<NamedChoice>,
    vias: Vec<NamedChoice>,
    /// Whether the top cell's own drawing is procedural.
    procedural: bool,
}

impl PinProfile {
    fn matches(&self, other: &PinProfile) -> bool {
        self.whole_coverage == other.whole_coverage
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

/// Cached per-(cell, port) stated-choice profiles.
struct NetProfiles {
    procedural: bool,
    by_pin: HashMap<usize, PinProfile>,
    by_site: HashMap<String, PinProfile>,
}

impl NetProfiles {
    fn get(&self, pin_index: usize) -> PinProfile {
        self.by_pin
            .get(&pin_index)
            .cloned()
            .unwrap_or_else(|| PinProfile {
                procedural: self.procedural,
                ..Default::default()
            })
    }

    fn get_site(&self, site_key: &str) -> PinProfile {
        self.by_site
            .get(site_key)
            .cloned()
            .unwrap_or_else(|| PinProfile {
                procedural: self.procedural,
                ..Default::default()
            })
    }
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
    let part_prefix = if !expanded.subcell_path.is_empty() {
        expanded.subcell_path.as_str()
    } else {
        inputs.part.as_ref().map(|p| p.name.as_str()).unwrap_or("")
    };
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

fn loaded_cell<'a>(held: HeldTree<'a>, block_module: Option<String>) -> LoadedCell<'a> {
    loaded_cell_with_interface(held, block_module, None)
}

fn loaded_cell_with_interface<'a>(
    held: HeldTree<'a>,
    block_module: Option<String>,
    interface: Option<&'a PhysicalInterface>,
) -> LoadedCell<'a> {
    let has_single_cuts = tree_has_single_cuts(held.tree());
    LoadedCell {
        held,
        block_module,
        interface,
        has_single_cuts,
    }
}

/// Loads every placed cell's `Tree` once per [`CellKey`] and builds the exact
/// `Contact.name -> PlacedPin` map using the same pin-naming rule as
/// `rows/native/records.rs::instance_row`.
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
                if let Some(subcell) = subcell {
                    let key = CellKey::Subcell(at.name.clone());
                    if !cells.contains_key(&key) {
                        let library = subcell.cells.as_option().cloned().unwrap_or_default();
                        let tree = Tree::read(library.encode_to_vec()).map_err(|e| {
                            Failure::Unread(format!("subcell `{}`'s cells: {e}", at.name))
                        })?;
                        cells.insert(key.clone(), loaded_cell(HeldTree::Owned(tree), None));
                    }
                    (key, true, HashMap::new())
                } else {
                    let Some(&inst) = instances_by_name.get(at.name.as_str()) else {
                        continue;
                    };
                    let Ok(idx) = draw_rows::row_cells::resolve_child_instance_readonly(
                        &at.name,
                        &inst.module,
                        inputs.tech.name(),
                        inputs.bindings.as_ref(),
                        &inputs.children,
                    ) else {
                        continue;
                    };
                    let key = CellKey::Child(idx);
                    if !cells.contains_key(&key) {
                        let child = inputs.children.child(idx);
                        let held = if let Some(tree) = inputs.children.made(idx) {
                            HeldTree::Borrowed(tree)
                        } else if let Some(library) = child.library() {
                            let tree = Tree::read(library.encode_to_vec()).map_err(|e| {
                                Failure::Unread(format!("block `{}`'s cells: {e}", inst.module))
                            })?;
                            HeldTree::Owned(tree)
                        } else {
                            continue;
                        };
                        cells.insert(
                            key.clone(),
                            loaded_cell_with_interface(
                                held,
                                Some(inst.module.clone()),
                                child.interface(),
                            ),
                        );
                    }
                    let conns = inst
                        .connections
                        .iter()
                        .map(|c| (c.port.as_str(), c.net.as_str()))
                        .collect();
                    (key, false, conns)
                };
            if let Some(iface) = cells[&cell_key].interface {
                for port in &iface.ports {
                    let base = format!("{}.{}.{}", row.name, at.name, port.name);
                    let outer_net = connections
                        .get(port.name.as_str())
                        .map(|n| (*n).to_string())
                        .unwrap_or_else(|| port.name.clone());
                    for site in &port.sites {
                        let contact_name = if site.key.is_empty() {
                            base.clone()
                        } else {
                            format!("{base}.{}", site.key)
                        };
                        pin_map.insert(
                            contact_name,
                            PlacedPin {
                                row: row.name.clone(),
                                instance: at.name.clone(),
                                cell: cell_key.clone(),
                                is_subcell,
                                port: port.name.clone(),
                                outer_net: outer_net.clone(),
                                pin_index: 0,
                                site_key: Some(site.key.clone()),
                            },
                        );
                    }
                }
                continue;
            }
            let pins = &cells[&cell_key].held.tree().geometry(0).pins;
            let mut totals: HashMap<&str, usize> = HashMap::new();
            for pin in pins {
                *totals.entry(pin.net.as_str()).or_insert(0) += 1;
            }
            let mut seen: HashMap<&str, usize> = HashMap::new();
            for (k, pin) in pins.iter().enumerate() {
                let place = seen.entry(pin.net.as_str()).or_insert(0);
                let base = format!("{}.{}.{}", row.name, at.name, pin.net);
                let contact_name = if totals[pin.net.as_str()] > 1 {
                    format!("{base}.{place}")
                } else {
                    base
                };
                *place += 1;
                let outer_net = connections
                    .get(pin.net.as_str())
                    .map(|n| (*n).to_string())
                    .unwrap_or_else(|| pin.net.clone());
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
                        site_key: None,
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
    pairings: &[CellPinPairs],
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
    let mut cache: BTreeMap<(CellKey, String), NetProfiles> = BTreeMap::new();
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
            // guaranteed identical—skip connectivity analysis.
            if a.cell == b.cell
                && a.port == b.port
                && a.pin_index == b.pin_index
                && a.site_key == b.site_key
            {
                continue;
            }
            // Fast path 2: neither cell tree has any `single_cuts` statement.
            if !cells[&a.cell].has_single_cuts && !cells[&b.cell].has_single_cuts {
                continue;
            }
            let profile_a = cached_profile(&mut cache, cells, a, tech, &blocks, top_module)?;
            let profile_b = cached_profile(&mut cache, cells, b, tech, &blocks, top_module)?;
            if profile_a.matches(&profile_b) {
                continue;
            }
            return Err(Failure::Refused(mismatch_words(
                top_name,
                part_prefix,
                &paired.name,
                (&pair.first, a, &profile_a),
                (&pair.second, b, &profile_b),
            )));
        }
    }
    Ok(())
}

fn cached_profile(
    cache: &mut BTreeMap<(CellKey, String), NetProfiles>,
    cells: &BTreeMap<CellKey, LoadedCell<'_>>,
    pin: &PlacedPin,
    tech: &Tech,
    blocks: &HashMap<&str, &Module>,
    top_module: &Module,
) -> Result<PinProfile, Failure> {
    let key = (pin.cell.clone(), pin.port.clone());
    if !cache.contains_key(&key) {
        let profiles = analyze_net(&cells[&pin.cell], &pin.port, tech, blocks, top_module)?;
        cache.insert(key.clone(), profiles);
    }
    Ok(match &pin.site_key {
        Some(site_key) => cache[&key].get_site(site_key),
        None => cache[&key].get(pin.pin_index),
    })
}

/// Walks one cell tree to collect all drawing scopes and conductor/cut shapes
/// belonging to a port's net hierarchy.
struct NetWalker<'a> {
    tree: &'a Tree,
    tech: &'a Tech,
    blocks: &'a HashMap<&'a str, &'a Module>,
    visited: BTreeSet<(usize, String, String)>,
    scopes: Vec<ScopeInfo<'a>>,
    shapes: Vec<NetShape>,
}

impl<'a> NetWalker<'a> {
    fn walk(
        &mut self,
        at: usize,
        cur_module: Option<&Module>,
        local_net: &str,
        scope_prefix: &str,
        transform: Transform,
        in_block: bool,
    ) -> Result<(), Failure> {
        if !self
            .visited
            .insert((at, scope_prefix.to_string(), local_net.to_string()))
        {
            return Ok(());
        }
        let geo: &'a Geometry = self.tree.geometry(at);
        let block_name = if in_block {
            self.tree.name(at).to_string()
        } else {
            String::new()
        };
        self.scopes.push(ScopeInfo {
            path: scope_prefix.to_string(),
            block_scope: String::new(),
            local_net: local_net.to_string(),
            transform,
            single_cuts: &geo.single_cuts,
            named_cuts: &geo.named_cuts,
            sized_cuts: &geo.sized_cuts,
            procedural: geo.procedural,
            block_name: block_name.clone(),
        });
        for sub in &geo.subcells {
            let sub_t = Transform::checked(sub.x, sub.y, i64::from(sub.rotation), sub.mirror)
                .map_err(|e| Failure::Unread(format!("subcell scope `{}`: {e}", sub.path)))?;
            let composed = sub_t.checked_then(&transform).ok_or_else(|| {
                Failure::Unread(format!("subcell scope `{}`: coordinate overflow", sub.path))
            })?;
            self.scopes.push(ScopeInfo {
                path: within(scope_prefix, &sub.path),
                block_scope: sub.path.clone(),
                local_net: local_net.to_string(),
                transform: composed,
                single_cuts: &sub.single_cuts,
                named_cuts: &sub.named_cuts,
                sized_cuts: &sub.sized_cuts,
                procedural: geo.procedural,
                block_name: block_name.clone(),
            });
        }
        let made = &self.tree.cells()[at];
        for (shape, rect) in geo.shapes.iter().zip(&made.rects) {
            if shape.net != local_net {
                continue;
            }
            let is_cut = self.tech.is_cut(&shape.layer);
            if !is_cut && !self.tech.is_conductor(&shape.layer) {
                continue;
            }
            let moved = transform
                .checked_rect(rect)
                .ok_or_else(|| Failure::Unread("shape coordinate overflow".to_string()))?;
            self.shapes.push(NetShape {
                layer: shape.layer.clone(),
                rect: moved,
                scope: (within(scope_prefix, &shape.scope), local_net.to_string()),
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
            let child_module = self.blocks.get(self.tree.name(child.cell)).copied();
            let mut seen_ports: BTreeSet<&str> = BTreeSet::new();
            for conn in &decl.connections {
                if conn.net == local_net && seen_ports.insert(conn.port.as_str()) {
                    self.walk(
                        child.cell,
                        child_module,
                        &conn.port,
                        &child_scope,
                        composed,
                        true,
                    )?;
                }
            }
        }
        Ok(())
    }
}

/// Named cuts in `sc` that are named by a non-empty `single_cuts.at` statement
/// on `sc.local_net`, honoring head-name precedence (a name of `at` that is a
/// head's names its head records alone, never a via of the same name, matching
/// `signoff/cells/cells.rs`).
fn active_named_cuts<'a>(
    sc: &'a ScopeInfo<'a>,
) -> Vec<(&'a SingleCuts, &'a NamedCut, &'a ProtoShape)> {
    let mut stated_at: HashMap<&str, &SingleCuts> = HashMap::new();
    for stmt in sc.single_cuts.iter().filter(|s| !s.at.is_empty()) {
        for entry in &stmt.at {
            stated_at.entry(entry.as_str()).or_insert(stmt);
        }
    }
    if stated_at.is_empty() {
        return Vec::new();
    }
    let head_names: HashSet<&str> = sc
        .named_cuts
        .iter()
        .filter(|nc| nc.head)
        .map(|nc| nc.via.as_str())
        .collect();
    sc.named_cuts
        .iter()
        .filter_map(|nc| {
            let &stmt = stated_at.get(nc.via.as_str())?;
            if !nc.head && head_names.contains(nc.via.as_str()) {
                return None;
            }
            let cut = nc.cut.as_option()?;
            (cut.net == sc.local_net).then_some((stmt, nc, cut))
        })
        .collect()
}

/// Whether `sc` has any stated `single_cuts` entry on `sc.local_net`.
fn scope_states_net(sc: &ScopeInfo<'_>) -> bool {
    sc.single_cuts
        .iter()
        .any(|s| s.at.is_empty() && s.nets.iter().any(|n| n == &sc.local_net))
        || !active_named_cuts(sc).is_empty()
}

/// Computes connected components (via `finish/connectivity.rs::components`) and
/// stated [`PinProfile`]s for all pins on `port` in `cell`.
fn analyze_net(
    cell: &LoadedCell<'_>,
    port: &str,
    tech: &Tech,
    blocks: &HashMap<&str, &Module>,
    top_module: &Module,
) -> Result<NetProfiles, Failure> {
    let tree = cell.held.tree();
    let root_geo = tree.geometry(0);
    let procedural = root_geo.procedural;
    let in_block = cell.block_module.is_some();
    let cur_module = match &cell.block_module {
        Some(name) => blocks.get(name.as_str()).copied(),
        None => Some(top_module),
    };
    let mut walker = NetWalker {
        tree,
        tech,
        blocks,
        visited: BTreeSet::new(),
        scopes: Vec::new(),
        shapes: Vec::new(),
    };
    walker.walk(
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
    )?;
    let (scopes, shapes) = (walker.scopes, walker.shapes);
    // Skip component calculation when no scope on this net states any single cuts.
    if !scopes.iter().any(scope_states_net) {
        return Ok(NetProfiles {
            procedural,
            by_pin: HashMap::new(),
            by_site: HashMap::new(),
        });
    }
    let (cut_shapes, cond_shapes): (Vec<&NetShape>, Vec<&NetShape>) =
        shapes.iter().partition(|s| s.is_cut);
    let conductors: Vec<SpacingShape<'_>> = cond_shapes
        .iter()
        .map(|s| SpacingShape {
            layer: &s.layer,
            rect: s.rect,
            net: port,
        })
        .collect();
    let cuts: Vec<SpacingShape<'_>> = cut_shapes
        .iter()
        .map(|s| SpacingShape {
            layer: &s.layer,
            rect: s.rect,
            net: port,
        })
        .collect();
    let comps =
        components(&conductors, &cuts, tech).map_err(|e| Failure::Refused(e.to_string()))?;
    let mut root_shapes: HashMap<usize, Vec<&NetShape>> = HashMap::new();
    for (idx, s) in cond_shapes.into_iter().chain(cut_shapes).enumerate() {
        root_shapes.entry(comps.root(idx)).or_default().push(s);
    }
    // Geometry-forced cuts (`sized_cuts`) stay in `cuts` so connectivity across
    // them is preserved, but are excluded from coverage classification so a
    // scope whose only cuts on the component are sized counts as cut-free.
    let mut sized_cut_set: BTreeSet<(ScopeKey, String, Rect)> = BTreeSet::new();
    for sc in &scopes {
        let key = sc.key();
        for sized in sc.sized_cuts {
            let Some(cut) = sized.cut.as_option() else {
                continue;
            };
            if !cut.net.is_empty() && cut.net != sc.local_net {
                continue;
            }
            let moved = sc
                .transform
                .checked_rect(&cell_tree::rect(cut.rect.as_option()))
                .ok_or_else(|| Failure::Unread("sized cut coordinate overflow".to_string()))?;
            sized_cut_set.insert((key.clone(), cut.layer.clone(), moved));
        }
    }
    let mut by_pin: HashMap<usize, PinProfile> = HashMap::new();
    for (pin_idx, pin) in root_geo.pins.iter().enumerate() {
        if pin.net != port {
            continue;
        }
        let pin_rect = cell_tree::rect(pin.rect.as_option());
        let roots = comps.roots_overlapping(&pin.layer, &pin_rect);
        let mut touched_scopes: BTreeSet<ScopeKey> =
            BTreeSet::from([(pin.scope.clone(), port.to_string())]);
        let mut cut_layers_by_scope: BTreeMap<ScopeKey, BTreeSet<String>> = BTreeMap::new();
        let mut comp_cuts: BTreeSet<(ScopeKey, String, Rect)> = BTreeSet::new();
        for root in roots {
            for s in root_shapes.get(&root).into_iter().flatten() {
                touched_scopes.insert(s.scope.clone());
                if s.is_cut {
                    let cut_key = (s.scope.clone(), s.layer.clone(), s.rect);
                    if sized_cut_set.contains(&cut_key) {
                        continue;
                    }
                    cut_layers_by_scope
                        .entry(s.scope.clone())
                        .or_default()
                        .insert(s.layer.clone());
                    comp_cuts.insert(cut_key);
                }
            }
        }
        let profile = build_profile(
            &scopes,
            &touched_scopes,
            &cut_layers_by_scope,
            &comp_cuts,
            procedural,
        )?;
        by_pin.insert(pin_idx, profile);
    }
    let mut by_site: HashMap<String, PinProfile> = HashMap::new();
    if let Some(iface) = cell.interface
        && let Some(iface_port) = iface.ports.iter().find(|p| p.name == port)
    {
        for site in &iface_port.sites {
            let rects: Vec<Rect> = site
                .region
                .as_option()
                .and_then(|r| Region::from_proto_strict(r).ok())
                .map(|r| r.rects())
                .unwrap_or_default();
            let mut roots: BTreeSet<usize> = BTreeSet::new();
            for rect in &rects {
                roots.extend(comps.roots_overlapping(&site.layer, rect));
            }
            let mut touched_scopes: BTreeSet<ScopeKey> = BTreeSet::new();
            for pin in &root_geo.pins {
                if pin.net == port && pin.layer == site.layer {
                    let pin_rect = cell_tree::rect(pin.rect.as_option());
                    let touches = rects.iter().any(|r| {
                        r.x0 <= pin_rect.x1
                            && pin_rect.x0 <= r.x1
                            && r.y0 <= pin_rect.y1
                            && pin_rect.y0 <= r.y1
                    });
                    if touches {
                        touched_scopes.insert((pin.scope.clone(), port.to_string()));
                    }
                }
            }
            if touched_scopes.is_empty() {
                touched_scopes.insert((String::new(), port.to_string()));
            }
            let mut cut_layers_by_scope: BTreeMap<ScopeKey, BTreeSet<String>> = BTreeMap::new();
            let mut comp_cuts: BTreeSet<(ScopeKey, String, Rect)> = BTreeSet::new();
            for root in roots {
                for s in root_shapes.get(&root).into_iter().flatten() {
                    touched_scopes.insert(s.scope.clone());
                    if s.is_cut {
                        let cut_key = (s.scope.clone(), s.layer.clone(), s.rect);
                        if sized_cut_set.contains(&cut_key) {
                            continue;
                        }
                        cut_layers_by_scope
                            .entry(s.scope.clone())
                            .or_default()
                            .insert(s.layer.clone());
                        comp_cuts.insert(cut_key);
                    }
                }
            }
            let profile = build_profile(
                &scopes,
                &touched_scopes,
                &cut_layers_by_scope,
                &comp_cuts,
                procedural,
            )?;
            by_site.insert(site.key.clone(), profile);
        }
    }
    Ok(NetProfiles {
        procedural,
        by_pin,
        by_site,
    })
}

/// Extracts stated single-cut choices (whole-net, named heads, named vias)
/// reaching a pin's connected component, keyed per `(scope_path, local_net)`.
fn build_profile(
    scopes: &[ScopeInfo<'_>],
    touched_scopes: &BTreeSet<ScopeKey>,
    cut_layers_by_scope: &BTreeMap<ScopeKey, BTreeSet<String>>,
    comp_cuts: &BTreeSet<(ScopeKey, String, Rect)>,
    procedural: bool,
) -> Result<PinProfile, Failure> {
    let mut whole: Vec<WholeChoice> = Vec::new();
    let mut whole_scopes: BTreeSet<ScopeKey> = BTreeSet::new();
    for sc in scopes {
        let key = sc.key();
        if !touched_scopes.contains(&key) {
            continue;
        }
        // Drop nested scopes that draw no non-sized cuts on this component
        // before classifying whole-net coverage; keep the top scope
        // (`path.is_empty()`) so an explicit top-level whole-net statement
        // still registers.
        if !sc.path.is_empty() && !cut_layers_by_scope.contains_key(&key) {
            continue;
        }
        if let Some(stmt) = sc
            .single_cuts
            .iter()
            .find(|s| s.at.is_empty() && s.nets.iter().any(|n| n == &sc.local_net))
            && whole_scopes.insert(key.clone())
        {
            whole.push(WholeChoice {
                scope: sc.path.clone(),
                local_net: sc.local_net.clone(),
                nets: stmt.nets.clone(),
                layers: cut_layers_by_scope.get(&key).cloned().unwrap_or_default(),
                procedural: sc.procedural,
                block_name: sc.block_name.clone(),
            });
        }
    }
    let whole_coverage = if whole_scopes.is_empty() {
        WholeCoverage::None
    } else if cut_layers_by_scope.keys().all(|k| whole_scopes.contains(k)) {
        WholeCoverage::All
    } else {
        let mut covered_layers: Vec<BTreeSet<String>> = Vec::new();
        let mut uncovered_layers: Vec<BTreeSet<String>> = Vec::new();
        for (k, layers) in cut_layers_by_scope {
            if whole_scopes.contains(k) {
                covered_layers.push(layers.clone());
            } else {
                uncovered_layers.push(layers.clone());
            }
        }
        covered_layers.sort();
        uncovered_layers.sort();
        WholeCoverage::Partial {
            top_covered: whole_scopes.iter().any(|(path, _)| path.is_empty()),
            covered_layers,
            uncovered_layers,
        }
    };
    let mut heads_map: BTreeMap<(String, String, String), NamedChoice> = BTreeMap::new();
    let mut vias_map: BTreeMap<(String, String, String), NamedChoice> = BTreeMap::new();
    for sc in scopes {
        let key = sc.key();
        if !touched_scopes.contains(&key) || whole_scopes.contains(&key) {
            continue;
        }
        for (stmt, nc, cut) in active_named_cuts(sc) {
            let moved = sc
                .transform
                .checked_rect(&cell_tree::rect(cut.rect.as_option()))
                .ok_or_else(|| Failure::Unread("named cut coordinate overflow".to_string()))?;
            if !comp_cuts.contains(&(key.clone(), cut.layer.clone(), moved)) {
                continue;
            }
            let target = if nc.head {
                &mut heads_map
            } else {
                &mut vias_map
            };
            let entry = target
                .entry((sc.path.clone(), sc.local_net.clone(), nc.via.clone()))
                .or_insert_with(|| NamedChoice {
                    scope: sc.path.clone(),
                    block_scope: sc.block_scope.clone(),
                    name: nc.via.clone(),
                    local_net: sc.local_net.clone(),
                    nets: stmt.nets.clone(),
                    layers: BTreeSet::new(),
                    procedural: sc.procedural,
                    block_name: sc.block_name.clone(),
                });
            entry.layers.insert(cut.layer.clone());
        }
    }
    Ok(PinProfile {
        whole_coverage,
        whole,
        heads: heads_map.into_values().collect(),
        vias: vias_map.into_values().collect(),
        procedural,
    })
}

/// `nets` as a stick diagram's statement lists them: `[net("a"), net("b")]`.
fn net_references(nets: &[String]) -> String {
    let written: Vec<String> = nets.iter().map(|net| format!("net({net:?})")).collect();
    format!("[{}]", written.join(", "))
}

fn format_nets(nets: &[String]) -> String {
    let items: Vec<String> = nets.iter().map(|n| format!("{n:?}")).collect();
    format!("[{}]", items.join(", "))
}

fn format_layers(layers: &BTreeSet<String>) -> String {
    layers.iter().cloned().collect::<Vec<_>>().join(", ")
}

fn pin_header(contact: &str, pin: &PlacedPin) -> String {
    let kind = if pin.is_subcell { "subcell" } else { "block" };
    if pin.port == pin.outer_net {
        format!(
            "`{contact}` (`{}`'s pin of {:?} in {kind} `{}`)",
            pin.row, pin.outer_net, pin.instance
        )
    } else {
        format!(
            "`{contact}` (`{}`'s pin of {:?}, port {:?} of {kind} `{}`)",
            pin.row, pin.outer_net, pin.port, pin.instance
        )
    }
}

fn procedural_at_entry(part_prefix: &str, pin: &PlacedPin, item: &NamedChoice) -> String {
    let local = within(&item.block_scope, &item.name);
    if item.block_name.is_empty() && pin.is_subcell {
        within(&within(part_prefix, &pin.instance), &local)
    } else {
        local
    }
}

fn params_owner(block_name: &str) -> String {
    if block_name.is_empty() {
        "the parameters'".to_string()
    } else {
        format!("block `{block_name}`'s parameters'")
    }
}

fn quote_whole(choice: &WholeChoice) -> String {
    let nets = format_nets(&choice.nets);
    if choice.procedural {
        format!(
            "{} `single_cuts {{ nets: {nets} }}`",
            params_owner(&choice.block_name)
        )
    } else {
        format!("`single_cuts({})`", net_references(&choice.nets))
    }
}

fn quote_named(part_prefix: &str, pin: &PlacedPin, item: &NamedChoice, head: bool) -> String {
    let shown = within(&item.scope, &item.name);
    let layers = format_layers(&item.layers);
    if item.procedural {
        let nets = format_nets(&item.nets);
        let at = procedural_at_entry(part_prefix, pin, item);
        format!(
            "`{shown}` ({layers}), from {} `single_cuts {{ nets: {nets}, at: [{at:?}] }}`",
            params_owner(&item.block_name)
        )
    } else if head {
        format!("`{shown}` ({layers}), from a `gate` join's `head_cuts = \"one\"`")
    } else {
        format!("`{shown}` ({layers}), from a join's `cuts = \"one\"`")
    }
}

fn describe_named(
    part_prefix: &str,
    pin: &PlacedPin,
    items: &[NamedChoice],
    noun: &str,
    head: bool,
) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    let n = items.len();
    let listed: Vec<String> = items
        .iter()
        .map(|i| quote_named(part_prefix, pin, i, head))
        .collect();
    Some(format!(
        "{n} single-cut {noun}{}: {}",
        if n == 1 { "" } else { "s" },
        listed.join("; ")
    ))
}

fn describe_side(
    contact: &str,
    part_prefix: &str,
    pin: &PlacedPin,
    profile: &PinProfile,
) -> String {
    let mut clauses: Vec<String> = Vec::new();
    if !profile.whole.is_empty() {
        let partial = matches!(profile.whole_coverage, WholeCoverage::Partial { .. });
        let listed: Vec<String> = profile
            .whole
            .iter()
            .map(|w| {
                let quoted = quote_whole(w);
                let mut detail: Vec<String> = Vec::new();
                if !w.scope.is_empty() {
                    detail.push(format!("in `{}`", within(&pin.instance, &w.scope)));
                }
                if partial && !w.layers.is_empty() {
                    detail.push(format!("on {}", format_layers(&w.layers)));
                }
                if detail.is_empty() {
                    quoted
                } else {
                    format!("{quoted} ({})", detail.join(", "))
                }
            })
            .collect();
        match profile.whole_coverage {
            WholeCoverage::All => clauses.push(format!("is stated whole by {}", listed.join(", "))),
            WholeCoverage::Partial { .. } => {
                clauses.push(format!("is stated whole in part by {}", listed.join(", ")))
            }
            WholeCoverage::None => {}
        }
    }
    let named_parts: Vec<String> = [
        describe_named(part_prefix, pin, &profile.heads, "head", true),
        describe_named(part_prefix, pin, &profile.vias, "via", false),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !named_parts.is_empty() {
        clauses.push(format!("has {}", named_parts.join(", and ")));
    }
    let body = if clauses.is_empty() {
        "has no statement of single cuts".to_string()
    } else {
        clauses.join(", and ")
    };
    format!(
        "  - `{contact}` (in `{}`, {:?}) {body}",
        pin.instance, pin.port
    )
}

/// Advice for whole-net coverage mismatches.
fn whole_advice((a, pa): (&PlacedPin, &PinProfile), (b, pb): (&PlacedPin, &PinProfile)) -> String {
    let one_whole_other_none = |whole_pin: &PlacedPin,
                                whole_p: &PinProfile,
                                none_pin: &PlacedPin,
                                none_p: &PinProfile|
     -> Option<String> {
        if whole_p.whole_coverage != WholeCoverage::All
            || none_p.whole_coverage != WholeCoverage::None
            || !none_p.heads.is_empty()
            || !none_p.vias.is_empty()
        {
            return None;
        }
        let add = if none_p.procedural {
            if none_pin.is_subcell {
                format!(
                    "add {:?} to the parameters' `single_cuts {{ nets: [...], why: \"...\" }}` \
                     (without `at`)",
                    none_pin.port
                )
            } else {
                format!(
                    "add `single_cuts {{ nets: [{:?}], why: \"...\" }}` to `{}`'s parameters",
                    none_pin.port, none_pin.instance
                )
            }
        } else {
            format!(
                "add `single_cuts([net({:?})])` to `{}`",
                none_pin.port, none_pin.instance
            )
        };
        let remove = match whole_p.whole.first() {
            Some(w) if w.procedural => {
                let owner = params_owner(&w.block_name);
                if w.nets.len() <= 1 {
                    format!(
                        "delete {owner} `single_cuts` statement for {:?}",
                        w.local_net
                    )
                } else {
                    format!(
                        "remove {:?} from {owner} `single_cuts {{ nets: [...] }}` (keeping its \
                         other nets)",
                        w.local_net
                    )
                }
            }
            Some(w) => {
                let place = within(&whole_pin.instance, &w.scope);
                if w.nets.len() <= 1 {
                    format!(
                        "delete `single_cuts({})` from `{place}`",
                        net_references(&w.nets)
                    )
                } else {
                    format!(
                        "remove `net({:?})` from `single_cuts({})` in `{place}`",
                        w.local_net,
                        net_references(&w.nets)
                    )
                }
            }
            None => format!(
                "remove the whole-net statement from `{}`",
                whole_pin.instance
            ),
        };
        Some(format!(
            "Mirror images keep their cuts alike: {add}, or {remove}."
        ))
    };
    if let Some(msg) =
        one_whole_other_none(a, pa, b, pb).or_else(|| one_whole_other_none(b, pb, a, pa))
    {
        return msg;
    }
    if !pa.procedural && !pb.procedural {
        return format!(
            "Mirror images keep their cuts alike: state both nets whole (`single_cuts([net({:?})])` in \
             `{}` and `single_cuts([net({:?})])` in `{}`), or state matching joins (`cuts = \"one\"` \
             or `head_cuts = \"one\"`) on both.",
            a.port, a.instance, b.port, b.instance
        );
    }
    if pa.procedural && pb.procedural && a.is_subcell && b.is_subcell {
        return format!(
            "Mirror images keep their cuts alike: state both nets whole in the parameters' \
             `single_cuts {{ nets: [{:?}, {:?}], why: \"...\" }}` (without `at`), or name \
             matching items in `single_cuts {{ nets: [...], at: [...], why: \"...\" }}` on both.",
            a.port, b.port
        );
    }
    "Mirror images keep their cuts alike: state both nets whole, or state matching items on both."
        .to_string()
}

/// Items in `ours` whose cut-layer set has no matching partner in `theirs`
/// (cancelling one item per matching layer set in deterministic order).
fn excess_items<'a>(ours: &'a [NamedChoice], theirs: &[NamedChoice]) -> Vec<&'a NamedChoice> {
    let mut matched: BTreeMap<&BTreeSet<String>, usize> = BTreeMap::new();
    for item in theirs {
        *matched.entry(&item.layers).or_insert(0) += 1;
    }
    let mut excess = Vec::new();
    for item in ours {
        if let Some(count) = matched.get_mut(&item.layers)
            && *count > 0
        {
            *count -= 1;
            continue;
        }
        excess.push(item);
    }
    excess
}

fn add_named_clause(
    part_prefix: &str,
    head: bool,
    target_pin: &PlacedPin,
    target_p: &PinProfile,
    lacking: &[&NamedChoice],
) -> String {
    let plural = lacking.len() > 1;
    let (noun, placeholder, stick_attr, stick_join) = if head {
        (
            if plural { "heads" } else { "head" },
            "<head>",
            "`head_cuts = \"one\"`",
            if plural {
                "`gate` joins"
            } else {
                "`gate` join"
            },
        )
    } else {
        (
            if plural { "vias" } else { "via" },
            "<via>",
            "`cuts = \"one\"`",
            if plural { "joins" } else { "join" },
        )
    };
    let layers: Vec<String> = lacking.iter().map(|i| format_layers(&i.layers)).collect();
    let layers_hint = if layers.is_empty() {
        String::new()
    } else {
        format!(" (on {})", layers.join(", "))
    };
    if target_p.procedural {
        if target_pin.is_subcell {
            let at_hint = format!(
                "{}/{placeholder}",
                within(part_prefix, &target_pin.instance)
            );
            format!(
                "add the matching {noun} of {:?} to the parameters' `single_cuts {{ nets: [{:?}], \
                 at: [{at_hint:?}], why: \"...\" }}`{layers_hint}",
                target_pin.port, target_pin.port
            )
        } else {
            format!(
                "add the matching {noun} of {:?} to `{}`'s parameters' `single_cuts {{ nets: \
                 [{:?}], at: [{placeholder:?}], why: \"...\" }}`{layers_hint}",
                target_pin.port, target_pin.instance, target_pin.port
            )
        }
    } else {
        format!(
            "write {stick_attr} on the matching {stick_join} of {:?} in `{}`{layers_hint}",
            target_pin.port, target_pin.instance
        )
    }
}

fn remove_named_clause(
    part_prefix: &str,
    head: bool,
    pin: &PlacedPin,
    excess: &[&NamedChoice],
) -> String {
    let (stick_attr, stick_join) = if head {
        ("`head_cuts = \"one\"`", "`gate` join")
    } else {
        ("`cuts = \"one\"`", "join")
    };
    let clauses: Vec<String> = excess
        .iter()
        .map(|item| {
            if item.procedural {
                let at = procedural_at_entry(part_prefix, pin, item);
                let owner = params_owner(&item.block_name);
                format!(
                    "remove {at:?} from {owner} `single_cuts` `at` (or delete that statement if \
                     {at:?} is its last `at` entry, since an empty `at` states {:?} whole)",
                    item.local_net
                )
            } else {
                let shown = within(&item.scope, &item.name);
                format!(
                    "remove {stick_attr} from the {stick_join} `{shown}` in `{}`",
                    pin.instance
                )
            }
        })
        .collect();
    clauses.join(" and ")
}

/// Advice for named head or named via mismatches, computed from the multiset
/// difference of cut-layer sets so shared items are never named for removal or
/// duplication. Every procedural creation example includes `why`, and every
/// procedural removal warns to delete the statement if removing its last `at`
/// entry would leave `at` empty.
fn named_advice(
    part_prefix: &str,
    head: bool,
    (a, pa): (&PlacedPin, &PinProfile),
    (b, pb): (&PlacedPin, &PinProfile),
) -> String {
    let (items_a, items_b) = if head {
        (&pa.heads, &pb.heads)
    } else {
        (&pa.vias, &pb.vias)
    };
    let excess_a = excess_items(items_a, items_b);
    let excess_b = excess_items(items_b, items_a);
    let mut adds = Vec::new();
    let mut removes = Vec::new();
    if !excess_a.is_empty() {
        adds.push(add_named_clause(part_prefix, head, b, pb, &excess_a));
        removes.push(remove_named_clause(part_prefix, head, a, &excess_a));
    }
    if !excess_b.is_empty() {
        adds.push(add_named_clause(part_prefix, head, a, pa, &excess_b));
        removes.push(remove_named_clause(part_prefix, head, b, &excess_b));
    }
    format!(
        "Mirror images keep their cuts alike: {}, or {}.",
        adds.join(" and "),
        removes.join(" and ")
    )
}

/// Actionable advice telling the designer what to write in their layout's own
/// syntax to make the two sides agree.
fn fix_advice(
    part_prefix: &str,
    first: (&PlacedPin, &PinProfile),
    second: (&PlacedPin, &PinProfile),
) -> String {
    if first.1.whole_coverage != second.1.whole_coverage {
        return whole_advice(first, second);
    }
    let head = layer_multiset(&first.1.heads) != layer_multiset(&second.1.heads);
    named_advice(part_prefix, head, first, second)
}

fn mismatch_words(
    top_name: &str,
    part_prefix: &str,
    pairing_name: &str,
    first: (&str, &PlacedPin, &PinProfile),
    second: (&str, &PlacedPin, &PinProfile),
) -> String {
    let header = format!(
        "{top_name}: `{pairing_name}` pairs {} and {} as mirror images, whose cut choices differ:",
        pin_header(first.0, first.1),
        pin_header(second.0, second.1)
    );
    let side_a = describe_side(first.0, part_prefix, first.1, first.2);
    let side_b = describe_side(second.0, part_prefix, second.1, second.2);
    let advice = fix_advice(part_prefix, (first.1, first.2), (second.1, second.2));
    format!("{header}\n{side_a};\n{side_b}.\n{advice}")
}

#[cfg(test)]
#[path = "cell_cuts_tests.rs"]
mod tests;
