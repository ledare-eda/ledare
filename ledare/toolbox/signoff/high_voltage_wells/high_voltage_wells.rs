// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The high-voltage wells' check's measuring (high_voltage_wells.py's
//! docstring says what it holds and why), in Rust
//! (proposals/done/layout_in_rust.md, step 16e): the crate
//! `signoff_high_voltage_wells`, which the check's extension,
//! `ledare.signoff.high_voltage_wells._high_voltage_wells`, binds for
//! high_voltage_wells.py, and the check's program runs, and which gives
//! every report the bytes that high_voltage_wells.py gave. It reads the
//! drawn cells as a tree (`cell_tree`: their shapes flat, as `Cell.flat`
//! gave them, and their nets as `Nets` named them), the readings' voltages
//! as the voltage check reads them (`signoff_readings`), the block's
//! devices as the voltage check's crate walks them
//! (`signoff_devices::flat_devices`, operating_point.py's `flat_devices`), and
//! NumPy's argmax (`signoff_devices::series`); what it refused it refuses
//! in the same order, by its class and its words (`Fault`).

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::convert::Infallible;

use cell_rust_proto::ledare::Rect as ProtoRect;
use cell_tree::{Nets, Tree};
use circuit_rust_proto::ledare::{Module, Package};
use geometry::{Rect, Transform};
use high_voltage_well_rule_rust_proto::ledare::HighVoltageWellRule;
use high_voltage_wells_report_rust_proto::ledare::{HighVoltageWellsReport, WellFinding, WellPart};
use pdk_rust_proto::ledare::Pdk;
use signoff_devices::series;
use signoff_devices::{Placed, STATIC_RELTOL, TRANSIENT_RELTOL, Terminals, VNTOL};
use signoff_readings::pool_measuring;
use signoff_readings::{
    At, Class, Condition, Dict, Failure, PoolPart, PoolReadings, Raised, Readings, Source,
    VoltageWaveforms, Voltages, described,
};
use signoff_rust_proto::ledare::HighVoltageWells;
use signoff_rust_proto::ledare::high_voltage_wells::Answer;

/// The hazard, its field of `HazardAnswers`.
pub const HAZARD: &str = "high_voltage_wells";

/// Ledare's n-well, the same on every PDK (as the old connectivity.py's was).
pub const NWELL: &str = "nwell";

/// Why the check stopped: an error that its report records (its own, a
/// `HighVoltageWellsError`, and pool_measuring.py's `ERRORS`), what the
/// Python raised, or what reading the pool failed with in process
/// (`Pool`).
#[derive(Debug)]
pub enum Fault<E = Infallible> {
    Reported(String),
    Raised(Raised),
    Pool(E),
}

impl<E> From<Raised> for Fault<E> {
    fn from(raised: Raised) -> Self {
        Fault::Raised(raised)
    }
}

impl<E> From<Failure> for Fault<E> {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Reported(words) => Fault::Reported(words),
            Failure::Raised(raised) => Fault::Raised(raised),
        }
    }
}

impl Fault {
    /// The fault of a function that reads no pool, of a caller's that may.
    pub fn lift<E>(self) -> Fault<E> {
        match self {
            Fault::Reported(words) => Fault::Reported(words),
            Fault::Raised(raised) => Fault::Raised(raised),
            Fault::Pool(never) => match never {},
        }
    }
}

/// The drawn cells, of which the check reads its layers' shapes, flat, where
/// it counts the wells, and their nets where it finds them, as the Python
/// read a `Cell`'s.
pub trait Drawn<E> {
    fn flat(&self, layers: &[&str]) -> Result<Flat, Fault<E>>;
    fn nets(&self) -> Result<Box<dyn NetNames + '_>, Fault<E>>;
    /// Each direct named level-1 instance's own `NetNames` (in that child's
    /// top-cell net terms), keyed by direct level-1 instance name.
    fn child_nets(&self) -> Result<HashMap<String, Box<dyn NetNames + '_>>, Fault<E>> {
        Ok(HashMap::new())
    }
}

/// The cells of the layout action's library, a tree, the layout of
/// `package`'s top module, as a program reads them.
pub struct Library<'t> {
    pub tree: &'t Tree,
    pub package: &'t Package,
}

impl<E> Drawn<E> for Library<'_> {
    fn flat(&self, layers: &[&str]) -> Result<Flat, Fault<E>> {
        Ok(Flat::of_tree(self.tree, layers)?)
    }

    fn nets(&self) -> Result<Box<dyn NetNames + '_>, Fault<E>> {
        Ok(Box::new(Nets::new(self.tree, 0, self.package)))
    }

    fn child_nets(&self) -> Result<HashMap<String, Box<dyn NetNames + '_>>, Fault<E>> {
        let mut modules: HashMap<&str, &Module> =
            HashMap::with_capacity(self.package.modules.len());
        for module in &self.package.modules {
            modules.insert(module.name.as_str(), module);
        }
        let mut found: HashMap<String, Box<dyn NetNames + '_>> = HashMap::new();
        for inst in &self.tree.cells()[0].instances {
            if !inst.name.is_empty() {
                found.insert(
                    inst.name.clone(),
                    Box::new(Nets::with_modules(self.tree, inst.cell, &modules)),
                );
            }
        }
        Ok(found)
    }
}

/// Where the check reads late what high_voltage_wells.py read only where
/// it measured, as a sweep or a test may build it in process: the pool's
/// part (`pool`), with what fetches its periods' devices' voltages, and the
/// block under test (`dut`). Of a file's readings, each is the file's.
pub struct Late<P, D> {
    pub pool: P,
    pub dut: D,
}

