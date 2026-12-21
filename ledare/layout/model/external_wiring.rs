// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! External wiring component graph, attachment checks, `connect` policy
//! coverage gate, derived `can_leave_open`, and `no_connect()` enforcement for
//! checked physical block interfaces.
//!
//! Ordinary electrical opens and shorts are checked first during drawing on the
//! full finished layout. This module checks compositional distribution across a
//! block's boundary using a separate external wiring graph built once per net:
//!
//! 1. Direct child interiors, forwarded pin copies, and finishing additions
//!    (G13 widening strips, end-pad extensions, and notch fills) are excluded
//!    from supplying attachments or linking components.
//! 2. Each placed checked child `(occurrence, port, site_key)` is a single
//!    graph node preserving continuity across its own exact canonical region,
//!    with no edge added between distinct sites or distinct pins of the same
//!    child merely because the child connects them internally.
//! 3. Attachments occur only through layer-wise parent via landings wholly
//!    enclosed within one site (never retrying a via pad as a same-layer wire),
//!    same-layer parent wires or terminals sharing a continuous cross-section
//!    at least `min_width_nm` long, or direct mating seams between sites of
//!    different instances sharing a continuous cross-section at least
//!    `min_width_nm` long.
//! 4. Every published parent site (including unions of child sites) must be
//!    wholly covered on its declared layer by one external component without
//!    manufacturing a bridge across disconnected child sites or leaving a gap.
//! 5. Internal nets require one common component across all internal choices
//!    plus a second distinct logical endpoint whenever a connected child pin is
//!    present. Exported nets require every internal choice `I` to contain some
//!    published public choice `P` (`P ⊆ I`), constructing a concrete
//!    counterexample hookup on failure.
//! 6. Every published port derives `can_leave_open` from internal endpoints and
//!    internal choices alone (without public choices and without the
//!    distinct-endpoint test), and any parent `no_connect()` targeting a placed
//!    checked child port with `can_leave_open == false` is rejected.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{Geometry, Rect as ProtoRect, cell};
use cell_tree::Tree;
use circuit_rust_proto::ledare::{Module, module};
use cut_connections::Index as RectGridIndex;
use geometry::{Rect, Transform};
use pdk_rust_proto::ledare::Pdk;
use physical_interface::region::{Region, Slab, YInterval};
use physical_interface::resolve_port_connect_requirements;
use physical_interface_rust_proto::ledare::{
    AttachmentEvent, ComponentPath, ConnectForm, ConnectRequirement, ContributionKind,
    Counterexample, DrawingBindings, ForwardedCopy, InterfaceCheckEntry, InterfaceCheckEntryKind,
    InterfaceCheckStatus, InterfaceDiagnostic, InterfacePort, LayerOwnership, MeasuredWitness,
    PhysicalInterface, PrivateSite, Requirement, Site, SourceLocation, requirement,
};

/// Connected-component identifier within a single net's external wiring graph.
pub type CompId = usize;

/// Connectivity rules for a PDK cut layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutSpec {
    pub below: Vec<String>,
    pub above: String,
}

impl CutSpec {
    /// Whether `layer` is one of the conductor endpoints of this cut layer.
    pub fn touches_layer(&self, layer: &str) -> bool {
        self.above == layer || self.below.iter().any(|b| b == layer)
    }

    /// Whether `layer` is a lower conductor of this cut layer.
    pub fn is_below(&self, layer: &str) -> bool {
        self.below.iter().any(|b| b == layer)
    }

    /// Whether `layer` is the upper conductor of this cut layer.
    pub fn is_above(&self, layer: &str) -> bool {
        self.above == layer
    }
}

/// PDK metal minimum widths, cut connectivity, and cut enclosure rules read
/// directly from a [`Pdk`] descriptor (supporting both full PDK descriptors and
/// minimal synthetic descriptors in unit tests).
#[derive(Clone, Debug, Default)]
pub struct WiringRules {
    min_width_nm: HashMap<String, i64>,
    cuts: HashMap<String, CutSpec>,
    conductors: HashSet<String>,
    cut_enclosures: HashMap<(String, String), (i64, i64)>,
}

impl WiringRules {
    /// Extracts wiring, cut, and enclosure rules from `pdk`.
    pub fn from_pdk(pdk: &Pdk) -> Self {
        let mut min_width_nm: HashMap<String, i64> = HashMap::new();
        let mut cuts: HashMap<String, CutSpec> = HashMap::new();
        let mut conductors: HashSet<String> = HashSet::new();
        let mut cut_enclosures: HashMap<(String, String), (i64, i64)> = HashMap::new();

        if let Some(layout) = pdk.layout.as_option() {
            for layer in &layout.layers {
                if layer.min_width_nm > 0 {
                    min_width_nm.insert(layer.name.clone(), layer.min_width_nm);
                }
            }
            for metal in &layout.metals {
                conductors.insert(metal.clone());
            }
            for cut in &layout.cuts {
                for b in &cut.below {
                    conductors.insert(b.clone());
                }
                if !cut.above.is_empty() {
                    conductors.insert(cut.above.clone());
                }
                cuts.insert(
                    cut.name.clone(),
                    CutSpec {
                        below: cut.below.clone(),
                        above: cut.above.clone(),
                    },
                );
            }
            // Match `Tech::enclosure`: directed `(layer, other)`, last rule wins,
            // `ends = sides.max(end_enclosure_nm.unwrap_or(0))`.
            for rule in &layout.rules {
                if let Some(sides) = rule.enclosure_nm {
                    let sides = sides.max(0);
                    let ends = sides.max(rule.end_enclosure_nm.unwrap_or(0));
                    cut_enclosures.insert((rule.layer.clone(), rule.other.clone()), (sides, ends));
                }
            }
        }

        Self {
            min_width_nm,
            cuts,
            conductors,
            cut_enclosures,
        }
    }

    /// Minimum width for `layer` in nm, falling back to `1` nm when a minimal
    /// synthetic PDK omits `min_width_nm` so corner touches never qualify.
    pub fn min_width_nm(&self, layer: &str) -> i64 {
        self.min_width_nm
            .get(layer)
            .copied()
            .filter(|&w| w > 0)
            .unwrap_or(1)
    }

    /// Whether `layer` is a cut layer.
    pub fn is_cut(&self, layer: &str) -> bool {
        self.cuts.contains_key(layer)
    }

    /// Cut connectivity specification for `cut_layer`, if it is a cut layer.
    pub fn cut_spec(&self, cut_layer: &str) -> Option<&CutSpec> {
        self.cuts.get(cut_layer)
    }

    /// Whether `layer` is a conductor layer. When a minimal synthetic PDK lists
    /// neither metals nor cuts, any non-cut layer is treated as a conductor.
    pub fn is_conductor(&self, layer: &str) -> bool {
        if self.is_cut(layer) {
            return false;
        }
        if self.conductors.is_empty() {
            return true;
        }
        self.conductors.contains(layer)
    }

    /// Directed `(sides, ends)` enclosure of `cut_layer` by conductor `layer`
    /// in nm (`ends >= sides >= 0`). Defaults to `(0, 0)` when unspecified.
    pub fn cut_enclosure(&self, layer: &str, cut_layer: &str) -> (i64, i64) {
        self.cut_enclosures
            .get(&(layer.to_string(), cut_layer.to_string()))
            .copied()
            .unwrap_or((0, 0))
    }
}

/// Geometric witness of a qualifying same-layer continuous cross-section join.
///
/// For an interior overlap, `x0 < x1` and `y0 < y1`. For a pure abutting seam
/// (zero overlap depth), either `x0 == x1` (vertical seam) or `y0 == y1`
/// (horizontal seam).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JoinWitness {
    pub x0: i64,
    pub y0: i64,
    pub x1: i64,
    pub y1: i64,
    pub length_nm: i64,
}

impl JoinWitness {
    fn to_proto_rect(self) -> ProtoRect {
        ProtoRect {
            x0: self.x0,
            y0: self.y0,
            x1: self.x1,
            y1: self.y1,
            ..Default::default()
        }
    }
}

/// Whether conductor rectangle `r` physically participates in the qualifying
/// same-layer join segment/overlap `w` (excluding distant wires in the same
/// merged polygon and excluding corner-only touches).
fn rect_contacts_join_witness(r: Rect, w: JoinWitness) -> bool {
    if w.x0 == w.x1 {
        // Vertical abutting seam at x = w.x0 along (w.y0, w.y1).
        r.x0 <= w.x0 && w.x0 <= r.x1 && r.y0 < w.y1 && w.y0 < r.y1
    } else if w.y0 == w.y1 {
        // Horizontal abutting seam at y = w.y0 along (w.x0, w.x1).
        r.y0 <= w.y0 && w.y0 <= r.y1 && r.x0 < w.x1 && w.x0 < r.x1
    } else {
        // Positive-area interior overlap rectangle.
        r.x0 < w.x1 && w.x0 < r.x1 && r.y0 < w.y1 && w.y0 < r.y1
    }
}

/// Tests whether two canonical [`Region`]s on the same layer share a continuous
/// horizontal or vertical cross-section of length at least `min_width_nm`.
///
/// Evaluates both vertical lines (sweeping consecutive x-edges and open
/// x-intervals) and horizontal lines (exact transpose swapping x and y):
/// - Along each open interval between consecutive rectangle edges, intersects
///   the active merged span lists of `a` and `b`.
/// - Along each boundary coordinate `c`, intersects the merged spans of one
///   region immediately on one side of `c` with those of the other immediately
///   on the opposite side, in both orders (`left(a) ∩ right(b)` and
///   `right(a) ∩ left(b)`).
///
/// Disconnected spans are never summed, corner touches and narrow corner clips
/// are rejected, and shallow full-width T joins and subdivided regions pass.
pub fn same_layer_join_witness(a: &Region, b: &Region, min_width_nm: i64) -> Option<JoinWitness> {
    let min_w = min_width_nm.max(1);
    let (ba, bb) = (a.bounds()?, b.bounds()?);
    if ba.x1 < bb.x0 || bb.x1 < ba.x0 || ba.y1 < bb.y0 || bb.y1 < ba.y0 {
        return None;
    }

    let mut best = best_vertical_cross_section(a, b, min_w);
    let a_t = transpose_region(a);
    let b_t = transpose_region(b);
    if let Some(w_t) = best_vertical_cross_section(&a_t, &b_t, min_w) {
        let horiz = JoinWitness {
            x0: w_t.y0,
            y0: w_t.x0,
            x1: w_t.y1,
            y1: w_t.x1,
            length_nm: w_t.length_nm,
        };
        if best.is_none_or(|cur| horiz.length_nm > cur.length_nm) {
            best = Some(horiz);
        }
    }
    best
}

fn transpose_region(r: &Region) -> Region {
    let rects = r
        .rects()
        .into_iter()
        .map(|rc| Rect::new(rc.y0, rc.x0, rc.y1, rc.x1));
    Region::from_rects(rects).unwrap_or_else(|_| Region::empty())
}

fn best_vertical_cross_section(a: &Region, b: &Region, min_width_nm: i64) -> Option<JoinWitness> {
    let mut xs: Vec<i64> = Vec::with_capacity((a.slabs().len() + b.slabs().len()) * 2);
    for s in a.slabs() {
        xs.push(s.x0);
        xs.push(s.x1);
    }
    for s in b.slabs() {
        xs.push(s.x0);
        xs.push(s.x1);
    }
    xs.sort_unstable();
    xs.dedup();
    if xs.is_empty() {
        return None;
    }

    let mut best: Option<JoinWitness> = None;
    let mut consider = |w: JoinWitness| {
        if w.length_nm >= min_width_nm && best.is_none_or(|cur| w.length_nm > cur.length_nm) {
            best = Some(w);
        }
    };

    // 1. Test every boundary line x = c in both abutting orders:
    //    left(a, c) ∩ right(b, c) and right(a, c) ∩ left(b, c).
    for &c in &xs {
        let a_left = slab_left_of(a.slabs(), c);
        let a_right = slab_right_of(a.slabs(), c);
        let b_left = slab_left_of(b.slabs(), c);
        let b_right = slab_right_of(b.slabs(), c);

        if let (Some(al), Some(br)) = (a_left, b_right)
            && let Some((y0, y1, len)) = max_y_intersection(&al.y_intervals, &br.y_intervals)
        {
            consider(JoinWitness {
                x0: c,
                y0,
                x1: c,
                y1,
                length_nm: len,
            });
        }
        if let (Some(ar), Some(bl)) = (a_right, b_left)
            && let Some((y0, y1, len)) = max_y_intersection(&ar.y_intervals, &bl.y_intervals)
        {
            consider(JoinWitness {
                x0: c,
                y0,
                x1: c,
                y1,
                length_nm: len,
            });
        }
    }

    // 2. Test every open interior interval (x_k, x_{k+1}) between consecutive edges.
    for pair in xs.windows(2) {
        let (x0, x1) = (pair[0], pair[1]);
        if let (Some(sa), Some(sb)) = (
            slab_covering(a.slabs(), x0, x1),
            slab_covering(b.slabs(), x0, x1),
        ) && let Some((y0, y1, len)) = max_y_intersection(&sa.y_intervals, &sb.y_intervals)
        {
            consider(JoinWitness {
                x0,
                y0,
                x1,
                y1,
                length_nm: len,
            });
        }
    }

    best
}

/// Slab covering the open neighborhood immediately left of `x` (`x0 < x <= x1`).
fn slab_left_of(slabs: &[Slab], x: i64) -> Option<&Slab> {
    let idx = slabs.partition_point(|s| s.x1 < x);
    slabs.get(idx).filter(|s| s.x0 < x && x <= s.x1)
}

/// Slab covering the open neighborhood immediately right of `x` (`x0 <= x < x1`).
fn slab_right_of(slabs: &[Slab], x: i64) -> Option<&Slab> {
    let idx = slabs.partition_point(|s| s.x1 <= x);
    slabs.get(idx).filter(|s| s.x0 <= x && x < s.x1)
}

fn slab_covering(slabs: &[Slab], x0: i64, x1: i64) -> Option<&Slab> {
    let idx = slabs.partition_point(|s| s.x1 <= x0);
    slabs.get(idx).filter(|s| s.x0 <= x0 && s.x1 >= x1)
}

/// Longest single overlapping closed y-interval between two sorted disjoint
/// interval lists. Never adds disconnected intervals together.
fn max_y_intersection(a: &[YInterval], b: &[YInterval]) -> Option<(i64, i64, i64)> {
    let mut i = 0usize;
    let mut j = 0usize;
    let mut best: Option<(i64, i64, i64)> = None;
    while i < a.len() && j < b.len() {
        let y0 = a[i].y0.max(b[j].y0);
        let y1 = a[i].y1.min(b[j].y1);
        if y0 < y1 {
            let len = y1 - y0;
            if best.is_none_or(|(_, _, bl)| len > bl) {
                best = Some((y0, y1, len));
            }
        }
        if a[i].y1 < b[j].y1 {
            i += 1;
        } else {
            j += 1;
        }
    }
    best
}

/// Returns `rect` expanded by `(dx, dy)` in integer nm, or `None` on overflow.
fn grown_checked(rect: &Rect, dx: i64, dy: i64) -> Option<Rect> {
    let x0 = rect.x0.checked_sub(dx)?;
    let y0 = rect.y0.checked_sub(dy)?;
    let x1 = rect.x1.checked_add(dx)?;
    let y1 = rect.y1.checked_add(dy)?;
    (x0 < x1 && y0 < y1).then(|| Rect::new(x0, y0, x1, y1))
}

/// Whether `region` encloses `cut` with symmetric or asymmetric `(sides, ends)`
/// cut enclosure rules (either horizontal or vertical end orientation).
pub fn rect_enclosed_in_region(region: &Region, cut: &Rect, sides: i64, ends: i64) -> bool {
    let sides = sides.max(0);
    let ends = ends.max(sides);
    let horiz = grown_checked(cut, ends, sides).is_some_and(|r| region.contains_rect(&r));
    if horiz {
        return true;
    }
    if ends == sides {
        return false;
    }
    grown_checked(cut, sides, ends).is_some_and(|r| region.contains_rect(&r))
}

/// Returns the smallest component occurring in every choice of `choices`, or
/// `None` if `choices` is empty or the intersection is empty.
pub fn common_component(choices: &[BTreeSet<CompId>]) -> Option<CompId> {
    let first = choices.first()?;
    if first.is_empty() {
        return None;
    }
    for &c in first {
        if choices[1..].iter().all(|ch| ch.contains(&c)) {
            return Some(c);
        }
    }
    None
}

/// Indexed family of public choices supporting fast containment queries
/// `∃ P ∈ public: P ⊆ I` without enumerating hookup combinations.
///
/// Singleton public choices are indexed directly by their sole component;
/// larger choices are indexed under one representative component (their
/// minimum `CompId`). Testing an internal choice `I` checks direct singleton
/// hits and then only candidates indexed under components present in `I`.
#[derive(Clone, Debug)]
pub struct PublicChoiceIndex {
    choices: Vec<BTreeSet<CompId>>,
    singletons: HashMap<CompId, usize>,
    multi_by_rep: HashMap<CompId, Vec<usize>>,
}

impl PublicChoiceIndex {
    /// Builds an index over `choices`. Empty choices are ignored because no
    /// valid port requirement can produce an empty choice.
    pub fn new(choices: Vec<BTreeSet<CompId>>) -> Self {
        let mut singletons: HashMap<CompId, usize> = HashMap::new();
        let mut multi_by_rep: HashMap<CompId, Vec<usize>> = HashMap::new();
        for (idx, ch) in choices.iter().enumerate() {
            match ch.len() {
                0 => {}
                1 => {
                    let c = *ch.iter().next().unwrap();
                    singletons.entry(c).or_insert(idx);
                }
                _ => {
                    let rep = *ch.iter().next().unwrap();
                    multi_by_rep.entry(rep).or_default().push(idx);
                }
            }
        }
        Self {
            choices,
            singletons,
            multi_by_rep,
        }
    }

    /// Returns the index of a public choice `P` with `P ⊆ internal`, if any.
    pub fn find_covering(&self, internal: &BTreeSet<CompId>) -> Option<usize> {
        // Fast path: singleton mandatory public choices.
        for &c in internal {
            if let Some(&idx) = self.singletons.get(&c) {
                return Some(idx);
            }
        }
        // Multi-component public choices indexed by one representative.
        for &c in internal {
            if let Some(cands) = self.multi_by_rep.get(&c) {
                for &idx in cands {
                    if self.choices[idx].is_subset(internal) {
                        return Some(idx);
                    }
                }
            }
        }
        None
    }
}

/// Checks exported-net policy coverage: for every internal choice `I`, finds a
/// public choice `P` with `P ⊆ I`. Returns `Ok(covering_indices)` on success or
/// `Err(first_uncovered_internal_index)` on failure.
pub fn check_exported_policy_choices(
    internal: &[BTreeSet<CompId>],
    public: &[BTreeSet<CompId>],
) -> Result<Vec<usize>, usize> {
    let index = PublicChoiceIndex::new(public.to_vec());
    let mut witnesses = Vec::with_capacity(internal.len());
    for (i, ch) in internal.iter().enumerate() {
        let Some(p_idx) = index.find_covering(ch) else {
            return Err(i);
        };
        witnesses.push(p_idx);
    }
    Ok(witnesses)
}

/// Whether `choices[idx]` is redundant in a family of distinct nonempty public
/// choices: removing it leaves the set of permitted hookups unchanged iff
/// another choice in `choices` is a proper subset of `choices[idx]`.
pub fn is_public_choice_redundant(choices: &[BTreeSet<CompId>], idx: usize) -> bool {
    let target = &choices[idx];
    choices
        .iter()
        .enumerate()
        .any(|(j, other)| j != idx && other.len() < target.len() && other.is_subset(target))
}

/// One placed direct checked child instance supplied to [`check_external_wiring`].
#[derive(Clone, Copy, Debug)]
pub struct PlacedChildInput<'a> {
    pub instance: &'a str,
    pub transform: Transform,
    pub interface: &'a PhysicalInterface,
}

/// Complete inputs for [`check_external_wiring`].
pub struct ExternalWiringInput<'a> {
    pub candidate: &'a PhysicalInterface,
    pub tree: &'a Tree,
    pub pdk: &'a Pdk,
    pub drawing_bindings: &'a DrawingBindings,
    pub top_module: &'a Module,
    /// Explicitly left-open child pins `(instance, child_port)` declared via
    /// schematic `no_connect()`.
    pub open_pins: &'a BTreeSet<(String, String)>,
    /// Placed direct checked child instances with their cell-0 transforms and
    /// validated `PhysicalInterface` contracts.
    pub placed_children: &'a [PlacedChildInput<'a>],
}

/// Output of [`check_external_wiring`]: pass/fail verdict, derived
/// `can_leave_open` per published port, resolved connect choices for any
/// `WholeForward` port requirements, and deterministic inspection entries.
#[derive(Clone, Debug)]
pub struct ExternalWiringResult {
    pub passed: bool,
    pub derived_can_leave_open: BTreeMap<String, bool>,
    pub resolved_whole_forwards: BTreeMap<String, Vec<ConnectRequirement>>,
    pub entries: Vec<InterfaceCheckEntry>,
}

/// Distinct logical endpoint identity on a net (counted before grouping
/// physical terminal pieces by component).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum LogicalEndpoint {
    ChildPin { instance: String, port: String },
    Terminal(String),
}

