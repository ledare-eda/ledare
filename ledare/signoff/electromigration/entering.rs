// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Where each device of a block lets its terminals' currents into its
//! cell's nets (entering.py's `inlets_of`), found once, as the Python found
//! it, in its order (proposals/done/layout_in_rust.md, step 16g): a MOSFET's by
//! its fingers, at their sources and drains, at the poly over their
//! channels and at the tap of its bulk's net nearest each; a resistor's by
//! its strips, at their heads, and its body's at the tap nearest each; a
//! capacitor's by its plates, where they face each other; a diode's at its
//! diffusion and the tap that ties its substrate or well. It reads what the
//! Python read (`Read`): the flat cell's shapes, each on its net as the top
//! names it, and their paths; the cells placed; the devices' terminals'
//! nets; the fingers; the PDK's layout rules and classes. What the Python
//! refused it refuses as the Python did, at its point, with its words
//! (`Refused`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use std::hash::Hash;

use buffa::Enumeration;
use circuit_rust_proto::ledare::{
    Device, Module, Package, PdkCapacitor, PdkDiode, PdkResistor, device, module,
};
use geometry::Rect;
use pdk_rust_proto::ledare::{
    CapacitorLayout, LayoutRules, ResistorLayout, diode_class::Junction, marker,
};

use crate::{Amount, Name, Raised, Shape, regions};

/// A face of a plate where a current enters it: its key, the plate's shape
/// by its index among the cell's flat shapes, its layer and where it faces
/// the other plate (shapes.py's `Face`).
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub key: i64,
    pub plate: usize,
    pub layer: String,
    pub rect: Rect,
}

/// A terminal's share of a region: the device by its flat name, the
/// terminal, the region's key, and the part of the parts that enters it,
/// each an int or a float as the Python's was.
#[derive(Clone, Debug, PartialEq)]
pub struct Inlet {
    pub device: String,
    pub terminal: String,
    pub region: i64,
    pub part: Amount,
    pub parts: Amount,
}

/// entering.py's `Inlets`, as the Python built it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inlets {
    pub inlets: Vec<Inlet>,
    /// Each device's kind by its flat name, in the order first named, its
    /// last kind of a name; None of a device of no kind.
    pub kinds: Vec<(String, Option<&'static str>)>,
    /// Each resistor's, capacitor's and diode's words, by its flat name, in
    /// the order first named, its last words of a name.
    pub passives: Vec<(String, String)>,
    pub drawn: Vec<String>,
    pub faces: Vec<Face>,
    pub entries: Vec<Rect>,
    pub held: Vec<i64>,
}

/// A finger of a MOSFET, as fingers.py's `Finger` gives what the inlets
/// read of it: the path of the cell that draws it, its device, its
/// channel, its source's and its drain's diffusions by their indices among
/// the flat cell's shapes, and whether it is a dummy.
#[derive(Clone, Debug, PartialEq)]
pub struct Finger {
    pub path: String,
    pub device: String,
    pub channel: Rect,
    pub source_diffusion: usize,
    pub drain_diffusion: usize,
    pub dummy: bool,
}

/// What entering.py's `inlets_of` read, at its point, of its `Flat`, its
/// circuit and its `Tech`.
pub struct Read<'a> {
    /// The flat cell's shapes (`Flat.cell`), each on its net as the top
    /// names it, the path of each (`Flat.paths`), each shape's net as its own
    /// cell names it (`Flat.local_nets`), the placed cells turned a quarter
    /// (`Flat.quarter_cells`), and the capacitor top plates recorded as turned
    /// in top-cell coordinates (`Flat.turned_plates`).
    pub shapes: &'a [Shape],
    pub paths: &'a [String],
    pub local_nets: &'a [Name],
    pub quarter_cells: &'a HashSet<String>,
    pub turned_plates: &'a HashSet<(String, Rect)>,
    /// The first shape whose layer or net isn't text, which the Python
    /// first read as text where it found the resistors' strips: the names
    /// before it hold, as no step before that compares them but by
    /// equality.
    pub unread: Option<usize>,
    /// The cells placed, at every level, by path, each its cell's name
    /// (`Flat.hierarchy.walk`).
    pub walk: &'a [(String, String)],
    pub package: &'a Package,
    /// The net, as the top names it, of each terminal of each MOSFET (its
    /// bulk), resistor, capacitor and diode of each placed cell's module,
    /// by the cell's path and the net as its module names it
    /// (`Flat.nets`).
    pub ends: &'a HashMap<(String, String), String>,
    /// The fingers (fingers.py's `fingers`), or None where finding them
    /// raised, which the Python raised where it found them.
    pub fingers: Option<&'a [Finger]>,
    /// The PDK's layout rules (`Tech.rules`), each resistor class's name and
    /// whether its model holds its heads, and each diode class's cell and
    /// junction, of its descriptor.
    pub rules: &'a LayoutRules,
    pub holds: &'a [(String, bool)],
    pub junctions: &'a [(String, i32)],
}

/// What `inlets_of` refused: what the Python raised itself (`Raised`); the
/// error of reading the first shape whose layer or net isn't text
/// (`Read::unread`); or the fingers' error (`Read::fingers`), each where
/// the Python raised it.
#[derive(Debug, PartialEq)]
pub enum Refused {
    Raised(Raised),
    Unread,
    Fingers,
}

impl From<Raised> for Refused {
    fn from(raised: Raised) -> Self {
        Refused::Raised(raised)
    }
}

/// Which net of the top a terminal's `net` of the cell at `path` is, as
/// `Flat.nets` names it; "" for none.
fn top_net(ends: &HashMap<(String, String), String>, path: &str, net: &str) -> String {
    if net.is_empty() {
        return String::new();
    }
    match ends.get(&(path.to_string(), net.to_string())) {
        Some(found) => found.clone(),
        // inlets.py gives every terminal's; a caller of its own that gives
        // none, `Nets`' name of a net it doesn't map.
        None if path.is_empty() => net.to_string(),
        None => format!("{path}/{net}"),
    }
}

/// The poly with a net that a gate's current enters: of the shapes that
/// overlap a channel, the first by index, as the Python's `Index` found it.
/// Each shape is held in the squares that it overlaps of the finest of
/// grids, each `SCALE` times coarser than the one before, in which it
/// overlaps no more than `WIDE`: the Python's index held a shape in each of
/// its squares of one grid, however many, and a list read whole would read
/// every wide shape for each channel.
#[derive(Default)]
struct Gates {
    levels: Vec<HashMap<(i128, i128), Vec<usize>>>,
}

/// The side of a square of `Gates`' finest grid, as the old indexing.py's.
const SQUARE: i128 = 2000;

/// How much coarser each of `Gates`' grids is than the one before.
const SCALE: i128 = 8;

/// The most squares of its grid that `Gates` holds a shape in.
const WIDE: i128 = 64;

/// The squares of a grid of `side` that `rect` overlaps, its columns' and
/// its rows' first and last, and how many.
fn squares(rect: &Rect, side: i128) -> ((i128, i128), (i128, i128), i128) {
    let at = |v: i64| i128::from(v).div_euclid(side);
    let (x0, x1, y0, y1) = (at(rect.x0), at(rect.x1), at(rect.y0), at(rect.y1));
    ((x0, x1), (y0, y1), (x1 - x0 + 1) * (y1 - y0 + 1))
}

/// The side of the squares of `Gates`' grid `level`.
fn side(level: usize) -> i128 {
    // 2000 nm times 8^21 is past any 64-bit coordinate's span, where every
    // shape is in no more than four squares.
    SQUARE * SCALE.pow(level.min(21) as u32)
}

impl Gates {
    fn add(&mut self, k: usize, rect: &Rect) {
        let mut level = 0;
        while squares(rect, side(level)).2 > WIDE && level < 21 {
            level += 1;
        }
        if self.levels.len() <= level {
            self.levels.resize_with(level + 1, HashMap::new);
        }
        let ((x0, x1), (y0, y1), _) = squares(rect, side(level));
        for i in x0..=x1 {
            for j in y0..=y1 {
                self.levels[level].entry((i, j)).or_default().push(k);
            }
        }
    }

    /// The first of the shapes that overlap `channel`, by index: of each
    /// grid, those in its squares, or, where it overlaps more squares than
    /// the grid holds, those in each square held within it.
    fn first_over(&self, channel: &Rect, shapes: &[Shape]) -> Option<usize> {
        let mut found: Option<usize> = None;
        for (level, held) in self.levels.iter().enumerate() {
            let ((x0, x1), (y0, y1), count) = squares(channel, side(level));
            let mut take = |ks: &Vec<usize>| {
                for &k in ks {
                    if found.is_none_or(|f| k < f) && shapes[k].rect.overlaps(channel) {
                        found = Some(k);
                    }
                }
            };
            if count > held.len() as i128 {
                for ((i, j), ks) in held {
                    if (x0..=x1).contains(i) && (y0..=y1).contains(j) {
                        take(ks);
                    }
                }
            } else {
                for i in x0..=x1 {
                    for j in y0..=y1 {
                        if let Some(ks) = held.get(&(i, j)) {
                            take(ks);
                        }
                    }
                }
            }
        }
        found
    }
}

/// The name of a device's kind, as circuit/devices.py's `which` gives it.
fn kind_of(d: &Device) -> Option<&'static str> {
    Some(match d.kind.as_ref()? {
        device::Kind::Mosfet(_) => "mosfet",
        device::Kind::PdkResistor(_) => "pdk_resistor",
        device::Kind::PdkCapacitor(_) => "pdk_capacitor",
        device::Kind::PdkDiode(_) => "pdk_diode",
        device::Kind::IdealResistor(_) => "ideal_resistor",
        device::Kind::IdealCapacitor(_) => "ideal_capacitor",
        device::Kind::IdealInductor(_) => "ideal_inductor",
        device::Kind::VoltageSource(_) => "voltage_source",
        device::Kind::CurrentSource(_) => "current_source",
        device::Kind::Vcvs(_) => "vcvs",
        device::Kind::Vccs(_) => "vccs",
        device::Kind::Switch(_) => "switch",
    })
}

/// `" in X1/X3"` after what a placed cell draws; "" for the cell's own.
fn within(path: &str) -> String {
    if path.is_empty() {
        String::new()
    } else {
        format!(" in {path}")
    }
}

/// Python's `math.sqrt` of an int of up to 129 bits, `high` times 2^128
/// plus `low`, which rounds the int to a float first, ties to even.
fn root(high: bool, low: u128) -> f64 {
    if !high {
        return (low as f64).sqrt();
    }
    // Halved, its lost bit kept as a sticky bit far below a float's 53, so
    // that the conversion rounds as the whole int's would.
    let halved = (low >> 1) | (1u128 << 127) | (low & 1);
    (halved as f64 * 2.0).sqrt()
}