/// A well: the touching shapes of the rule's layer, flat, where they are in
/// the cell, and the net that the taps in it tie it to, as the cell names
/// it (high_voltage_wells.py's `Well`).
#[derive(Clone, Debug, PartialEq)]
pub struct Well {
    pub rects: Vec<Rect>,
    pub net: String,
    /// Direct level-1 instance whose cell holds every n-well shape of this
    /// connected well, or "" when the parent holds it (including wells merged
    /// with parent n-well or across instances).
    pub instance: String,
    /// This well's net in `instance`'s own net terms, or "" when `instance` is
    /// empty.
    pub local_net: String,
}

/// A net's highest voltage over an activity's period, and how far into the
/// period it is, in seconds (high_voltage_wells.py's `Peak`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Peak {
    pub volts: f64,
    pub into_s: f64,
}

/// A shape of the drawn cells, flat, of a layer that the check reads: its
/// layer, the path of the cell that it is in, as `Cell.flat` names it, its
/// direct level-1 instance holder and path below it (resolved from the cell
/// placement walk without splitting `path` on '/'), its rectangle where it is
/// in the top cell, and its net.
#[derive(Clone, Debug, PartialEq)]
pub struct FlatShape {
    pub layer: String,
    pub path: String,
    pub segments: Vec<String>,
    pub instance: String,
    pub below: String,
    pub rect: Rect,
    pub net: String,
}

/// The drawn cells as the check reads them: the top cell's name, its shapes,
/// flat, of the layers that it reads, in `Cell.flat`'s order, and each direct
/// named level-1 instance's transform in the top cell. A program reads them of
/// the layout action's library (`of_tree`); a binding is given them of the
/// live cell, as cell.py's `Cell.flat` gives them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flat {
    pub name: String,
    pub shapes: Vec<FlatShape>,
    pub transforms: HashMap<String, Transform>,
}

impl Flat {
    /// The shapes of `tree`'s top cell on `layers`, flat: an OverflowError
    /// of a shape placed past 64 bits, of any layer, as `Cell.flat` raised
    /// it where it met it. Walks `tree.flat(0)` with structural instance
    /// segments so level-1 holders and net lookups never split joined paths on
    /// `'/'` or collide between `"A/B"` and `"A"` -> `"B"`.
    pub fn of_tree(tree: &Tree, layers: &[&str]) -> Result<Flat, Raised> {
        let mut shapes = Vec::new();
        let mut transforms: HashMap<String, Transform> = HashMap::new();
        for inst in &tree.cells()[0].instances {
            if !inst.name.is_empty() {
                transforms.insert(inst.name.clone(), inst.transform);
            }
        }
        let mut walk = tree.flat(0);
        while let Some(local) = walk.next() {
            let local = local
                .map_err(|overflow| Raised::new(Class::OverflowError, overflow.to_string()))?;
            let shape = local.message(tree);
            if layers.contains(&shape.layer.as_str()) {
                let segs = walk.current_segments();
                let instance = segs.first().copied().unwrap_or("").to_string();
                let below = if segs.len() > 1 {
                    segs[1..].join("/")
                } else {
                    String::new()
                };
                shapes.push(FlatShape {
                    layer: shape.layer.clone(),
                    path: local.path.to_string(),
                    segments: segs.into_iter().map(str::to_string).collect(),
                    instance,
                    below,
                    rect: local.rect,
                    net: shape.net.clone(),
                });
            }
        }
        Ok(Flat {
            name: tree.name(0).to_string(),
            shapes,
            transforms,
        })
    }

    /// The shapes on `layer`, in their order.
    pub fn on<'f>(&'f self, layer: &'f str) -> impl Iterator<Item = &'f FlatShape> + 'f {
        self.shapes.iter().filter(move |s| s.layer == layer)
    }

    /// The rectangles on `layer`, in their order.
    pub fn rects(&self, layer: &str) -> Vec<Rect> {
        self.on(layer).map(|s| s.rect).collect()
    }
}

/// The nets of the cells placed in the top cell, as cell.py's `Nets` names
/// them: net `net` of the cell placed at `path`; "" for no net.
pub trait NetNames {
    fn net(&self, path: &str, net: &str) -> String;

    /// Like [`NetNames::net`], resolving structurally from instance-name
    /// segments when supported so an instance named `"A/B"` never collides
    /// with `"A"` placing `"B"`.
    fn net_segments(&self, segments: &[&str], path: &str, net: &str) -> String {
        let _ = segments;
        self.net(path, net)
    }

    /// Like [`NetNames::net_segments`], also returning a canonical structural
    /// origin `(origin_node, local_net)` when backed by `Nets` and whether
    /// that origin node shares a rendered prefix with another distinct
    /// placement in the hierarchy.
    fn resolve_segments(
        &self,
        segments: &[&str],
        path: &str,
        net: &str,
    ) -> (String, Option<(usize, String)>, bool) {
        (self.net_segments(segments, path, net), None, false)
    }
}

impl NetNames for Nets {
    fn net(&self, path: &str, net: &str) -> String {
        Nets::net(self, path, net)
    }

    fn net_segments(&self, segments: &[&str], path: &str, net: &str) -> String {
        Nets::at_segments(self, segments, path).net(net)
    }

    fn resolve_segments(
        &self,
        segments: &[&str],
        path: &str,
        net: &str,
    ) -> (String, Option<(usize, String)>, bool) {
        let (rendered, origin, ambiguous) = Nets::at_segments(self, segments, path).resolve(net);
        (
            rendered,
            origin.map(|(node, local)| (node, local.to_string())),
            ambiguous,
        )
    }
}

/// `Nets`' table of a live cell, as cell.py's `Nets` keeps it: each placed
/// cell's ports as the cell names them, and the prefix of its other nets,
/// by its path, a later visit of a path in an earlier one's place.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetTable {
    names: HashMap<String, Visited>,
}