impl LogicalEndpoint {
    fn display(&self) -> String {
        match self {
            LogicalEndpoint::ChildPin { instance, port } => format!("{instance}.{port}"),
            LogicalEndpoint::Terminal(name) => name.clone(),
        }
    }
}

/// One node in a net's external wiring graph.
#[derive(Clone, Debug)]
struct GraphNode {
    label: String,
    kind: GraphNodeKind,
}

#[derive(Clone, Debug)]
enum GraphNodeKind {
    ParentWire { layer: String, rect: Rect },
    ParentViaPad { layer: String, rect: Rect },
    ParentCut,
    ParentTerminal { layer: String, rect: Rect },
    ChildSite { layer: String, region: Region },
}

/// One placed checked child site transformed into cell 0's frame.
#[derive(Clone, Debug)]
struct PlacedSiteInfo {
    node_id: usize,
    instance: String,
    port: String,
    site_key: String,
    layer: String,
    region: Region,
}

impl PlacedSiteInfo {
    fn display_name(&self) -> String {
        if self.site_key.is_empty() {
            format!("{}.{}", self.instance, self.port)
        } else {
            format!("{}.{}:{}", self.instance, self.port, self.site_key)
        }
    }
}

/// One parent via stack on a net, keeping required pre-finishing cuts and pads
/// separate from finishing metal and same-layer wires.
#[derive(Clone, Debug, Default)]
struct ViaGroup {
    cuts: Vec<(usize, String, Rect)>,
    pads_by_layer: BTreeMap<String, Vec<(usize, Rect)>>,
}

impl ViaGroup {
    /// Marks every cut and pad node of this via stack as excluded from
    /// baseline component computation while any layer of the via is deferred.
    fn mark_nodes_excluded(&self, excluded: &mut [bool]) {
        for &(nid, _, _) in &self.cuts {
            excluded[nid] = true;
        }
        for pads in self.pads_by_layer.values() {
            for &(nid, _) in pads {
                excluded[nid] = true;
            }
        }
    }
}

/// One finishing shape retained strictly for single-component public-site
/// support coverage (never for attachments or bridging components).
#[derive(Clone, Debug)]
struct FinishingShapeInfo {
    layer: String,
    rect: Rect,
    origin_shape_index: Option<u32>,
}

/// One internal choice on a net (either from a placed checked child pin
/// requirement or from one physical parent `TerminalPiece`).
#[derive(Clone, Debug)]
struct InternalChoice {
    components: BTreeSet<CompId>,
    /// `(node_id, comp_id, display_label)` of each participating site/piece.
    members: Vec<(usize, CompId, String)>,
    /// Distinct logical endpoints represented by this choice.
    logical_endpoints: Vec<LogicalEndpoint>,
    declaration: String,
    occurrence_path: String,
    site_key: String,
    /// Owning device/row name and scope when this choice represents a parent
    /// `TerminalPiece` (`occurrence_path` is empty).
    terminal_owner: String,
    /// True when `terminal_owner` is a generic native-rows fallback rather than
    /// an explicit user-declared row name (preventing a user row literally named
    /// `"rows"` from being confused with the fallback).
    terminal_owner_is_fallback: bool,
    terminal_scope: String,
    /// Schematic device names parsed from `TerminalPiece.endpoints` as a
    /// fallback when `terminal_owner` is absent or marked as a generic fallback.
    terminal_devices: Vec<String>,
}

/// Lookup table resolving declaring and using [`SourceLocation`]s for
/// external-wiring diagnostics from private `DrawingBindings` provenance.
struct LocationLookup<'a> {
    by_scope_kind_handle: HashMap<(&'a str, &'a str, &'a str), &'a SourceLocation>,
    by_kind_handle: HashMap<(&'a str, &'a str), &'a SourceLocation>,
    by_scope_handle: HashMap<(&'a str, &'a str), &'a SourceLocation>,
    by_handle: HashMap<&'a str, &'a SourceLocation>,
    child_target_by_inst: HashMap<&'a str, &'a str>,
}

impl<'a> LocationLookup<'a> {
    fn new(bindings: &'a DrawingBindings) -> Self {
        let mut by_scope_kind_handle = HashMap::new();
        let mut by_kind_handle = HashMap::new();
        let mut by_scope_handle = HashMap::new();
        let mut by_handle = HashMap::new();
        for sh in &bindings.source_handles {
            let Some(loc) = sh.location.as_option() else {
                continue;
            };
            if loc.file.is_empty() && loc.line == 0 {
                continue;
            }
            by_scope_kind_handle
                .entry((sh.scope.as_str(), sh.kind.as_str(), sh.handle.as_str()))
                .or_insert(loc);
            by_kind_handle
                .entry((sh.kind.as_str(), sh.handle.as_str()))
                .or_insert(loc);
            by_scope_handle
                .entry((sh.scope.as_str(), sh.handle.as_str()))
                .or_insert(loc);
            by_handle.entry(sh.handle.as_str()).or_insert(loc);
        }
        let mut child_target_by_inst = HashMap::new();
        for inst in &bindings.instances {
            if !inst.instance.is_empty() && !inst.child_target_label.is_empty() {
                child_target_by_inst
                    .entry(inst.instance.as_str())
                    .or_insert(inst.child_target_label.as_str());
            }
        }
        Self {
            by_scope_kind_handle,
            by_kind_handle,
            by_scope_handle,
            by_handle,
            child_target_by_inst,
        }
    }

    fn root(&self, kind: &str, handle: &str) -> Option<SourceLocation> {
        self.by_scope_kind_handle
            .get(&("", kind, handle))
            .copied()
            .cloned()
    }

    fn interface_loc(&self) -> Option<SourceLocation> {
        self.root("interface", "interface")
    }

    fn port_decl(&self, port: &str) -> Option<SourceLocation> {
        self.root("port", port)
            .or_else(|| self.root("forward", port))
            .or_else(|| self.interface_loc())
    }

    fn connect_decl_for(
        &self,
        port: &str,
        ic: &InternalChoice,
        public_choices: &[PublicChoice],
    ) -> Option<SourceLocation> {
        for pc in public_choices {
            if !pc.components.is_disjoint(&ic.components)
                && let Some(handle) = pc.source_handle.as_deref()
                && let Some(loc) = self.root("connect", handle)
            {
                return Some(loc);
            }
        }
        for pc in public_choices {
            if let Some(handle) = pc.source_handle.as_deref()
                && let Some(loc) = self.root("connect", handle)
            {
                return Some(loc);
            }
        }
        self.root("connect", port)
            .or_else(|| self.root("forward", port))
            .or_else(|| self.root("port", port))
            .or_else(|| self.interface_loc())
    }

    fn site_decl(&self, port: &str, site_key: &str) -> Option<SourceLocation> {
        let key = if site_key.is_empty() {
            port.to_string()
        } else {
            format!("{port}:{site_key}")
        };
        self.root("site", &key)
            .or_else(|| self.port_decl(port))
            .or_else(|| self.interface_loc())
    }

    fn scoped_site_decl(&self, scope: &str, port: &str, site_key: &str) -> Option<SourceLocation> {
        let key = if site_key.is_empty() {
            port.to_string()
        } else {
            format!("{port}:{site_key}")
        };
        self.by_scope_kind_handle
            .get(&(scope, "site", key.as_str()))
            .or_else(|| self.by_scope_kind_handle.get(&(scope, "port", port)))
            .or_else(|| self.by_scope_kind_handle.get(&(scope, "forward", port)))
            .or_else(|| {
                self.by_scope_kind_handle
                    .get(&(scope, "interface", "interface"))
            })
            .copied()
            .cloned()
            .or_else(|| self.site_decl(port, site_key))
    }

    fn instance_use(&self, inst: &str) -> Option<SourceLocation> {
        if inst.is_empty() {
            return None;
        }
        self.root("instance", inst)
            .or_else(|| {
                self.by_kind_handle
                    .get(&("instance", inst))
                    .copied()
                    .cloned()
            })
            .or_else(|| self.by_handle.get(inst).copied().cloned())
    }

    fn child_target_decl(&self, inst: &str) -> Option<SourceLocation> {
        self.child_target_by_inst
            .get(inst)
            .map(|label| SourceLocation {
                file: (*label).to_string(),
                ..Default::default()
            })
    }

    fn via_use(&self, scope: &str, via_name: &str) -> Option<SourceLocation> {
        let local_name = strip_scope_prefix(scope, via_name);
        self.by_scope_kind_handle
            .get(&(scope, "via", local_name))
            .or_else(|| self.by_scope_handle.get(&(scope, local_name)))
            .or_else(|| self.by_scope_kind_handle.get(&(scope, "via", via_name)))
            .or_else(|| self.by_scope_handle.get(&(scope, via_name)))
            .or_else(|| self.by_kind_handle.get(&("via", local_name)))
            .or_else(|| self.by_handle.get(local_name))
            .or_else(|| self.by_kind_handle.get(&("via", via_name)))
            .or_else(|| self.by_handle.get(via_name))
            .copied()
            .cloned()
    }

    fn row_in_scope(&self, scope: &str, owner: &str) -> Option<SourceLocation> {
        if owner.is_empty() {
            return None;
        }
        let local_owner = strip_scope_prefix(scope, owner);
        self.by_scope_kind_handle
            .get(&(scope, "row", local_owner))
            .or_else(|| self.by_scope_kind_handle.get(&(scope, "row", owner)))
            .copied()
            .cloned()
    }

    fn device_in_scope(&self, scope: &str, device: &str) -> Option<SourceLocation> {
        if device.is_empty() {
            return None;
        }
        let local_dev = strip_scope_prefix(scope, device);
        self.by_scope_kind_handle
            .get(&(scope, "device", local_dev))
            .or_else(|| self.by_scope_kind_handle.get(&(scope, "device", device)))
            .copied()
            .cloned()
    }

    fn row_any_scope(&self, owner: &str) -> Option<SourceLocation> {
        if owner.is_empty() {
            return None;
        }
        self.by_kind_handle.get(&("row", owner)).copied().cloned()
    }

    fn device_any_scope(&self, device: &str) -> Option<SourceLocation> {
        if device.is_empty() {
            return None;
        }
        self.by_kind_handle
            .get(&("device", device))
            .copied()
            .cloned()
    }

    fn terminal_use(&self, scope: &str, owner: &str) -> Option<SourceLocation> {
        if owner.is_empty() {
            return None;
        }
        let local_owner = strip_scope_prefix(scope, owner);
        self.by_scope_kind_handle
            .get(&(scope, "row", local_owner))
            .or_else(|| self.by_scope_kind_handle.get(&(scope, "row", owner)))
            .or_else(|| {
                self.by_scope_kind_handle
                    .get(&(scope, "device", local_owner))
            })
            .or_else(|| self.by_scope_kind_handle.get(&(scope, "device", owner)))
            .or_else(|| self.by_scope_handle.get(&(scope, local_owner)))
            .or_else(|| self.by_scope_handle.get(&(scope, owner)))
            .or_else(|| self.by_kind_handle.get(&("row", local_owner)))
            .or_else(|| self.by_kind_handle.get(&("row", owner)))
            .or_else(|| self.by_kind_handle.get(&("device", local_owner)))
            .or_else(|| self.by_kind_handle.get(&("device", owner)))
            .or_else(|| self.by_handle.get(local_owner))
            .or_else(|| self.by_handle.get(owner))
            .copied()
            .cloned()
    }

    fn choice_use(&self, ic: &InternalChoice) -> Option<SourceLocation> {
        if !ic.occurrence_path.is_empty() {
            self.instance_use(&ic.occurrence_path)
        } else {
            let explicit_row = !ic.terminal_owner.is_empty() && !ic.terminal_owner_is_fallback;
            let local_owner = strip_scope_prefix(&ic.terminal_scope, &ic.terminal_owner);
            explicit_row
                .then(|| self.row_in_scope(&ic.terminal_scope, &ic.terminal_owner))
                .flatten()
                .or_else(|| {
                    ic.terminal_devices
                        .iter()
                        .find_map(|dev| self.device_in_scope(&ic.terminal_scope, dev))
                })
                .or_else(|| {
                    explicit_row
                        .then(|| {
                            self.row_any_scope(local_owner)
                                .or_else(|| self.row_any_scope(&ic.terminal_owner))
                        })
                        .flatten()
                })
                .or_else(|| {
                    ic.terminal_devices.iter().find_map(|dev| {
                        let local_dev = strip_scope_prefix(&ic.terminal_scope, dev);
                        self.device_any_scope(local_dev)
                            .or_else(|| self.device_any_scope(dev))
                    })
                })
                .or_else(|| {
                    explicit_row
                        .then(|| self.terminal_use(&ic.terminal_scope, &ic.terminal_owner))
                        .flatten()
                })
                .or_else(|| {
                    ic.terminal_devices
                        .iter()
                        .find_map(|dev| self.terminal_use(&ic.terminal_scope, dev))
                })
        }
    }
}

/// Strips a leading `"{scope}/"` prefix from a flattened namespaced handle
/// when `scope` is non-empty, returning `name` unchanged otherwise.
fn strip_scope_prefix<'a>(scope: &str, name: &'a str) -> &'a str {
    if scope.is_empty() {
        return name;
    }
    name.strip_prefix(scope)
        .and_then(|rest| rest.strip_prefix('/'))
        .unwrap_or(name)
}

fn opt_loc(
    loc: Option<SourceLocation>,
) -> MessageField<SourceLocation, buffa::Inline<SourceLocation>> {
    loc.map_or_else(MessageField::none, MessageField::some)
}

/// One public choice on a published parent port.
#[derive(Clone, Debug)]
struct PublicChoice {
    components: BTreeSet<CompId>,
    /// `(site_key, Option<(comp_id, representative_node_id)>)` for each site in
    /// the choice; `None` marks a site whose export support check failed.
    sites: Vec<(String, Option<(CompId, usize)>)>,
    /// True iff this choice is non-empty and every site in it passed export
    /// support validation (only valid choices may cover internal choices).
    all_sites_valid: bool,
    declaration: String,
    /// Canonical `SourceHandle.handle` for an explicit `connect(...)`
    /// declaration, keeping multiple `connect` calls on one port distinct.
    source_handle: Option<String>,
}

/// Per-net verified external wiring graph after attachment resolution and
/// component computation.
///
/// Rejected via stacks (any via failing `via_landing`) have all incident edges
/// removed from `adj` and `comp_of[nid] == usize::MAX` so failed cuts/pads
/// never supply connectivity to policy coverage, `can_leave_open`, internal-net
/// checks, private-site support, or witness path reconstruction.
struct NetGraph {
    nodes: Vec<GraphNode>,
    adj: Vec<Vec<usize>>,
    comp_of: Vec<CompId>,
    placed_sites: Vec<PlacedSiteInfo>,
    child_site_index: HashMap<(String, String, String), usize>,
    shape_to_nodes: HashMap<u32, Vec<usize>>,
    finishing_shapes: Vec<FinishingShapeInfo>,
    attachments: Vec<AttachmentEvent>,
    landing_violations: Vec<InterfaceCheckEntry>,
}

/// Component-grouped same-layer planar support on one `(net, layer)`.
///
/// Shared by both deferred composite via-landing evaluation and unconditional
/// `PrivateSite` connected-support validation so both enforce the exact same
/// single-component coverage predicate:
///
/// `∃ verified component c: (child_sites[c] ∪ parent_metal[c]) ⊇ target`
///
/// Verified native via pads are retained separately and permitted only when
/// `allow_via_pads` is true (pure parent/subcell private sites overlapping zero
/// placed checked child sites).
struct ComponentLayerSupport {
    /// Combined planar support per verified component from `ParentWire`,
    /// `ParentTerminal`, and `ChildSite` nodes only (never via pads).
    region_by_comp: BTreeMap<CompId, Region>,
    /// Placed checked child site indices belonging to each verified component.
    child_sites_by_comp: BTreeMap<CompId, HashSet<usize>>,
    /// Eligible parent wire/terminal rectangles with `(comp_id, label, rect)`.
    parent_shapes: Vec<(CompId, String, Rect)>,
    /// Verified non-deferred parent via pads with `(comp_id, label, rect)`
    /// (used only when a private site overlaps zero placed child sites, e.g.
    /// a native MIM capacitor top-plate via landing pad).
    parent_via_pads: Vec<(CompId, String, Rect)>,
    /// Placed checked child sites with
    /// `(comp_id, site_idx, instance, display_name, region)`.
    child_sites: Vec<(CompId, usize, String, String, Region)>,
}

/// Diagnosis when no single verified component wholly covers a target region on
/// a layer.
enum UncoveredSupportDiagnosis {
    /// Multiple verified components contribute distinct non-redundant area
    /// inside the target region without a genuine external join.
    DisconnectedComponents {
        /// `(comp_id, operand_labels)` for each non-redundant contributing component.
        components: Vec<(CompId, Vec<String>)>,
        /// Child instances belonging to the contributing components.
        child_instances: Vec<String>,
        /// Whether more than one contributing component carries child sites.
        multiple_child_components: bool,
    },
    /// At most one verified component accounts for all supported area inside
    /// the target region, leaving an uncovered same-layer gap.
    UncoveredGap {
        /// The single dominant component covering all supported area, if any.
        sole_comp: Option<CompId>,
        /// Child instances in `sole_comp` overlapping the target region.
        child_instances: Vec<String>,
    },
}

/// Given non-empty per-component coverage regions inside a target whose union
/// is not covered by any single component, returns the indices of components
/// that contribute non-redundant coverage.
///
/// Prefers strictly essential components (each uniquely covering at least one
/// point covered by no other component); falls back to non-strictly-subsumed
/// components if fewer than two are strictly essential.
fn contributing_component_indices(covered: &[Region]) -> Vec<usize> {
    let essential: Vec<usize> = (0..covered.len())
        .filter(|&i| {
            let others = Region::from_rects(
                covered
                    .iter()
                    .enumerate()
                    .filter(|&(j, _)| j != i)
                    .flat_map(|(_, reg)| reg.rects()),
            )
            .unwrap_or_else(|_| Region::empty());
            !others.contains_region(&covered[i])
        })
        .collect();
    if essential.len() >= 2 {
        return essential;
    }
    (0..covered.len())
        .filter(|&i| {
            !(0..covered.len()).any(|j| {
                j != i && covered[j] != covered[i] && covered[j].contains_region(&covered[i])
            })
        })
        .collect()
}

impl ComponentLayerSupport {
    fn from_parts(
        parent_shapes: Vec<(CompId, String, Rect)>,
        parent_via_pads: Vec<(CompId, String, Rect)>,
        child_sites: Vec<(CompId, usize, String, String, Region)>,
    ) -> Option<Self> {
        if parent_shapes.is_empty() && parent_via_pads.is_empty() && child_sites.is_empty() {
            return None;
        }
        let mut rects_by_comp: BTreeMap<CompId, Vec<Rect>> = BTreeMap::new();
        let mut child_sites_by_comp: BTreeMap<CompId, HashSet<usize>> = BTreeMap::new();
        for &(cid, _, rect) in &parent_shapes {
            rects_by_comp.entry(cid).or_default().push(rect);
        }
        for (cid, s_idx, _, _, reg) in &child_sites {
            child_sites_by_comp.entry(*cid).or_default().insert(*s_idx);
            rects_by_comp
                .entry(*cid)
                .or_default()
                .extend(reg.rects().iter().copied());
        }
        let region_by_comp: BTreeMap<CompId, Region> = rects_by_comp
            .into_iter()
            .filter_map(|(cid, rects)| {
                let reg = Region::from_rects(rects).ok()?;
                (!reg.is_empty()).then_some((cid, reg))
            })
            .collect();
        Some(Self {
            region_by_comp,
            child_sites_by_comp,
            parent_shapes,
            parent_via_pads,
            child_sites,
        })
    }

    fn overlaps_child_site(&self, region: &Region) -> bool {
        self.child_sites
            .iter()
            .any(|(_, _, _, _, sreg)| sreg.overlaps_interior(region))
    }

    fn overlaps_wire_or_child(&self, region: &Region) -> bool {
        self.overlaps_child_site(region)
            || self
                .parent_shapes
                .iter()
                .any(|(_, _, rect)| region.overlaps_interior_rect(rect))
    }

    fn overlaps_via_pad(&self, region: &Region) -> bool {
        self.parent_via_pads
            .iter()
            .any(|(_, _, rect)| region.overlaps_interior_rect(rect))
    }

    fn child_sites_for_comp(&self, cid: CompId) -> HashSet<usize> {
        self.child_sites_by_comp
            .get(&cid)
            .cloned()
            .unwrap_or_default()
    }

    fn support_region_for(&self, cid: CompId, allow_via_pads: bool) -> Region {
        if !allow_via_pads {
            return self
                .region_by_comp
                .get(&cid)
                .cloned()
                .unwrap_or_else(Region::empty);
        }
        let mut rects: Vec<Rect> = self
            .region_by_comp
            .get(&cid)
            .map(Region::rects)
            .unwrap_or_default();
        for &(pad_cid, _, rect) in &self.parent_via_pads {
            if pad_cid == cid {
                rects.push(rect);
            }
        }
        Region::from_rects(rects).unwrap_or_else(|_| Region::empty())
    }