/// `Rect.distance`, as the Python's `_core` gives it: the square root of
/// the exact squared distance, rounded to a float.
fn distance(a: &Rect, b: &Rect) -> f64 {
    if let Some(found) = a.distance(b) {
        return found;
    }
    let gap = |a0: i64, a1: i64, b0: i64, b1: i64| -> u128 {
        let (a0, a1, b0, b1) = (
            i128::from(a0),
            i128::from(a1),
            i128::from(b0),
            i128::from(b1),
        );
        (b0 - a1).max(a0 - b1).max(0) as u128
    };
    let (dx, dy) = (gap(a.x0, a.x1, b.x0, b.x1), gap(a.y0, a.y1, b.y0, b.y1));
    let (low, carried) = (dx * dx).overflowing_add(dy * dy);
    root(carried, low)
}

/// `_nearest_tap`: of `taps`, the nearest to `rect`, the first of those as
/// near; None where there are none.
fn nearest_tap(rect: &Rect, taps: &[usize], shapes: &[Shape]) -> Option<usize> {
    let mut best: Option<(f64, usize)> = None;
    for &k in taps {
        let d = distance(rect, &shapes[k].rect);
        let better = match best {
            None => true,
            Some((bd, bk)) => d < bd || (d == bd && k < bk),
        };
        if better {
            best = Some((d, k));
        }
    }
    best.map(|(_, k)| k)
}

/// `_edge`: where a resistor's current enters `head` from `body`, which
/// touches it at an end: the head's first nanometre from their shared edge.
fn edge(body: &Rect, head: &Rect) -> Rect {
    if head.x0 == body.x1 || head.x1 == body.x0 {
        let x = if head.x0 == body.x1 {
            head.x0
        } else {
            head.x1 - 1
        };
        return Rect {
            x0: x,
            y0: head.y0.max(body.y0),
            x1: x + 1,
            y1: head.y1.min(body.y1),
        };
    }
    let y = if head.y0 == body.y1 {
        head.y0
    } else {
        head.y1 - 1
    };
    Rect {
        x0: head.x0.max(body.x0),
        y0: y,
        x1: head.x1.min(body.x1),
        y1: y + 1,
    }
}

/// The words of the OverflowError for an area, or a sum of areas, past
/// the 127 bits that a part holds, where the Python's ints grew: no cell
/// draws one, which is 10^19 µm² and more.
const PAST_127_BITS: &str = "an area past the 127 bits that a part of a current holds";

/// A rectangle's area, as the Python's `Rect.area`.
fn area(rect: &Rect) -> Result<i128, Raised> {
    i128::try_from(rect.wide_area()).map_err(|_| Raised::Overflow(PAST_127_BITS.to_string()))
}

/// The sum of `areas`, as the Python's `sum`.
fn summed(areas: impl IntoIterator<Item = Result<i128, Raised>>) -> Result<i128, Raised> {
    areas.into_iter().try_fold(0i128, |sum, area| {
        sum.checked_add(area?)
            .ok_or_else(|| Raised::Overflow(PAST_127_BITS.to_string()))
    })
}

/// Resistor strips' key: the path of the cell that draws them and their
/// heads' local nets, sorted, once each, as the Python's `frozenset`.
type StripsKey = (String, Vec<String>);

/// A resistor strip: its heads, the lower index first, its body, and its
/// `(width_nm, length_nm)` from the body's spans along and across its current
/// direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Strip {
    first: usize,
    second: usize,
    body: usize,
    size: (i128, i128),
}

/// A valid resistor strip candidate formed on one `(body, head)` layer pair
/// within a placed cell.
#[derive(Clone, Debug, PartialEq, Eq)]
struct StripCandidate<'a> {
    strip: Strip,
    head_layer: &'a str,
    nets: Vec<String>,
}

/// Capacitor plates' key: the path of the cell that draws them, the top
/// plate's local net and the bottom plate's local net.
type PlatesKey = (String, String, String);

/// A selected MIM capacitor plate pair together with the descriptor cell
/// class(es) whose distinguishing marker signature matched it (if the
/// top-plate layer is shared across layouts with distinguishing markers).
struct SelectedPlate<'a> {
    top: Face,
    bottom: Face,
    matched_cells: Option<BTreeSet<&'a str>>,
}

/// A resistor subgroup key: `(cell, width_nm, length_nm)`.
type ResistorSpec<'a> = (&'a str, i128, i128);

/// A capacitor subgroup key: `(cell, (width_nm, length_nm))`, preserving
/// width and length orientation via placement rotation and turn records.
type CapacitorSpec<'a> = (&'a str, (i128, i128));

/// Cached per-cell marker sets and their distinguishing marker layers for
/// competing passive classes that share drawn layers.
type MarkerDistinction<'b> = (Vec<(&'b str, BTreeSet<&'b str>)>, BTreeSet<&'b str>);

/// Marker layers that cover a resistor layout's body rectangle (BODY and STRIP
/// markers; HEADS markers stop at the body's ends).
fn resistor_body_markers(layout: &ResistorLayout) -> BTreeSet<&str> {
    layout
        .markers
        .iter()
        .filter(|m| {
            matches!(
                m.part.as_known(),
                Some(marker::Part::BODY | marker::Part::STRIP)
            )
        })
        .map(|m| m.layer.as_str())
        .collect()
}

/// Marker layers declared on a capacitor layout.
fn capacitor_markers(layout: &CapacitorLayout) -> BTreeSet<&str> {
    layout.markers.iter().map(|m| m.layer.as_str()).collect()
}

/// Groups flat shape indices by their cell path once, in flat shape order.
fn group_shapes_by_path(paths: &[String]) -> BTreeMap<&str, Vec<usize>> {
    let mut by_path: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (k, path) in paths.iter().enumerate() {
        by_path.entry(path.as_str()).or_default().push(k);
    }
    by_path
}

/// Pre-indexed unlabeled shapes within one cell's `path_indices` for the
/// requested `layers`.
fn marker_rects_by_layer<'a>(
    shapes: &'a [Shape],
    local_nets: &[Name],
    path_indices: &[usize],
    layers: &BTreeSet<&str>,
) -> HashMap<&'a str, Vec<Rect>> {
    let mut by_layer: HashMap<&str, Vec<Rect>> = HashMap::new();
    for &k in path_indices {
        let shape = &shapes[k];
        if local_nets[k].is_empty() && layers.contains(&*shape.layer) {
            by_layer.entry(&*shape.layer).or_default().push(shape.rect);
        }
    }
    by_layer
}

/// Whether `rects` on one marker layer completely cover `rect`.
fn layer_covers(rects: &[Rect], rect: &Rect) -> bool {
    let mut overlapping = Vec::new();
    for &r in rects {
        if r.contains(rect) {
            return true;
        }
        if r.overlaps(rect) {
            overlapping.push(r);
        }
    }
    if overlapping.is_empty() {
        return false;
    }
    geometry::covered::<()>(rect, overlapping.into_iter().map(Ok)).unwrap_or(false)
}

/// Marker layers that differ across `competing` entries (present in some,
/// absent in others).
fn distinguishing_markers<'a, T>(competing: &[(T, BTreeSet<&'a str>)]) -> BTreeSet<&'a str> {
    let mut all: BTreeSet<&str> = BTreeSet::new();
    for (_, markers) in competing {
        all.extend(markers.iter().copied());
    }
    all.into_iter()
        .filter(|layer| !competing.iter().all(|(_, m)| m.contains(layer)))
        .collect()
}

/// Marker layers in `diff` that completely cover `rect`.
fn present_markers<'a>(
    diff: &BTreeSet<&'a str>,
    by_layer: &HashMap<&str, Vec<Rect>>,
    rect: &Rect,
) -> BTreeSet<&'a str> {
    diff.iter()
        .copied()
        .filter(|layer| {
            by_layer
                .get(layer)
                .is_some_and(|rects| layer_covers(rects, rect))
        })
        .collect()
}

/// Whether `markers` agrees with `present` on every distinguishing layer in
/// `diff`.
fn markers_match(
    markers: &BTreeSet<&str>,
    diff: &BTreeSet<&str>,
    present: &BTreeSet<&str>,
) -> bool {
    diff.iter()
        .all(|layer| markers.contains(layer) == present.contains(layer))
}

/// Tells apart competing PDK cells that share drawn layers and size by their
/// `diff` markers over `rect`. Returns the unique matching cell, or None if
/// zero or several match.
fn disambiguate_by_markers<'c, 'm, 's: 'm>(
    competing: impl IntoIterator<Item = (&'c str, &'m BTreeSet<&'s str>)>,
    diff: &BTreeSet<&str>,
    by_layer: &HashMap<&str, Vec<Rect>>,
    rect: &Rect,
) -> Option<&'c str> {
    if diff.is_empty() {
        return None;
    }
    let present = present_markers(diff, by_layer, rect);
    let mut matched: Option<&'c str> = None;
    for (cell, markers) in competing {
        if markers_match(markers, diff, &present) {
            if matched.is_some() {
                return None;
            }
            matched = Some(cell);
        }
    }
    matched
}

/// A map in the order of its keys' first insertion, its last value of a
/// key, as a Python dict keeps them.
struct Ordered<K, V> {
    keys: Vec<K>,
    values: HashMap<K, V>,
}

impl<K: Hash + Eq + Clone, V> Ordered<K, V> {
    fn new() -> Self {
        Ordered {
            keys: Vec::new(),
            values: HashMap::new(),
        }
    }

    fn insert(&mut self, key: K, value: V) {
        if self.values.insert(key.clone(), value).is_none() {
            self.keys.push(key);
        }
    }

    fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.keys.iter().map(|k| (k, &self.values[k]))
    }
}

/// entering.py's `inlets_of` of what it read (`read`); with `poly`, a
/// gate's current entering the poly over its finger's channel, and a
/// resistor's on a head of poly at the edge where its body meets it, each a
/// face of its own; and with `held_heads`, a resistor's over the whole of a
/// head that its class's model holds. Refuses as the Python did, at its
/// point (`Refused`): the fingers' error; ElectromigrationError for a finger
/// without poly with a net over its channel, a resistor body without two
/// heads, a capacitor's top plate over no bottom plate or two nets', and
/// strips or plates between two nets that the module's resistors or
/// capacitors on them don't have as many of; a KeyError of a shape of no
/// region; and the first name that isn't text, where the strips are found.
pub fn inlets_of(read: &Read<'_>, poly: bool, held_heads: bool) -> Result<Inlets, Refused> {
    let modules: HashMap<&str, &Module> = (read.package.modules)
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    inlets_of_with_modules(read, &modules, poly, held_heads)
}

type Of<'p, T> = Vec<(String, &'p T)>;

fn make_inlet(device: &str, terminal: &str, region: i64, part: Amount, parts: Amount) -> Inlet {
    Inlet {
        device: device.to_string(),
        terminal: terminal.to_string(),
        region,
        part,
        parts,
    }
}