/// A visited cell's ports' nets as the cell names them, and its prefix.
type Visited = (HashMap<String, String>, String);

/// A visited cell as cell.py's `Nets` table crosses: its path, its ports'
/// nets and its prefix.
pub type VisitedPath = (String, Vec<(String, String)>, String);

impl NetTable {
    /// The table of `visited`, each path with its ports' nets and its
    /// prefix, in the order of the visit.
    pub fn new(visited: Vec<VisitedPath>) -> NetTable {
        let mut names = HashMap::new();
        for (path, outer, prefix) in visited {
            names.insert(path, (outer.into_iter().collect(), prefix));
        }
        NetTable { names }
    }
}

impl NetNames for NetTable {
    /// `Nets.net`: `outer.get(net, prefix + net) if net else ""`, of the
    /// path's ports and prefix, or, of a path that the visit didn't reach,
    /// none and the path's own.
    fn net(&self, path: &str, net: &str) -> String {
        if net.is_empty() {
            return String::new();
        }
        match self.names.get(path) {
            Some((outer, prefix)) => outer
                .get(net)
                .cloned()
                .unwrap_or_else(|| format!("{prefix}{net}")),
            None if path.is_empty() => net.to_string(),
            None => format!("{path}/{net}"),
        }
    }
}

/// A cell's coordinate, an int of nm, in um, as Python divided it by 1000,
/// rounded once.
pub fn um(nm: i64) -> f64 {
    python_int::true_division(i128::from(nm), 1000)
}

/// Where a well is, in its error's words: its shapes' lower left corner,
/// in um, as `:g` printed them.
fn place(corner: &Rect) -> String {
    format!(
        "({}, {}) um",
        python_format::format_g(um(corner.x0)),
        python_format::format_g(um(corner.y0))
    )
}

/// How many n-wells the drawn cells have, flat: the touching shapes of
/// Ledare's n-well (high_voltage_wells.py's `well_count`).
pub fn well_count(flat: &Flat) -> usize {
    geometry::regions(&flat.rects(NWELL)).len()
}

/// The wells of the drawn cells, `flat`, on `layer`, each on the net that
/// its shapes carry, as the cells name it (`nets`), in the order of their
/// first shape: a `HighVoltageWellsError` of a well that no tap ties, or
/// that taps tie to two nets (high_voltage_wells.py's `wells`).
pub fn wells(flat: &Flat, nets: &dyn NetNames, layer: &str) -> Result<Vec<Well>, Fault> {
    wells_with_children(flat, nets, &HashMap::new(), layer)
}

/// Like [`wells`], resolving each direct level-1 instance's own net name
/// (`Well.local_net`) from `child_nets`. A connected well region carries a
/// non-empty `instance` only when every n-well shape in the region belongs to
/// that single named direct level-1 instance and all tapped shapes in the
/// region resolve to one net in that instance's frame.
pub fn wells_with_children(
    flat: &Flat,
    nets: &dyn NetNames,
    child_nets: &HashMap<String, Box<dyn NetNames + '_>>,
    layer: &str,
) -> Result<Vec<Well>, Fault> {
    #[derive(PartialEq, Eq)]
    enum OriginKey {
        Visited(usize, String),
        Unvisited(Vec<String>, String),
    }
    let shapes: Vec<&FlatShape> = flat.on(layer).collect();
    let rects: Vec<Rect> = shapes.iter().map(|s| s.rect).collect();
    // Resolve every tapped shape once so we detect any rendered top-level net
    // name that is ambiguous across distinct placements (e.g. internal net `o`
    // under both literal `A/B` and nested `A -> B`), and conservatively clear
    // child attribution on wells tied to ambiguous rendered nets.
    let mut shape_top_nets: Vec<String> = Vec::with_capacity(shapes.len());
    let mut seen_top_origins: HashMap<String, OriginKey> = HashMap::new();
    let mut ambiguous_top_nets: HashSet<String> = HashSet::new();
    for s in &shapes {
        if s.net.is_empty() {
            shape_top_nets.push(String::new());
            continue;
        }
        let (rendered, origin, amb_prefix) = if s.segments.is_empty() && !s.path.is_empty() {
            (nets.net(&s.path, &s.net), None, false)
        } else {
            let segs: Vec<&str> = s.segments.iter().map(String::as_str).collect();
            nets.resolve_segments(&segs, &s.path, &s.net)
        };
        if !rendered.is_empty() {
            let key = match origin {
                Some((node, local)) => OriginKey::Visited(node, local),
                None => OriginKey::Unvisited(s.segments.clone(), s.net.clone()),
            };
            if amb_prefix {
                ambiguous_top_nets.insert(rendered.clone());
            } else if let Some(prev) = seen_top_origins.get(&rendered) {
                if *prev != key {
                    ambiguous_top_nets.insert(rendered.clone());
                }
            } else {
                seen_top_origins.insert(rendered.clone(), key);
            }
        }
        shape_top_nets.push(rendered);
    }

    let mut found = Vec::new();
    for group in geometry::regions(&rects) {
        let members: Vec<Rect> = group.iter().map(|&i| rects[i]).collect();
        let mut tied: Vec<String> = group
            .iter()
            .filter(|&&i| !shapes[i].net.is_empty())
            .map(|&i| shape_top_nets[i].clone())
            .collect();
        // Python's `sorted` of a set of str, by their code points, as
        // Rust's order of str is.
        tied.sort();
        tied.dedup();
        let corner = Rect::bounding(members.iter().copied()).expect("a region of shapes");
        if tied.is_empty() {
            return Err(Fault::Reported(format!(
                "{}'s {layer} at {} has no tap, which would tie it to a net",
                flat.name,
                place(&corner)
            )));
        }
        if tied.len() > 1 {
            return Err(Fault::Reported(format!(
                "{}'s {layer} at {} has taps of {}",
                flat.name,
                place(&corner),
                tied.join(", ")
            )));
        }
        let well_net = tied.remove(0);
        // Every n-well shape in the connected region must share one non-empty
        // direct level-1 instance, the top net must not be ambiguous across
        // distinct placements, and its tapped shapes must agree on one
        // unambiguous non-empty net in that child's own frame.
        let holder = if ambiguous_top_nets.contains(&well_net) {
            None
        } else {
            let first = shapes[group[0]].instance.as_str();
            if !first.is_empty() && group.iter().all(|&i| shapes[i].instance == first) {
                Some(first)
            } else {
                None
            }
        };
        let (instance, local_net) = if let Some(inst) = holder {
            let mut local_tied: Option<Vec<String>> = Some(Vec::new());
            let mut local_origin: Option<OriginKey> = None;
            for &i in &group {
                if shapes[i].net.is_empty() {
                    continue;
                }
                let (resolved, origin_key, child_amb) = if let Some(cn) = child_nets.get(inst) {
                    if shapes[i].segments.is_empty() {
                        (
                            cn.net(&shapes[i].below, &shapes[i].net),
                            OriginKey::Unvisited(Vec::new(), shapes[i].net.clone()),
                            false,
                        )
                    } else {
                        let below_segs: Vec<&str> =
                            shapes[i].segments[1..].iter().map(String::as_str).collect();
                        let (name, origin, amb) =
                            cn.resolve_segments(&below_segs, &shapes[i].below, &shapes[i].net);
                        let key = match origin {
                            Some((node, local)) => OriginKey::Visited(node, local),
                            None => OriginKey::Unvisited(
                                shapes[i].segments[1..].to_vec(),
                                shapes[i].net.clone(),
                            ),
                        };
                        (name, key, amb)
                    }
                } else if shapes[i].below.is_empty() && shapes[i].segments.len() <= 1 {
                    (
                        shapes[i].net.clone(),
                        OriginKey::Unvisited(Vec::new(), shapes[i].net.clone()),
                        false,
                    )
                } else {
                    local_tied = None;
                    break;
                };
                if child_amb {
                    local_tied = None;
                    break;
                }
                match &local_origin {
                    None => local_origin = Some(origin_key),
                    Some(prev) if *prev == origin_key => {}
                    Some(_) => {
                        local_tied = None;
                        break;
                    }
                }
                if let Some(list) = local_tied.as_mut() {
                    list.push(resolved);
                }
            }
            if let Some(mut list) = local_tied {
                list.sort();
                list.dedup();
                if list.len() == 1 && !list[0].is_empty() {
                    (inst.to_string(), list.remove(0))
                } else {
                    (String::new(), String::new())
                }
            } else {
                (String::new(), String::new())
            }
        } else {
            (String::new(), String::new())
        };
        found.push(Well {
            rects: members,
            net: well_net,
            instance,
            local_net,
        });
    }
    Ok(found)
}