    /// Returns a verified component `cid` whose combined same-layer support
    /// `(child_sites[cid] ∪ parent_metal[cid])` (plus verified native via pads
    /// when `allow_via_pads` is true) completely contains `target`, uniformly
    /// handling pure parent metal, pure child sites, and mixed child+parent
    /// unions without rejecting incidental overlaps with unrelated components.
    fn covering_component(&self, target: &Region, allow_via_pads: bool) -> Option<CompId> {
        if target.is_empty() {
            return None;
        }
        if !allow_via_pads {
            return self
                .region_by_comp
                .iter()
                .find_map(|(&cid, reg)| reg.contains_region(target).then_some(cid));
        }
        let mut candidate_comps: BTreeSet<CompId> = BTreeSet::new();
        for &(cid, _, rect) in &self.parent_shapes {
            if target.overlaps_interior_rect(&rect) {
                candidate_comps.insert(cid);
            }
        }
        for &(cid, _, rect) in &self.parent_via_pads {
            if target.overlaps_interior_rect(&rect) {
                candidate_comps.insert(cid);
            }
        }
        for (cid, _, _, _, sreg) in &self.child_sites {
            if sreg.overlaps_interior(target) {
                candidate_comps.insert(*cid);
            }
        }
        candidate_comps
            .into_iter()
            .find(|&cid| self.support_region_for(cid, true).contains_region(target))
    }

    /// Diagnoses why no single verified component covers `target`, attributing
    /// `DisconnectedComponents` only when multiple verified components
    /// contribute actual non-redundant area inside `target` (never blaming
    /// incidental overlaps wholly covered by another component).
    fn diagnose_uncovered(
        &self,
        target: &Region,
        allow_via_pads: bool,
    ) -> UncoveredSupportDiagnosis {
        struct CompTargetOverlap {
            cid: CompId,
            covered: Region,
            child_labels: Vec<String>,
            child_instances: Vec<String>,
            parent_labels: Vec<String>,
        }

        let mut overlapping_cids: BTreeSet<CompId> = BTreeSet::new();
        for (cid, _, _, _, sreg) in &self.child_sites {
            if sreg.overlaps_interior(target) {
                overlapping_cids.insert(*cid);
            }
        }
        for &(cid, _, rect) in &self.parent_shapes {
            if target.overlaps_interior_rect(&rect) {
                overlapping_cids.insert(cid);
            }
        }
        if allow_via_pads {
            for &(cid, _, rect) in &self.parent_via_pads {
                if target.overlaps_interior_rect(&rect) {
                    overlapping_cids.insert(cid);
                }
            }
        }

        let mut overlaps: Vec<CompTargetOverlap> = Vec::new();
        for cid in overlapping_cids {
            let covered = self
                .support_region_for(cid, allow_via_pads)
                .intersect(target);
            if covered.is_empty() {
                continue;
            }
            let mut child_labels: Vec<String> = Vec::new();
            let mut child_instances: Vec<String> = Vec::new();
            for (s_cid, _, inst, display, sreg) in &self.child_sites {
                if *s_cid == cid && sreg.overlaps_interior(target) {
                    if !child_labels.contains(display) {
                        child_labels.push(display.clone());
                    }
                    if !child_instances.contains(inst) {
                        child_instances.push(inst.clone());
                    }
                }
            }
            let mut parent_labels: Vec<String> = Vec::new();
            for (p_cid, label, rect) in &self.parent_shapes {
                if *p_cid == cid
                    && target.overlaps_interior_rect(rect)
                    && !parent_labels.contains(label)
                {
                    parent_labels.push(label.clone());
                }
            }
            if allow_via_pads {
                for (p_cid, label, rect) in &self.parent_via_pads {
                    if *p_cid == cid
                        && target.overlaps_interior_rect(rect)
                        && !parent_labels.contains(label)
                    {
                        parent_labels.push(label.clone());
                    }
                }
            }
            overlaps.push(CompTargetOverlap {
                cid,
                covered,
                child_labels,
                child_instances,
                parent_labels,
            });
        }

        if overlaps.is_empty() {
            return UncoveredSupportDiagnosis::UncoveredGap {
                sole_comp: None,
                child_instances: Vec::new(),
            };
        }

        let total_supported = Region::from_rects(overlaps.iter().flat_map(|o| o.covered.rects()))
            .unwrap_or_else(|_| Region::empty());
        if let Some(sole) = overlaps
            .iter()
            .find(|o| !o.child_labels.is_empty() && o.covered == total_supported)
            .or_else(|| overlaps.iter().find(|o| o.covered == total_supported))
        {
            return UncoveredSupportDiagnosis::UncoveredGap {
                sole_comp: Some(sole.cid),
                child_instances: sole.child_instances.clone(),
            };
        }

        let covered_regions: Vec<Region> = overlaps.iter().map(|o| o.covered.clone()).collect();
        let kept = contributing_component_indices(&covered_regions);
        let mut components: Vec<(CompId, Vec<String>)> = Vec::with_capacity(kept.len());
        let mut child_instances: Vec<String> = Vec::new();
        let mut child_comp_count = 0usize;
        for idx in kept {
            let o = &overlaps[idx];
            let labels = if !o.child_labels.is_empty() {
                child_comp_count += 1;
                o.child_labels.clone()
            } else {
                o.parent_labels.clone()
            };
            for inst in &o.child_instances {
                if !child_instances.contains(inst) {
                    child_instances.push(inst.clone());
                }
            }
            components.push((o.cid, labels));
        }
        UncoveredSupportDiagnosis::DisconnectedComponents {
            components,
            child_instances,
            multiple_child_components: child_comp_count > 1,
        }
    }
}

impl NetGraph {
    /// Deterministic shortest node-label path between `src` and `dst` within
    /// the same verified connected component.
    fn shortest_path(&self, src: usize, dst: usize) -> Option<ComponentPath> {
        let (&cs, &cd) = (self.comp_of.get(src)?, self.comp_of.get(dst)?);
        if cs == usize::MAX || cs != cd {
            return None;
        }
        if src == dst {
            return Some(ComponentPath {
                nodes: vec![self.nodes[src].label.clone()],
                ..Default::default()
            });
        }
        let mut prev: Vec<Option<usize>> = vec![None; self.nodes.len()];
        let mut visited = vec![false; self.nodes.len()];
        let mut queue = VecDeque::new();
        visited[src] = true;
        queue.push_back(src);
        while let Some(u) = queue.pop_front() {
            for &v in &self.adj[u] {
                if !visited[v] {
                    visited[v] = true;
                    prev[v] = Some(u);
                    if v == dst {
                        let mut chain = vec![dst];
                        let mut cur = dst;
                        while let Some(p) = prev[cur] {
                            chain.push(p);
                            cur = p;
                        }
                        chain.reverse();
                        return Some(ComponentPath {
                            nodes: chain
                                .into_iter()
                                .map(|id| self.nodes[id].label.clone())
                                .collect(),
                            ..Default::default()
                        });
                    }
                    queue.push_back(v);
                }
            }
        }
        None
    }

    /// Computes the same-layer planar support region of component `comp` on
    /// `layer`, including parent non-excluded conductor shapes in `comp`,
    /// finishing shapes originating from parent shapes in `comp`, and the exact
    /// transformed regions of explicitly allowed child sites in `comp`.
    fn support_region_for_component(
        &self,
        comp: CompId,
        layer: &str,
        allowed_child_site_nodes: &HashSet<usize>,
    ) -> Region {
        let mut rects: Vec<Rect> = Vec::new();
        for (node_id, node) in self.nodes.iter().enumerate() {
            if self.comp_of[node_id] != comp {
                continue;
            }
            match &node.kind {
                GraphNodeKind::ParentWire { layer: l, rect, .. }
                | GraphNodeKind::ParentViaPad { layer: l, rect, .. }
                | GraphNodeKind::ParentTerminal { layer: l, rect, .. }
                    if l == layer =>
                {
                    rects.push(*rect)
                }
                GraphNodeKind::ChildSite {
                    layer: l, region, ..
                } if l == layer && allowed_child_site_nodes.contains(&node_id) => {
                    rects.extend(region.rects());
                }
                _ => {}
            }
        }
        for fin in &self.finishing_shapes {
            if fin.layer != layer {
                continue;
            }
            if let Some(orig_idx) = fin.origin_shape_index
                && let Some(orig_nodes) = self.shape_to_nodes.get(&orig_idx)
                && orig_nodes.iter().any(|&nid| self.comp_of[nid] == comp)
            {
                rects.push(fin.rect);
            }
        }
        Region::from_rects(rects).unwrap_or_else(|_| Region::empty())
    }

    /// Picks a deterministic representative node in component `comp` on `layer`
    /// that intersects `region` (preferring an explicit child site origin when
    /// present, otherwise a parent conductor overlapping `region`).
    fn representative_node_for_site(
        &self,
        comp: CompId,
        layer: &str,
        region: &Region,
        origin_nodes: &[usize],
    ) -> Option<usize> {
        if let Some(&nid) = origin_nodes.iter().find(|&&nid| self.comp_of[nid] == comp) {
            return Some(nid);
        }
        for (node_id, node) in self.nodes.iter().enumerate() {
            if self.comp_of[node_id] != comp {
                continue;
            }
            match &node.kind {
                GraphNodeKind::ParentWire { layer: l, rect, .. }
                | GraphNodeKind::ParentViaPad { layer: l, rect, .. }
                | GraphNodeKind::ParentTerminal { layer: l, rect, .. }
                    if l == layer && region.overlaps_interior_rect(rect) =>
                {
                    return Some(node_id);
                }
                _ => {}
            }
        }
        // Fallback: any node in `comp` on `layer`, or any node in `comp`.
        for (node_id, node) in self.nodes.iter().enumerate() {
            if self.comp_of[node_id] != comp {
                continue;
            }
            let same_layer = match &node.kind {
                GraphNodeKind::ParentWire { layer: l, .. }
                | GraphNodeKind::ParentViaPad { layer: l, .. }
                | GraphNodeKind::ParentTerminal { layer: l, .. }
                | GraphNodeKind::ChildSite { layer: l, .. } => l == layer,
                GraphNodeKind::ParentCut => false,
            };
            if same_layer {
                return Some(node_id);
            }
        }
        self.comp_of.iter().position(|&c| c == comp)
    }

    /// Extracts eligible same-layer support (`ParentWire`, `ParentTerminal`,
    /// placed `ChildSite`, and verified non-deferred `ParentViaPad` nodes
    /// grouped by verified external component, strictly excluding finishing
    /// shapes, forwarded copies, and failed deferred vias) on `layer` for
    /// private-site validation.
    fn private_layer_support(&self, layer: &str) -> Option<ComponentLayerSupport> {
        let mut parent_shapes: Vec<(CompId, String, Rect)> = Vec::new();
        let mut parent_via_pads: Vec<(CompId, String, Rect)> = Vec::new();
        let mut child_sites: Vec<(CompId, usize, String, String, Region)> = Vec::new();

        for (nid, node) in self.nodes.iter().enumerate() {
            let cid = self.comp_of[nid];
            if cid == usize::MAX {
                continue;
            }
            match &node.kind {
                GraphNodeKind::ParentWire { layer: l, rect }
                | GraphNodeKind::ParentTerminal { layer: l, rect }
                    if l == layer =>
                {
                    parent_shapes.push((cid, node.label.clone(), *rect));
                }
                GraphNodeKind::ParentViaPad { layer: l, rect } if l == layer => {
                    parent_via_pads.push((cid, node.label.clone(), *rect));
                }
                _ => {}
            }
        }
        for (s_idx, site) in self.placed_sites.iter().enumerate() {
            if site.layer != layer {
                continue;
            }
            let cid = self.comp_of[site.node_id];
            if cid == usize::MAX {
                continue;
            }
            child_sites.push((
                cid,
                s_idx,
                site.instance.clone(),
                site.display_name(),
                site.region.clone(),
            ));
        }
        ComponentLayerSupport::from_parts(parent_shapes, parent_via_pads, child_sites)
    }
}