fn finger_name(f: &Finger) -> String {
    if f.path.is_empty() {
        f.device.clone()
    } else {
        format!("{}/{}", f.path, f.device)
    }
}

/// Indexes tap shapes by net and poly shapes in the spatial `Gates` index.
fn index_taps_and_polys(shapes: &[Shape]) -> (HashMap<&str, Vec<usize>>, Gates) {
    let mut taps: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut polys = Gates::default();
    for (k, shape) in shapes.iter().enumerate() {
        if &*shape.layer == "tap" && !shape.net.is_empty() {
            taps.entry(&shape.net).or_default().push(k);
        }
        if &*shape.layer == "poly" && !shape.net.is_empty() {
            polys.add(k, &shape.rect);
        }
    }
    (taps, polys)
}

/// Longest common `'/'`-delimited hierarchy path prefix of `a` and `b`
/// (`""` is the root cell).
fn nearest_common_ancestor<'a>(a: &'a str, b: &'a str) -> &'a str {
    if a.is_empty() || b.is_empty() {
        return "";
    }
    let mut end = 0;
    for (i, (sa, sb)) in a.split('/').zip(b.split('/')).enumerate() {
        if sa != sb {
            break;
        }
        if i > 0 {
            end += 1;
        }
        end += sa.len();
    }
    &a[..end]
}

/// Resolves `local_net` of the cell at `desc_path` into the namespace of
/// ancestor `anc_path` (which is an ancestor of or equal to `desc_path`).
/// Climbs parent modules' netlists using `cell_tree::Nets` last-wins semantics
/// for both instances and port connections, returning `None` if a parent
/// module, netlist, or instance is missing so the caller can fall back to
/// top-level net resolution.
fn net_in_ancestor(
    desc_path: &str,
    local_net: &str,
    anc_path: &str,
    module_by_path: &HashMap<&str, &Module>,
) -> Option<String> {
    if local_net.is_empty() {
        return Some(String::new());
    }
    let mut cur_path = desc_path;
    let mut cur_net = local_net.to_string();
    while cur_path != anc_path {
        if cur_path.is_empty() {
            return None;
        }
        let (parent_path, inst_name) = match cur_path.rsplit_once('/') {
            Some((parent, inst)) => (parent, inst),
            None => ("", cur_path),
        };
        let parent_mod = module_by_path.get(parent_path)?;
        let Some(module::Body::Netlist(netlist)) = &parent_mod.body else {
            return None;
        };
        let inst = netlist
            .instances
            .iter()
            .rev()
            .find(|i| i.name == inst_name)?;
        match inst.connections.iter().rev().find(|c| c.port == cur_net) {
            Some(c) => {
                if c.net.is_empty() {
                    return Some(String::new());
                }
                cur_net = c.net.clone();
                cur_path = parent_path;
            }
            None => {
                let rel_path = if anc_path.is_empty() {
                    cur_path
                } else {
                    cur_path.strip_prefix(anc_path)?.strip_prefix('/')?
                };
                return Some(format!("{rel_path}/{cur_net}"));
            }
        }
    }
    Some(cur_net)
}

/// Each placed cell's module's devices by path, each device's kind by flat
/// name (each in the order first encountered), and the last module placed at
/// each path.
struct PlacedModules<'a, 'm> {
    placed: Ordered<String, &'m [Device]>,
    kinds: Ordered<String, Option<&'static str>>,
    modules_by_path: HashMap<&'a str, &'m Module>,
}

fn placed_modules<'a, 'm>(
    walk: &'a [(String, String)],
    modules: &HashMap<&str, &'m Module>,
) -> PlacedModules<'a, 'm> {
    let mut placed: Ordered<String, &'m [Device]> = Ordered::new();
    let mut modules_by_path: HashMap<&'a str, &'m Module> = HashMap::new();
    for (path, name) in walk {
        if let Some(&m) = modules.get(name.as_str()) {
            let devices: &[Device] = match &m.body {
                Some(module::Body::Netlist(netlist)) => &netlist.devices,
                _ => &[],
            };
            placed.insert(path.clone(), devices);
            modules_by_path.insert(path.as_str(), m);
        } else {
            modules_by_path.remove(path.as_str());
        }
    }
    let mut kinds: Ordered<String, Option<&'static str>> = Ordered::new();
    for (path, devices) in placed.iter() {
        for d in devices.iter() {
            kinds.insert(cell_tree::flat_name(path, &d.name), kind_of(d));
        }
    }
    PlacedModules {
        placed,
        kinds,
        modules_by_path,
    }
}

/// Passive devices grouped by cell path, plus their human-readable descriptions
/// in the order first encountered.
struct PassiveDevices<'m> {
    passives: Ordered<String, String>,
    resistors: HashMap<String, Of<'m, PdkResistor>>,
    capacitors: HashMap<String, Of<'m, PdkCapacitor>>,
    diodes: BTreeMap<String, Of<'m, PdkDiode>>,
}

fn collect_passives<'m>(
    placed: &Ordered<String, &'m [Device]>,
    ends: &HashMap<(String, String), String>,
) -> PassiveDevices<'m> {
    let mut passives: Ordered<String, String> = Ordered::new();
    let mut resistors: HashMap<String, Of<'m, PdkResistor>> = HashMap::new();
    let mut capacitors: HashMap<String, Of<'m, PdkCapacitor>> = HashMap::new();
    let mut diodes: BTreeMap<String, Of<'m, PdkDiode>> = BTreeMap::new();
    for (path, devices) in placed.iter() {
        for d in devices.iter() {
            let name = cell_tree::flat_name(path, &d.name);
            let net = |n: &str| top_net(ends, path, n);
            match &d.kind {
                Some(device::Kind::PdkResistor(r)) => {
                    resistors
                        .entry(path.clone())
                        .or_default()
                        .push((name.clone(), &**r));
                    let words = format!("a resistor between {} and {}", net(&r.a), net(&r.b));
                    passives.insert(name, words);
                }
                Some(device::Kind::PdkCapacitor(c)) => {
                    capacitors
                        .entry(path.clone())
                        .or_default()
                        .push((name.clone(), &**c));
                    let words = format!("a capacitor between {} and {}", net(&c.a), net(&c.b));
                    passives.insert(name, words);
                }
                Some(device::Kind::PdkDiode(diode)) => {
                    diodes
                        .entry(path.clone())
                        .or_default()
                        .push((name.clone(), &**diode));
                    let words = format!("a diode from {} to {}", net(&diode.a), net(&diode.c));
                    passives.insert(name, words);
                }
                Some(
                    device::Kind::Mosfet(_)
                    | device::Kind::IdealResistor(_)
                    | device::Kind::IdealCapacitor(_)
                    | device::Kind::IdealInductor(_)
                    | device::Kind::VoltageSource(_)
                    | device::Kind::CurrentSource(_)
                    | device::Kind::Vcvs(_)
                    | device::Kind::Vccs(_)
                    | device::Kind::Switch(_),
                )
                | None => {}
            }
        }
    }
    PassiveDevices {
        passives,
        resistors,
        capacitors,
        diodes,
    }
}

/// Shared spatial indices and output accumulators while building a cell's
/// `Inlets` in the Python's exact order.
struct Collector<'a> {
    read: &'a Read<'a>,
    poly: bool,
    held_heads: bool,
    region_of: HashMap<usize, usize>,
    taps: HashMap<&'a str, Vec<usize>>,
    polys: Gates,
    shapes_by_path: BTreeMap<&'a str, Vec<usize>>,
    inlets: Vec<Inlet>,
    drawn: Vec<String>,
    faces: Vec<Face>,
    entries: Vec<Rect>,
    held: Vec<i64>,
}

impl<'a> Collector<'a> {
    fn new(read: &'a Read<'a>, poly: bool, held_heads: bool) -> Self {
        let region_of = regions(read.shapes);
        let (taps, polys) = index_taps_and_polys(read.shapes);
        let shapes_by_path = group_shapes_by_path(read.paths);
        Self {
            read,
            poly,
            held_heads,
            region_of,
            taps,
            polys,
            shapes_by_path,
            inlets: Vec::new(),
            drawn: Vec::new(),
            faces: Vec::new(),
            entries: Vec::new(),
            held: Vec::new(),
        }
    }

    fn net_of(&self, path: &str, net: &str) -> String {
        top_net(self.read.ends, path, net)
    }

    /// A shape of no region, as the Python's dict lookup refused it.
    fn region(&self, k: usize) -> Result<i64, Raised> {
        self.region_of
            .get(&k)
            .map(|&r| r as i64)
            .ok_or(Raised::Key(k as i64))
    }

    fn add_poly_face(&mut self, plate: usize, rect: Rect) -> i64 {
        let key = (2 * self.read.shapes.len() + self.faces.len()) as i64;
        self.faces.push(Face {
            key,
            plate,
            layer: "poly".to_string(),
            rect,
        });
        key
    }

    fn add_mosfet_inlets(&mut self, placed: &Ordered<String, &[Device]>) -> Result<(), Refused> {
        let shapes = self.read.shapes;
        let every = self.read.fingers.ok_or(Refused::Fingers)?;
        let mut counted: HashMap<String, i128> = HashMap::new();
        for finger in every {
            if !finger.dummy {
                *counted.entry(finger_name(finger)).or_default() += 1;
            }
        }
        let mut bulks: HashMap<(&str, &str), &str> = HashMap::new();
        for (path, devices) in placed.iter() {
            for d in devices.iter() {
                if let Some(device::Kind::Mosfet(m)) = &d.kind {
                    bulks.insert((path.as_str(), d.name.as_str()), m.b.as_str());
                }
            }
        }
        for finger in every {
            if finger.dummy {
                continue;
            }
            let parts = Amount::Int(counted.get(&finger_name(finger)).copied().unwrap_or(0));
            let name = cell_tree::flat_name(&finger.path, &finger.device);
            for (terminal, diffusion) in [
                ("s", finger.source_diffusion),
                ("d", finger.drain_diffusion),
            ] {
                self.inlets.push(make_inlet(
                    &name,
                    terminal,
                    self.region(diffusion)?,
                    Amount::Float(1.0),
                    parts,
                ));
                self.entries.push(finger.channel);
            }
            let Some(gate) = self.polys.first_over(&finger.channel, shapes) else {
                return Err(Refused::Raised(Raised::Electromigration(format!(
                    "{}'s finger at {} has no poly with a net over it, its gate",
                    finger_name(finger),
                    finger.channel
                ))));
            };
            let entry = if self.poly {
                self.add_poly_face(gate, finger.channel)
            } else {
                self.region(gate)?
            };
            self.inlets
                .push(make_inlet(&name, "g", entry, Amount::Float(1.0), parts));
            self.entries.push(finger.channel);
            let bulk_name = bulks
                .get(&(finger.path.as_str(), finger.device.as_str()))
                .copied()
                .unwrap_or("");
            let bulk = self.net_of(&finger.path, bulk_name);
            let tap = nearest_tap(
                &finger.channel,
                self.taps.get(bulk.as_str()).map_or(&[][..], Vec::as_slice),
                shapes,
            );
            if let Some(tap) = tap {
                self.inlets.push(make_inlet(
                    &name,
                    "b",
                    self.region(tap)?,
                    Amount::Float(1.0),
                    parts,
                ));
                self.entries.push(finger.channel);
            }
        }
        Ok(())
    }