/// What of `rect` `cut` leaves, as up to four rectangles
/// (high_voltage_wells.py's `_minus`).
fn minus(rect: Rect, cut: &Rect) -> Vec<Rect> {
    if !rect.overlaps(cut) {
        return vec![rect];
    }
    let mut left = Vec::new();
    if rect.x0 < cut.x0 {
        left.push(Rect::new(rect.x0, rect.y0, cut.x0, rect.y1));
    }
    if cut.x1 < rect.x1 {
        left.push(Rect::new(cut.x1, rect.y0, rect.x1, rect.y1));
    }
    let (x0, x1) = (rect.x0.max(cut.x0), rect.x1.min(cut.x1));
    if rect.y0 < cut.y0 {
        left.push(Rect::new(x0, rect.y0, x1, cut.y0));
    }
    if cut.y1 < rect.y1 {
        left.push(Rect::new(x0, cut.y1, x1, rect.y1));
    }
    left
}

/// Whether `markers`, the marker's shapes, pulled one at a time, cover
/// every shape of `rects`, a well's, each subtracted from what the earlier
/// left, as high_voltage_wells.py's `covered` subtracted them: no marker is
/// pulled once the well is covered, and what pulling one fails with stops
/// it there.
pub fn covered_by<E>(
    rects: &[Rect],
    markers: impl IntoIterator<Item = Result<Rect, E>>,
) -> Result<bool, E> {
    let mut left = rects.to_vec();
    for marker in markers {
        let marker = marker?;
        left = left
            .into_iter()
            .flat_map(|rect| minus(rect, &marker))
            .collect();
        if left.is_empty() {
            return Ok(true);
        }
    }
    Ok(left.is_empty())
}

/// `covered_by` of markers that pulling can't fail.
pub fn covered(rects: &[Rect], markers: &[Rect]) -> bool {
    covered_by(rects, markers.iter().map(|m| Ok::<Rect, Infallible>(*m)))
        .unwrap_or_else(|never| match never {})
}

/// How many of the markers, in their order, a well looks at for one that
/// encloses it, before it is held to those that reach it (`Markers::cover`).
const FIRST_FEW: usize = 64;

/// Whether `outer` encloses `inner`, its edges on or beyond `inner`'s.
fn encloses(outer: &Rect, inner: &Rect) -> bool {
    outer.x0 <= inner.x0 && outer.y0 <= inner.y0 && outer.x1 >= inner.x1 && outer.y1 >= inner.y1
}