/// Runs the complete external wiring check, policy coverage gate,
/// `can_leave_open` derivation, and `no_connect()` enforcement on a checked
/// physical interface candidate.
pub fn check_external_wiring(input: &ExternalWiringInput<'_>) -> ExternalWiringResult {
    let rules = WiringRules::from_pdk(input.pdk);
    let cell0_geom: Option<&Geometry> = match &input.tree.message(0).body {
        Some(cell::Body::Geometry(g)) => Some(g),
        _ => None,
    };

    // Map `(instance_name, child_port) -> parent_net` from circuit top module.
    let mut inst_connections: HashMap<(&str, &str), &str> = HashMap::new();
    if let Some(module::Body::Netlist(netlist)) = &input.top_module.body {
        for inst in &netlist.instances {
            for conn in &inst.connections {
                inst_connections
                    .insert((inst.name.as_str(), conn.port.as_str()), conn.net.as_str());
            }
        }
    }

    // Index placed checked children by instance name (sorted deterministically).
    let mut children_by_inst: BTreeMap<&str, PlacedChildInput<'_>> = BTreeMap::new();
    for &child in input.placed_children {
        children_by_inst.insert(child.instance, child);
    }

    // Index published parent ports by port name.
    let mut published_ports_by_name: BTreeMap<&str, &InterfacePort> = BTreeMap::new();
    for port in &input.candidate.ports {
        published_ports_by_name.insert(port.name.as_str(), port);
    }

    // Group candidate requirements by parent port.
    let mut parent_reqs_by_port: HashMap<&str, Vec<&Requirement>> = HashMap::new();
    for req in &input.candidate.requirements {
        parent_reqs_by_port
            .entry(req.port.as_str())
            .or_default()
            .push(req);
    }

    // Collect excluded finishing shape indices once across cell 0.
    let mut excluded_finishing_shapes: HashSet<u32> = HashSet::new();
    let mut finishing_by_net: HashMap<&str, Vec<FinishingShapeInfo>> = HashMap::new();
    for fin in &input.drawing_bindings.finishing_provenance {
        excluded_finishing_shapes.insert(fin.shape_index);
        if let Some(r) = pi_rect_checked(fin.rect.as_option()) {
            finishing_by_net
                .entry(fin.net.as_str())
                .or_default()
                .push(FinishingShapeInfo {
                    layer: fin.layer.clone(),
                    rect: r,
                    origin_shape_index: fin.origin_shape_index,
                });
        }
    }
    if let Some(geom) = cell0_geom {
        for (idx, shape) in geom.shapes.iter().enumerate() {
            if shape.relaxed_strip
                && let Ok(u) = u32::try_from(idx)
            {
                excluded_finishing_shapes.insert(u);
            }
        }
    }
    for rc in &input.drawing_bindings.run_contributions {
        if matches!(
            rc.kind.as_known(),
            Some(
                ContributionKind::CONTRIBUTION_RELAXED_STRIP
                    | ContributionKind::CONTRIBUTION_END_PAD
                    | ContributionKind::CONTRIBUTION_NOTCH_FILL
            )
        ) {
            excluded_finishing_shapes.insert(rc.shape_index);
        }
    }

    // Forwarded-copy-only shapes: exclude any shape_index whose ONLY
    // run_contributions are `CONTRIBUTION_FORWARDED_COPY`.
    let mut forwarded_copy_shapes: HashSet<u32> = HashSet::new();
    let mut non_copy_shapes: HashSet<u32> = HashSet::new();
    for rc in &input.drawing_bindings.run_contributions {
        match rc.kind.as_known() {
            Some(ContributionKind::CONTRIBUTION_FORWARDED_COPY) => {
                forwarded_copy_shapes.insert(rc.shape_index);
            }
            Some(
                ContributionKind::CONTRIBUTION_WIRE
                | ContributionKind::CONTRIBUTION_VIA_PAD
                | ContributionKind::CONTRIBUTION_VIA_CUT
                | ContributionKind::CONTRIBUTION_TERMINAL,
            ) => {
                non_copy_shapes.insert(rc.shape_index);
            }
            _ => {}
        }
    }
    let pure_forwarded_copy_shapes: HashSet<u32> = forwarded_copy_shapes
        .difference(&non_copy_shapes)
        .copied()
        .collect();

    // Index `LayerOwnership` by shape_index for via_name/scope resolution.
    let mut ownership_by_shape: HashMap<u32, Vec<&LayerOwnership>> = HashMap::new();
    for lo in &input.drawing_bindings.layer_ownership {
        ownership_by_shape
            .entry(lo.shape_index)
            .or_default()
            .push(lo);
    }

    let locations = LocationLookup::new(input.drawing_bindings);

    let mut entries: Vec<InterfaceCheckEntry> = Vec::new();
    let mut passed = true;

    // 1. Check `no_connect()` enforcement on every explicitly left-open pin of
    //    every placed checked child.
    let mut child_can_leave_open: HashMap<(String, String), bool> = HashMap::new();
    for (&inst_name, child) in &children_by_inst {
        for cport in &child.interface.ports {
            child_can_leave_open.insert(
                (inst_name.to_string(), cport.name.clone()),
                cport.can_leave_open,
            );
            let pin_key = (inst_name.to_string(), cport.name.clone());
            if input.open_pins.contains(&pin_key) {
                if cport.can_leave_open {
                    entries.push(InterfaceCheckEntry {
                        key: format!("external_wiring:open_pin:{inst_name}:{}", cport.name),
                        kind: EnumValue::from(
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                        ),
                        status: EnumValue::from(
                            InterfaceCheckStatus::INTERFACE_CHECK_STATUS_DELIBERATELY_UNUSED,
                        ),
                        occurrence_path: inst_name.to_string(),
                        port: cport.name.clone(),
                        ..Default::default()
                    });
                } else {
                    passed = false;
                    let using_loc = locations
                        .instance_use(inst_name)
                        .or_else(|| locations.interface_loc());
                    let declaring_loc = locations
                        .child_target_decl(inst_name)
                        .or_else(|| locations.interface_loc())
                        .or_else(|| using_loc.clone());
                    entries.push(InterfaceCheckEntry {
                        key: format!("external_wiring:open_pin:{inst_name}:{}", cport.name),
                        kind: EnumValue::from(
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE,
                        ),
                        status: EnumValue::from(
                            InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
                        ),
                        occurrence_path: inst_name.to_string(),
                        port: cport.name.clone(),
                        diagnostics: vec![InterfaceDiagnostic {
                            message: format!(
                                "{inst_name}.{} is left open via no_connect(), but its checked \
                                 interface sets can_leave_open=false because its internal branches \
                                 require an external parent connection",
                                cport.name
                            ),
                            rule: "no_connect".to_string(),
                            declaring_location: opt_loc(declaring_loc),
                            using_location: opt_loc(using_loc),
                            ..Default::default()
                        }],
                        ..Default::default()
                    });
                }
            }
        }
    }

    // Collect every net to inspect in deterministic sorted order.
    let mut all_nets: BTreeSet<String> = BTreeSet::new();
    for port in &input.candidate.ports {
        all_nets.insert(port.name.clone());
    }
    for &net in inst_connections.values() {
        if !net.is_empty() {
            all_nets.insert(net.to_string());
        }
    }
    for tp in &input.drawing_bindings.terminal_pieces {
        if !tp.net.is_empty() {
            all_nets.insert(tp.net.clone());
        }
    }
    for rc in &input.drawing_bindings.run_contributions {
        if !rc.net.is_empty() {
            all_nets.insert(rc.net.clone());
        }
    }

    // Group placed child ports by parent net.
    let mut child_pins_by_net: BTreeMap<String, Vec<(&str, &InterfacePort, &PhysicalInterface)>> =
        BTreeMap::new();
    for (&inst_name, child) in &children_by_inst {
        for cport in &child.interface.ports {
            if let Some(&parent_net) = inst_connections.get(&(inst_name, cport.name.as_str()))
                && !parent_net.is_empty()
            {
                child_pins_by_net
                    .entry(parent_net.to_string())
                    .or_default()
                    .push((inst_name, cport, child.interface));
            }
        }
    }

    let mut derived_can_leave_open: BTreeMap<String, bool> = BTreeMap::new();
    let mut resolved_whole_forwards: BTreeMap<String, Vec<ConnectRequirement>> = BTreeMap::new();
    for req in &input.candidate.requirements {
        if let Some(requirement::Kind::WholeForward(fwd)) = &req.kind
            && let Some(child) = children_by_inst.get(fwd.instance.as_str())
            && let Some(cport) = child
                .interface
                .ports
                .iter()
                .find(|p| p.name == fwd.child_port)
        {
            let creqs: Vec<&Requirement> = child
                .interface
                .requirements
                .iter()
                .filter(|r| r.port == cport.name)
                .collect();
            resolved_whole_forwards.insert(
                req.port.clone(),
                resolve_port_connect_requirements(cport, &creqs),
            );
        }
    }

    // 2. Build the external wiring graph ONCE per net and evaluate attachments,
    //    public exports/unions, policy coverage, and derived `can_leave_open`.
    let private_layers: HashSet<&str> = input
        .drawing_bindings
        .private_sites
        .iter()
        .map(|ps| ps.layer.as_str())
        .collect();
    let mut private_support_by_net: BTreeMap<String, BTreeMap<String, ComponentLayerSupport>> =
        BTreeMap::new();

    for net in &all_nets {
        let net_graph = build_net_graph(
            net,
            &rules,
            input.drawing_bindings,
            &excluded_finishing_shapes,
            &pure_forwarded_copy_shapes,
            &ownership_by_shape,
            finishing_by_net
                .get(net.as_str())
                .map(Vec::as_slice)
                .unwrap_or(&[]),
            &children_by_inst,
            &inst_connections,
            &locations,
        );

        if !private_layers.is_empty() {
            let mut per_layer: BTreeMap<String, ComponentLayerSupport> = BTreeMap::new();
            for &layer in &private_layers {
                if let Some(support) = net_graph.private_layer_support(layer) {
                    per_layer.insert(layer.to_string(), support);
                }
            }
            if !per_layer.is_empty() {
                private_support_by_net.insert(net.clone(), per_layer);
            }
        }

        if !net_graph.landing_violations.is_empty() {
            passed = false;
            entries.extend(net_graph.landing_violations.iter().cloned());
        }

        // Gather logical endpoints (before grouping physical pieces by component)
        // and internal choices for this net.
        let mut endpoints: BTreeSet<LogicalEndpoint> = BTreeSet::new();
        let mut internal_choices: Vec<InternalChoice> = Vec::new();
        let mut has_connected_child_pin = false;

        if let Some(child_pins) = child_pins_by_net.get(net.as_str()) {
            for &(inst_name, cport, child_iface) in child_pins {
                if input
                    .open_pins
                    .contains(&(inst_name.to_string(), cport.name.clone()))
                {
                    // Skip feed requirements ONLY for explicitly `no_connect()` pins.
                    continue;
                }
                has_connected_child_pin = true;
                endpoints.insert(LogicalEndpoint::ChildPin {
                    instance: inst_name.to_string(),
                    port: cport.name.clone(),
                });
                let child_reqs: Vec<&Requirement> = child_iface
                    .requirements
                    .iter()
                    .filter(|r| r.port == cport.name)
                    .collect();
                let raw_choices = reduce_child_port_choices(cport, &child_reqs);
                for (keys, decl) in raw_choices {
                    let mut components = BTreeSet::new();
                    let mut members = Vec::new();
                    let single_site_key = if keys.len() == 1 {
                        keys[0].clone()
                    } else {
                        String::new()
                    };
                    for sk in &keys {
                        if let Some(&site_idx) = net_graph.child_site_index.get(&(
                            inst_name.to_string(),
                            cport.name.clone(),
                            sk.clone(),
                        )) {
                            let site_info = &net_graph.placed_sites[site_idx];
                            let nid = site_info.node_id;
                            let cid = net_graph.comp_of[nid];
                            components.insert(cid);
                            members.push((nid, cid, site_info.display_name()));
                        }
                    }
                    internal_choices.push(InternalChoice {
                        components,
                        members,
                        logical_endpoints: vec![LogicalEndpoint::ChildPin {
                            instance: inst_name.to_string(),
                            port: cport.name.clone(),
                        }],
                        declaration: format!("{inst_name}.{} {decl}", cport.name),
                        occurrence_path: inst_name.to_string(),
                        site_key: single_site_key,
                        terminal_owner: String::new(),
                        terminal_owner_is_fallback: false,
                        terminal_scope: String::new(),
                        terminal_devices: Vec::new(),
                    });
                }
            }
        }

        // Add every physical parent `TerminalPiece` on this net as its own
        // singleton choice while keeping logical endpoint identity separate.
        for tp in &input.drawing_bindings.terminal_pieces {
            if tp.net != *net || excluded_finishing_shapes.contains(&tp.shape_index) {
                continue;
            }
            let logical_eps: Vec<String> = if tp.endpoints.is_empty() {
                vec![format!("{}.{}", tp.owner, tp.terminal)]
            } else {
                tp.endpoints.clone()
            };
            for ep in &logical_eps {
                endpoints.insert(LogicalEndpoint::Terminal(ep.clone()));
            }
            let Some(node_id) = net_graph.shape_to_nodes.get(&tp.shape_index).and_then(|v| {
                v.iter()
                    .copied()
                    .find(|&nid| net_graph.comp_of[nid] != usize::MAX)
            }) else {
                continue;
            };
            let comp = net_graph.comp_of[node_id];
            let ep_label = logical_eps.join(",");
            let piece_label = format!("terminal:{ep_label}@{}({})", tp.layer, tp.piece_id);
            let mut components = BTreeSet::new();
            components.insert(comp);
            let mut terminal_devices: Vec<String> = Vec::new();
            for ep in &logical_eps {
                if !ep.starts_with("tap:")
                    && !ep.starts_with("dummy:")
                    && let Some((dev, _)) = ep.split_once('.')
                    && !dev.is_empty()
                    && !terminal_devices.iter().any(|existing| existing == dev)
                {
                    terminal_devices.push(dev.to_string());
                }
            }
            internal_choices.push(InternalChoice {
                components,
                members: vec![(node_id, comp, piece_label)],
                logical_endpoints: logical_eps
                    .iter()
                    .cloned()
                    .map(LogicalEndpoint::Terminal)
                    .collect(),
                declaration: format!("parent terminal `{ep_label}` ({})", tp.piece_id),
                occurrence_path: String::new(),
                site_key: tp.piece_id.clone(),
                terminal_owner: tp.owner.clone(),
                terminal_owner_is_fallback: tp.fallback_owner,
                terminal_scope: tp.scope.clone(),
                terminal_devices,
            });
        }

        if let Some(&pub_port) = published_ports_by_name.get(net.as_str()) {
            // Exported net:
            // (a) Derive `can_leave_open` from internal endpoints & choices alone
            //     (no help from public choices; omits distinct-endpoint test).
            let (can_open, open_reason) =
                derive_can_leave_open(&endpoints, &internal_choices, &child_can_leave_open);
            derived_can_leave_open.insert(pub_port.name.clone(), can_open);
            entries.push(InterfaceCheckEntry {
                key: format!("external_wiring:can_leave_open:{}", pub_port.name),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION),
                status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED),
                port: pub_port.name.clone(),
                witnesses: vec![MeasuredWitness {
                    label: "can_leave_open".to_string(),
                    unit: "bool".to_string(),
                    actual: i64::from(can_open),
                    requested: 0,
                    detail: open_reason,
                    ..Default::default()
                }],
                ..Default::default()
            });

            // (b) Associate every public site of `pub_port` with one supporting
            //     external component (rejecting unions without a genuine
            //     external join and rejecting gaps on the site's declared layer).
            let mut public_site_support: HashMap<String, (CompId, usize)> = HashMap::new();
            let mut all_public_sites_ok = true;
            for site in &pub_port.sites {
                match resolve_public_site_support(
                    pub_port,
                    site,
                    &net_graph,
                    &input.drawing_bindings.forwarded_copies,
                    &locations,
                ) {
                    Ok((comp, rep_node)) => {
                        public_site_support.insert(site.key.clone(), (comp, rep_node));
                    }
                    Err(violation_entry) => {
                        passed = false;
                        all_public_sites_ok = false;
                        entries.push(*violation_entry);
                    }
                }
            }

            // (c) Reduce published requirements on `pub_port` into public
            //     choices. Invalid exports remain excluded from supplying
            //     valid coverage, while all remaining valid choices still run
            //     coverage and emit their witnesses.
            let pub_reqs = parent_reqs_by_port
                .get(pub_port.name.as_str())
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let raw_public = reduce_parent_port_choices(pub_port, pub_reqs, &children_by_inst);
            let mut public_choices: Vec<PublicChoice> = Vec::with_capacity(raw_public.len());
            for (keys, decl, source_handle) in raw_public {
                let mut components = BTreeSet::new();
                let mut sites = Vec::with_capacity(keys.len());
                let mut all_sites_valid = !keys.is_empty();
                for sk in keys {
                    if let Some(&(comp, rep_node)) = public_site_support.get(&sk) {
                        components.insert(comp);
                        sites.push((sk, Some((comp, rep_node))));
                    } else {
                        all_sites_valid = false;
                        sites.push((sk, None));
                    }
                }
                public_choices.push(PublicChoice {
                    components,
                    sites,
                    all_sites_valid,
                    declaration: decl,
                    source_handle,
                });
            }

            // (d) Policy coverage gate: for every internal choice `I`, require
            //     some valid public choice `P` with `P.components ⊆ I.components`.
            let pub_sets: Vec<BTreeSet<CompId>> = public_choices
                .iter()
                .map(|p| {
                    if p.all_sites_valid {
                        p.components.clone()
                    } else {
                        BTreeSet::new()
                    }
                })
                .collect();
            let index = PublicChoiceIndex::new(pub_sets);

            if internal_choices.is_empty() {
                if all_public_sites_ok {
                    entries.push(InterfaceCheckEntry {
                        key: format!("external_wiring:net:{net}"),
                        kind: EnumValue::from(
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                        ),
                        status: EnumValue::from(
                            InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED,
                        ),
                        port: pub_port.name.clone(),
                        attachment_events: net_graph.attachments.clone(),
                        ..Default::default()
                    });
                }
                continue;
            }

            let mut net_covered = true;
            let mut covering_decls: Vec<String> = Vec::new();
            let mut witness_paths: Vec<ComponentPath> = Vec::new();
            let mut per_choice_entries: Vec<InterfaceCheckEntry> =
                Vec::with_capacity(internal_choices.len());

            for (ic_idx, ic) in internal_choices.iter().enumerate() {
                if let Some(p_idx) = index.find_covering(&ic.components) {
                    let pc = &public_choices[p_idx];
                    if !covering_decls.contains(&pc.declaration) {
                        covering_decls.push(pc.declaration.clone());
                    }
                    // Reconstruct deterministic shortest paths from each
                    // covered public site to a matching internal member in the
                    // same component.
                    let mut choice_paths: Vec<ComponentPath> = Vec::new();
                    for (_, sup) in &pc.sites {
                        if let Some((p_comp, p_node)) = *sup
                            && let Some(&(i_node, _, _)) =
                                ic.members.iter().find(|&&(_, m_comp, _)| m_comp == p_comp)
                            && let Some(path) = net_graph.shortest_path(p_node, i_node)
                        {
                            choice_paths.push(path);
                        }
                    }
                    witness_paths.extend(choice_paths.iter().cloned());
                    per_choice_entries.push(InterfaceCheckEntry {
                        key: format!("external_wiring:coverage:{net}:{ic_idx}"),
                        kind: EnumValue::from(
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                        ),
                        status: EnumValue::from(
                            InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
                        ),
                        occurrence_path: ic.occurrence_path.clone(),
                        port: pub_port.name.clone(),
                        site_key: ic.site_key.clone(),
                        attachment_events: net_graph.attachments.clone(),
                        component_paths: choice_paths,
                        covering_requirements: vec![pc.declaration.clone()],
                        required_declaration: ic.declaration.clone(),
                        ..Default::default()
                    });
                } else {
                    net_covered = false;
                    passed = false;
                    let ce = build_counterexample(pub_port, ic, &public_choices);
                    let declaring_loc =
                        locations.connect_decl_for(&pub_port.name, ic, &public_choices);
                    let using_loc = locations.choice_use(ic).or_else(|| declaring_loc.clone());
                    per_choice_entries.push(InterfaceCheckEntry {
                        key: format!("external_wiring:coverage:{net}:{ic_idx}"),
                        kind: EnumValue::from(
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                        ),
                        status: EnumValue::from(
                            InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
                        ),
                        occurrence_path: ic.occurrence_path.clone(),
                        port: pub_port.name.clone(),
                        site_key: ic.site_key.clone(),
                        attachment_events: net_graph.attachments.clone(),
                        counterexample: MessageField::some(ce.clone()),
                        diagnostics: vec![InterfaceDiagnostic {
                            message: ce.description.clone(),
                            rule: "connect_coverage".to_string(),
                            declaring_location: opt_loc(declaring_loc),
                            using_location: opt_loc(using_loc),
                            ..Default::default()
                        }],
                        required_declaration: ic.declaration.clone(),
                        ..Default::default()
                    });
                }
            }

            if net_covered {
                entries.push(InterfaceCheckEntry {
                    key: format!("external_wiring:net:{net}"),
                    kind: EnumValue::from(
                        InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                    ),
                    status: EnumValue::from(
                        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
                    ),
                    port: pub_port.name.clone(),
                    attachment_events: net_graph.attachments.clone(),
                    component_paths: witness_paths,
                    covering_requirements: covering_decls,
                    ..Default::default()
                });
            }
            entries.extend(per_choice_entries);
        } else {
            // Internal net (not exported as a port of the parent).
            if internal_choices.is_empty() {
                continue;
            }
            let choice_sets: Vec<BTreeSet<CompId>> = internal_choices
                .iter()
                .map(|ic| ic.components.clone())
                .collect();
            match common_component(&choice_sets) {
                None => {
                    passed = false;
                    let main_comp =
                        select_main_internal_component(&internal_choices, has_connected_child_pin);
                    let mut connected_set: BTreeSet<String> = BTreeSet::new();
                    if let Some(mc) = main_comp {
                        for ic in &internal_choices {
                            if ic.components.contains(&mc) {
                                for (_, c, lbl) in &ic.members {
                                    if *c == mc {
                                        connected_set.insert(lbl.clone());
                                    }
                                }
                            }
                        }
                    }
                    let connected_sites: Vec<String> = connected_set.into_iter().collect();
                    let main_anchor_loc = main_comp.and_then(|mc| {
                        internal_choices
                            .iter()
                            .filter(|ic| ic.components.contains(&mc))
                            .find_map(|ic| locations.choice_use(ic))
                    });

                    let mut net_unfed: BTreeSet<String> = BTreeSet::new();
                    let mut unsatisfied_branch_list: Vec<String> = Vec::new();
                    let mut per_choice_entries: Vec<InterfaceCheckEntry> =
                        Vec::with_capacity(internal_choices.len());

                    for (ic_idx, ic) in internal_choices.iter().enumerate() {
                        if let Some(mc) = main_comp
                            && ic.components.contains(&mc)
                        {
                            let choice_paths = witness_paths_for_internal_choice(
                                ic_idx,
                                mc,
                                &internal_choices,
                                &net_graph,
                            );
                            per_choice_entries.push(InterfaceCheckEntry {
                                key: format!("external_wiring:internal_choice:{net}:{ic_idx}"),
                                kind: EnumValue::from(
                                    InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                                ),
                                status: EnumValue::from(
                                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY,
                                ),
                                occurrence_path: ic.occurrence_path.clone(),
                                port: net.clone(),
                                site_key: ic.site_key.clone(),
                                attachment_events: net_graph.attachments.clone(),
                                component_paths: choice_paths,
                                required_declaration: ic.declaration.clone(),
                                ..Default::default()
                            });
                        } else {
                            let choice_unfed_set: BTreeSet<String> = ic
                                .members
                                .iter()
                                .filter(|&&(_, c, _)| Some(c) != main_comp)
                                .map(|(_, _, lbl)| lbl.clone())
                                .collect();
                            net_unfed.extend(choice_unfed_set.iter().cloned());
                            let choice_unfed: Vec<String> = choice_unfed_set.into_iter().collect();
                            let comps: Vec<String> =
                                ic.components.iter().map(|c| format!("#{c}")).collect();
                            unsatisfied_branch_list.push(format!(
                                "{} (components [{}])",
                                ic.declaration,
                                comps.join(", ")
                            ));

                            let using_loc = locations
                                .choice_use(ic)
                                .or_else(|| locations.interface_loc());
                            let declaring_loc = if !ic.occurrence_path.is_empty() {
                                locations
                                    .child_target_decl(&ic.occurrence_path)
                                    .or_else(|| main_anchor_loc.clone())
                                    .or_else(|| locations.interface_loc())
                                    .or_else(|| using_loc.clone())
                            } else {
                                main_anchor_loc
                                    .clone()
                                    .or_else(|| locations.interface_loc())
                                    .or_else(|| using_loc.clone())
                            };
                            let desc = if !connected_sites.is_empty() {
                                format!(
                                    "internal net `{net}`: {} is not reached by main connected \
                                     component [{}]; disconnected branch(es): [{}]",
                                    ic.declaration,
                                    connected_sites.join(", "),
                                    choice_unfed.join(", "),
                                )
                            } else {
                                format!(
                                    "internal net `{net}`: {} has no external connection to \
                                     another endpoint; disconnected branch(es): [{}]",
                                    ic.declaration,
                                    choice_unfed.join(", "),
                                )
                            };
                            let choice_ce = Counterexample {
                                description: desc.clone(),
                                connected_sites: connected_sites.clone(),
                                unfed_branches: choice_unfed,
                                ..Default::default()
                            };
                            per_choice_entries.push(InterfaceCheckEntry {
                                key: format!("external_wiring:internal_choice:{net}:{ic_idx}"),
                                kind: EnumValue::from(
                                    InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                                ),
                                status: EnumValue::from(
                                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
                                ),
                                occurrence_path: ic.occurrence_path.clone(),
                                port: net.clone(),
                                site_key: ic.site_key.clone(),
                                attachment_events: net_graph.attachments.clone(),
                                counterexample: MessageField::some(choice_ce),
                                diagnostics: vec![InterfaceDiagnostic {
                                    message: desc,
                                    rule: "internal_net_connectivity".to_string(),
                                    declaring_location: opt_loc(declaring_loc),
                                    using_location: opt_loc(using_loc),
                                    ..Default::default()
                                }],
                                required_declaration: ic.declaration.clone(),
                                ..Default::default()
                            });
                        }
                    }

                    let unfed: Vec<String> = net_unfed.into_iter().collect();
                    let first_loc = internal_choices
                        .iter()
                        .filter(|ic| main_comp.is_none_or(|mc| !ic.components.contains(&mc)))
                        .find_map(|ic| locations.choice_use(ic))
                        .or_else(|| {
                            internal_choices
                                .iter()
                                .find_map(|ic| locations.choice_use(ic))
                        })
                        .or_else(|| locations.interface_loc());
                    let second_loc = main_anchor_loc
                        .filter(|loc| first_loc.as_ref() != Some(loc))
                        .or_else(|| {
                            internal_choices.iter().find_map(|ic| {
                                let loc = locations.choice_use(ic)?;
                                (first_loc.as_ref() != Some(&loc)).then_some(loc)
                            })
                        })
                        .or_else(|| locations.interface_loc())
                        .or_else(|| first_loc.clone());
                    let summary_msg = if !connected_sites.is_empty() {
                        format!(
                            "internal net `{net}` has no single external wiring component \
                             reaching all required choices (connected group [{}]; unfed \
                             branch(es) [{}]): {}",
                            connected_sites.join(", "),
                            unfed.join(", "),
                            unsatisfied_branch_list.join("; ")
                        )
                    } else {
                        format!(
                            "internal net `{net}` has no single external wiring component \
                             reaching all required choices: {}",
                            unsatisfied_branch_list.join("; ")
                        )
                    };
                    entries.push(InterfaceCheckEntry {
                        key: format!("external_wiring:internal:{net}"),
                        kind: EnumValue::from(
                            InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                        ),
                        status: EnumValue::from(
                            InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
                        ),
                        port: net.clone(),
                        attachment_events: net_graph.attachments.clone(),
                        counterexample: MessageField::some(Counterexample {
                            description: summary_msg.clone(),
                            connected_sites,
                            unfed_branches: unfed,
                            ..Default::default()
                        }),
                        diagnostics: vec![InterfaceDiagnostic {
                            message: summary_msg,
                            rule: "internal_net_connectivity".to_string(),
                            declaring_location: opt_loc(first_loc),
                            using_location: opt_loc(second_loc),
                            ..Default::default()
                        }],
                        ..Default::default()
                    });
                    entries.extend(per_choice_entries);
                }
                Some(common_comp) => {
                    // Require another distinct logical endpoint whenever a
                    // connected child pin sits on this internal net.
                    if has_connected_child_pin && endpoints.len() < 2 {
                        passed = false;
                        let sole = endpoints
                            .iter()
                            .next()
                            .map(LogicalEndpoint::display)
                            .unwrap_or_else(|| net.clone());
                        let using_loc = internal_choices
                            .iter()
                            .find_map(|ic| locations.choice_use(ic))
                            .or_else(|| locations.interface_loc());
                        let declaring_loc = internal_choices
                            .iter()
                            .find(|ic| !ic.occurrence_path.is_empty())
                            .and_then(|ic| locations.child_target_decl(&ic.occurrence_path))
                            .or_else(|| locations.interface_loc())
                            .or_else(|| using_loc.clone());
                        let msg = format!(
                            "internal net `{net}` has only one logical endpoint (`{sole}`); \
                             joining sites of a single child pin without another distinct \
                             endpoint does not satisfy its connection requirement"
                        );
                        entries.push(InterfaceCheckEntry {
                            key: format!("external_wiring:internal:{net}"),
                            kind: EnumValue::from(
                                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                            ),
                            status: EnumValue::from(
                                InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
                            ),
                            port: net.clone(),
                            attachment_events: net_graph.attachments.clone(),
                            diagnostics: vec![InterfaceDiagnostic {
                                message: msg.clone(),
                                rule: "distinct_endpoint".to_string(),
                                declaring_location: opt_loc(declaring_loc.clone()),
                                using_location: opt_loc(using_loc.clone()),
                                ..Default::default()
                            }],
                            ..Default::default()
                        });
                        for (ic_idx, ic) in internal_choices.iter().enumerate() {
                            let choice_use = locations.choice_use(ic).or_else(|| using_loc.clone());
                            let choice_decl = if !ic.occurrence_path.is_empty() {
                                locations
                                    .child_target_decl(&ic.occurrence_path)
                                    .or_else(|| declaring_loc.clone())
                            } else {
                                declaring_loc.clone()
                            };
                            entries.push(InterfaceCheckEntry {
                                key: format!("external_wiring:internal_choice:{net}:{ic_idx}"),
                                kind: EnumValue::from(
                                    InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                                ),
                                status: EnumValue::from(
                                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
                                ),
                                occurrence_path: ic.occurrence_path.clone(),
                                port: net.clone(),
                                site_key: ic.site_key.clone(),
                                attachment_events: net_graph.attachments.clone(),
                                diagnostics: vec![InterfaceDiagnostic {
                                    message: msg.clone(),
                                    rule: "distinct_endpoint".to_string(),
                                    declaring_location: opt_loc(choice_decl),
                                    using_location: opt_loc(choice_use),
                                    ..Default::default()
                                }],
                                required_declaration: ic.declaration.clone(),
                                ..Default::default()
                            });
                        }
                    } else {
                        // Reconstruct shortest paths from the first member in
                        // `common_comp` to every subsequent choice's member in
                        // `common_comp`, and record independent per-choice
                        // `SATISFIED_LOCALLY` witness entries.
                        let mut seen_nodes: HashSet<usize> = HashSet::new();
                        let chosen_nodes: Vec<usize> = internal_choices
                            .iter()
                            .filter_map(|ic| {
                                ic.members
                                    .iter()
                                    .find(|&&(_, m_comp, _)| m_comp == common_comp)
                                    .map(|&(nid, _, _)| nid)
                            })
                            .filter(|&nid| seen_nodes.insert(nid))
                            .collect();
                        let mut paths = Vec::new();
                        if let Some(&anchor) = chosen_nodes.first() {
                            for &other in &chosen_nodes[1..] {
                                if let Some(p) = net_graph.shortest_path(anchor, other) {
                                    paths.push(p);
                                }
                            }
                        }
                        entries.push(InterfaceCheckEntry {
                            key: format!("external_wiring:internal:{net}"),
                            kind: EnumValue::from(
                                InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                            ),
                            status: EnumValue::from(
                                InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY,
                            ),
                            port: net.clone(),
                            attachment_events: net_graph.attachments.clone(),
                            component_paths: paths,
                            ..Default::default()
                        });
                        for (ic_idx, ic) in internal_choices.iter().enumerate() {
                            let choice_paths = witness_paths_for_internal_choice(
                                ic_idx,
                                common_comp,
                                &internal_choices,
                                &net_graph,
                            );
                            entries.push(InterfaceCheckEntry {
                                key: format!("external_wiring:internal_choice:{net}:{ic_idx}"),
                                kind: EnumValue::from(
                                    InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT,
                                ),
                                status: EnumValue::from(
                                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY,
                                ),
                                occurrence_path: ic.occurrence_path.clone(),
                                port: net.clone(),
                                site_key: ic.site_key.clone(),
                                attachment_events: net_graph.attachments.clone(),
                                component_paths: choice_paths,
                                required_declaration: ic.declaration.clone(),
                                ..Default::default()
                            });
                        }
                    }
                }
            }
        }
    }

    // 3. Unconditionally validate connected support for every individual
    //    `PrivateSite` across all flattened private subcells, even when no via
    //    landing was deferred on that site.
    for ps in &input.drawing_bindings.private_sites {
        if let Err(violation) =
            validate_private_site_support(ps, &private_support_by_net, &locations)
        {
            passed = false;
            entries.push(*violation);
        }
    }

    ExternalWiringResult {
        passed,
        derived_can_leave_open,
        resolved_whole_forwards,
        entries,
    }
}