    fn add_resistor_inlets(
        &mut self,
        resistors: &HashMap<String, Of<'_, PdkResistor>>,
    ) -> Result<(), Refused> {
        let shapes = self.read.shapes;
        let paths = self.read.paths;
        let local_nets = self.read.local_nets;
        let found_candidates =
            strip_candidates_by_path(shapes, local_nets, &self.shapes_by_path, self.read.rules)?;
        let holds: HashMap<&str, bool> = (self.read.holds.iter())
            .map(|(name, holds)| (name.as_str(), *holds))
            .collect();
        let rules_by_cell: HashMap<&str, &ResistorLayout> = (self.read.rules.resistors.iter())
            .map(|r| (r.cell.as_str(), r))
            .collect();
        let mut marker_cache: HashMap<&'a str, HashMap<&'a str, Vec<Rect>>> = HashMap::new();
        // The strips by the path of the cell that draws them and their heads'
        // local nets, sorted by key, each group in the order first found.
        let mut by_nets: BTreeMap<StripsKey, Vec<Strip>> = BTreeMap::new();
        for candidates in &found_candidates {
            let path = paths[candidates[0].strip.body].as_str();
            let in_path = resistors.get(path).map_or(&[][..], Vec::as_slice);
            let chosen = self.resolve_strip_candidate(
                path,
                candidates,
                in_path,
                &rules_by_cell,
                &mut marker_cache,
            )?;
            by_nets
                .entry((path.to_string(), chosen.nets.clone()))
                .or_default()
                .push(chosen.strip);
        }
        for ((path, nets), group_strips) in &by_nets {
            let in_path = resistors.get(path).map_or(&[][..], Vec::as_slice);
            self.add_resistor_group(path, nets, group_strips, in_path, &holds, &rules_by_cell)?;
        }
        Ok(())
    }