/// The marker's shapes, and their order by their left edges, by which a
/// well is held to those that reach its bounding box alone, in their own
/// order (`cover`): a marker that overlaps no shape of the well leaves
/// `covered`'s pieces as they are, so that leaving it out changes nothing
/// that `covered` finds, nor where it stops. Those that reach are found as
/// `regions` finds a rectangle's neighbours, by a sweep of the left edges.
pub struct Markers<'m> {
    markers: &'m [Rect],
    by_left: Vec<usize>,
}

impl<'m> Markers<'m> {
    pub fn new(markers: &'m [Rect]) -> Markers<'m> {
        let mut by_left: Vec<usize> = (0..markers.len()).collect();
        by_left.sort_by_key(|&k| markers[k].x0);
        Markers { markers, by_left }
    }

    /// Whether the markers cover every shape of `rects`, as `covered` of
    /// them all says, subtracting those that reach it in their order.
    pub fn cover(&self, rects: &[Rect]) -> bool {
        let Some(bounds) = Rect::bounding(rects.iter().copied()) else {
            // Nothing to cover, as `covered` finds of no shapes.
            return true;
        };
        // The first marker that reaches the well, in their order, where it
        // is among the first few and encloses the well's bounds: those
        // before it leave the well as it is, and it covers the whole, where
        // `covered` stops, so that markers that each cover every well, as a
        // block's one marker over its wells, cost a well one look.
        for marker in self.markers.iter().take(FIRST_FEW) {
            if marker.overlaps(&bounds) {
                if encloses(marker, &bounds) {
                    return true;
                }
                break;
            }
        }
        let reach = self
            .by_left
            .partition_point(|&k| self.markers[k].x0 < bounds.x1);
        let mut near: Vec<usize> = self.by_left[..reach]
            .iter()
            .copied()
            .filter(|&k| self.markers[k].overlaps(&bounds))
            .collect();
        near.sort_unstable();
        covered_by(
            rects,
            near.into_iter()
                .map(|k| Ok::<Rect, Infallible>(self.markers[k])),
        )
        .unwrap_or_else(|never| match never {})
    }

    /// Whether every marker overlapping any rectangle of `rects` belongs to
    /// `instance`. Returns `true` when no marker overlaps `rects`. When
    /// `holders` is shorter than `self.markers` (unattributed markers), any
    /// overlapping marker returns `false`.
    pub fn all_overlapping_held_by(
        &self,
        rects: &[Rect],
        holders: &[&str],
        instance: &str,
    ) -> bool {
        let Some(bounds) = Rect::bounding(rects.iter().copied()) else {
            return true;
        };
        let reach = self
            .by_left
            .partition_point(|&k| self.markers[k].x0 < bounds.x1);
        for &k in &self.by_left[..reach] {
            let marker = &self.markers[k];
            if marker.overlaps(&bounds) && rects.iter().any(|r| r.overlaps(marker)) {
                let holder = holders.get(k).copied().unwrap_or("");
                if holder != instance {
                    return false;
                }
            }
        }
        true
    }
}

/// A terminal of a device of the block: the net that the cell names it on,
/// the device's flat name and the terminal.
pub type OnNet<'d> = (String, &'d str, &'static str);

/// Each terminal of `devices`, the block's (`signoff_devices::flat_devices`),
/// as the net that the drawn cells name it on (`nets`), the device's flat
/// name and the terminal, in their order (high_voltage_wells.py's
/// `_on_nets`).
pub fn on_nets<'d>(nets: &dyn NetNames, devices: &'d [Placed]) -> Result<Vec<OnNet<'d>>, Raised> {
    let mut found = Vec::new();
    for placed in devices {
        let path = placed.instances.join("/");
        let segs: Vec<&str> = placed.instances.iter().map(String::as_str).collect();
        // `flat_devices` has refused a device without a kind, as
        // operating_point.py's did.
        let terminals = circuit::devices::terminals(&placed.device).map_err(|_| {
            Raised::new(
                Class::ValueError,
                format!(
                    "device {} has no kind",
                    ledare_literals::quoted(&placed.device.name)
                ),
            )
        })?;
        for (terminal, net) in terminals {
            found.push((
                nets.net_segments(&segs, &path, net),
                placed.flat.as_str(),
                terminal,
            ));
        }
    }
    Ok(found)
}