/// Builds the external wiring graph for a single net `net`:
/// - Parent non-excluded wires, terminals, via pads, and cuts (excluding
///   forwarded copies and finishing shapes).
/// - One node per placed checked child site on `net` (no internal child edges).
/// - Parent-to-parent connectivity (same-layer touching + cut overlap).
/// - Attachment edges: layer-wise via landings, same-layer wire/terminal joins
///   (`>= min_width_nm`), and direct mating seams between sites of different
///   instances (`>= min_width_nm`).
#[allow(clippy::too_many_arguments)]
fn build_net_graph(
    net: &str,
    rules: &WiringRules,
    drawing_bindings: &DrawingBindings,
    excluded_finishing_shapes: &HashSet<u32>,
    pure_forwarded_copy_shapes: &HashSet<u32>,
    ownership_by_shape: &HashMap<u32, Vec<&LayerOwnership>>,
    finishing_shapes: &[FinishingShapeInfo],
    children_by_inst: &BTreeMap<&str, PlacedChildInput<'_>>,
    inst_connections: &HashMap<(&str, &str), &str>,
    locations: &LocationLookup<'_>,
) -> NetGraph {
    let mut nodes: Vec<GraphNode> = Vec::new();
    let mut shape_to_nodes: HashMap<u32, Vec<usize>> = HashMap::new();
    let mut via_groups: BTreeMap<(String, String), ViaGroup> = BTreeMap::new();

    // Parent conductor nodes indexed by layer for parent-to-parent connectivity.
    let mut parent_conductors_by_layer: BTreeMap<String, Vec<(usize, Rect)>> = BTreeMap::new();
    // Parent wire/terminal nodes ONLY (excluding via pads!) for same-layer site joins.
    let mut wire_terminal_by_layer: BTreeMap<String, Vec<(usize, Rect)>> = BTreeMap::new();
    // Parent cuts for parent-to-parent cut connectivity.
    let mut parent_cuts: Vec<(usize, String, Rect)> = Vec::new();

    let mut seen_contrib_shapes: HashSet<u32> = HashSet::new();

    // 1. Collect pre-union parent contributions from `run_contributions`,
    //    excluding forwarded copies and finishing additions.
    for rc in &drawing_bindings.run_contributions {
        if rc.net != net || excluded_finishing_shapes.contains(&rc.shape_index) {
            continue;
        }
        let kind = rc
            .kind
            .as_known()
            .unwrap_or(ContributionKind::CONTRIBUTION_KIND_UNSPECIFIED);
        if matches!(
            kind,
            ContributionKind::CONTRIBUTION_FORWARDED_COPY
                | ContributionKind::CONTRIBUTION_RELAXED_STRIP
                | ContributionKind::CONTRIBUTION_END_PAD
                | ContributionKind::CONTRIBUTION_NOTCH_FILL
        ) {
            continue;
        }
        let Some(rect) = pi_rect_checked(rc.rect.as_option()) else {
            continue;
        };
        seen_contrib_shapes.insert(rc.shape_index);
        match kind {
            ContributionKind::CONTRIBUTION_VIA_CUT => {
                if !rules.is_cut(&rc.layer) {
                    continue;
                }
                let via_key =
                    resolve_via_key(rc.shape_index, &rc.scope, true, false, ownership_by_shape);
                let via_name = via_key.1.clone();
                let nid = nodes.len();
                nodes.push(GraphNode {
                    label: format!("via_cut:{via_name}:{}", rc.layer),
                    kind: GraphNodeKind::ParentCut,
                });
                shape_to_nodes.entry(rc.shape_index).or_default().push(nid);
                parent_cuts.push((nid, rc.layer.clone(), rect));
                let vg = via_groups.entry(via_key).or_default();
                vg.cuts.push((nid, rc.layer.clone(), rect));
            }
            ContributionKind::CONTRIBUTION_VIA_PAD => {
                if !rules.is_conductor(&rc.layer) {
                    continue;
                }
                let via_key =
                    resolve_via_key(rc.shape_index, &rc.scope, false, true, ownership_by_shape);
                let via_name = via_key.1.clone();
                let nid = nodes.len();
                nodes.push(GraphNode {
                    label: format!("via_pad:{via_name}:{}", rc.layer),
                    kind: GraphNodeKind::ParentViaPad {
                        layer: rc.layer.clone(),
                        rect,
                    },
                });
                shape_to_nodes.entry(rc.shape_index).or_default().push(nid);
                parent_conductors_by_layer
                    .entry(rc.layer.clone())
                    .or_default()
                    .push((nid, rect));
                let vg = via_groups.entry(via_key).or_default();
                vg.pads_by_layer
                    .entry(rc.layer.clone())
                    .or_default()
                    .push((nid, rect));
            }
            ContributionKind::CONTRIBUTION_WIRE
            | ContributionKind::CONTRIBUTION_KIND_UNSPECIFIED => {
                if !rules.is_conductor(&rc.layer) {
                    continue;
                }
                let run_tag = if !rc.run_id.is_empty() {
                    rc.run_id.as_str()
                } else {
                    rc.contribution_id.as_str()
                };
                let nid = nodes.len();
                nodes.push(GraphNode {
                    label: format!("wire:{run_tag}:{}", rc.layer),
                    kind: GraphNodeKind::ParentWire {
                        layer: rc.layer.clone(),
                        rect,
                    },
                });
                shape_to_nodes.entry(rc.shape_index).or_default().push(nid);
                parent_conductors_by_layer
                    .entry(rc.layer.clone())
                    .or_default()
                    .push((nid, rect));
                wire_terminal_by_layer
                    .entry(rc.layer.clone())
                    .or_default()
                    .push((nid, rect));
            }
            ContributionKind::CONTRIBUTION_TERMINAL => {
                let nid = nodes.len();
                nodes.push(GraphNode {
                    label: format!("terminal:{}:{}", rc.run_id, rc.layer),
                    kind: GraphNodeKind::ParentTerminal {
                        layer: rc.layer.clone(),
                        rect,
                    },
                });
                shape_to_nodes.entry(rc.shape_index).or_default().push(nid);
                parent_conductors_by_layer
                    .entry(rc.layer.clone())
                    .or_default()
                    .push((nid, rect));
                wire_terminal_by_layer
                    .entry(rc.layer.clone())
                    .or_default()
                    .push((nid, rect));
            }
            _ => {}
        }
    }

    // 2. Include any non-excluded `LayerOwnership` shapes not already covered by
    //    `run_contributions` (defensive for synthetic test bindings).
    for lo in &drawing_bindings.layer_ownership {
        if lo.net != net
            || excluded_finishing_shapes.contains(&lo.shape_index)
            || pure_forwarded_copy_shapes.contains(&lo.shape_index)
            || seen_contrib_shapes.contains(&lo.shape_index)
        {
            continue;
        }
        let Some(rect) = pi_rect_checked(lo.rect.as_option()) else {
            continue;
        };
        seen_contrib_shapes.insert(lo.shape_index);
        if lo.is_via_cut && rules.is_cut(&lo.layer) {
            let via_name = if !lo.via_name.is_empty() {
                lo.via_name.clone()
            } else {
                format!("cut:{}", lo.shape_index)
            };
            let via_key = (lo.scope.clone(), via_name.clone());
            let nid = nodes.len();
            nodes.push(GraphNode {
                label: format!("via_cut:{via_name}:{}", lo.layer),
                kind: GraphNodeKind::ParentCut,
            });
            shape_to_nodes.entry(lo.shape_index).or_default().push(nid);
            parent_cuts.push((nid, lo.layer.clone(), rect));
            let vg = via_groups.entry(via_key).or_default();
            vg.cuts.push((nid, lo.layer.clone(), rect));
        } else if lo.is_via_pad && rules.is_conductor(&lo.layer) {
            let via_name = if !lo.via_name.is_empty() {
                lo.via_name.clone()
            } else {
                format!("pad:{}", lo.shape_index)
            };
            let via_key = (lo.scope.clone(), via_name.clone());
            let nid = nodes.len();
            nodes.push(GraphNode {
                label: format!("via_pad:{via_name}:{}", lo.layer),
                kind: GraphNodeKind::ParentViaPad {
                    layer: lo.layer.clone(),
                    rect,
                },
            });
            shape_to_nodes.entry(lo.shape_index).or_default().push(nid);
            parent_conductors_by_layer
                .entry(lo.layer.clone())
                .or_default()
                .push((nid, rect));
            let vg = via_groups.entry(via_key).or_default();
            vg.pads_by_layer
                .entry(lo.layer.clone())
                .or_default()
                .push((nid, rect));
        } else if !lo.is_via_cut && !lo.is_via_pad && rules.is_conductor(&lo.layer) {
            let nid = nodes.len();
            nodes.push(GraphNode {
                label: format!("wire:{}:{}", lo.owner_id, lo.layer),
                kind: GraphNodeKind::ParentWire {
                    layer: lo.layer.clone(),
                    rect,
                },
            });
            shape_to_nodes.entry(lo.shape_index).or_default().push(nid);
            parent_conductors_by_layer
                .entry(lo.layer.clone())
                .or_default()
                .push((nid, rect));
            wire_terminal_by_layer
                .entry(lo.layer.clone())
                .or_default()
                .push((nid, rect));
        }
    }

    // 3. Ensure every physical parent `TerminalPiece` on `net` has a node.
    for tp in &drawing_bindings.terminal_pieces {
        if tp.net != net || excluded_finishing_shapes.contains(&tp.shape_index) {
            continue;
        }
        if shape_to_nodes.contains_key(&tp.shape_index) {
            continue;
        }
        let Some(rect) = pi_rect_checked(tp.rect.as_option()) else {
            continue;
        };
        let nid = nodes.len();
        let ep_label = if tp.endpoints.is_empty() {
            format!("{}.{}", tp.owner, tp.terminal)
        } else {
            tp.endpoints.join(",")
        };
        nodes.push(GraphNode {
            label: format!("terminal:{ep_label}:{}", tp.layer),
            kind: GraphNodeKind::ParentTerminal {
                layer: tp.layer.clone(),
                rect,
            },
        });
        shape_to_nodes.entry(tp.shape_index).or_default().push(nid);
        parent_conductors_by_layer
            .entry(tp.layer.clone())
            .or_default()
            .push((nid, rect));
        wire_terminal_by_layer
            .entry(tp.layer.clone())
            .or_default()
            .push((nid, rect));
    }

    // 4. Create one node per placed checked child `(instance, port, site_key)`
    //    connected to `net` (including optional sites; never adding internal
    //    edges between different sites or pins of the child).
    let mut placed_sites: Vec<PlacedSiteInfo> = Vec::new();
    let mut child_site_index: HashMap<(String, String, String), usize> = HashMap::new();
    let mut sites_by_layer: BTreeMap<String, Vec<usize>> = BTreeMap::new();

    for (&inst_name, child) in children_by_inst {
        for cport in &child.interface.ports {
            if inst_connections.get(&(inst_name, cport.name.as_str())) != Some(&net) {
                continue;
            }
            for site in &cport.sites {
                let Some(proto_reg) = site.region.as_option() else {
                    continue;
                };
                let Ok(local_reg) = Region::from_proto_normalized(proto_reg) else {
                    continue;
                };
                let Ok(transformed_reg) = local_reg.transform(&child.transform) else {
                    continue;
                };
                if transformed_reg.is_empty() {
                    continue;
                }
                let nid = nodes.len();
                let label = if site.key.is_empty() {
                    format!("site:{inst_name}.{}@{}", cport.name, site.layer)
                } else {
                    format!(
                        "site:{inst_name}.{}:{}@{}",
                        cport.name, site.key, site.layer
                    )
                };
                nodes.push(GraphNode {
                    label,
                    kind: GraphNodeKind::ChildSite {
                        layer: site.layer.clone(),
                        region: transformed_reg.clone(),
                    },
                });
                let site_idx = placed_sites.len();
                placed_sites.push(PlacedSiteInfo {
                    node_id: nid,
                    instance: inst_name.to_string(),
                    port: cport.name.clone(),
                    site_key: site.key.clone(),
                    layer: site.layer.clone(),
                    region: transformed_reg,
                });
                child_site_index.insert(
                    (inst_name.to_string(), cport.name.clone(), site.key.clone()),
                    site_idx,
                );
                sites_by_layer
                    .entry(site.layer.clone())
                    .or_default()
                    .push(site_idx);
            }
        }
    }

    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];

    // 5. Connect parent-to-parent conductors on the same layer via touching /
    //    overlapping rectangles (`Rect::touches`, excluding corner-only contact,
    //    matching `geometry::regions` and finish).
    let mut cond_indices_by_layer: HashMap<String, (Vec<(usize, Rect)>, RectGridIndex)> =
        HashMap::new();
    for (layer, items) in &parent_conductors_by_layer {
        let rects: Vec<Rect> = items.iter().map(|&(_, r)| r).collect();
        let grid = RectGridIndex::new(&rects);
        for (i, &(u, ri)) in items.iter().enumerate() {
            for j in grid.near(&ri) {
                if j > i && ri.touches(&rects[j]) {
                    add_edge(&mut adj, u, items[j].0);
                }
            }
        }
        cond_indices_by_layer.insert(layer.clone(), (items.clone(), grid));
    }

    // 6. Connect each parent cut to overlapping parent conductors on its
    //    `below` and `above` layers (matching `cut_connections::Pieces`).
    for &(cut_nid, ref cut_layer, cut_rect) in &parent_cuts {
        let Some(spec) = rules.cut_spec(cut_layer) else {
            continue;
        };
        for low_layer in &spec.below {
            if let Some((items, grid)) = cond_indices_by_layer.get(low_layer) {
                for j in grid.near(&cut_rect) {
                    if items[j].1.overlaps(&cut_rect) {
                        add_edge(&mut adj, cut_nid, items[j].0);
                    }
                }
            }
        }
        if let Some((items, grid)) = cond_indices_by_layer.get(&spec.above) {
            for j in grid.near(&cut_rect) {
                if items[j].1.overlaps(&cut_rect) {
                    add_edge(&mut adj, cut_nid, items[j].0);
                }
            }
        }
    }

    // Precompute parent wire/terminal union regions per layer (excluding via
    // pads, forwarded copies, and finishing shapes) for both same-layer wire
    // attachment and checking whether a non-qualifying via is already supported
    // on parent wire/terminal metal.
    struct WireTerminalPiece {
        nodes: Vec<(usize, Rect)>,
        region: Region,
    }
    let mut wire_terminal_pieces_by_layer: BTreeMap<String, Vec<WireTerminalPiece>> =
        BTreeMap::new();
    let mut wire_terminal_union_by_layer: HashMap<String, Region> = HashMap::new();
    for (layer, items) in &wire_terminal_by_layer {
        let rects: Vec<Rect> = items.iter().map(|&(_, r)| r).collect();
        let groups = geometry::regions(&rects);
        let mut pieces = Vec::with_capacity(groups.len());
        for group in groups {
            let group_nodes: Vec<(usize, Rect)> = group.iter().map(|&k| items[k]).collect();
            let group_rects: Vec<Rect> = group.iter().map(|&k| items[k].1).collect();
            let reg = Region::from_rects(group_rects).unwrap_or_else(|_| Region::empty());
            if !reg.is_empty() {
                pieces.push(WireTerminalPiece {
                    nodes: group_nodes,
                    region: reg,
                });
            }
        }
        let full_union = Region::from_rects(rects).unwrap_or_else(|_| Region::empty());
        wire_terminal_pieces_by_layer.insert(layer.clone(), pieces);
        wire_terminal_union_by_layer.insert(layer.clone(), full_union);
    }

    let mut attachments: Vec<AttachmentEvent> = Vec::new();
    let mut landing_violations: Vec<InterfaceCheckEntry> = Vec::new();

    // Connected same-layer wire+site surfaces formed by genuine same-layer
    // wire-to-site joins (strictly excluding via pads, forwarded copies,
    // finishing shapes, and unbridged same-instance site pairs). Verified
    // composite private-subcell surfaces are evaluated in the second pass from
    // baseline external connectivity (including cross-layer verified bridges)
    // while excluding all deferred vias so no unverified via can bootstrap its
    // own support.
    let mut wire_site_surfaces_by_layer: HashMap<String, Vec<CompositeLandingSurface>> =
        HashMap::new();

    // 7. Attachment check (a): Same-layer parent wire/terminal attachments
    //    (continuous shared cross-section >= min_width_nm; strictly excludes
    //    via pads, forwarded copies, and finishing additions) and direct mating
    //    seams between sites of DIFFERENT child instances.
    for (layer, site_indices) in &sites_by_layer {
        let min_w = rules.min_width_nm(layer);
        let wire_pieces: &[WireTerminalPiece] = wire_terminal_pieces_by_layer
            .get(layer)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let w_count = wire_pieces.len();
        let s_count = site_indices.len();
        let mut wire_site_adj: Vec<Vec<usize>> = vec![Vec::new(); w_count + s_count];

        for (local_s, &s_idx) in site_indices.iter().enumerate() {
            let site = &placed_sites[s_idx];
            for (w_idx, piece) in wire_pieces.iter().enumerate() {
                if let Some(witness) = same_layer_join_witness(&piece.region, &site.region, min_w) {
                    let mut attached = false;
                    for &(wire_nid, wire_rect) in &piece.nodes {
                        if rect_contacts_join_witness(wire_rect, witness) {
                            add_edge(&mut adj, site.node_id, wire_nid);
                            attached = true;
                        }
                    }
                    if !attached && let Some(&(rep_wire_node, _)) = piece.nodes.first() {
                        add_edge(&mut adj, site.node_id, rep_wire_node);
                    }
                    attachments.push(AttachmentEvent {
                        instance: site.instance.clone(),
                        port: site.port.clone(),
                        site_key: site.site_key.clone(),
                        layer: layer.clone(),
                        rect: MessageField::some(witness.to_proto_rect()),
                        cut_count: 0,
                        parent_net: net.to_string(),
                        ..Default::default()
                    });
                    add_edge(&mut wire_site_adj, w_idx, w_count + local_s);
                }
            }
        }

        // Direct mating seams between sites of DIFFERENT child instances on
        // the same net and layer.
        for a in 0..s_count {
            let site_a = &placed_sites[site_indices[a]];
            for b in (a + 1)..s_count {
                let site_b = &placed_sites[site_indices[b]];
                if site_a.instance == site_b.instance {
                    continue;
                }
                if let Some(witness) =
                    same_layer_join_witness(&site_a.region, &site_b.region, min_w)
                {
                    add_edge(&mut adj, site_a.node_id, site_b.node_id);
                    let w_rect = witness.to_proto_rect();
                    attachments.push(AttachmentEvent {
                        instance: site_a.instance.clone(),
                        port: site_a.port.clone(),
                        site_key: site_a.site_key.clone(),
                        layer: layer.clone(),
                        rect: MessageField::some(w_rect.clone()),
                        cut_count: 0,
                        parent_net: net.to_string(),
                        ..Default::default()
                    });
                    attachments.push(AttachmentEvent {
                        instance: site_b.instance.clone(),
                        port: site_b.port.clone(),
                        site_key: site_b.site_key.clone(),
                        layer: layer.clone(),
                        rect: MessageField::some(w_rect),
                        cut_count: 0,
                        parent_net: net.to_string(),
                        ..Default::default()
                    });
                }
            }
        }

        // Composite wire+site surfaces formed by genuine wire-to-site joins
        // (requires at least one wire piece and at least one child site).
        let mut surfaces: Vec<CompositeLandingSurface> = Vec::new();
        let ws_comp = compute_components(&wire_site_adj);
        let mut ws_groups: BTreeMap<CompId, (bool, HashSet<usize>, Vec<Rect>)> = BTreeMap::new();
        for (w_idx, piece) in wire_pieces.iter().enumerate() {
            let entry = ws_groups.entry(ws_comp[w_idx]).or_default();
            entry.0 = true;
            entry.2.extend(piece.region.rects().iter().copied());
        }
        for (local_s, &s_idx) in site_indices.iter().enumerate() {
            let entry = ws_groups.entry(ws_comp[w_count + local_s]).or_default();
            entry.1.insert(s_idx);
            entry
                .2
                .extend(placed_sites[s_idx].region.rects().iter().copied());
        }
        for (_, (has_wire, comp_sites, rects)) in ws_groups {
            if has_wire
                && !comp_sites.is_empty()
                && let Ok(region) = Region::from_rects(rects)
                && !region.is_empty()
            {
                surfaces.push(CompositeLandingSurface {
                    region,
                    site_indices: comp_sites,
                });
            }
        }

        if !surfaces.is_empty() {
            wire_site_surfaces_by_layer.insert(layer.clone(), surfaces);
        }
    }

    // 8. Attachment check (b): Layer-wise parent via landings on child sites.
    //
    //    Evaluated in two stratified passes so verified private-subcell
    //    surfaces can witness genuine cross-layer bridges (e.g., two child M1
    //    sites joined through independent M1->M2 vias and an M2 strap inside a
    //    private subcell) without ever letting an unverified via bootstrap its
    //    own support:
    //    - First pass: admit ordinary single-site landings, wire+site composite
    //      landings, pure parent-wire landings, and intermediate pass-through
    //      layers of multi-layer stacks. Defer any other via layer overlapping
    //      child sites without adding cut-to-site edges yet.
    //    - Second pass: compute baseline external components while excluding
    //      every pad and cut of all still-deferred via stacks, admit each
    //      `PrivateSite` on `(net, layer)` wholly backed by non-excluded parent
    //      wire/terminal pieces and child sites in one baseline component, and
    //      evaluate deferred vias against those verified surfaces (repeating
    //      only while strictly more nested private landings qualify).
    struct DeferredViaLayer<'a> {
        scope: &'a str,
        via_name: &'a str,
        vg: &'a ViaGroup,
        layer: String,
        overlapped_site_indices: Vec<usize>,
        cuts_on_layer: Vec<(usize, &'a str, Rect)>,
        pads_on_layer: &'a [(usize, Rect)],
    }
    let mut deferred_vias: Vec<DeferredViaLayer<'_>> = Vec::new();
    let mut via_attachments: Vec<((&str, &str), AttachmentEvent)> = Vec::new();

    for ((scope, via_name), vg) in &via_groups {
        // Gather every conductor layer participating in this via stack (any
        // endpoint layer of its cuts, plus any layer carrying its via pads).
        let mut layers: BTreeSet<String> = BTreeSet::new();
        for (_, cut_layer, _) in &vg.cuts {
            if let Some(spec) = rules.cut_spec(cut_layer) {
                for b in &spec.below {
                    layers.insert(b.clone());
                }
                if !spec.above.is_empty() {
                    layers.insert(spec.above.clone());
                }
            }
        }
        for pad_layer in vg.pads_by_layer.keys() {
            layers.insert(pad_layer.clone());
        }

        for layer in layers {
            let Some(site_indices) = sites_by_layer.get(&layer) else {
                continue;
            };
            let cuts_on_layer: Vec<(usize, &str, Rect)> = vg
                .cuts
                .iter()
                .filter(|(_, cl, _)| {
                    rules
                        .cut_spec(cl)
                        .is_some_and(|sp| sp.touches_layer(&layer))
                })
                .map(|(nid, cl, r)| (*nid, cl.as_str(), *r))
                .collect();
            let pads_on_layer: &[(usize, Rect)] = vg
                .pads_by_layer
                .get(&layer)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            if cuts_on_layer.is_empty() && pads_on_layer.is_empty() {
                continue;
            }

            // A qualifying single-site via landing on `(layer, site)` requires:
            // - at least one actual cut touching `layer`,
            // - every required `ViaPad` of this via on `layer` contained in `site.region`,
            // - every participating cut enclosed (sides/ends) within `site.region`.
            let mut qualifying_sites: Vec<usize> = Vec::new();
            if !cuts_on_layer.is_empty() {
                for &s_idx in site_indices {
                    let site = &placed_sites[s_idx];
                    let pads_ok = pads_on_layer
                        .iter()
                        .all(|&(_, pad)| site.region.contains_rect(&pad));
                    if !pads_ok {
                        continue;
                    }
                    let cuts_ok = cuts_on_layer.iter().all(|&(_, cut_layer, cut_rect)| {
                        let (sides, ends) = rules.cut_enclosure(&layer, cut_layer);
                        rect_enclosed_in_region(&site.region, &cut_rect, sides, ends)
                    });
                    if cuts_ok {
                        qualifying_sites.push(s_idx);
                    }
                }
            }

            if !qualifying_sites.is_empty() {
                let landing_bbox = bounding_box_of(
                    cuts_on_layer
                        .iter()
                        .map(|&(_, _, r)| r)
                        .chain(pads_on_layer.iter().map(|&(_, r)| r)),
                );
                for &s_idx in &qualifying_sites {
                    let site = &placed_sites[s_idx];
                    for &(cut_nid, _, _) in &cuts_on_layer {
                        add_edge(&mut adj, site.node_id, cut_nid);
                    }
                    via_attachments.push((
                        (scope.as_str(), via_name.as_str()),
                        AttachmentEvent {
                            instance: site.instance.clone(),
                            port: site.port.clone(),
                            site_key: site.site_key.clone(),
                            layer: layer.clone(),
                            rect: landing_bbox.map(to_pi_rect).into(),
                            cut_count: cuts_on_layer.len() as u32,
                            parent_net: net.to_string(),
                            ..Default::default()
                        },
                    ));
                }
                continue;
            }

            let overlapped_site_indices: Vec<usize> = site_indices
                .iter()
                .copied()
                .filter(|&s_idx| {
                    let site = &placed_sites[s_idx];
                    pads_on_layer
                        .iter()
                        .any(|&(_, pad)| site.region.overlaps_interior_rect(&pad))
                        || cuts_on_layer
                            .iter()
                            .any(|&(_, _, cut)| site.region.overlaps_interior_rect(&cut))
                })
                .collect();

            if overlapped_site_indices.is_empty() {
                continue;
            }

            let qualified_wire_site_indices =
                wire_site_surfaces_by_layer
                    .get(&layer)
                    .and_then(|surfaces| {
                        qualifying_composite_site_indices(
                            &layer,
                            rules,
                            surfaces,
                            &cuts_on_layer,
                            pads_on_layer,
                        )
                    });
            if let Some(allowed_sites) = qualified_wire_site_indices {
                let target_sites: Vec<usize> = overlapped_site_indices
                    .iter()
                    .copied()
                    .filter(|s_idx| allowed_sites.contains(s_idx))
                    .collect();
                let mut local_attachments = Vec::new();
                attach_composite_via_landing(
                    net,
                    &layer,
                    &target_sites,
                    &cuts_on_layer,
                    pads_on_layer,
                    &placed_sites,
                    &mut adj,
                    &mut local_attachments,
                );
                for ev in local_attachments {
                    via_attachments.push(((scope.as_str(), via_name.as_str()), ev));
                }
                continue;
            }

            let supported_by_parent_wire =
                wire_terminal_union_by_layer
                    .get(&layer)
                    .is_some_and(|wire_reg| {
                        !cuts_on_layer.is_empty()
                            && pads_on_layer
                                .iter()
                                .all(|&(_, pad)| wire_reg.contains_rect(&pad))
                            && cuts_on_layer.iter().all(|&(_, cut_layer, cut_rect)| {
                                let (sides, ends) = rules.cut_enclosure(&layer, cut_layer);
                                rect_enclosed_in_region(wire_reg, &cut_rect, sides, ends)
                            })
                    });
            if supported_by_parent_wire {
                continue;
            }

            let has_cut_below = cuts_on_layer
                .iter()
                .any(|&(_, cl, _)| rules.cut_spec(cl).is_some_and(|sp| sp.is_above(&layer)));
            let has_cut_above = cuts_on_layer
                .iter()
                .any(|&(_, cl, _)| rules.cut_spec(cl).is_some_and(|sp| sp.is_below(&layer)));
            let intermediate_stack_layer = if has_cut_below && has_cut_above {
                let pad_union = Region::from_rects(pads_on_layer.iter().map(|&(_, r)| r))
                    .unwrap_or_else(|_| Region::empty());
                cuts_on_layer.iter().all(|&(_, cut_layer, cut_rect)| {
                    let (sides, ends) = rules.cut_enclosure(&layer, cut_layer);
                    rect_enclosed_in_region(&pad_union, &cut_rect, sides, ends)
                })
            } else {
                false
            };
            if intermediate_stack_layer {
                continue;
            }

            deferred_vias.push(DeferredViaLayer {
                scope: scope.as_str(),
                via_name: via_name.as_str(),
                vg,
                layer,
                overlapped_site_indices,
                cuts_on_layer,
                pads_on_layer,
            });
        }
    }

    // Second pass: evaluate deferred vias against verified private-subcell
    // surfaces backed by baseline external components (excluding all
    // still-deferred vias' own pads and cuts).
    let mut failed_via_excluded: Option<Vec<bool>> = None;
    let mut failed_via_keys: HashSet<(&str, &str)> = HashSet::new();
    if !deferred_vias.is_empty() {
        let has_private_sites = !drawing_bindings.private_sites.is_empty();
        if has_private_sites {
            loop {
                let mut excluded = vec![false; nodes.len()];
                for d in &deferred_vias {
                    d.vg.mark_nodes_excluded(&mut excluded);
                }
                let baseline_comp_of = compute_components_excluding(&adj, &excluded);

                let deferred_layers: BTreeSet<String> =
                    deferred_vias.iter().map(|d| d.layer.clone()).collect();
                let mut verified_private_surfaces: HashMap<String, Vec<CompositeLandingSurface>> =
                    HashMap::new();

                for layer in &deferred_layers {
                    let Some(site_indices) = sites_by_layer.get(layer.as_str()) else {
                        continue;
                    };
                    let private_on_layer: Vec<&PrivateSite> = drawing_bindings
                        .private_sites
                        .iter()
                        .filter(|ps| ps.layer == *layer)
                        .collect();
                    if private_on_layer.is_empty() {
                        continue;
                    }

                    let mut parent_shapes: Vec<(CompId, String, Rect)> = Vec::new();
                    if let Some(items) = wire_terminal_by_layer.get(layer.as_str()) {
                        for &(nid, rect) in items {
                            let cid = baseline_comp_of[nid];
                            if cid != usize::MAX {
                                parent_shapes.push((cid, nodes[nid].label.clone(), rect));
                            }
                        }
                    }
                    let mut child_sites: Vec<(CompId, usize, String, String, Region)> = Vec::new();
                    for &s_idx in site_indices {
                        let site = &placed_sites[s_idx];
                        let cid = baseline_comp_of[site.node_id];
                        if cid != usize::MAX {
                            child_sites.push((
                                cid,
                                s_idx,
                                site.instance.clone(),
                                site.display_name(),
                                site.region.clone(),
                            ));
                        }
                    }
                    let Some(layer_support) =
                        ComponentLayerSupport::from_parts(parent_shapes, Vec::new(), child_sites)
                    else {
                        continue;
                    };

                    let mut surfaces: Vec<CompositeLandingSurface> = Vec::new();
                    for ps in private_on_layer {
                        let Some(proto_reg) = ps.region.as_option() else {
                            continue;
                        };
                        let Ok(ps_reg) = Region::from_proto_normalized(proto_reg) else {
                            continue;
                        };
                        if ps_reg.is_empty() {
                            continue;
                        }
                        if let Some(cid) = layer_support.covering_component(&ps_reg, false) {
                            surfaces.push(CompositeLandingSurface {
                                region: ps_reg,
                                site_indices: layer_support.child_sites_for_comp(cid),
                            });
                        }
                    }
                    if !surfaces.is_empty() {
                        verified_private_surfaces.insert(layer.clone(), surfaces);
                    }
                }

                let mut newly_verified = false;
                let mut still_deferred: Vec<DeferredViaLayer<'_>> =
                    Vec::with_capacity(deferred_vias.len());
                for d in deferred_vias {
                    let qualified_sites =
                        verified_private_surfaces
                            .get(d.layer.as_str())
                            .and_then(|surfaces| {
                                qualifying_composite_site_indices(
                                    &d.layer,
                                    rules,
                                    surfaces,
                                    &d.cuts_on_layer,
                                    d.pads_on_layer,
                                )
                            });
                    if let Some(allowed_sites) = qualified_sites {
                        let target_sites: Vec<usize> = d
                            .overlapped_site_indices
                            .iter()
                            .copied()
                            .filter(|s_idx| allowed_sites.contains(s_idx))
                            .collect();
                        let mut local_attachments = Vec::new();
                        attach_composite_via_landing(
                            net,
                            &d.layer,
                            &target_sites,
                            &d.cuts_on_layer,
                            d.pads_on_layer,
                            &placed_sites,
                            &mut adj,
                            &mut local_attachments,
                        );
                        for ev in local_attachments {
                            via_attachments.push(((d.scope, d.via_name), ev));
                        }
                        newly_verified = true;
                    } else {
                        still_deferred.push(d);
                    }
                }
                deferred_vias = still_deferred;
                if !newly_verified || deferred_vias.is_empty() {
                    break;
                }
            }
        }

        // Record failed via stacks so their cuts and pads stay excluded from
        // the verified connectivity graph used by policy coverage,
        // `can_leave_open`, internal-net checks, private-site support, and
        // witness path reconstruction.
        if !deferred_vias.is_empty() {
            let mut excluded = vec![false; nodes.len()];
            for d in &deferred_vias {
                d.vg.mark_nodes_excluded(&mut excluded);
                failed_via_keys.insert((d.scope, d.via_name));
            }
            failed_via_excluded = Some(excluded);
        }

        // Report failed requested landings even when another route supplies the
        // feed, using normalized local names to resolve nested private scopes.
        for d in deferred_vias {
            let overlapped_sites: Vec<&PlacedSiteInfo> = d
                .overlapped_site_indices
                .iter()
                .map(|&s_idx| &placed_sites[s_idx])
                .collect();
            let site_names: Vec<String> =
                overlapped_sites.iter().map(|s| s.display_name()).collect();
            let local_via_name = strip_scope_prefix(d.scope, d.via_name);
            let key_scope = if d.scope.is_empty() {
                local_via_name.to_string()
            } else {
                format!("{}/{local_via_name}", d.scope)
            };
            let detail = if d.cuts_on_layer.is_empty() {
                format!(
                    "parent via pad `{key_scope}` on `{}` (net `{net}`) overlaps \
                     child site(s) [{}] without an actual cut; a via pad cannot attach \
                     as a same-layer wire",
                    d.layer,
                    site_names.join(", ")
                )
            } else if overlapped_sites.len() > 1 {
                format!(
                    "parent via `{key_scope}` on `{}` (net `{net}`) straddles \
                     multiple child sites [{}] instead of landing wholly inside one site",
                    d.layer,
                    site_names.join(", ")
                )
            } else {
                format!(
                    "parent via `{key_scope}` on `{}` (net `{net}`) overlaps child \
                     site `{}` but its required pads or cut enclosures do not lie wholly \
                     within that site's exact region",
                    d.layer, site_names[0]
                )
            };
            let declaring_loc = locations
                .instance_use(&overlapped_sites[0].instance)
                .or_else(|| locations.interface_loc());
            let using_loc = locations
                .via_use(d.scope, d.via_name)
                .or_else(|| declaring_loc.clone());
            landing_violations.push(InterfaceCheckEntry {
                key: format!("external_wiring:via_landing:{net}:{}:{key_scope}", d.layer),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_OCCURRENCE),
                status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
                occurrence_path: overlapped_sites[0].instance.clone(),
                port: overlapped_sites[0].port.clone(),
                site_key: overlapped_sites[0].site_key.clone(),
                diagnostics: vec![InterfaceDiagnostic {
                    message: detail,
                    rule: "via_landing".to_string(),
                    declaring_location: opt_loc(declaring_loc),
                    using_location: opt_loc(using_loc),
                    ..Default::default()
                }],
                ..Default::default()
            });
        }
    }

    for (via_key, ev) in via_attachments {
        if !failed_via_keys.contains(&via_key) {
            attachments.push(ev);
        }
    }

    // Strip all edges incident to rejected via stacks so only verified
    // connectivity participates in components and witness path reconstruction.
    if let Some(ref excluded) = failed_via_excluded {
        for (u, neighbors) in adj.iter_mut().enumerate() {
            if excluded[u] {
                neighbors.clear();
            } else {
                neighbors.retain(|&v| !excluded[v]);
            }
        }
    }

    // Canonicalize adjacency lists and compute deterministic verified components.
    for neighbors in &mut adj {
        neighbors.sort_unstable();
        neighbors.dedup();
    }
    let comp_of = match failed_via_excluded {
        Some(ref excluded) => compute_components_excluding(&adj, excluded),
        None => compute_components(&adj),
    };

    // Sort attachments deterministically.
    attachments.sort_by(|a, b| {
        (
            a.instance.as_str(),
            a.port.as_str(),
            a.site_key.as_str(),
            a.layer.as_str(),
            a.cut_count,
            a.rect.as_option().map(|r| (r.x0, r.y0, r.x1, r.y1)),
        )
            .cmp(&(
                b.instance.as_str(),
                b.port.as_str(),
                b.site_key.as_str(),
                b.layer.as_str(),
                b.cut_count,
                b.rect.as_option().map(|r| (r.x0, r.y0, r.x1, r.y1)),
            ))
    });

    NetGraph {
        nodes,
        adj,
        comp_of,
        placed_sites,
        child_site_index,
        shape_to_nodes,
        finishing_shapes: finishing_shapes.to_vec(),
        attachments,
        landing_violations,
    }
}