    fn resolve_strip_candidate<'c>(
        &self,
        path: &'a str,
        candidates: &'c [StripCandidate<'a>],
        in_path: &[(String, &PdkResistor)],
        rules_by_cell: &HashMap<&str, &ResistorLayout>,
        marker_cache: &mut HashMap<&'a str, HashMap<&'a str, Vec<Rect>>>,
    ) -> Result<&'c StripCandidate<'a>, Refused> {
        if candidates.len() == 1 {
            return Ok(&candidates[0]);
        }
        let shapes = self.read.shapes;
        let local_nets = self.read.local_nets;
        let body = candidates[0].strip.body;
        let body_layer = &*shapes[body].layer;
        let mut matched_set: BTreeSet<(usize, ResistorSpec<'_>)> = BTreeSet::new();
        for (cand_idx, cand) in candidates.iter().enumerate() {
            for (_, r) in in_path {
                let mut ends = vec![r.a.clone(), r.b.clone()];
                ends.sort();
                ends.dedup();
                if ends != cand.nets {
                    continue;
                }
                if rules_by_cell.get(r.cell.as_str()).is_some_and(|layout| {
                    layout.body == body_layer && layout.head == cand.head_layer
                }) {
                    matched_set.insert((
                        cand_idx,
                        (
                            r.cell.as_str(),
                            i128::from(r.width_nm),
                            i128::from(r.length_nm),
                        ),
                    ));
                }
            }
        }
        let matched_pairs: Vec<(usize, ResistorSpec<'_>)> = matched_set.into_iter().collect();
        let matched_cands = distinct_candidate_indices(&matched_pairs);
        match matched_cands.as_slice() {
            [] => return Ok(&candidates[0]),
            [only] => return Ok(&candidates[*only]),
            _ => {}
        }

        let mut distinct_cells: Vec<&str> = matched_pairs
            .iter()
            .map(|&(_, (cell, _, _))| cell)
            .collect();
        distinct_cells.sort_unstable();
        distinct_cells.dedup();
        let competing_all: Vec<(&str, BTreeSet<&str>)> = distinct_cells
            .iter()
            .map(|&cell| (cell, resistor_body_markers(rules_by_cell[cell])))
            .collect();
        let diff = distinguishing_markers(&competing_all);

        let size_matched: Vec<(usize, ResistorSpec<'_>)> = matched_pairs
            .iter()
            .copied()
            .filter(|&(idx, (_, w, l))| (w, l) == candidates[idx].strip.size)
            .collect();
        let size_cands = distinct_candidate_indices(&size_matched);
        if size_cands.is_empty() {
            let detail = strip_candidates_detail(candidates, &matched_cands);
            return Err(Refused::Raised(Raised::Electromigration(format!(
                "the resistor strip at {}{detail}{} matches none of the module's competing \
                 resistors ({})",
                shapes[body].rect,
                within(path),
                distinct_cells.join(", ")
            ))));
        }

        let final_matched: Vec<(usize, ResistorSpec<'_>)> =
            if competing_all.len() > 1 && !diff.is_empty() {
                let path_indices = self.shapes_by_path.get(path).map_or(&[][..], Vec::as_slice);
                let by_layer = marker_cache.entry(path).or_insert_with(|| {
                    let all_markers: BTreeSet<&str> = rules_by_cell
                        .values()
                        .flat_map(|layout| resistor_body_markers(layout))
                        .collect();
                    marker_rects_by_layer(shapes, local_nets, path_indices, &all_markers)
                });
                let present = present_markers(&diff, by_layer, &shapes[body].rect);
                size_matched
                    .iter()
                    .copied()
                    .filter(|&(_, (cell, _, _))| {
                        competing_all
                            .iter()
                            .find(|(c, _)| *c == cell)
                            .is_some_and(|(_, markers)| markers_match(markers, &diff, &present))
                    })
                    .collect()
            } else {
                size_matched
            };
        let final_cands = distinct_candidate_indices(&final_matched);
        match final_cands.as_slice() {
            [] => {
                let detail = strip_candidates_detail(candidates, &size_cands);
                Err(Refused::Raised(Raised::Electromigration(format!(
                    "the resistor strip at {}{detail}{} matches none of the module's competing \
                     resistors ({})",
                    shapes[body].rect,
                    within(path),
                    distinct_cells.join(", ")
                ))))
            }
            [only] => Ok(&candidates[*only]),
            _ => {
                let mut surviving_cells: Vec<&str> = final_matched
                    .iter()
                    .map(|&(_, (cell, _, _))| cell)
                    .collect();
                surviving_cells.sort_unstable();
                surviving_cells.dedup();
                let detail = strip_candidates_detail(candidates, &final_cands);
                Err(Refused::Raised(Raised::Electromigration(format!(
                    "the resistor strip at {}{detail}{} can't be told apart among {}",
                    shapes[body].rect,
                    within(path),
                    surviving_cells.join(", ")
                ))))
            }
        }
    }

    fn add_resistor_group(
        &mut self,
        path: &str,
        nets: &[String],
        found_strips: &[Strip],
        resistors_in_path: &[(String, &PdkResistor)],
        holds: &HashMap<&str, bool>,
        rules_by_cell: &HashMap<&str, &ResistorLayout>,
    ) -> Result<(), Refused> {
        let shapes = self.read.shapes;
        let local_nets = self.read.local_nets;
        let mut on_nets: Vec<(String, &PdkResistor)> = (resistors_in_path.iter())
            .filter(|(_, r)| {
                let mut ends = vec![r.a.clone(), r.b.clone()];
                ends.sort();
                ends.dedup();
                ends.as_slice() == nets
            })
            .map(|(n, r)| (n.clone(), *r))
            .collect();
        on_nets.sort_by(|a, b| a.0.cmp(&b.0));

        if on_nets.is_empty() {
            return self.emit_resistor_group(path, nets, None, found_strips, &on_nets, holds);
        }

        let mut subgroups: BTreeMap<ResistorSpec<'_>, Vec<(String, &PdkResistor)>> =
            BTreeMap::new();
        for (name, r) in &on_nets {
            let spec = (
                r.cell.as_str(),
                i128::from(r.width_nm),
                i128::from(r.length_nm),
            );
            subgroups.entry(spec).or_default().push((name.clone(), *r));
        }

        // Validate every strip against the drawable resistors on these local
        // nets by drawn layers, and validate distinguishing BODY/STRIP markers
        // across all drawable schematic classes sharing `(path, local_nets,
        // body_layer)` (even when only one head layer is drawn on a strip or a
        // sole size match occurs). When multiple distinct `(cell, width,
        // length)` subgroups share `(body, head)`, also disambiguate by
        // `(width, length)` from strip direction and distinguishing BODY/STRIP
        // markers. A single drawable subgroup on matching `(body, head)` layers
        // is accepted without comparing drawn dimensions (matching
        // `passive_units.rs`), so `matching`'s `unit devices` and `dummies`
        // rules can measure and report dimension shortfalls. Schematic cells
        // with no drawing rule in `rules` never match strips and remain
        // eligible for `check.rs`'s missing-drawing current check.
        let path_indices = self.shapes_by_path.get(path).map_or(&[][..], Vec::as_slice);
        let mut by_spec: BTreeMap<ResistorSpec<'_>, Vec<Strip>> = BTreeMap::new();
        let mut marker_index: Option<HashMap<&'a str, Vec<Rect>>> = None;
        let mut body_diff_cache: HashMap<&str, MarkerDistinction<'_>> = HashMap::new();
        let no_match = |strip: Strip| {
            let listed: Vec<&str> = on_nets.iter().map(|(n, _)| n.as_str()).collect();
            Refused::Raised(Raised::Electromigration(format!(
                "the resistor strip at {} ({} x {} nm) between {}{} matches none of the \
                 module's resistors on them ({})",
                shapes[strip.body].rect,
                strip.size.0,
                strip.size.1,
                nets.join(" and "),
                within(path),
                listed.join(", ")
            )))
        };
        let build_marker_index = || {
            let all_markers: BTreeSet<&str> = subgroups
                .keys()
                .filter_map(|&(cell, _, _)| rules_by_cell.get(cell))
                .flat_map(|layout| resistor_body_markers(layout))
                .collect();
            marker_rects_by_layer(shapes, local_nets, path_indices, &all_markers)
        };
        for &strip in found_strips {
            let body_layer = &*shapes[strip.body].layer;
            let head_layer = &*shapes[strip.first].layer;
            let second_head_layer = &*shapes[strip.second].layer;
            let layer_candidates: Vec<ResistorSpec<'_>> = subgroups
                .keys()
                .copied()
                .filter(|&(cell, _, _)| {
                    rules_by_cell.get(cell).is_some_and(|layout| {
                        layout.body == body_layer
                            && layout.head == head_layer
                            && layout.head == second_head_layer
                    })
                })
                .collect();
            let single_or_many = match layer_candidates.as_slice() {
                [] => return Err(no_match(strip)),
                [only] => Ok(*only),
                _ => {
                    let candidates: Vec<ResistorSpec<'_>> = layer_candidates
                        .into_iter()
                        .filter(|&(_, w, l)| (w, l) == strip.size)
                        .collect();
                    match candidates.as_slice() {
                        [] => return Err(no_match(strip)),
                        [only] => Ok(*only),
                        _ => Err(candidates),
                    }
                }
            };
            let (body_competing, body_diff) =
                body_diff_cache.entry(body_layer).or_insert_with(|| {
                    let mut body_cells: Vec<&str> = subgroups
                        .keys()
                        .copied()
                        .filter(|&(cell, _, _)| {
                            rules_by_cell
                                .get(cell)
                                .is_some_and(|layout| layout.body == body_layer)
                        })
                        .map(|(cell, _, _)| cell)
                        .collect();
                    body_cells.sort_unstable();
                    body_cells.dedup();
                    let competing: Vec<(&str, BTreeSet<&str>)> = body_cells
                        .iter()
                        .map(|&cell| (cell, resistor_body_markers(rules_by_cell[cell])))
                        .collect();
                    let diff = if competing.len() > 1 {
                        distinguishing_markers(&competing)
                    } else {
                        BTreeSet::new()
                    };
                    (competing, diff)
                });
            let chosen = match single_or_many {
                Ok(only) => {
                    if body_competing.len() > 1 && !body_diff.is_empty() {
                        let by_layer = marker_index.get_or_insert_with(build_marker_index);
                        let present =
                            present_markers(body_diff, by_layer, &shapes[strip.body].rect);
                        let (_, only_markers) = body_competing
                            .iter()
                            .find(|(cell, _)| *cell == only.0)
                            .expect("candidate cell in body_competing");
                        if !markers_match(only_markers, body_diff, &present) {
                            return Err(no_match(strip));
                        }
                    }
                    only
                }
                Err(many) => {
                    let many_cells: HashSet<&str> = many.iter().map(|&(cell, _, _)| cell).collect();
                    let by_layer = marker_index.get_or_insert_with(build_marker_index);
                    let Some(cell) = disambiguate_by_markers(
                        body_competing
                            .iter()
                            .filter(|(cell, _)| many_cells.contains(cell))
                            .map(|(cell, markers)| (*cell, markers)),
                        body_diff,
                        by_layer,
                        &shapes[strip.body].rect,
                    ) else {
                        let cells: Vec<&str> = many.iter().map(|&(cell, _, _)| cell).collect();
                        return Err(Refused::Raised(Raised::Electromigration(format!(
                            "the resistor strip at {} ({} x {} nm) between {}{} can't be \
                             told apart among {}",
                            shapes[strip.body].rect,
                            strip.size.0,
                            strip.size.1,
                            nets.join(" and "),
                            within(path),
                            cells.join(", ")
                        ))));
                    };
                    (cell, strip.size.0, strip.size.1)
                }
            };
            by_spec.entry(chosen).or_default().push(strip);
        }

        let describe_spec = subgroups.len() > 1;
        for (spec, members) in &subgroups {
            if !rules_by_cell.contains_key(spec.0) {
                continue;
            }
            let matched = by_spec.get(spec).map_or(&[][..], Vec::as_slice);
            self.emit_resistor_group(
                path,
                nets,
                describe_spec.then_some(*spec),
                matched,
                members,
                holds,
            )?;
        }
        Ok(())
    }

    fn emit_resistor_group(
        &mut self,
        path: &str,
        nets: &[String],
        spec: Option<ResistorSpec<'_>>,
        found_strips: &[Strip],
        names: &[(String, &PdkResistor)],
        holds: &HashMap<&str, bool>,
    ) -> Result<(), Refused> {
        let shapes = self.read.shapes;
        let local_nets = self.read.local_nets;
        self.drawn.extend(names.iter().map(|(n, _)| n.clone()));
        let expected: i128 = names.iter().map(|(_, r)| i128::from(r.multiplier)).sum();
        if found_strips.len() as i128 != expected {
            let listed: Vec<&str> = names.iter().map(|(n, _)| n.as_str()).collect();
            let of_spec = match spec {
                Some((cell, w, l)) => format!(" of {cell} ({w} x {l} nm)"),
                None => String::new(),
            };
            return Err(Refused::Raised(Raised::Electromigration(format!(
                "the cell has {} resistor strips{of_spec} between {}{}, where the module's \
                 resistors on them ({}) have {expected}",
                found_strips.len(),
                nets.join(" and "),
                within(path),
                if listed.is_empty() {
                    "none".to_string()
                } else {
                    listed.join(", ")
                }
            ))));
        }
        let whole_heads = self.held_heads
            && !names.is_empty()
            && names
                .iter()
                .all(|(_, r)| holds.get(r.device_class.as_str()).copied().unwrap_or(false));
        let count = Amount::Int(found_strips.len() as i128);
        for &Strip {
            first,
            second,
            body,
            ..
        } in found_strips
        {
            let heads = [first, second];
            let mut entry: HashMap<usize, i64> = HashMap::new();
            for h in heads {
                let key = if self.poly && &*shapes[h].layer == "poly" {
                    let rect = if whole_heads {
                        shapes[h].rect
                    } else {
                        edge(&shapes[body].rect, &shapes[h].rect)
                    };
                    self.add_poly_face(h, rect)
                } else {
                    self.region(h)?
                };
                entry.insert(h, key);
            }
            if whole_heads {
                self.held.extend(
                    heads
                        .iter()
                        .filter(|&&h| self.poly && &*shapes[h].layer == "poly")
                        .map(|h| entry[h]),
                );
            }
            for (name, device) in names {
                for (terminal, end) in [("a", &device.a), ("b", &device.b)] {
                    // Its ends' local nets are its strips' heads', by the
                    // filter above: the Python's `next` found one.
                    let Some(&first_head) = heads.iter().find(|&&h| *local_nets[h] == *end) else {
                        continue;
                    };
                    let mut head = first_head;
                    // A resistor whose ends the cell joins: one end a head.
                    if nets.len() == 1 && terminal == "b" {
                        head = heads[1];
                    }
                    self.inlets.push(make_inlet(
                        name,
                        terminal,
                        entry[&head],
                        Amount::Float(1.0),
                        count,
                    ));
                    self.entries
                        .push(edge(&shapes[body].rect, &shapes[head].rect));
                }
                let body_net = self.net_of(path, &device.body);
                let tap = nearest_tap(
                    &shapes[body].rect,
                    self.taps
                        .get(body_net.as_str())
                        .map_or(&[][..], Vec::as_slice),
                    shapes,
                );
                if let Some(tap) = tap {
                    self.inlets.push(make_inlet(
                        name,
                        "body",
                        self.region(tap)?,
                        Amount::Float(1.0),
                        count,
                    ));
                    self.entries.push(shapes[body].rect);
                }
            }
        }
        Ok(())
    }

    fn add_capacitor_inlets(
        &mut self,
        capacitors: &HashMap<String, Of<'_, PdkCapacitor>>,
    ) -> Result<(), Refused> {
        let shapes = self.read.shapes;
        let paths = self.read.paths;
        let local_nets = self.read.local_nets;
        let rules_by_cell: HashMap<&str, &CapacitorLayout> = (self.read.rules.capacitors.iter())
            .map(|c| (c.cell.as_str(), c))
            .collect();
        // Each top plate and its selected bottom plate, by the path of the cell
        // that draws them and their local nets.
        let mut by_plates: BTreeMap<PlatesKey, Vec<SelectedPlate<'_>>> = BTreeMap::new();
        for plate in plates_with_classes_in_flat_with_paths(
            shapes,
            local_nets,
            &self.shapes_by_path,
            self.read.rules,
        )? {
            let key = (
                paths[plate.top.plate].clone(),
                local_nets[plate.top.plate].to_string(),
                local_nets[plate.bottom.plate].to_string(),
            );
            by_plates.entry(key).or_default().push(plate);
        }
        for ((path, a, b), plates) in &by_plates {
            let path: &str = path;
            let mut on_nets: Vec<(&String, &PdkCapacitor)> =
                (capacitors.get(path).map_or(&[][..], Vec::as_slice).iter())
                    .filter(|(_, c)| c.a == *a && c.b == *b)
                    .map(|(n, c)| (n, *c))
                    .collect();
            on_nets.sort_by(|x, y| x.0.cmp(y.0));

            if on_nets.is_empty() {
                let pairs: Vec<(Face, Face)> = plates
                    .iter()
                    .map(|p| (p.top.clone(), p.bottom.clone()))
                    .collect();
                self.emit_capacitor_group(path, a, b, None, &pairs, &on_nets)?;
                continue;
            }

            let mut subgroups: BTreeMap<CapacitorSpec<'_>, Vec<(&String, &PdkCapacitor)>> =
                BTreeMap::new();
            for &(name, c) in &on_nets {
                let spec = (
                    c.cell.as_str(),
                    (i128::from(c.width_nm), i128::from(c.length_nm)),
                );
                subgroups.entry(spec).or_default().push((name, c));
            }

            let is_quarter = self.read.quarter_cells.contains(path);
            let mut by_spec: BTreeMap<CapacitorSpec<'_>, Vec<(Face, Face)>> = BTreeMap::new();
            let no_match = |top: &Face, size: (i128, i128)| {
                let listed: Vec<&str> = on_nets.iter().map(|(n, _)| n.as_str()).collect();
                Refused::Raised(Raised::Electromigration(format!(
                    "the capacitor top plate at {} ({} x {} nm) of {a} over bottom plate \
                     of {b}{} matches none of the module's capacitors on them ({})",
                    top.rect,
                    size.0,
                    size.1,
                    within(path),
                    listed.join(", ")
                )))
            };
            for SelectedPlate {
                top,
                bottom,
                matched_cells,
            } in plates
            {
                let is_turned = self
                    .read
                    .turned_plates
                    .contains(&(path.to_string(), top.rect));
                let across = is_turned != is_quarter;
                let (w, h) = top.rect.spans();
                let size = if across { (h, w) } else { (w, h) };
                let raw_layer_candidates: Vec<CapacitorSpec<'_>> = subgroups
                    .keys()
                    .copied()
                    .filter(|&(cell, _)| {
                        rules_by_cell.get(cell).is_some_and(|layout| {
                            layout.plate == top.layer && layout.bottom == bottom.layer
                        })
                    })
                    .collect();
                let class_candidates: Vec<CapacitorSpec<'_>> = raw_layer_candidates
                    .iter()
                    .copied()
                    .filter(|&(cell, _)| {
                        matched_cells
                            .as_ref()
                            .is_none_or(|allowed| allowed.contains(cell))
                    })
                    .collect();
                let chosen = if class_candidates.is_empty() {
                    return Err(no_match(top, size));
                } else if raw_layer_candidates.len() == 1 {
                    // Single drawable subgroup on `(path, a, b, top.layer,
                    // bottom.layer)` whose class already matched any
                    // distinguishing marker signature: keep single-subgroup
                    // dimension tolerance for `matching`'s `unit devices` and
                    // `dummies` checks.
                    class_candidates[0]
                } else {
                    // Multiple drawable subgroups share `(top.layer,
                    // bottom.layer)` on these local nets, so exact
                    // `(width, length)` matching applies. Any distinguishing
                    // markers across layouts sharing `top.layer` were already
                    // enforced in `plates_with_classes_in_flat_with_paths`, so
                    // all surviving `class_candidates` share the same marker
                    // signature and multiple same-size survivors cannot be
                    // told apart by markers.
                    let candidates: Vec<CapacitorSpec<'_>> = class_candidates
                        .into_iter()
                        .filter(|&(_, spec_size)| spec_size == size)
                        .collect();
                    match candidates.as_slice() {
                        [] => return Err(no_match(top, size)),
                        [only] => *only,
                        many => {
                            let cells: Vec<&str> = many.iter().map(|&(cell, _)| cell).collect();
                            return Err(Refused::Raised(Raised::Electromigration(format!(
                                "the capacitor top plate at {} ({} x {} nm) of {a} \
                                 over bottom plate of {b}{} can't be told apart \
                                 among {}",
                                top.rect,
                                size.0,
                                size.1,
                                within(path),
                                cells.join(", ")
                            ))));
                        }
                    }
                };
                by_spec
                    .entry(chosen)
                    .or_default()
                    .push((top.clone(), bottom.clone()));
            }
            let describe_spec = subgroups.len() > 1;
            for (spec, members) in &subgroups {
                if !rules_by_cell.contains_key(spec.0) {
                    continue;
                }
                let matched = by_spec.get(spec).map_or(&[][..], Vec::as_slice);
                self.emit_capacitor_group(
                    path,
                    a,
                    b,
                    describe_spec.then_some(*spec),
                    matched,
                    members,
                )?;
            }
        }
        Ok(())
    }

    fn emit_capacitor_group(
        &mut self,
        path: &str,
        a: &str,
        b: &str,
        spec: Option<CapacitorSpec<'_>>,
        pairs: &[(Face, Face)],
        named: &[(&String, &PdkCapacitor)],
    ) -> Result<(), Refused> {
        let names: Vec<&String> = named.iter().map(|(n, _)| *n).collect();
        self.drawn.extend(names.iter().map(|n| (*n).clone()));
        let expected: i128 = named.iter().map(|(_, c)| i128::from(c.multiplier)).sum();
        if pairs.len() as i128 != expected {
            let listed: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
            let of_spec = match spec {
                Some((cell, (w, l))) => format!(" of {cell} ({w} x {l} nm)"),
                None => String::new(),
            };
            return Err(Refused::Raised(Raised::Electromigration(format!(
                "the cell has {} capacitor top plates{of_spec} of {a} over bottom plates of \
                 {b}{}, where the module's capacitors on them ({}) have {expected}",
                pairs.len(),
                within(path),
                if listed.is_empty() {
                    "none".to_string()
                } else {
                    listed.join(", ")
                }
            ))));
        }
        let whole = summed(pairs.iter().map(|(top, _)| area(&top.rect)))?;
        for name in &names {
            for (top, bottom) in pairs {
                let part = Amount::Int(area(&top.rect)?);
                self.inlets
                    .push(make_inlet(name, "a", top.key, part, Amount::Int(whole)));
                self.inlets
                    .push(make_inlet(name, "b", bottom.key, part, Amount::Int(whole)));
                self.entries.extend([top.rect, top.rect]);
            }
        }
        Ok(())
    }

    fn add_diode_inlets(
        &mut self,
        diodes: &BTreeMap<String, Of<'_, PdkDiode>>,
        module_by_path: &HashMap<&str, &Module>,
    ) -> Result<(), Refused> {
        let shapes = self.read.shapes;
        let paths = self.read.paths;
        let local_nets = self.read.local_nets;
        // By path, sorted, as the Python sorted them.
        for (path, placed_diodes) in diodes {
            let path_indices = self
                .shapes_by_path
                .get(path.as_str())
                .map_or(&[][..], Vec::as_slice);
            let mut drawings = diode_diffusions(
                shapes,
                local_nets,
                paths,
                path_indices,
                self.read.rules,
                &self.taps,
                path,
                self.read.junctions,
            );
            for d in &mut drawings {
                let tap_path = paths[d.tap].as_str();
                let anc = nearest_common_ancestor(path, tap_path);
                let tap_net_in_anc = if tap_path == path {
                    Some(local_nets[d.tap].to_string())
                } else if anc.is_empty() {
                    None
                } else {
                    net_in_ancestor(tap_path, &local_nets[d.tap], anc, module_by_path)
                };
                let mut used_anc = false;
                let matches_tap_in_anc = |local_well_net: &str, used_anc: &mut bool| -> bool {
                    if tap_path == path {
                        *used_anc = true;
                        local_well_net == &*local_nets[d.tap]
                    } else if let Some(ref tap_anc) = tap_net_in_anc
                        && let Some(dev_anc) =
                            net_in_ancestor(path, local_well_net, anc, module_by_path)
                    {
                        *used_anc = true;
                        dev_anc == *tap_anc
                    } else {
                        self.net_of(path, local_well_net) == d.top_tap
                    }
                };
                let tap_net_label = |used_anc: bool| -> String {
                    if tap_path == path {
                        local_nets[d.tap].to_string()
                    } else {
                        match &tap_net_in_anc {
                            Some(net) if used_anc => format!("{anc}/{net}"),
                            _ => d.top_tap.clone(),
                        }
                    }
                };
                if !d.well_local_nets.is_empty() {
                    let conflicting: Vec<&str> = d
                        .well_local_nets
                        .iter()
                        .map(String::as_str)
                        .filter(|w_net| !matches_tap_in_anc(w_net, &mut used_anc))
                        .collect();
                    if !conflicting.is_empty() {
                        let tap_net = tap_net_label(used_anc);
                        return Err(Refused::Raised(Raised::Electromigration(format!(
                            "the diode diffusion at {} on {} has nwell label {} conflicting with \
                             its tap on {}{}",
                            shapes[d.diffusion].rect,
                            d.local_inner,
                            conflicting.join(", "),
                            tap_net,
                            within(path),
                        ))));
                    }
                    if d.local_tap.is_none() {
                        if d.well_local_nets.len() == 1 {
                            d.local_tap = d.well_local_nets.iter().next().cloned();
                        } else {
                            let labels: Vec<&str> =
                                d.well_local_nets.iter().map(String::as_str).collect();
                            let tap_net = tap_net_label(used_anc);
                            return Err(Refused::Raised(Raised::Electromigration(format!(
                                "the diode diffusion at {} on {} whose tap is on {}{} has \
                                 ambiguous nwell labels {}",
                                shapes[d.diffusion].rect,
                                d.local_inner,
                                tap_net,
                                within(path),
                                labels.join(", "),
                            ))));
                        }
                    }
                } else if d.local_tap.is_none() {
                    let (w, h) = shapes[d.diffusion].rect.spans();
                    let mut drawn_size = [w, h];
                    drawn_size.sort();
                    let mut matching_outer_ends: BTreeSet<&str> = BTreeSet::new();
                    for (_, device) in placed_diodes {
                        let (junction, inner, _) = sides(self.read.junctions, device);
                        if junction.is_none() || device.cell != d.cell {
                            continue;
                        }
                        let (inner_end, outer_end) = if inner == "a" {
                            (&device.a, &device.c)
                        } else {
                            (&device.c, &device.a)
                        };
                        if *inner_end != d.local_inner {
                            continue;
                        }
                        let mut size = [i128::from(device.width_nm), i128::from(device.length_nm)];
                        size.sort();
                        if size != drawn_size {
                            continue;
                        }
                        if matches_tap_in_anc(outer_end, &mut used_anc) {
                            matching_outer_ends.insert(outer_end.as_str());
                        }
                    }
                    if matching_outer_ends.len() == 1 {
                        d.local_tap = matching_outer_ends.into_iter().next().map(str::to_string);
                    } else if matching_outer_ends.len() > 1 {
                        let nets: Vec<&str> = matching_outer_ends.into_iter().collect();
                        let tap_net = tap_net_label(used_anc);
                        return Err(Refused::Raised(Raised::Electromigration(format!(
                            "the diode diffusion at {} on {} whose tap is on {}{} can't be told \
                             apart among child well/substrate nets {}",
                            shapes[d.diffusion].rect,
                            d.local_inner,
                            tap_net,
                            within(path),
                            nets.join(", ")
                        ))));
                    }
                }
            }
            for (name, device) in placed_diodes {
                let (junction, inner, outer) = sides(self.read.junctions, device);
                let (inner_end, outer_end) = if inner == "a" {
                    (&device.a, &device.c)
                } else {
                    (&device.c, &device.a)
                };
                let mut size = [i128::from(device.width_nm), i128::from(device.length_nm)];
                size.sort();
                let diffusions: Vec<(usize, usize)> = (drawings.iter())
                    .filter(|d| {
                        let (w, h) = shapes[d.diffusion].rect.spans();
                        let mut drawn_size = [w, h];
                        drawn_size.sort();
                        d.cell == device.cell
                            && d.local_inner == *inner_end
                            && d.local_tap.as_deref() == Some(outer_end.as_str())
                            && drawn_size == size
                    })
                    .map(|d| (d.diffusion, d.tap))
                    .collect();
                if junction.is_none() || diffusions.is_empty() {
                    continue;
                }
                self.drawn.push(name.clone());
                let whole = summed(diffusions.iter().map(|(k, _)| area(&shapes[*k].rect)))?;
                for (k, tap) in diffusions {
                    let part = area(&shapes[k].rect)?;
                    self.inlets.push(make_inlet(
                        name,
                        inner,
                        self.region(k)?,
                        Amount::Int(part),
                        Amount::Int(whole),
                    ));
                    self.entries.push(shapes[k].rect);
                    self.inlets.push(make_inlet(
                        name,
                        outer,
                        self.region(tap)?,
                        Amount::Int(part),
                        Amount::Int(whole),
                    ));
                    self.entries.push(shapes[k].rect);
                }
            }
        }
        Ok(())
    }

    fn finish(
        mut self,
        kinds: Ordered<String, Option<&'static str>>,
        passives: Ordered<String, String>,
    ) -> Inlets {
        self.drawn.sort();
        self.drawn.dedup();
        self.held.sort_unstable();
        self.held.dedup();
        Inlets {
            inlets: self.inlets,
            kinds: kinds.iter().map(|(k, v)| (k.clone(), *v)).collect(),
            passives: passives
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            drawn: self.drawn,
            faces: self.faces,
            entries: self.entries,
            held: self.held,
        }
    }
}

/// As [`inlets_of`], reading the circuit's modules from `modules`, a map by
/// name holding the last module of each name in `read.package`.
pub fn inlets_of_with_modules(
    read: &Read<'_>,
    modules: &HashMap<&str, &Module>,
    poly: bool,
    held_heads: bool,
) -> Result<Inlets, Refused> {
    let mut collector = Collector::new(read, poly, held_heads);
    let PlacedModules {
        placed,
        kinds,
        modules_by_path,
    } = placed_modules(read.walk, modules);
    collector.add_mosfet_inlets(&placed)?;
    let passives = collect_passives(&placed, read.ends);
    // The Python first read the shapes' names as text here.
    if read.unread.is_some() {
        return Err(Refused::Unread);
    }
    collector.add_resistor_inlets(&passives.resistors)?;
    collector.add_capacitor_inlets(&passives.capacitors)?;
    collector.add_diode_inlets(&passives.diodes, &modules_by_path)?;
    Ok(collector.finish(kinds, passives.passives))
}

fn distinct_candidate_indices(pairs: &[(usize, ResistorSpec<'_>)]) -> Vec<usize> {
    let mut indices: Vec<usize> = pairs.iter().map(|&(idx, _)| idx).collect();
    indices.sort_unstable();
    indices.dedup();
    indices
}

fn strip_candidates_detail(candidates: &[StripCandidate<'_>], indices: &[usize]) -> String {
    let Some(&first) = indices.first() else {
        return String::new();
    };
    let first_cand = &candidates[first];
    if indices.iter().all(|&idx| {
        candidates[idx].strip.size == first_cand.strip.size
            && candidates[idx].nets == first_cand.nets
    }) {
        format!(
            " ({} x {} nm) between {}",
            first_cand.strip.size.0,
            first_cand.strip.size.1,
            first_cand.nets.join(" and ")
        )
    } else {
        String::new()
    }
}

/// `_strips`: each resistor strip of `shapes`, matched within its own placed
/// cell using each shape's local net (`local_nets`), with the flat indices of
/// a head at each end (lower first), its body, and its `(width_nm, length_nm)`
/// along/across current flow. Raises ElectromigrationError for a body that is
/// no strip.
#[cfg(test)]
fn strips(
    shapes: &[Shape],
    local_nets: &[Name],
    paths: &[String],
    rules: &LayoutRules,
) -> Result<Vec<Strip>, Raised> {
    let by_path = group_shapes_by_path(paths);
    Ok(
        strip_candidates_by_path(shapes, local_nets, &by_path, rules)?
            .into_iter()
            .map(|cands| cands[0].strip)
            .collect(),
    )
}

/// Evaluates each distinct `(body_layer, head_layer)` resistor layout pair
/// separately per placed cell so an unrelated shape on another head layer
/// sharing the same body layer cannot mask or hijack a valid strip. Each body
/// flat index that yields at least one valid candidate across its registered
/// head layers succeeds (returning its candidate list); a body yielding zero
/// valid candidates reports its failure.
fn strip_candidates_by_path<'a>(
    shapes: &[Shape],
    local_nets: &[Name],
    by_path: &BTreeMap<&str, Vec<usize>>,
    rules: &'a LayoutRules,
) -> Result<Vec<Vec<StripCandidate<'a>>>, Raised> {
    // Keep the last layout definition per cell, then group distinct head
    // layers per body layer.
    let mut last_by_cell: BTreeMap<&str, &ResistorLayout> = BTreeMap::new();
    for r in &rules.resistors {
        last_by_cell.insert(r.cell.as_str(), r);
    }
    let mut head_layers_by_body: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for layout in last_by_cell.values() {
        head_layers_by_body
            .entry(layout.body.as_str())
            .or_default()
            .insert(layout.head.as_str());
    }
    let mut found: Vec<Vec<StripCandidate<'a>>> = Vec::new();
    let mut problems: Vec<(usize, String)> = Vec::new();
    for indices in by_path.values() {
        if !indices.iter().any(|&k| {
            head_layers_by_body.contains_key(&*shapes[k].layer) && local_nets[k].is_empty()
        }) {
            continue;
        }
        let view: Vec<passive_shapes::Shape<'_>> = (indices.iter())
            .map(|&k| passive_shapes::Shape {
                layer: &shapes[k].layer,
                rect: shapes[k].rect,
                net: &local_nets[k],
            })
            .collect();
        for (&body_layer, head_layers) in &head_layers_by_body {
            if !indices
                .iter()
                .any(|&k| &*shapes[k].layer == body_layer && local_nets[k].is_empty())
            {
                continue;
            }
            let mut candidates_for_body: BTreeMap<usize, Vec<StripCandidate<'a>>> = BTreeMap::new();
            let mut problems_for_body: BTreeMap<usize, Vec<(&'a str, String)>> = BTreeMap::new();
            for &head_layer in head_layers {
                let (cell_found, cell_problems) =
                    passive_shapes::strips(&view, &[(body_layer, head_layer)]);
                for strip in cell_found {
                    let (a, b) = (indices[strip.start[0]], indices[strip.end[0]]);
                    let body = indices[strip.body];
                    let (w, h) = shapes[body].rect.spans();
                    let size = match strip.direction {
                        passive_shapes::Direction::X => (h, w),
                        passive_shapes::Direction::Y => (w, h),
                    };
                    let first = a.min(b);
                    let second = a.max(b);
                    let mut nets = vec![
                        local_nets[first].to_string(),
                        local_nets[second].to_string(),
                    ];
                    nets.sort();
                    nets.dedup();
                    candidates_for_body
                        .entry(body)
                        .or_default()
                        .push(StripCandidate {
                            strip: Strip {
                                first,
                                second,
                                body,
                                size,
                            },
                            head_layer,
                            nets,
                        });
                }
                for (k, problem) in cell_problems {
                    problems_for_body
                        .entry(indices[k])
                        .or_default()
                        .push((head_layer, problem));
                }
            }
            for &body in indices {
                if &*shapes[body].layer != body_layer || !local_nets[body].is_empty() {
                    continue;
                }
                if let Some(cands) = candidates_for_body.remove(&body) {
                    found.push(cands);
                } else if let Some(body_problems) = problems_for_body.remove(&body) {
                    let message = if head_layers.len() == 1 {
                        body_problems.into_iter().next().expect("one problem").1
                    } else {
                        body_problems
                            .into_iter()
                            .map(|(head, problem)| format!("{head}: {problem}"))
                            .collect::<Vec<_>>()
                            .join("; ")
                    };
                    problems.push((body, message));
                }
            }
        }
    }
    if let Some((k, problem)) = problems
        .iter()
        .min_by(|(ka, _), (kb, _)| (&*shapes[*ka].layer, *ka).cmp(&(&*shapes[*kb].layer, *kb)))
    {
        return Err(Raised::Electromigration(format!(
            "the resistor body at {}: {problem}",
            shapes[*k].rect
        )));
    }
    Ok(found)
}

/// Each MIM capacitor's top plate over its selected bottom plate, matched
/// within its own placed cell using `local_nets`, keeping the flat `Face` keys
/// used by both inlet assignment and network construction (`check::cell_of`).
///
/// When multiple capacitor layouts in `rules` share a top-plate layer and have
/// distinguishing layout markers, every top plate must match one layout's
/// distinguishing marker signature, identifying its matching capacitor
/// class(es) and restricting it to those classes' bottom layer(s) even when
/// only one candidate bottom layer overlaps it (and refusing missing or
/// conflicting markers), avoiding spurious missing-layer errors, misattributed
/// bottom plates, misattributed classes, and duplicate face keys.
pub fn plates_in_flat(
    shapes: &[Shape],
    local_nets: &[Name],
    paths: &[String],
    rules: &LayoutRules,
) -> Result<Vec<(Face, Face)>, Raised> {
    let by_path = group_shapes_by_path(paths);
    plates_in_flat_with_paths(shapes, local_nets, &by_path, rules)
}

fn plates_in_flat_with_paths(
    shapes: &[Shape],
    local_nets: &[Name],
    by_path: &BTreeMap<&str, Vec<usize>>,
    rules: &LayoutRules,
) -> Result<Vec<(Face, Face)>, Raised> {
    Ok(
        plates_with_classes_in_flat_with_paths(shapes, local_nets, by_path, rules)?
            .into_iter()
            .map(|p| (p.top, p.bottom))
            .collect(),
    )
}

fn plates_with_classes_in_flat_with_paths<'a>(
    shapes: &[Shape],
    local_nets: &[Name],
    by_path: &BTreeMap<&str, Vec<usize>>,
    rules: &'a LayoutRules,
) -> Result<Vec<SelectedPlate<'a>>, Raised> {
    // Keep the last layout definition per cell, then group by plate layer.
    let mut last_by_cell: BTreeMap<&'a str, &'a CapacitorLayout> = BTreeMap::new();
    for c in &rules.capacitors {
        last_by_cell.insert(c.cell.as_str(), c);
    }
    let mut by_plate_layer: BTreeMap<&'a str, Vec<&'a CapacitorLayout>> = BTreeMap::new();
    for layout in last_by_cell.values() {
        by_plate_layer
            .entry(layout.plate.as_str())
            .or_default()
            .push(*layout);
    }
    struct PlateLayerInfo<'a> {
        bottom_layers: BTreeSet<&'a str>,
        competing_all: Vec<(&'a CapacitorLayout, BTreeSet<&'a str>)>,
        diff_all: BTreeSet<&'a str>,
    }
    let plate_info: BTreeMap<&'a str, PlateLayerInfo<'a>> = by_plate_layer
        .into_iter()
        .map(|(plate_layer, layouts)| {
            let bottom_layers: BTreeSet<&'a str> =
                layouts.iter().map(|c| c.bottom.as_str()).collect();
            let (competing_all, diff_all) = if layouts.len() > 1 {
                let competing: Vec<(&'a CapacitorLayout, BTreeSet<&'a str>)> =
                    layouts.iter().map(|&c| (c, capacitor_markers(c))).collect();
                let diff = distinguishing_markers(&competing);
                (competing, diff)
            } else {
                (Vec::new(), BTreeSet::new())
            };
            (
                plate_layer,
                PlateLayerInfo {
                    bottom_layers,
                    competing_all,
                    diff_all,
                },
            )
        })
        .collect();
    let all_bottom_layers: HashSet<&'a str> =
        last_by_cell.values().map(|c| c.bottom.as_str()).collect();
    let mut found = Vec::new();
    let mut problems: Vec<(usize, String)> = Vec::new();
    for indices in by_path.values() {
        if !indices
            .iter()
            .any(|&k| plate_info.contains_key(&*shapes[k].layer) && !local_nets[k].is_empty())
        {
            continue;
        }
        let mut bottoms_in_path: HashMap<&str, Vec<usize>> = HashMap::new();
        for &k in indices {
            if all_bottom_layers.contains(&*shapes[k].layer) && !local_nets[k].is_empty() {
                bottoms_in_path
                    .entry(&*shapes[k].layer)
                    .or_default()
                    .push(k);
            }
        }
        let mut marker_index: Option<HashMap<&str, Vec<Rect>>> = None;
        for (&plate_layer, info) in &plate_info {
            for &k in indices {
                if &*shapes[k].layer != plate_layer || local_nets[k].is_empty() {
                    continue;
                }
                let rect = shapes[k].rect;
                let matched_layouts: Option<Vec<&'a CapacitorLayout>> = if info.diff_all.is_empty()
                {
                    None
                } else {
                    let by_layer = marker_index.get_or_insert_with(|| {
                        let all_markers: BTreeSet<&str> = last_by_cell
                            .values()
                            .flat_map(|c| capacitor_markers(c))
                            .collect();
                        marker_rects_by_layer(shapes, local_nets, indices, &all_markers)
                    });
                    let present = present_markers(&info.diff_all, by_layer, &rect);
                    let matched: Vec<&'a CapacitorLayout> = info
                        .competing_all
                        .iter()
                        .filter(|(_, markers)| markers_match(markers, &info.diff_all, &present))
                        .map(|(layout, _)| *layout)
                        .collect();
                    if !matched.is_empty() {
                        Some(matched)
                    } else if !present.is_empty() {
                        let names: Vec<&str> = present.into_iter().collect();
                        let purpose = if info.bottom_layers.len() > 1 {
                            "for its bottom plate"
                        } else {
                            "for its capacitor class"
                        };
                        problems.push((
                            k,
                            format!("under conflicting markers ({}) {purpose}", names.join(", ")),
                        ));
                        continue;
                    } else {
                        let names: Vec<&str> = info.diff_all.iter().copied().collect();
                        let purpose = if info.bottom_layers.len() > 1 {
                            "for its bottom plate"
                        } else {
                            "for its capacitor class"
                        };
                        problems.push((
                            k,
                            format!(
                                "under no distinguishing marker ({}) {purpose}",
                                names.join(", ")
                            ),
                        ));
                        continue;
                    }
                };
                let candidate_bottoms: BTreeSet<&'a str> = match &matched_layouts {
                    Some(matched) => matched.iter().map(|c| c.bottom.as_str()).collect(),
                    None => info.bottom_layers.clone(),
                };
                let mut present: Vec<(&'a str, Vec<usize>)> = Vec::new();
                for &bottom_layer in &candidate_bottoms {
                    let under: Vec<usize> = bottoms_in_path
                        .get(bottom_layer)
                        .map_or(&[][..], Vec::as_slice)
                        .iter()
                        .copied()
                        .filter(|&b| shapes[b].rect.overlaps(&rect))
                        .collect();
                    if !under.is_empty() {
                        present.push((bottom_layer, under));
                    }
                }
                let selected: (&'a str, &[usize]) = match present.as_slice() {
                    [] => {
                        let wanted = candidate_bottoms
                            .iter()
                            .copied()
                            .collect::<Vec<_>>()
                            .join(" or ");
                        problems.push((
                            k,
                            format!("over no {wanted} of a net, its bottom plate, not one"),
                        ));
                        continue;
                    }
                    [(bottom_layer, under)] => (*bottom_layer, under.as_slice()),
                    many => {
                        let names: Vec<&str> = many.iter().map(|(l, _)| *l).collect();
                        problems.push((
                            k,
                            format!(
                                "over {} of a net, its bottom plate, not one",
                                names.join(" and ")
                            ),
                        ));
                        continue;
                    }
                };
                let (bottom_layer, under) = selected;
                let nets: BTreeSet<&str> = under.iter().map(|&b| &*local_nets[b]).collect();
                if nets.len() > 1 {
                    let names: Vec<&str> = nets.into_iter().collect();
                    problems.push((
                        k,
                        format!(
                            "over {} {bottom_layer} of a net, its bottom plate, not one",
                            names.join(" and ")
                        ),
                    ));
                    continue;
                }
                let matched_cells: Option<BTreeSet<&'a str>> = matched_layouts.map(|matched| {
                    matched
                        .into_iter()
                        .filter(|c| c.bottom.as_str() == bottom_layer)
                        .map(|c| c.cell.as_str())
                        .collect()
                });
                let bottom_idx = under[0];
                let (top, bottom) = (&shapes[k], &shapes[bottom_idx]);
                found.push(SelectedPlate {
                    top: Face {
                        key: k as i64,
                        plate: k,
                        layer: top.layer.to_string(),
                        rect: top.rect,
                    },
                    bottom: Face {
                        key: (shapes.len() + k) as i64,
                        plate: bottom_idx,
                        layer: bottom.layer.to_string(),
                        rect: top.rect,
                    },
                    matched_cells,
                });
            }
        }
    }
    if let Some((k, problem)) = problems
        .iter()
        .min_by(|(ka, _), (kb, _)| (&*shapes[*ka].layer, *ka).cmp(&(&*shapes[*kb].layer, *kb)))
    {
        let shape = &shapes[*k];
        return Err(Raised::Electromigration(format!(
            "the capacitor's top plate of {} at {} is {problem}",
            shape.net, shape.rect
        )));
    }
    Ok(found)
}