/// Each net's voltage of `volts`, the devices' terminals' voltages at a DC
/// state, by `on_nets`' terminals: a net's the first of its terminals' that
/// `volts` gives (high_voltage_wells.py's `net_voltages`).
pub fn net_voltages(on_nets: &[OnNet<'_>], volts: &Voltages) -> Dict<String, f64> {
    let mut found: Dict<String, f64> = Dict::new();
    for (net, flat, terminal) in on_nets {
        if let Some(value) = volts.get(flat).and_then(|t| t.get(terminal))
            && !found.contains(net)
        {
            found.insert(net.clone(), value);
        }
    }
    found
}

/// Each net's highest voltage over `period`, as `net_voltages` names and
/// reads a net, at the earliest time where it is highest, each device's
/// waveforms fetched by `fetch` where they aren't held, where it reads
/// them, the last kept for its next terminal (high_voltage_wells.py's
/// `net_peaks`).
pub fn net_peaks<E>(
    on_nets: &[OnNet<'_>],
    period: &VoltageWaveforms,
    fetch: &dyn Fn(usize, usize) -> Result<Terminals, Fault<E>>,
) -> Result<Dict<String, Peak>, Fault<E>> {
    let mut found: Dict<String, Peak> = Dict::new();
    let mut last: Option<((usize, usize), Terminals)> = None;
    for (net, flat, terminal) in on_nets {
        if found.contains(net) {
            continue;
        }
        let Some(held) = period.volts.get(&flat.to_string()) else {
            continue;
        };
        let terminals = match held {
            Source::Owned(terminals) => terminals,
            Source::At { reading, device } => {
                let key = (*reading, *device);
                if last.as_ref().is_none_or(|(at, _)| *at != key) {
                    last = Some((key, fetch(*reading, *device)?));
                }
                &last.as_ref().expect("fetched").1
            }
        };
        let Some(values) = terminals.get(&terminal.to_string()) else {
            continue;
        };
        let k = series::argmax(values)?;
        let volts = values[k];
        let times = &period.times;
        let late = times[series::index(times.len(), k as isize)?];
        let start = times[series::index(times.len(), 0)?];
        found.insert(
            net.clone(),
            Peak {
                volts,
                // NumPy's difference, x86's NaN of two infinities on every
                // CPU.
                into_s: signoff_numpy::subtract(late, start),
            },
        );
    }
    Ok(found)
}

/// A reading of a net: where, its voltage, the reltol of the analysis that
/// gave it, and, over a period, how far into it.
type NetReading<'a> = (&'a At, f64, f64, Option<f64>);

/// `net`'s voltage at each DC state of `states`, then its highest over each
/// period of `periods`: a `HighVoltageWellsError` at the first that doesn't
/// give it (high_voltage_wells.py's `_readings`).
fn readings_of<'a>(
    net: &str,
    states: &'a [(&'a At, Dict<String, f64>)],
    periods: &'a [(&'a At, Dict<String, Peak>)],
) -> Result<Vec<NetReading<'a>>, Fault> {
    let missing = |at: &At| {
        Fault::Reported(format!(
            "{} gives no voltage of {net}, which a well is on",
            at.describe()
        ))
    };
    let key = net.to_string();
    let mut found = Vec::new();
    for (at, volts) in states {
        let volts = *volts.get(&key).ok_or_else(|| missing(at))?;
        found.push((*at, volts, STATIC_RELTOL, None));
    }
    for (at, peaks) in periods {
        let peak = peaks.get(&key).ok_or_else(|| missing(at))?;
        found.push((*at, peak.volts, TRANSIENT_RELTOL, Some(peak.into_s)));
    }
    Ok(found)
}

/// Each net of `wells`, in their order, its highest voltage at `states` and
/// over `periods`, the earliest where several are as high, against `rule`'s
/// voltage, above it where any is beyond it by more than its tolerance
/// (`holding.tolerance`), and whether `markers` cover its wells
/// (high_voltage_wells.py's `findings`).
pub fn findings(
    rule: &HighVoltageWellRule,
    wells: &[Well],
    markers: &[Rect],
    states: &[(&At, Dict<String, f64>)],
    periods: &[(&At, Dict<String, Peak>)],
) -> Result<Vec<WellFinding>, Fault> {
    let empty_transforms = HashMap::new();
    let empty_map = HashMap::new();
    findings_with_parts(
        rule,
        wells,
        markers,
        &[],
        &empty_transforms,
        &empty_map,
        &empty_map,
        states,
        periods,
    )
}

/// Like [`findings`], recording per-well parts on each `WellFinding` with
/// direct level-1 holder attribution (requiring every n-well polygon in the
/// connected well and every overlapping HV marker shape to lie in that single
/// instance), child-frame rectangles via `Transform::checked_inverse()`,
/// `field`/`child` from `PoolReadings`, and `beyond_v`.
#[allow(clippy::too_many_arguments)]
pub fn findings_with_parts<S: std::hash::BuildHasher>(
    rule: &HighVoltageWellRule,
    wells: &[Well],
    markers: &[Rect],
    marker_holders: &[&str],
    transforms: &HashMap<String, Transform>,
    children: &HashMap<String, String, S>,
    child_fields: &HashMap<String, String, S>,
    states: &[(&At, Dict<String, f64>)],
    periods: &[(&At, Dict<String, Peak>)],
) -> Result<Vec<WellFinding>, Fault> {
    let unset = quantity_rust_proto::ledare::Quantity::default();
    let above = quantity::value_in(rule.above.as_option().unwrap_or(&unset), "V")
        .map_err(|e| Raised::new(Class::QuantityError, e.to_string()))?;
    let mut by_net: Dict<String, Vec<&Well>> = Dict::new();
    for well in wells {
        match by_net.get_mut(&well.net) {
            Some(on) => on.push(well),
            None => by_net.insert(well.net.clone(), vec![well]),
        }
    }
    let index = Markers::new(markers);
    let mut found = Vec::new();
    for (net, on) in by_net.iter() {
        // Each well's, once, where the Python asked twice of the same.
        let marks: Vec<bool> = on.iter().map(|w| index.cover(&w.rects)).collect();
        let parts: Vec<WellPart> = on
            .iter()
            .zip(&marks)
            .map(|(well, &is_marked)| {
                let held_by_child = !well.instance.is_empty()
                    && index.all_overlapping_held_by(&well.rects, marker_holders, &well.instance);
                let mut instance = if held_by_child {
                    well.instance.clone()
                } else {
                    String::new()
                };
                // Transform rectangles into `instance`'s top-cell frame via
                // `checked_inverse()`. If `instance` has no transform entry or
                // inverse / rectangle transform fails, fall back to parent
                // ownership so `rects` never mismatch `instance`'s frame.
                let mut local_rects: Option<Vec<Rect>> = if instance.is_empty() {
                    Some(well.rects.clone())
                } else {
                    transforms
                        .get(&instance)
                        .and_then(Transform::checked_inverse)
                        .and_then(|inv| well.rects.iter().map(|r| inv.checked_rect(r)).collect())
                };
                if local_rects.is_none() {
                    instance.clear();
                    local_rects = Some(well.rects.clone());
                }
                let mut rects = local_rects.expect("well rects");
                rects.sort_unstable();
                rects.dedup();
                let proto_rects: Vec<ProtoRect> = rects
                    .into_iter()
                    .map(|r| ProtoRect {
                        x0: r.x0,
                        y0: r.y0,
                        x1: r.x1,
                        y1: r.y1,
                        ..Default::default()
                    })
                    .collect();
                let (field, child, local_net) = if instance.is_empty() {
                    (String::new(), String::new(), String::new())
                } else {
                    (
                        child_fields.get(&instance).cloned().unwrap_or_default(),
                        children.get(&instance).cloned().unwrap_or_default(),
                        well.local_net.clone(),
                    )
                };
                WellPart {
                    instance,
                    field,
                    child,
                    local_net,
                    marked: is_marked,
                    rects: proto_rects,
                    ..Default::default()
                }
            })
            .collect();
        let mut finding = WellFinding {
            item: net.clone(),
            wells: count(on.len())?,
            marked: count(marks.iter().filter(|&&m| m).count())?,
            above_v: above,
            parts,
            ..Default::default()
        };
        let mut worst: Option<(f64, &At, Option<f64>)> = None;
        let mut beyond = f64::NEG_INFINITY;
        for (at, volts, reltol, into_s) in readings_of(net, states, periods)? {
            if worst.is_none_or(|(most, _, _)| volts > most) {
                worst = Some((volts, at, into_s));
            }
            let tolerance = signoff_holding::tolerance(&reltol, &[volts], || Ok(VNTOL))
                .unwrap_or_else(|never: Infallible| match never {});
            // Python's `max(beyond, ...)`: the first unless the second is
            // larger.
            let excess = volts - tolerance;
            if excess > beyond {
                beyond = excess;
            }
        }
        if let Some((volts, at, into_s)) = worst {
            finding.volts = volts;
            finding.state = at.state.clone();
            finding.condition = at.condition.clone();
            finding.time_s = into_s;
            if beyond > f64::NEG_INFINITY {
                finding.beyond_v = beyond;
            }
            finding.high = beyond > above;
        }
        let unmarked = on.iter().zip(&marks).find(|(_, m)| !**m).map(|(w, _)| w);
        if finding.high
            && let Some(well) = unmarked
        {
            finding.falls_short = true;
            let corner = Rect::bounding(well.rects.iter().copied()).expect("a well of shapes");
            finding.x_um = um(corner.x0);
            finding.y_um = um(corner.y0);
        }
        found.push(finding);
    }
    Ok(found)
}