/// Validates that one flattened private subcell site (`PrivateSite`) has its
/// exact advertised region wholly backed on `ps.layer` by a single verified
/// external component (using non-excluded parent wire/terminal metal and placed
/// child sites in that single component, strictly excluding via pads, finishing
/// strips, forwarded copies, and failed deferred vias).
fn validate_private_site_support(
    ps: &PrivateSite,
    private_support_by_net: &BTreeMap<String, BTreeMap<String, ComponentLayerSupport>>,
    locations: &LocationLookup<'_>,
) -> Result<(), Box<InterfaceCheckEntry>> {
    let site_label = if ps.site_key.is_empty() {
        format!("{}.{}", ps.scope, ps.port)
    } else {
        format!("{}.{}:{}", ps.scope, ps.port, ps.site_key)
    };
    let declaring_loc = locations.scoped_site_decl(&ps.scope, &ps.port, &ps.site_key);
    let make_err = |msg: String, rule: &str, using_loc: Option<SourceLocation>| {
        let resolved_using = using_loc.or_else(|| declaring_loc.clone());
        Box::new(InterfaceCheckEntry {
            key: format!(
                "external_wiring:private_site:{}:{}:{}",
                ps.scope, ps.port, ps.site_key
            ),
            kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION),
            status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
            occurrence_path: ps.scope.clone(),
            port: ps.port.clone(),
            site_key: ps.site_key.clone(),
            diagnostics: vec![InterfaceDiagnostic {
                message: msg,
                rule: rule.to_string(),
                declaring_location: opt_loc(declaring_loc.clone()),
                using_location: opt_loc(resolved_using),
                ..Default::default()
            }],
            ..Default::default()
        })
    };

    let Some(proto_reg) = ps.region.as_option() else {
        return Err(make_err(
            format!("private site `{site_label}` has no canonical region"),
            "export_support",
            None,
        ));
    };
    let Ok(ps_reg) = Region::from_proto_normalized(proto_reg) else {
        return Err(make_err(
            format!("private site `{site_label}` has an invalid canonical region"),
            "export_support",
            None,
        ));
    };
    if ps_reg.is_empty() {
        return Err(make_err(
            format!("private site `{site_label}` has an empty canonical region"),
            "export_support",
            None,
        ));
    }

    // Match the private site to the net whose non-excluded conductors or placed
    // child sites overlap `ps_reg` on `ps.layer` (handling renamed private
    // ports cleanly), falling back to verified native via pads (when no child
    // site or wire overlaps) and finally to `ps.port`.
    let mut overlapping_nets: Vec<(&str, &ComponentLayerSupport)> = private_support_by_net
        .iter()
        .filter_map(|(net, layers)| {
            let support = layers.get(ps.layer.as_str())?;
            support
                .overlaps_wire_or_child(&ps_reg)
                .then_some((net.as_str(), support))
        })
        .collect();
    if overlapping_nets.is_empty() {
        overlapping_nets = private_support_by_net
            .iter()
            .filter_map(|(net, layers)| {
                let support = layers.get(ps.layer.as_str())?;
                support
                    .overlaps_via_pad(&ps_reg)
                    .then_some((net.as_str(), support))
            })
            .collect();
    }

    if overlapping_nets.len() > 1 {
        let net_names: Vec<&str> = overlapping_nets.iter().map(|&(n, _)| n).collect();
        return Err(make_err(
            format!(
                "private site `{site_label}` on `{}` spans conductors across multiple distinct \
                 nets [{}] instead of one single external component",
                ps.layer,
                net_names.join(", ")
            ),
            "export_union",
            None,
        ));
    }

    let Some((matched_net, layer_support)) = overlapping_nets.first().copied().or_else(|| {
        private_support_by_net
            .get(ps.port.as_str())
            .and_then(|layers| layers.get(ps.layer.as_str()))
            .map(|support| (ps.port.as_str(), support))
    }) else {
        return Err(make_err(
            format!(
                "private site `{site_label}` on `{}` leaves an uncovered gap with no non-excluded \
                 same-layer supporting metal on `{}`",
                ps.layer, ps.layer
            ),
            "export_gap",
            None,
        ));
    };

    // Verified native via pads (e.g. a MIM capacitor's native `capm_via` top
    // landing pad inside a pure device-level private subcell) are permitted
    // ONLY when the private site overlaps zero placed checked child sites; via
    // pads are strictly excluded whenever any placed child site participates.
    let allow_native_via_pads = !layer_support.overlaps_child_site(&ps_reg);

    // 1. Unified single-component coverage check: pass whenever ANY single
    //    verified component wholly covers `ps_reg` via
    //    `(child_sites[c] ∪ parent_metal[c])` (pure parent metal, pure child
    //    sites, or mixed child+parent union), regardless of incidental overlap
    //    with unselected child sites or wires from unrelated components.
    if layer_support
        .covering_component(&ps_reg, allow_native_via_pads)
        .is_some()
    {
        return Ok(());
    }

    // 2. No single verified component wholly covers `ps_reg`: diagnose
    //    disconnected multi-component unions (`export_union`) vs uncovered
    //    same-layer gaps (`export_gap`) strictly from components contributing
    //    actual non-redundant area inside `ps_reg`.
    match layer_support.diagnose_uncovered(&ps_reg, allow_native_via_pads) {
        UncoveredSupportDiagnosis::DisconnectedComponents {
            components,
            child_instances,
            multiple_child_components,
        } => {
            let first_child_use = child_instances
                .iter()
                .find_map(|inst| locations.instance_use(inst));
            let groups: Vec<String> = components
                .iter()
                .map(|(cid, ops)| format!("component #{cid}: [{}]", ops.join(", ")))
                .collect();
            let detail = if multiple_child_components {
                format!(
                    "private site `{site_label}` on `{}` (net `{matched_net}`) combines child \
                     site operands that lack a genuine external join ({})",
                    ps.layer,
                    groups.join("; ")
                )
            } else {
                format!(
                    "private site `{site_label}` on `{}` (net `{matched_net}`) spans disconnected \
                     external components ({}) without a genuine external join",
                    ps.layer,
                    groups.join("; ")
                )
            };
            Err(make_err(detail, "export_union", first_child_use))
        }
        UncoveredSupportDiagnosis::UncoveredGap {
            sole_comp,
            child_instances,
        } => {
            let first_child_use = child_instances
                .iter()
                .find_map(|inst| locations.instance_use(inst));
            if let Some(comp) = sole_comp {
                Err(make_err(
                    format!(
                        "private site `{site_label}` on `{}` (net `{matched_net}`) leaves an \
                         uncovered gap not backed by non-excluded same-layer metal in component \
                         #{comp} (finishing strips, forwarded copies, via pads, and bridges on \
                         other layers cannot fill a gap on `{}`)",
                        ps.layer, ps.layer
                    ),
                    "export_gap",
                    first_child_use,
                ))
            } else {
                Err(make_err(
                    format!(
                        "private site `{site_label}` on `{}` (net `{matched_net}`) leaves an \
                         uncovered gap with no non-excluded same-layer supporting metal \
                         (finishing strips, forwarded copies, and via pads cannot support a \
                         private site)",
                        ps.layer
                    ),
                    "export_gap",
                    first_child_use,
                ))
            }
        }
    }
}