/// shapes.py's `plates`: each MIM capacitor's top plate's face and its
/// bottom plate's. Raises ElectromigrationError for a top plate over no
/// bottom plate, or over bottom plates of two nets.
pub fn plates(shapes: &[Shape], rules: &LayoutRules) -> Result<Vec<(Face, Face)>, Raised> {
    let local_nets: Vec<Name> = shapes.iter().map(|s| s.net.clone()).collect();
    let paths: Vec<String> = vec![String::new(); shapes.len()];
    plates_in_flat(shapes, &local_nets, &paths, rules)
}

/// `_sides`: a diode's class's junction, None for a cell of no class, and
/// its terminals: its diffusion's, then the substrate's or the well's.
fn sides(
    junctions: &[(String, i32)],
    device: &circuit_rust_proto::ledare::PdkDiode,
) -> (Option<i32>, &'static str, &'static str) {
    let junction = (junctions.iter())
        .find(|(cell, _)| *cell == device.cell)
        .map(|(_, junction)| *junction);
    if junction == Some(Junction::N_IN_SUBSTRATE.to_i32()) {
        (junction, "c", "a")
    } else {
        (junction, "a", "c")
    }
}

/// A diode's diffusion in its own cell paired with its nearest well/substrate
/// tap: `local_tap` holds the tap's local net when the tap lives in the same
/// cell `path`, or `None` until validated/resolved against any labeled
/// containing `nwell` in `path` (`well_local_nets`) or against the module's
/// diodes on the tap's net in their nearest shared ancestor (or `top_tap`).
struct DiodeDiffusion {
    diffusion: usize,
    tap: usize,
    cell: String,
    local_inner: String,
    local_tap: Option<String>,
    well_local_nets: BTreeSet<String>,
    top_tap: String,
}