/// `n` as an int32 field takes it: upb's ValueError past it.
fn count(n: usize) -> Result<i32, Raised> {
    i32::try_from(n).map_err(|_| Raised::new(Class::ValueError, format!("Value out of range: {n}")))
}

/// Python's `math.isclose(a, b, rel_tol=1e-9)`.
pub fn isclose(a: f64, b: f64) -> bool {
    const REL_TOL: f64 = 1e-9;
    if a == b {
        return true;
    }
    if a.is_infinite() || b.is_infinite() {
        return false;
    }
    let diff = (b - a).abs();
    diff <= (REL_TOL * b).abs() || diff <= (REL_TOL * a).abs() || diff <= 0.0
}

/// Those of `conditions` at `scale` of the use's nominal supplies
/// (high_voltage_wells.py's `at_scale`).
pub fn at_scale(conditions: &[Condition], scale: f64) -> Vec<&Condition> {
    conditions
        .iter()
        .filter(|c| isclose(c.supply_scale, scale))
        .collect()
}

/// The field of `answer`'s oneof that it sets, by its name; None where it
/// sets none.
fn answer_kind(answer: &HighVoltageWells) -> Option<&'static str> {
    match &answer.answer {
        Some(Answer::Limits(_)) => Some("limits"),
        Some(Answer::Deck(_)) => Some("deck"),
        Some(Answer::Unchecked(_)) => Some("unchecked"),
        None => None,
    }
}

/// Whether `rule` sets none of its fields, as `ListFields()` finds none:
/// fields that the schema lacks are unknown to it, and aren't the rule's;
/// a double is set where its bits are, -0.0's among them, as upb lists it.
/// A field added to the schema fails to compile here until it is judged.
fn no_rule(rule: &HighVoltageWellRule) -> bool {
    let HighVoltageWellRule {
        well,
        above,
        marker,
        supply_scale,
        __buffa_unknown_fields: _,
    } = rule;
    well.is_empty() && !above.is_set() && marker.is_empty() && supply_scale.to_bits() == 0
}