/// Connected same-layer surface formed by genuine wire-to-site joins or a
/// verified composite private-subcell site.
struct CompositeLandingSurface {
    region: Region,
    site_indices: HashSet<usize>,
}

fn add_edge(adj: &mut [Vec<usize>], u: usize, v: usize) {
    if u != v {
        adj[u].push(v);
        adj[v].push(u);
    }
}

/// Returns the child site indices belonging to composite surfaces on `layer`
/// whose verified single-component region wholly contains all pads and encloses
/// all cuts of the via on `layer`, or `None` if no composite surface qualifies.
///
/// Only child sites in the returned set may receive cut attachment edges for
/// this via, so incidental overlap with unselected child sites from another
/// component neither rejects a valid landing nor falsely bridges that component.
fn qualifying_composite_site_indices(
    layer: &str,
    rules: &WiringRules,
    surfaces: &[CompositeLandingSurface],
    cuts_on_layer: &[(usize, &str, Rect)],
    pads_on_layer: &[(usize, Rect)],
) -> Option<HashSet<usize>> {
    if cuts_on_layer.is_empty() {
        return None;
    }
    let mut qualified = false;
    let mut allowed_sites: HashSet<usize> = HashSet::new();
    for surface in surfaces {
        let pads_ok = pads_on_layer
            .iter()
            .all(|&(_, pad)| surface.region.contains_rect(&pad));
        if !pads_ok {
            continue;
        }
        let cuts_ok = cuts_on_layer.iter().all(|&(_, cut_layer, cut_rect)| {
            let (sides, ends) = rules.cut_enclosure(layer, cut_layer);
            rect_enclosed_in_region(&surface.region, &cut_rect, sides, ends)
        });
        if cuts_ok {
            qualified = true;
            allowed_sites.extend(surface.site_indices.iter().copied());
        }
    }
    qualified.then_some(allowed_sites)
}

/// Attaches a qualified composite via landing (wire+site or verified private
/// site) to the overlapped child sites, connecting each site only to the cuts
/// whose own rectangle physically overlaps `site.region` and emitting a cut
/// [`AttachmentEvent`] only for sites overlapped by at least one cut.
#[allow(clippy::too_many_arguments)]
fn attach_composite_via_landing(
    net: &str,
    layer: &str,
    overlapped_site_indices: &[usize],
    cuts_on_layer: &[(usize, &str, Rect)],
    pads_on_layer: &[(usize, Rect)],
    placed_sites: &[PlacedSiteInfo],
    adj: &mut [Vec<usize>],
    attachments: &mut Vec<AttachmentEvent>,
) {
    let landing_region = Region::from_rects(
        cuts_on_layer
            .iter()
            .map(|&(_, _, r)| r)
            .chain(pads_on_layer.iter().map(|&(_, r)| r)),
    )
    .unwrap_or_else(|_| Region::empty());

    for &s_idx in overlapped_site_indices {
        let site = &placed_sites[s_idx];
        let mut site_cut_count: u32 = 0;
        let mut site_cut_rects: Vec<Rect> = Vec::new();
        for &(cut_nid, _, cut_rect) in cuts_on_layer {
            if site.region.overlaps_interior_rect(&cut_rect) {
                add_edge(adj, site.node_id, cut_nid);
                site_cut_count += 1;
                site_cut_rects.push(cut_rect);
            }
        }
        if site_cut_count > 0 {
            let clipped_bbox = site
                .region
                .intersect(&landing_region)
                .bounds()
                .or_else(|| bounding_box_of(site_cut_rects.into_iter()));
            attachments.push(AttachmentEvent {
                instance: site.instance.clone(),
                port: site.port.clone(),
                site_key: site.site_key.clone(),
                layer: layer.to_string(),
                rect: clipped_bbox.map(to_pi_rect).into(),
                cut_count: site_cut_count,
                parent_net: net.to_string(),
                ..Default::default()
            });
        }
    }
}

fn resolve_via_key(
    shape_index: u32,
    scope: &str,
    want_cut: bool,
    want_pad: bool,
    ownership_by_shape: &HashMap<u32, Vec<&LayerOwnership>>,
) -> (String, String) {
    if let Some(entries) = ownership_by_shape.get(&shape_index)
        && let Some(lo) = entries
            .iter()
            .find(|lo| (want_cut && lo.is_via_cut) || (want_pad && lo.is_via_pad))
            .or_else(|| entries.first())
    {
        let name = if !lo.via_name.is_empty() {
            lo.via_name.clone()
        } else if !lo.owner_id.is_empty() {
            lo.owner_id.clone()
        } else {
            format!("shape:{shape_index}")
        };
        return (lo.scope.clone(), name);
    }
    (scope.to_string(), format!("shape:{shape_index}"))
}

fn compute_components(adj: &[Vec<usize>]) -> Vec<CompId> {
    let excluded = vec![false; adj.len()];
    compute_components_excluding(adj, &excluded)
}

fn compute_components_excluding(adj: &[Vec<usize>], excluded: &[bool]) -> Vec<CompId> {
    let mut comp_of = vec![usize::MAX; adj.len()];
    let mut next_comp = 0usize;
    let mut queue = VecDeque::new();
    for start in 0..adj.len() {
        if excluded[start] || comp_of[start] != usize::MAX {
            continue;
        }
        let cid = next_comp;
        next_comp += 1;
        comp_of[start] = cid;
        queue.push_back(start);
        while let Some(u) = queue.pop_front() {
            for &v in &adj[u] {
                if !excluded[v] && comp_of[v] == usize::MAX {
                    comp_of[v] = cid;
                    queue.push_back(v);
                }
            }
        }
    }
    comp_of
}

/// Resolves a published parent port site to the single external component that
/// supports every point of its advertised region on `site.layer`.
///
/// Rejects:
/// - unions or exports whose child-site origins belong to different external
///   components (lacking a genuine external join),
/// - exports whose advertised region spans multiple disconnected components,
/// - exports leaving an uncovered gap on `site.layer` (an external bridge on
///   another layer cannot fill a gap on `site.layer`).
fn resolve_public_site_support(
    port: &InterfacePort,
    site: &Site,
    net_graph: &NetGraph,
    forwarded_copies: &[ForwardedCopy],
    locations: &LocationLookup<'_>,
) -> Result<(CompId, usize), Box<InterfaceCheckEntry>> {
    let site_label = if site.key.is_empty() {
        port.name.clone()
    } else {
        format!("{}:{}", port.name, site.key)
    };
    let site_decl_loc = locations.site_decl(&port.name, &site.key);
    let make_err = |msg: String, rule: &str, using_loc: Option<SourceLocation>| {
        let resolved_using = using_loc.or_else(|| site_decl_loc.clone());
        Box::new(InterfaceCheckEntry {
            key: format!("external_wiring:export:{}:{}", port.name, site.key),
            kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION),
            status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
            port: port.name.clone(),
            site_key: site.key.clone(),
            diagnostics: vec![InterfaceDiagnostic {
                message: msg,
                rule: rule.to_string(),
                declaring_location: opt_loc(site_decl_loc.clone()),
                using_location: opt_loc(resolved_using),
                ..Default::default()
            }],
            ..Default::default()
        })
    };

    let Some(proto_reg) = site.region.as_option() else {
        return Err(make_err(
            format!("published site `{site_label}` has no canonical region"),
            "export_support",
            None,
        ));
    };
    let Ok(site_reg) = Region::from_proto_normalized(proto_reg) else {
        return Err(make_err(
            format!("published site `{site_label}` has an invalid canonical region"),
            "export_support",
            None,
        ));
    };

    // Separate explicit direct-child `site.origins` from overlapping merged
    // `DrawingBindings.forwarded_copies` (e.g. a private subcell `pass_through`
    // combined in a union with a direct child site or parent bridge) so single-
    // component coverage is tested BEFORE diagnosing disconnected operands, and
    // incidental overlap with an unselected forwarded copy does not trigger a
    // false `export_union`.
    let mut explicit_origin_nodes: Vec<usize> = Vec::with_capacity(site.origins.len());
    let mut seen_explicit_nodes: HashSet<usize> = HashSet::new();
    let mut allowed_child_nodes: HashSet<usize> = HashSet::new();
    let mut explicit_origin_comps: BTreeMap<CompId, Vec<String>> = BTreeMap::new();
    let mut explicit_origin_instances: Vec<String> = Vec::new();

    for origin in &site.origins {
        let op_name = if origin.site_key.is_empty() {
            format!("{}.{}", origin.instance, origin.port)
        } else {
            format!("{}.{}:{}", origin.instance, origin.port, origin.site_key)
        };
        let inst_loc = locations.instance_use(&origin.instance);
        let Some(&site_idx) = net_graph.child_site_index.get(&(
            origin.instance.clone(),
            origin.port.clone(),
            origin.site_key.clone(),
        )) else {
            return Err(make_err(
                format!(
                    "published site `{site_label}` references child site operand `{op_name}` \
                     which is not present on net `{}`",
                    port.name
                ),
                "export_union",
                inst_loc,
            ));
        };
        let placed = &net_graph.placed_sites[site_idx];
        if placed.layer != site.layer {
            return Err(make_err(
                format!(
                    "published site `{site_label}` on `{}` references child site operand \
                     `{op_name}` on different layer `{}`",
                    site.layer, placed.layer
                ),
                "export_union",
                inst_loc,
            ));
        }
        let comp = net_graph.comp_of[placed.node_id];
        allowed_child_nodes.insert(placed.node_id);
        if seen_explicit_nodes.insert(placed.node_id) {
            explicit_origin_nodes.push(placed.node_id);
            explicit_origin_comps.entry(comp).or_default().push(op_name);
            if !explicit_origin_instances.contains(&origin.instance) {
                explicit_origin_instances.push(origin.instance.clone());
            }
        }
    }

    if explicit_origin_comps.len() > 1 {
        let groups: Vec<String> = explicit_origin_comps
            .iter()
            .map(|(cid, ops)| format!("component #{cid}: [{}]", ops.join(", ")))
            .collect();
        let first_use = explicit_origin_instances
            .iter()
            .find_map(|inst| locations.instance_use(inst));
        return Err(make_err(
            format!(
                "published site `{site_label}` on `{}` combines child site operands that lack a \
                 genuine external join ({})",
                site.layer,
                groups.join("; ")
            ),
            "export_union",
            first_use,
        ));
    }

    #[derive(Default)]
    struct ForwardedCompGroup {
        nodes: Vec<usize>,
        labels: Vec<String>,
        instances: Vec<String>,
        rects: Vec<Rect>,
    }
    let mut fwd_by_comp: BTreeMap<CompId, ForwardedCompGroup> = BTreeMap::new();
    for fc in forwarded_copies {
        if fc.parent_port != port.name || fc.layer != site.layer {
            continue;
        }
        if !fc.parent_site_key.is_empty() && fc.parent_site_key != site.key {
            continue;
        }
        let Some(fc_reg) = forwarded_copy_region(fc) else {
            continue;
        };
        if !fc_reg.overlaps_interior(&site_reg) {
            continue;
        }
        let Some(&site_idx) = net_graph.child_site_index.get(&(
            fc.instance.clone(),
            fc.child_port.clone(),
            fc.child_site_key.clone(),
        )) else {
            // Forwarded copy of a private subcell's own native metal (not a
            // placed checked child): rely on parent-drawn metal for coverage.
            continue;
        };
        let placed = &net_graph.placed_sites[site_idx];
        if placed.layer != site.layer {
            continue;
        }
        let clipped = fc_reg.intersect(&placed.region);
        if clipped.is_empty() {
            continue;
        }
        let comp = net_graph.comp_of[placed.node_id];
        let group = fwd_by_comp.entry(comp).or_default();
        if !group.nodes.contains(&placed.node_id) {
            group.nodes.push(placed.node_id);
            group.labels.push(placed.display_name());
            if !group.instances.contains(&placed.instance) {
                group.instances.push(placed.instance.clone());
            }
        }
        group.rects.extend(clipped.rects());
    }

    let support_with_fwd = |comp: CompId| -> Region {
        let base_support =
            net_graph.support_region_for_component(comp, &site.layer, &allowed_child_nodes);
        match fwd_by_comp.get(&comp) {
            Some(group) if !group.rects.is_empty() => {
                let mut combined_rects = base_support.rects();
                combined_rects.extend(group.rects.iter().copied());
                Region::from_rects(combined_rects).unwrap_or_else(|_| Region::empty())
            }
            _ => base_support,
        }
    };

    if !explicit_origin_nodes.is_empty() {
        let (&comp, explicit_ops) = explicit_origin_comps.iter().next().unwrap();
        let support = support_with_fwd(comp);
        if support.contains_region(&site_reg) {
            let rep_node = net_graph
                .representative_node_for_site(comp, &site.layer, &site_reg, &explicit_origin_nodes)
                .unwrap_or(explicit_origin_nodes[0]);
            return Ok((comp, rep_node));
        }

        let first_origin_use = explicit_origin_instances
            .iter()
            .find_map(|inst| locations.instance_use(inst));
        // If another forwarded-copy component contributes uncovered area inside
        // `site_reg`, report both the explicit operand(s) and the uncovered
        // forwarded operand(s) as `export_union`.
        let mut unbridged_groups: BTreeMap<CompId, Vec<String>> = BTreeMap::new();
        unbridged_groups.insert(comp, explicit_ops.clone());
        for (&other_cid, group) in &fwd_by_comp {
            if other_cid == comp {
                continue;
            }
            let other_reg = Region::from_rects(group.rects.iter().copied())
                .unwrap_or_else(|_| Region::empty())
                .intersect(&site_reg);
            if !other_reg.is_empty() && !support.contains_region(&other_reg) {
                unbridged_groups.insert(other_cid, group.labels.clone());
            }
        }
        if unbridged_groups.len() > 1 {
            let groups: Vec<String> = unbridged_groups
                .iter()
                .map(|(cid, ops)| format!("component #{cid}: [{}]", ops.join(", ")))
                .collect();
            return Err(make_err(
                format!(
                    "published site `{site_label}` on `{}` combines child site operands that lack \
                     a genuine external join ({})",
                    site.layer,
                    groups.join("; ")
                ),
                "export_union",
                first_origin_use,
            ));
        }

        let other_comps =
            overlapping_other_components(net_graph, comp, &site.layer, &site_reg, &support);
        if !other_comps.is_empty() {
            return Err(make_err(
                format!(
                    "published site `{site_label}` on `{}` spans disconnected external \
                     component(s) ({}) without a genuine external join",
                    site.layer,
                    other_comps.join(", ")
                ),
                "export_union",
                first_origin_use,
            ));
        }
        return Err(make_err(
            format!(
                "published site `{site_label}` on `{}` leaves an uncovered gap not backed by \
                 same-layer metal in component #{comp} (an external bridge on another layer \
                 cannot fill a gap on `{}`)",
                site.layer, site.layer
            ),
            "export_gap",
            first_origin_use,
        ));
    }

    // Collect every parent-conductor/finishing component overlapping `site_reg`
    // on `site.layer`.
    let mut parent_candidate_comps: BTreeSet<CompId> = BTreeSet::new();
    for (nid, node) in net_graph.nodes.iter().enumerate() {
        let cid = net_graph.comp_of[nid];
        if cid == usize::MAX {
            continue;
        }
        match &node.kind {
            GraphNodeKind::ParentWire { layer: l, rect, .. }
            | GraphNodeKind::ParentViaPad { layer: l, rect, .. }
            | GraphNodeKind::ParentTerminal { layer: l, rect, .. }
                if l == &site.layer && site_reg.overlaps_interior_rect(rect) =>
            {
                parent_candidate_comps.insert(cid);
            }
            _ => {}
        }
    }
    for fin in &net_graph.finishing_shapes {
        if fin.layer == site.layer
            && site_reg.overlaps_interior_rect(&fin.rect)
            && let Some(orig_idx) = fin.origin_shape_index
            && let Some(orig_nodes) = net_graph.shape_to_nodes.get(&orig_idx)
        {
            for &nid in orig_nodes {
                let cid = net_graph.comp_of[nid];
                if cid != usize::MAX {
                    parent_candidate_comps.insert(cid);
                }
            }
        }
    }

    if !fwd_by_comp.is_empty() {
        let mut all_candidates: BTreeSet<CompId> = fwd_by_comp.keys().copied().collect();
        all_candidates.extend(parent_candidate_comps.iter().copied());
        for &comp in &all_candidates {
            let support = support_with_fwd(comp);
            if support.contains_region(&site_reg) {
                let origin_nodes = fwd_by_comp
                    .get(&comp)
                    .map(|g| g.nodes.as_slice())
                    .unwrap_or(&[]);
                let rep_node = net_graph
                    .representative_node_for_site(comp, &site.layer, &site_reg, origin_nodes)
                    .or_else(|| origin_nodes.first().copied())
                    .unwrap_or(0);
                return Ok((comp, rep_node));
            }
        }

        // No single component covers `site_reg`: diagnose `export_union` vs
        // `export_gap` strictly from components contributing non-redundant area.
        let mut comp_cov: Vec<(CompId, Region)> = Vec::new();
        for &comp in &all_candidates {
            let cov = support_with_fwd(comp).intersect(&site_reg);
            if !cov.is_empty() {
                comp_cov.push((comp, cov));
            }
        }
        let total_supported = Region::from_rects(comp_cov.iter().flat_map(|(_, r)| r.rects()))
            .unwrap_or_else(|_| Region::empty());
        if let Some((sole_comp, _)) = comp_cov
            .iter()
            .find(|(cid, cov)| fwd_by_comp.contains_key(cid) && *cov == total_supported)
            .or_else(|| comp_cov.iter().find(|(_, cov)| *cov == total_supported))
        {
            let support = support_with_fwd(*sole_comp);
            let first_use = fwd_by_comp
                .get(sole_comp)
                .into_iter()
                .flat_map(|g| g.instances.iter())
                .find_map(|inst| locations.instance_use(inst));
            let other_comps = overlapping_other_components(
                net_graph,
                *sole_comp,
                &site.layer,
                &site_reg,
                &support,
            );
            if !other_comps.is_empty() {
                return Err(make_err(
                    format!(
                        "published site `{site_label}` on `{}` spans disconnected external \
                         component(s) ({}) without a genuine external join",
                        site.layer,
                        other_comps.join(", ")
                    ),
                    "export_union",
                    first_use,
                ));
            }
            return Err(make_err(
                format!(
                    "published site `{site_label}` on `{}` leaves an uncovered gap not backed by \
                     same-layer metal in component #{sole_comp} (an external bridge on another \
                     layer cannot fill a gap on `{}`)",
                    site.layer, site.layer
                ),
                "export_gap",
                first_use,
            ));
        }

        let cov_regions: Vec<Region> = comp_cov.iter().map(|(_, r)| r.clone()).collect();
        let kept = contributing_component_indices(&cov_regions);
        let mut groups: Vec<String> = Vec::with_capacity(kept.len());
        let mut first_use: Option<SourceLocation> = None;
        for idx in kept {
            let cid = comp_cov[idx].0;
            if let Some(g) = fwd_by_comp.get(&cid) {
                groups.push(format!("component #{cid}: [{}]", g.labels.join(", ")));
                if first_use.is_none() {
                    first_use = g
                        .instances
                        .iter()
                        .find_map(|inst| locations.instance_use(inst));
                }
            } else {
                groups.push(format!("component #{cid}: [parent_metal]"));
            }
        }
        return Err(make_err(
            format!(
                "published site `{site_label}` on `{}` combines child site operands that lack a \
                 genuine external join ({})",
                site.layer,
                groups.join("; ")
            ),
            "export_union",
            first_use,
        ));
    }

    // Parent-drawn site (no declared or forwarded child site origins).
    let empty_allowed: HashSet<usize> = HashSet::new();
    let mut parent_cov: Vec<(CompId, Region, Region)> = Vec::new();
    for &comp in &parent_candidate_comps {
        let support = net_graph.support_region_for_component(comp, &site.layer, &empty_allowed);
        if support.contains_region(&site_reg) {
            let rep_node = net_graph
                .representative_node_for_site(comp, &site.layer, &site_reg, &[])
                .unwrap_or(0);
            return Ok((comp, rep_node));
        }
        let cov = support.intersect(&site_reg);
        if !cov.is_empty() {
            parent_cov.push((comp, support, cov));
        }
    }

    let sole_parent_support = if parent_cov.is_empty() {
        None
    } else {
        let total_parent = Region::from_rects(parent_cov.iter().flat_map(|(_, _, c)| c.rects()))
            .unwrap_or_else(|_| Region::empty());
        if let Some((_, support, _)) = parent_cov.iter().find(|(_, _, c)| *c == total_parent) {
            Some(support)
        } else {
            let cov_regions: Vec<Region> = parent_cov.iter().map(|(_, _, c)| c.clone()).collect();
            let kept = contributing_component_indices(&cov_regions);
            let comp_list: Vec<String> = kept
                .into_iter()
                .map(|i| format!("#{}", parent_cov[i].0))
                .collect();
            return Err(make_err(
                format!(
                    "published site `{site_label}` on `{}` spans multiple disconnected parent \
                     components [{}] without an external join",
                    site.layer,
                    comp_list.join(", ")
                ),
                "export_support",
                None,
            ));
        }
    };

    // Check if unreferenced child sites overlap uncovered area of `site_reg`
    // (attempting to export or bridge child sites without a genuine parent wire
    // or declared origin).
    let unref_sites: Vec<&PlacedSiteInfo> = net_graph
        .placed_sites
        .iter()
        .filter(|ps| {
            if ps.layer != site.layer {
                return false;
            }
            let piece = ps.region.intersect(&site_reg);
            !piece.is_empty() && !sole_parent_support.is_some_and(|sup| sup.contains_region(&piece))
        })
        .collect();
    if !unref_sites.is_empty() {
        let names: Vec<String> = unref_sites.iter().map(|ps| ps.display_name()).collect();
        let using_loc = unref_sites
            .iter()
            .find_map(|ps| locations.instance_use(&ps.instance));
        return Err(make_err(
            format!(
                "published site `{site_label}` on `{}` is not wholly backed by one external \
                 component (overlaps unbridged child site(s) [{}])",
                site.layer,
                names.join(", ")
            ),
            "export_support",
            using_loc,
        ));
    }

    Err(make_err(
        format!(
            "published site `{site_label}` on `{}` is not wholly backed by a single external \
             parent component on `{}`",
            site.layer, site.layer
        ),
        "export_gap",
        None,
    ))
}