/// `_diode_diffusions`: each diode's diffusion that the cell at `path`
/// draws, with the tap nearest it that ties its well or the substrate.
#[allow(clippy::too_many_arguments)]
fn diode_diffusions(
    shapes: &[Shape],
    local_nets: &[Name],
    paths: &[String],
    path_indices: &[usize],
    rules: &LayoutRules,
    taps: &HashMap<&str, Vec<usize>>,
    path: &str,
    classes: &[(String, i32)],
) -> Vec<DiodeDiffusion> {
    // The rules by cell, the last of a cell, sorted by cell.
    let mut by_cell: BTreeMap<&str, &pdk_rust_proto::ledare::DiodeLayout> = BTreeMap::new();
    for d in &rules.diodes {
        by_cell.insert(d.cell.as_str(), d);
    }
    let mut junctions: HashMap<&str, i32> = HashMap::new();
    for (cell, junction) in classes {
        junctions.insert(cell.as_str(), *junction);
    }
    let own: Vec<&Shape> = (path_indices.iter())
        .filter(|&&k| local_nets[k].is_empty())
        .map(|&k| &shapes[k])
        .collect();
    let own_labeled_wells: Vec<usize> = (path_indices.iter())
        .copied()
        .filter(|&w| &*shapes[w].layer == "nwell" && !local_nets[w].is_empty())
        .collect();
    let wells: Vec<Rect> = (shapes.iter())
        .filter(|s| &*s.layer == "nwell")
        .map(|s| s.rect)
        .collect();
    let mut every: Vec<usize> = taps.values().flatten().copied().collect();
    every.sort_unstable();
    let mut found = Vec::new();
    for &k in path_indices {
        let shape = &shapes[k];
        if &*shape.layer != "diff" || local_nets[k].is_empty() {
            continue;
        }
        let rect = shape.rect;
        for (cell, layout) in &by_cell {
            let markers: Vec<&str> = layout.markers.iter().map(|m| m.layer.as_str()).collect();
            let marked = own
                .iter()
                .any(|s| markers.contains(&&*s.layer) && s.rect.overlaps(&rect));
            let implanted = own
                .iter()
                .any(|s| *s.layer == *layout.implant && s.rect.contains(&rect));
            if !marked || !implanted {
                continue;
            }
            let around: Vec<Rect> = wells
                .iter()
                .copied()
                .filter(|w| w.contains(&rect))
                .collect();
            let in_well = junctions.get(cell).copied() == Some(Junction::P_IN_NWELL.to_i32());
            if in_well != !around.is_empty() {
                continue;
            }
            let ties: Vec<usize> = if in_well {
                (every.iter().copied())
                    .filter(|&t| around.iter().any(|w| shapes[t].rect.overlaps(w)))
                    .collect()
            } else {
                (every.iter().copied())
                    .filter(|&t| !wells.iter().any(|w| shapes[t].rect.overlaps(w)))
                    .collect()
            };
            if let Some(tap) = nearest_tap(&rect, &ties, shapes) {
                let well_local_nets: BTreeSet<String> = if in_well {
                    own_labeled_wells
                        .iter()
                        .copied()
                        .filter(|&w| shapes[w].rect.contains(&rect))
                        .map(|w| local_nets[w].to_string())
                        .collect()
                } else {
                    BTreeSet::new()
                };
                let local_tap = (paths[tap] == path).then(|| local_nets[tap].to_string());
                found.push(DiodeDiffusion {
                    diffusion: k,
                    tap,
                    cell: (*cell).to_string(),
                    local_inner: local_nets[k].to_string(),
                    local_tap,
                    well_local_nets,
                    top_tap: shapes[tap].net.to_string(),
                });
            }
        }
    }
    found
}

#[cfg(test)]
#[path = "entering_tests.rs"]
mod tests;