/// The report that `target`'s action writes of `tree`, the cells that the
/// layout action drew of `package`'s top module, whose spec and pool it
/// reads in `readings`, on `pdk`, which answers the hazard by `answer`,
/// what it reads late read where it reads it by `late`
/// (high_voltage_wells.py's `measure_target`, whose docstring says what it
/// records and when).
pub fn measure_target<'d, E, F, P, D>(
    drawn: &dyn Drawn<E>,
    package: &Package,
    pdk: &Pdk,
    answer: &HighVoltageWells,
    readings: &PoolReadings,
    late: Late<P, D>,
    target: &str,
) -> Result<HighVoltageWellsReport, Fault<E>>
where
    F: Fn(usize, usize) -> Result<Terminals, Fault<E>>,
    P: FnOnce() -> Result<(PoolPart, F), Fault<E>>,
    D: Fn() -> Result<Cow<'d, Package>, Fault<E>>,
{
    let readings = Readings(readings);
    let mut report = HighVoltageWellsReport {
        cell: package.top.clone(),
        pdk: pdk.name.clone(),
        ..Default::default()
    };
    let declared = pool_measuring::declared(&readings);
    report.declared = declared.declared.clone();
    report.no_operating_point = declared.no_operating_point.clone();
    report.no_activity = declared.no_activity.clone();
    // The shapes of the layers that the check reads, `Cell.flat`'s, of
    // Ledare's n-well and the rule's well and marker, as the Python read
    // them first where it counted the wells.
    let empty = HighVoltageWellRule::default();
    let rule = match &answer.answer {
        Some(Answer::Limits(rule)) => &**rule,
        _ => &empty,
    };
    let flat = drawn.flat(&[NWELL, &rule.well, &rule.marker])?;
    report.well_count = count(well_count(&flat))?;
    let reason = match &answer.answer {
        Some(Answer::Unchecked(u)) => u.reason.as_str(),
        _ => "",
    };
    let (unanswered, why) = pool_measuring::unchecked(
        &declared,
        readings.given(),
        &pdk.name,
        answer_kind(answer),
        reason,
        target,
        report.well_count != 0,
    );
    report.unanswered = unanswered;
    report.unchecked = why;
    if !report.unchecked.is_empty() {
        return Ok(report);
    }
    // `answer.limits`, an empty rule of another answer, copied whatever it
    // is, as `CopyFrom` sets the field.
    report.rule = buffa::MessageField::some(rule.clone());
    report.source = answer.source.clone();
    match measured(
        &mut report,
        drawn,
        &flat,
        pdk,
        answer,
        rule,
        &readings,
        late,
        target,
    ) {
        Ok(()) => Ok(report),
        Err(Fault::Reported(words)) => {
            // What the block's use, its layout or the PDK's answer gives the
            // check that it can't take.
            report.wells.clear();
            report.error = words;
            Ok(report)
        }
        Err(other) => Err(other),
    }
}

/// `measure_target`'s measuring, within its `try`, into `report`.
#[allow(clippy::too_many_arguments)]
fn measured<'d, E, F, P, D>(
    report: &mut HighVoltageWellsReport,
    drawn: &dyn Drawn<E>,
    flat: &Flat,
    pdk: &Pdk,
    answer: &HighVoltageWells,
    rule: &HighVoltageWellRule,
    readings: &Readings<'_>,
    late: Late<P, D>,
    target: &str,
) -> Result<(), Fault<E>>
where
    F: Fn(usize, usize) -> Result<Terminals, Fault<E>>,
    P: FnOnce() -> Result<(PoolPart, F), Fault<E>>,
    D: Fn() -> Result<Cow<'d, Package>, Fault<E>>,
{
    let kind = answer_kind(answer);
    let empty = kind == Some("limits") && no_rule(rule);
    figures::required(&pdk.name, HAZARD, kind, empty).map_err(Fault::Reported)?;
    if rule.supply_scale <= 0.0 {
        return Err(Fault::Reported(format!(
            "{}'s high-voltage wells' rule states no supply at which to read a well's net \
             (HighVoltageWellRule.supply_scale)",
            pdk.name
        )));
    }
    if report.well_count == 0 {
        // Nothing at risk, and so nothing to read or simulate, once the
        // rule is one that the check can hold.
        return Ok(());
    }
    report.states = readings.states().into_iter().map(str::to_string).collect();
    report.activities = readings
        .activities()
        .into_iter()
        .map(str::to_string)
        .collect();
    // The cells' nets, as the Python named them where it found the wells.
    let nets = drawn.nets()?;
    let child_nets = drawn.child_nets()?;
    let found_wells =
        wells_with_children(flat, &*nets, &child_nets, &rule.well).map_err(Fault::lift)?;
    let marker_shapes: Vec<&FlatShape> = flat.on(&rule.marker).collect();
    let markers: Vec<Rect> = marker_shapes.iter().map(|s| s.rect).collect();
    let marker_holders: Vec<&str> = marker_shapes.iter().map(|s| s.instance.as_str()).collect();
    let mut states: Vec<(&At, Dict<String, f64>)> = Vec::new();
    let mut periods: Vec<(&At, Dict<String, Peak>)> = Vec::new();
    let read;
    if !found_wells.is_empty() {
        // The pool's every condition, as it was planned, of which the check
        // reads those of the rule's supply.
        let tech = tech::Tech::new(pdk.clone()).map_err(signoff_readings::tech_failure)?;
        let conditions = readings.conditions(&tech, target, pdk)?;
        let at_supply = at_scale(&conditions, rule.supply_scale);
        if at_supply.is_empty() {
            return Err(Fault::Reported(format!(
                "{target}'s use states no supply at {} of its nominal, at which {}'s rule \
                 reads its wells' nets",
                python_format::format_g(rule.supply_scale),
                pdk.name
            )));
        }
        let chosen: Vec<Condition> = at_supply.iter().map(|&c| c.clone()).collect();
        report.conditions = described(&chosen);
        let read_at: Vec<&str> = chosen.iter().map(|c| c.described.as_str()).collect();
        let devices = signoff_devices::flat_devices(&*(late.dut)()?)?;
        let (part, fetch) = (late.pool)()?;
        signoff_readings::pool_part(&part)?;
        read = signoff_readings::voltages(part)?;
        let on = on_nets(&*nets, &devices)?;
        for (at, volts) in read.states.iter() {
            if read_at.contains(&at.condition.as_str()) {
                states.push((at, net_voltages(&on, volts)));
            }
        }
        for (at, period) in read.periods.iter() {
            if read_at.contains(&at.condition.as_str()) {
                periods.push((at, net_peaks(&on, period, &fetch)?));
            }
        }
    }
    let found = findings_with_parts(
        rule,
        &found_wells,
        &markers,
        &marker_holders,
        &flat.transforms,
        &readings.0.children,
        &readings.0.child_fields,
        &states,
        &periods,
    )
    .map_err(Fault::lift)?;
    report.wells.extend(found);
    Ok(())
}

#[cfg(test)]
#[path = "high_voltage_wells_tests.rs"]
mod tests;