fn overlapping_other_components(
    net_graph: &NetGraph,
    comp: CompId,
    layer: &str,
    region: &Region,
    covered_support: &Region,
) -> Vec<String> {
    let mut found: BTreeSet<String> = BTreeSet::new();
    for (nid, node) in net_graph.nodes.iter().enumerate() {
        let cid = net_graph.comp_of[nid];
        if cid == comp || cid == usize::MAX {
            continue;
        }
        match &node.kind {
            GraphNodeKind::ChildSite {
                layer: l,
                region: sreg,
                ..
            } if l == layer => {
                let piece = sreg.intersect(region);
                if !piece.is_empty() && !covered_support.contains_region(&piece) {
                    found.insert(format!(
                        "{} (component #{})",
                        node.label, net_graph.comp_of[nid]
                    ));
                }
            }
            GraphNodeKind::ParentWire { layer: l, rect, .. }
            | GraphNodeKind::ParentViaPad { layer: l, rect, .. }
            | GraphNodeKind::ParentTerminal { layer: l, rect, .. }
                if l == layer =>
            {
                let piece = region.intersect_rect(rect);
                if !piece.is_empty() && !covered_support.contains_region(&piece) {
                    found.insert(format!(
                        "{} (component #{})",
                        node.label, net_graph.comp_of[nid]
                    ));
                }
            }
            _ => {}
        }
    }
    found.into_iter().collect()
}

/// Reduces a placed child port's published requirements into `(site_keys, decl)`
/// choices. Optional sites produce no choice.
fn reduce_child_port_choices(
    port: &InterfacePort,
    reqs: &[&Requirement],
) -> Vec<(Vec<String>, String)> {
    let mut out: Vec<(Vec<String>, String)> = Vec::new();
    let mut has_explicit = false;
    let active_keys: Vec<String> = port
        .sites
        .iter()
        .filter(|s| !s.optional_site)
        .map(|s| s.key.clone())
        .collect();
    let active_set: HashSet<&str> = active_keys.iter().map(String::as_str).collect();

    for req in reqs {
        match &req.kind {
            Some(requirement::Kind::Connect(c)) => {
                has_explicit = true;
                match c.form.as_known() {
                    Some(ConnectForm::CONNECT_FORM_ALL_OF) => {
                        let decl = format!("requires all_of {:?}", c.site_keys);
                        for k in &c.site_keys {
                            out.push((vec![k.clone()], format!("requires site `{k}` ({decl})")));
                        }
                    }
                    Some(ConnectForm::CONNECT_FORM_ANY_OF) => {
                        out.push((
                            c.site_keys.clone(),
                            format!("requires any_of {:?}", c.site_keys),
                        ));
                    }
                    _ => {}
                }
            }
            Some(requirement::Kind::WholeForward(fwd)) => {
                has_explicit = true;
                let origin_tag = format!("{}.{}", fwd.instance, fwd.child_port);
                if !fwd.resolved_connects.is_empty() {
                    for c in &fwd.resolved_connects {
                        match c.form.as_known() {
                            Some(ConnectForm::CONNECT_FORM_ALL_OF) => {
                                let decl = format!(
                                    "requires all_of {:?} (forwarded from {origin_tag})",
                                    c.site_keys
                                );
                                for k in &c.site_keys {
                                    let desc = if k.is_empty() {
                                        format!("requires forwarded site ({origin_tag})")
                                    } else {
                                        format!("requires forwarded site `{k}` ({decl})")
                                    };
                                    out.push((vec![k.clone()], desc));
                                }
                            }
                            Some(ConnectForm::CONNECT_FORM_ANY_OF) => {
                                out.push((
                                    c.site_keys.clone(),
                                    format!(
                                        "requires any_of {:?} (forwarded from {origin_tag})",
                                        c.site_keys
                                    ),
                                ));
                            }
                            _ => {}
                        }
                    }
                } else {
                    for k in &fwd.site_keys {
                        if active_set.contains(k.as_str()) {
                            let desc = if k.is_empty() {
                                format!("requires forwarded site ({origin_tag})")
                            } else {
                                format!("requires forwarded site `{k}` ({origin_tag})")
                            };
                            out.push((vec![k.clone()], desc));
                        }
                    }
                }
            }
            None => {}
        }
    }

    if !has_explicit {
        for k in &active_keys {
            let desc = if k.is_empty() {
                "requires connection".to_string()
            } else {
                format!("requires site `{k}`")
            };
            out.push((vec![k.clone()], desc));
        }
    }
    out
}

/// Reduces a published parent port's requirements into `(site_keys, decl,
/// source_handle)` public choices. A `WholeForward` inherits the exact
/// requirements of the forwarded direct child port.
fn reduce_parent_port_choices(
    port: &InterfacePort,
    reqs: &[&Requirement],
    children_by_inst: &BTreeMap<&str, PlacedChildInput<'_>>,
) -> Vec<(Vec<String>, String, Option<String>)> {
    let mut out: Vec<(Vec<String>, String, Option<String>)> = Vec::new();
    let mut has_explicit = false;
    let active_keys: Vec<String> = port
        .sites
        .iter()
        .filter(|s| !s.optional_site)
        .map(|s| s.key.clone())
        .collect();

    for req in reqs {
        match &req.kind {
            Some(requirement::Kind::Connect(c)) => {
                has_explicit = true;
                match c.form.as_known() {
                    Some(ConnectForm::CONNECT_FORM_ALL_OF) => {
                        let decl = format!("connect({:?}, all_of = {:?})", port.name, c.site_keys);
                        let handle = physical_interface::connect_source_handle(
                            &port.name,
                            ConnectForm::CONNECT_FORM_ALL_OF,
                            &c.site_keys,
                        );
                        for k in &c.site_keys {
                            out.push((vec![k.clone()], decl.clone(), Some(handle.clone())));
                        }
                    }
                    Some(ConnectForm::CONNECT_FORM_ANY_OF) => {
                        let decl = format!("connect({:?}, any_of = {:?})", port.name, c.site_keys);
                        let handle = physical_interface::connect_source_handle(
                            &port.name,
                            ConnectForm::CONNECT_FORM_ANY_OF,
                            &c.site_keys,
                        );
                        out.push((c.site_keys.clone(), decl, Some(handle)));
                    }
                    _ => {}
                }
            }
            Some(requirement::Kind::WholeForward(fwd)) => {
                has_explicit = true;
                let fwd_decl = format!("forward(\"{}.{}\")", fwd.instance, fwd.child_port);
                if let Some(child) = children_by_inst.get(fwd.instance.as_str())
                    && let Some(cport) = child
                        .interface
                        .ports
                        .iter()
                        .find(|p| p.name == fwd.child_port)
                {
                    let creqs: Vec<&Requirement> = child
                        .interface
                        .requirements
                        .iter()
                        .filter(|r| r.port == cport.name)
                        .collect();
                    for (keys, child_desc) in reduce_child_port_choices(cport, &creqs) {
                        out.push((keys, format!("{fwd_decl} ({child_desc})"), None));
                    }
                } else if !fwd.resolved_connects.is_empty() {
                    for c in &fwd.resolved_connects {
                        match c.form.as_known() {
                            Some(ConnectForm::CONNECT_FORM_ALL_OF) => {
                                for k in &c.site_keys {
                                    out.push((vec![k.clone()], fwd_decl.clone(), None));
                                }
                            }
                            Some(ConnectForm::CONNECT_FORM_ANY_OF) => {
                                out.push((c.site_keys.clone(), fwd_decl.clone(), None));
                            }
                            _ => {}
                        }
                    }
                } else {
                    let active_set: HashSet<&str> =
                        active_keys.iter().map(String::as_str).collect();
                    for k in &fwd.site_keys {
                        if active_set.contains(k.as_str()) {
                            out.push((vec![k.clone()], fwd_decl.clone(), None));
                        }
                    }
                }
            }
            None => {}
        }
    }

    if !has_explicit {
        for k in &active_keys {
            out.push((vec![k.clone()], format!("port({:?})", port.name), None));
        }
    }
    out
}

/// Derives `can_leave_open` for a published port using only its internal
/// endpoints and internal choices (with no help from public choices and
/// omitting the distinct-endpoint test).
fn derive_can_leave_open(
    endpoints: &BTreeSet<LogicalEndpoint>,
    internal_choices: &[InternalChoice],
    child_can_leave_open: &HashMap<(String, String), bool>,
) -> (bool, String) {
    if endpoints.is_empty() {
        return (true, "port has no internal endpoints".to_string());
    }
    let choice_sets: Vec<BTreeSet<CompId>> = internal_choices
        .iter()
        .map(|ic| ic.components.clone())
        .collect();
    if let Some(comp) = common_component(&choice_sets) {
        return (
            true,
            format!("all internal choices share external component #{comp}"),
        );
    }
    if endpoints.len() == 1
        && let Some(LogicalEndpoint::ChildPin { instance, port }) = endpoints.iter().next()
    {
        let inherited = child_can_leave_open
            .get(&(instance.clone(), port.clone()))
            .copied()
            .unwrap_or(false);
        return (
            inherited,
            format!(
                "sole internal endpoint is `{instance}.{port}` (inherited can_leave_open={inherited})"
            ),
        );
    }
    (
        false,
        "internal endpoints span disconnected components and require an external parent connection"
            .to_string(),
    )
}

/// Selects the main connected component holding a genuine multi-endpoint group
/// on a failing internal net, returning `None` when no component joins multiple
/// endpoints (or multiple parent pieces when no child pin is present).
fn select_main_internal_component(
    internal_choices: &[InternalChoice],
    has_connected_child_pin: bool,
) -> Option<CompId> {
    let mut comp_stats: BTreeMap<CompId, (BTreeSet<&LogicalEndpoint>, usize)> = BTreeMap::new();
    for ic in internal_choices {
        for &comp in &ic.components {
            let entry = comp_stats.entry(comp).or_default();
            for ep in &ic.logical_endpoints {
                entry.0.insert(ep);
            }
            entry.1 += 1;
        }
    }
    comp_stats
        .into_iter()
        .filter(|(_, (eps, choices))| {
            if has_connected_child_pin {
                eps.len() >= 2
            } else {
                eps.len() >= 2 || *choices >= 2
            }
        })
        .max_by_key(|&(comp, (ref eps, choices))| (eps.len(), choices, std::cmp::Reverse(comp)))
        .map(|(comp, _)| comp)
}

/// Reconstructs a deterministic witness path within `comp` for internal choice
/// `ic_idx`, preferring a partner choice belonging to a distinct logical
/// endpoint before falling back to any other distinct graph node in `comp`.
fn witness_paths_for_internal_choice(
    ic_idx: usize,
    comp: CompId,
    internal_choices: &[InternalChoice],
    net_graph: &NetGraph,
) -> Vec<ComponentPath> {
    let ic = &internal_choices[ic_idx];
    let Some(my_node) = ic
        .members
        .iter()
        .find(|&&(_, m_comp, _)| m_comp == comp)
        .map(|&(nid, _, _)| nid)
    else {
        return Vec::new();
    };
    let partner_node = internal_choices
        .iter()
        .enumerate()
        .filter(|&(j, other)| {
            j != ic_idx
                && other
                    .logical_endpoints
                    .iter()
                    .all(|ep| !ic.logical_endpoints.contains(ep))
        })
        .find_map(|(_, other)| {
            other
                .members
                .iter()
                .find(|&&(nid, m_comp, _)| m_comp == comp && nid != my_node)
                .map(|&(nid, _, _)| nid)
        })
        .or_else(|| {
            internal_choices
                .iter()
                .enumerate()
                .filter(|&(j, _)| j != ic_idx)
                .find_map(|(_, other)| {
                    other
                        .members
                        .iter()
                        .find(|&&(nid, m_comp, _)| m_comp == comp && nid != my_node)
                        .map(|&(nid, _, _)| nid)
                })
        })
        .unwrap_or(my_node);
    net_graph
        .shortest_path(my_node, partner_node)
        .into_iter()
        .collect()
}

/// Constructs a concrete counterexample hookup permitted by the parent's
/// published requirements that misses uncovered internal choice `ic`.
fn build_counterexample(
    port: &InterfacePort,
    ic: &InternalChoice,
    public_choices: &[PublicChoice],
) -> Counterexample {
    let mut connected_sites: Vec<String> = Vec::new();
    let mut seen_sites: HashSet<String> = HashSet::new();
    let mut pub_decls: Vec<String> = Vec::new();

    for pc in public_choices {
        if !pub_decls.contains(&pc.declaration) {
            pub_decls.push(pc.declaration.clone());
        }
        // Because `pc` does not cover `ic`, either `pc` contains an invalid
        // site (unable to guarantee reaching `ic`) or a valid site whose
        // component is outside `ic.components`.
        if let Some((sk, _)) = pc
            .sites
            .iter()
            .find(|(_, sup)| sup.is_none_or(|(comp, _)| !ic.components.contains(&comp)))
        {
            let formatted = if sk.is_empty() {
                port.name.clone()
            } else {
                format!("{}:{sk}", port.name)
            };
            if seen_sites.insert(formatted.clone()) {
                connected_sites.push(formatted);
            }
        }
    }

    let unfed_branches: Vec<String> = ic.members.iter().map(|(_, _, lbl)| lbl.clone()).collect();

    let description = format!(
        "{}. Parent port `{}` permits connecting [{}] under [{}], leaving branch(es) [{}] unfed. \
         Join the branches on external parent wiring or strengthen the parent port's connect \
         requirements.",
        ic.declaration,
        port.name,
        connected_sites.join(", "),
        pub_decls.join("; "),
        unfed_branches.join(", "),
    );

    Counterexample {
        description,
        connected_sites,
        unfed_branches,
        ..Default::default()
    }
}

fn forwarded_copy_region(fc: &ForwardedCopy) -> Option<Region> {
    if let Some(proto_reg) = fc.region.as_option()
        && let Ok(reg) = Region::from_proto_normalized(proto_reg)
        && !reg.is_empty()
    {
        return Some(reg);
    }
    let rect = pi_rect_checked(fc.rect.as_option())?;
    Region::from_rects([rect]).ok().filter(|r| !r.is_empty())
}

fn pi_rect_checked(r: Option<&ProtoRect>) -> Option<Rect> {
    let r = r?;
    (r.x0 < r.x1 && r.y0 < r.y1).then(|| Rect::new(r.x0, r.y0, r.x1, r.y1))
}

fn to_pi_rect(r: Rect) -> ProtoRect {
    ProtoRect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    }
}

fn bounding_box_of(rects: impl Iterator<Item = Rect>) -> Option<Rect> {
    let mut acc: Option<Rect> = None;
    for r in rects {
        acc = Some(match acc {
            None => r,
            Some(cur) => Rect::new(
                cur.x0.min(r.x0),
                cur.y0.min(r.y0),
                cur.x1.max(r.x1),
                cur.y1.max(r.y1),
            ),
        });
    }
    acc
}

#[cfg(test)]
#[path = "external_wiring_tests.rs"]
mod tests;
