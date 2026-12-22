// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of a layout's passives and matched devices' cuts read of the
//! cells (proposals/done/layout_in_rust.md, step 15g4): the matched cuts, of the
//! matched transistors' fingers and resistors' strips, their cuts' enclosures
//! held to the PDK's figures, the judgements that the package's deck compares
//! and the cells' statements that keep their least enclosures (the crate
//! `matched_cuts`, as the Python, matched_cuts.py, did until step 15j); and the
//! routing over resistors, of the resistors' strips that the passives' units
//! find (passive_units.py's `placed` and `units`, the crate
//! `resistor_routing`). Each reads as its module did, in its order, and refuses
//! as it refused. Every cell's record of its strips and plates is also held to
//! its drawing once per cell, whatever reads it (`recorded_units_of`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;

use cell_tree::Tree;
use circuit_rust_proto::ledare::{Module, Netlist, Package, PdkResistor, device, module};
use geometry::Rect;
use passive_shapes::{distinguishing_markers, resistor_body_markers};
use passive_units::{Kind, in_words};
use pdk_rust_proto::ledare::{LayoutRules, MatchedCuts, ResistorLayout};
use placed_passives::{Placement, Walk};
use report_rust_proto::ledare::{
    FindingPart, LayerRect, MatchedCutJudgement, MatchedCutPart, ResistorRoutingPart,
    SignoffFinding, StatedMatchedCuts, finding_part,
};
use signoff_items::natural;
use signoff_rust_proto::ledare::RoutingOverResistors;

use super::{Cells, Failure, Reading, holders, proto_rect};

#[cfg(test)]
#[path = "matched_tests.rs"]
mod tests;

/// The conductor that a matched device's straps over its contacts reach,
/// as the cuts' climb stops below it (the Python's `STRAPS_TOP`).
const STRAPS_TOP: &str = "m1";

/// The conductors under the metals whose shapes the routing over resistors
/// holds a strip to (the routing over resistors' Python's `UNDER_METALS`).
const UNDER_METALS: [&str; 3] = ["diff", "tap", "poly"];

/// A cut of a matched device (the Python's `Cut`): the device as an
/// item names it, the cut's layer and place, its net as the cell names it,
/// and every matched device whose metal it serves, `device` the first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchedCut {
    pub device: String,
    pub layer: String,
    pub rect: Rect,
    pub net: String,
    pub owners: Vec<String>,
    pub external_fallback: bool,
}

/// Matched resistors of a class that the PDK's layout draws whose strip
/// the check doesn't find in their cell, or a cell whose record of its
/// strips falls short (the Python's StripError): the top's name and every
/// problem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StripError {
    pub cell: String,
    pub problems: Vec<String>,
}

impl fmt::Display for StripError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: its matched resistors' strips aren't found:\n  {}",
            self.cell,
            self.problems.join("\n  ")
        )
    }
}

/// Cached matched cuts alongside direct-instance holder maps for matched
/// devices and cut shapes.
pub(crate) struct MatchedCache {
    pub(crate) cuts: Vec<MatchedCut>,
    /// Maps top-frame device item (e.g. `"X1/M1"`) to `(holder_inst_idx, local_device)`.
    pub(crate) device_holders: HashMap<String, (Option<usize>, String)>,
    /// Maps `(cut_layer, cut_rect)` to the single direct instance that drew
    /// that cut shape, or `None` if parent-owned or ambiguous.
    pub(crate) cut_holders: HashMap<(String, Rect), Option<usize>>,
}

/// A statement of a cell that its matched devices' cuts keep their layers'
/// own least enclosures (the Python's `Declined`): its cell's path,
/// its devices as items name them, and its reason.
struct Declined {
    path: String,
    devices: Vec<String>,
    why: String,
}

/// A [`Declined`] statement with direct-instance provenance resolved from its
/// cell walk serial.
struct DeclinedWithHolder {
    statement: Declined,
    top_instance: Option<usize>,
    local_path: String,
    local_devices: Vec<String>,
}

/// `items`, sorted by the natural order of `key` of each, stable.
fn sorted_by_natural<T>(items: Vec<T>, key: impl Fn(&T) -> String) -> Vec<T> {
    let mut keyed: Vec<(Vec<signoff_items::NamePart>, T)> = items
        .into_iter()
        .map(|item| (natural(&key(&item)), item))
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    keyed.into_iter().map(|(_, item)| item).collect()
}

/// The modules of `package` by name, the last of a name, as a dict holds
/// them.
fn modules(package: &Package) -> HashMap<&str, &Module> {
    package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect()
}

fn netlist_of(module: &Module) -> Option<&Netlist> {
    match &module.body {
        Some(module::Body::Netlist(netlist)) => Some(netlist),
        _ => None,
    }
}

/// A device of the cell at `path` as an item names it, as the tap distance
/// names it (`items.device`).
fn item_of(path: &str, device: &str) -> String {
    let instances: Vec<&str> = if path.is_empty() {
        Vec::new()
    } else {
        path.split('/').collect()
    };
    signoff_items::device(&instances, device)
}

impl Reading<'_> {
    /// The cell's shapes, flat, by layer, each with its net as the cell
    /// names it, "" for none (the Python's `_flat`).
    fn matched_layers(&self) -> matched_cuts::Layers {
        let mut by_layer: HashMap<String, Vec<(Rect, String)>> = HashMap::new();
        for shape in &self.shapes.flat {
            let message = shape.message(self.tree);
            let net = if message.net.is_empty() {
                String::new()
            } else {
                self.nets.net(&shape.path, &message.net)
            };
            by_layer
                .entry(message.layer.clone())
                .or_default()
                .push((shape.rect, net));
        }
        matched_cuts::Layers { by_layer }
    }

    /// As [`Reading::matched_layers`], returning parallel direct-instance
    /// holder indices per layer.
    fn matched_layers_with_holders(
        &self,
        holders: &holders::TopInstances,
    ) -> (matched_cuts::Layers, HashMap<String, Vec<Option<usize>>>) {
        let mut by_layer: HashMap<String, Vec<(Rect, String)>> = HashMap::new();
        let mut by_holder: HashMap<String, Vec<Option<usize>>> = HashMap::new();
        for shape in &self.shapes.flat {
            let message = shape.message(self.tree);
            let net = if message.net.is_empty() {
                String::new()
            } else {
                self.nets.net(&shape.path, &message.net)
            };
            by_layer
                .entry(message.layer.clone())
                .or_default()
                .push((shape.rect, net));
            by_holder
                .entry(message.layer.clone())
                .or_default()
                .push(holders.holder_of(self.tree, shape.serial));
        }
        (matched_cuts::Layers { by_layer }, by_holder)
    }
}

/// A matched resistor's heads: its item, its heads' `(layer, rect, net)`, and
/// its direct holder + local device name in that holder's frame.
type Heads = (String, Vec<(String, Rect, String)>, Option<usize>, String);

/// A cut, a conductor that the answer names for its layer, the figure and
/// the value, in nm.
#[cfg(test)]
type Measured = (MatchedCut, String, i64, i64);

/// As `Measured`, plus the single direct instance holding the cut and every
/// enclosing conductor shape contributing to its enclosure, if any.
type MeasuredWithHolder = (MatchedCut, String, i64, i64, Option<usize>);

/// An item's worst so far: the ratio, the value, the figure, the conductor,
/// the cut, and the measurement's enclosure holder.
type Worst = (f64, i64, i64, String, MatchedCut, Option<usize>);

/// The unordered pair of a resistor's two end nets, canonicalized.
fn either_way<'a>(a: &'a str, b: &'a str) -> (&'a str, &'a str) {
    if a <= b { (a, b) } else { (b, a) }
}

/// `names` joined with commas and a final "and".
fn join_names(names: &[String]) -> String {
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((only, _)) => only.clone(),
        None => String::new(),
    }
}

/// The strips of a placed cell's resistors by its record of the strips and
/// plates that it draws, `passives` (`Walk::passives`), as the passives'
/// units read it (`passive_units::record`): `resistors` of its module of
/// `netlist`, those whose class the PDK's layout draws, each with its strip
/// query, and the cell's strips on each pair of their layers, as
/// `matched_cuts::drawn_strips` lists them. The record names a strip's
/// resistor alone; the strip is still held to it (`misfit`). Gives each
/// resistor's heads, by their places among the cell's shapes, of its strips
/// in the order of their bodies, each head once; and every problem, in
/// words, after the cell's `place`: an entry that names no resistor or
/// capacitor of the module, or a rectangle twice; a strip that the record
/// doesn't name, or names a resistor that it isn't of; a resistor's entry
/// that no strip takes; and a resistor, a dummy or one unmatched too, with
/// other than its multiplier of strips. Capacitors' entries are read, not
/// held to plates.
fn recorded_heads(
    place: &str,
    passives: &[(Rect, String)],
    netlist: &Netlist,
    (resistors, queries): (
        &[(&str, &PdkResistor, &ResistorLayout)],
        &[matched_cuts::StripQuery],
    ),
    (on, drawn): (&[matched_cuts::StripLayers], &[Vec<matched_cuts::Strip>]),
) -> (Vec<Vec<usize>>, Vec<String>) {
    let (mut record, wrong) = passive_units::record(passives, &netlist.devices);
    let mut problems: Vec<String> = wrong
        .into_iter()
        .map(|said| format!("{place}{said}"))
        .collect();
    let index: HashMap<&str, usize> = (resistors.iter().enumerate())
        .map(|(k, &(name, ..))| (name, k))
        .collect();
    let mut heads: Vec<Vec<usize>> = vec![Vec::new(); resistors.len()];
    let mut seen: Vec<HashSet<usize>> = vec![HashSet::new(); resistors.len()];
    let mut counts: HashMap<&str, i64> = HashMap::new();
    for (layers, strips) in on.iter().zip(drawn) {
        for strip in strips {
            let taken = record.take(Kind::Resistor, strip.body).and_then(|owner| {
                let Some(&k) = index.get(owner) else {
                    return Err(format!(
                        " is recorded as {owner}'s, a resistor whose class the PDK's layout \
                         rules don't draw"
                    ));
                };
                misfit(owner, resistors[k].1, &queries[k], layers, strip).map(|()| k)
            });
            match taken {
                Ok(k) => {
                    *counts.entry(resistors[k].0).or_default() += 1;
                    heads[k].extend(strip.heads.iter().filter(|&&h| seen[k].insert(h)));
                }
                Err(said) => {
                    problems.push(format!("{place}: resistor body at {}{said}", strip.body))
                }
            }
        }
    }
    problems
        .extend((record.untaken(Kind::Resistor).into_iter()).map(|said| format!("{place}{said}")));
    let multipliers: Vec<(&str, i32)> = (resistors.iter())
        .map(|&(name, device, _)| (name, device.multiplier))
        .collect();
    problems.extend(
        passive_units::miscounted(&counts, multipliers.iter(), &HashMap::new())
            .into_iter()
            .map(|said| format!("{place}{said}")),
    );
    (heads, problems)
}

/// What keeps `strip`, found on `layers`, from being a strip of `owner`, the
/// resistor `device` whose strip its cell records it as, of `query`, in
/// words to follow its place: a body that overlaps another; other layers
/// than its class's; other nets at its ends than its device's, either way
/// round; another size than its device's; or, where the module's classes on
/// its layers differ in their markers over a body, other markers than its
/// class's.
fn misfit(
    owner: &str,
    device: &PdkResistor,
    query: &matched_cuts::StripQuery,
    layers: &matched_cuts::StripLayers,
    strip: &matched_cuts::Strip,
) -> Result<(), String> {
    if strip.overlapping {
        return Err(format!(
            " is recorded as {owner}'s but overlaps another {} body, so it can't be counted",
            layers.body
        ));
    }
    if (&query.body, &query.head) != (&layers.body, &layers.head) {
        return Err(format!(
            " is recorded as {owner}'s, of {}, which the PDK draws on {} and {}",
            device.cell, query.body, query.head
        ));
    }
    let ([a, b], [da, db]) = (&strip.nets, &query.nets);
    if either_way(a, b) != either_way(da, db) {
        return Err(format!(
            " ({}) is recorded as {owner}'s, which is {}",
            Kind::Resistor.span(a, b),
            Kind::Resistor.span(da, db)
        ));
    }
    if strip.size != query.size {
        let ((w, l), (dw, dl)) = (strip.size, query.size);
        return Err(format!(
            " is {w} x {l} nm, recorded as {owner}'s, of {dw} x {dl} nm"
        ));
    }
    let present: BTreeSet<&str> = strip.markers.iter().map(String::as_str).collect();
    if !query.marked(&present) {
        let (distinguishing, own) = query.class_markers();
        return Err(format!(
            " is recorded as {owner}'s, of {}, whose markers of {} would be {}, not {}",
            device.cell,
            in_words(&distinguishing),
            in_words(&own),
            in_words(&present)
        ));
    }
    Ok(())
}

/// A matched resistor of a placed cell as `resistor_heads` finds its heads:
/// the cell's path, the resistor's item, and its direct holder and its
/// device's name in that holder's frame.
struct HeldResistor<'a> {
    path: &'a str,
    item: String,
    holder: Option<usize>,
    local_device: String,
}

/// A matched resistor's strips as `resistor_heads` asks for them: refused
/// up front, in words, as is every problem of a cell's record of its
/// strips; of a cell whose record is empty, looked up by index in
/// `matched_cuts::strips`; or of a cell whose record has any entry, found,
/// by their heads' places among the cell's shapes (`recorded_heads`).
enum Asked<'a> {
    Refused(String),
    Query {
        held: HeldResistor<'a>,
        rule: &'a ResistorLayout,
        device: &'a PdkResistor,
        query: usize,
    },
    Found {
        held: HeldResistor<'a>,
        heads: Vec<usize>,
    },
}

/// Observable identity of a drawable resistor's strips inside its cell: its
/// `(body, head)` layers, unordered local end nets, `(width_nm, length_nm)`,
/// and `BODY`/`STRIP` marker layers.
type StripIdentity<'a> = (
    &'a str,
    &'a str,
    (&'a str, &'a str),
    (i64, i64),
    BTreeSet<&'a str>,
);

impl Cells {
    /// The layers that the matched cuts read of the cell: diffusion and
    /// poly, which a finger's and a resistor's cuts land on; each cut layer
    /// and the conductors that it joins, up which the climb goes; the
    /// resistors' bodies, heads and body/strip markers; and the conductors
    /// whose enclosures `hazard` holds, where given.
    fn matched_layers_read<'c>(&'c self, hazard: Option<&'c MatchedCuts>) -> HashSet<&'c str> {
        use pdk_rust_proto::ledare::matched_cuts::Answer;
        let rules = &self.tech.pdk().layout;
        let mut read: HashSet<&str> = HashSet::from(["diff", "poly", STRAPS_TOP]);
        for cut in &rules.cuts {
            read.insert(&cut.name);
            read.insert(&cut.above);
            read.extend(cut.below.iter().map(String::as_str));
        }
        for resistor in &rules.resistors {
            read.insert(&resistor.body);
            read.insert(&resistor.head);
            read.extend(resistor_body_markers(resistor));
        }
        if let Some(Answer::Limits(limits)) = hazard.and_then(|h| h.answer.as_ref()) {
            for rule in &limits.enclosures {
                read.insert(&rule.cut);
                read.insert(&rule.layer);
            }
        }
        read
    }

    fn matched_cache(&self) -> Result<&MatchedCache, Failure> {
        if let Some(found) = self.matched.get() {
            return found.as_ref().map_err(Clone::clone);
        }
        let found = self.find_matched_cuts();
        self.matched
            .get_or_init(|| found)
            .as_ref()
            .map_err(Clone::clone)
    }

    /// The cuts of the matched transistors and resistors (the Python's
    /// `cuts`), found when first asked, once, of the fingers here: each cut
    /// once, by the first of the matched devices that it serves in the
    /// order of their names, transistors first, with every one of them; a
    /// matched resistor whose strip isn't found the StripError. Every check
    /// that reads them reads these, as each of the Python's found them
    /// alike.
    pub fn matched_cuts(&self) -> Result<&[MatchedCut], Failure> {
        Ok(&self.matched_cache()?.cuts)
    }

    fn find_matched_cuts(&self) -> Result<MatchedCache, Failure> {
        let read = self.matched_layers_read(None);
        let reading = self.reading(Some(&read))?;
        let (layers, layer_holders) = reading.matched_layers_with_holders(&self.holders);
        let fingers = self.fingers()?;
        let package = self.package()?;
        let modules = modules(package);
        let matched: HashMap<&str, BTreeSet<&str>> = modules
            .iter()
            .filter(|(_, m)| netlist_of(m).is_some())
            .map(|(name, m)| (*name, circuit::intents::enclosed_as_matched(m)))
            .collect();
        let held: Vec<&fingers::Found> = fingers
            .iter()
            .filter(|f| {
                !f.dummy
                    && matched
                        .get(f.module.as_str())
                        .is_some_and(|devices| devices.contains(f.device.as_str()))
            })
            .collect();
        let held = sorted_by_natural(held, |f| item_of(&f.path, &f.device));
        let heads = self.resistor_heads(&reading, &modules, &matched)?;
        let mut device_holders: HashMap<String, (Option<usize>, String)> = HashMap::new();
        let mut channel_holders: Vec<Option<usize>> = Vec::with_capacity(held.len());
        for f in &held {
            let item = item_of(&f.path, &f.device);
            let (holder, local_dev) = match self.channel_holder(&f.path, &f.channel, &f.device) {
                Some((inst_idx, local)) => (Some(inst_idx), local),
                None => (None, item.clone()),
            };
            channel_holders.push(holder);
            device_holders
                .entry(item)
                .and_modify(|existing| {
                    if existing.0 != holder || existing.1 != local_dev {
                        existing.0 = None;
                    }
                })
                .or_insert((holder, local_dev));
        }
        for (item, _, holder, local_dev) in &heads {
            device_holders
                .entry(item.clone())
                .and_modify(|existing| {
                    if existing.0 != *holder || existing.1 != *local_dev {
                        existing.0 = None;
                    }
                })
                .or_insert((*holder, local_dev.clone()));
        }
        // Each cut layer's name, by its first definition's place, its last
        // definition's layers below, as the Python's dict held them.
        let rules = &self.tech.pdk().layout;
        let cut_layer_names: HashSet<&str> = rules.cuts.iter().map(|c| c.name.as_str()).collect();
        let mut cut_holders: HashMap<(String, Rect), Option<usize>> = HashMap::new();
        for shape in &reading.shapes.flat {
            let message = shape.message(&self.tree);
            if !cut_layer_names.contains(message.layer.as_str()) {
                continue;
            }
            let h = self.holders.holder_of(&self.tree, shape.serial);
            cut_holders
                .entry((message.layer.clone(), shape.rect))
                .and_modify(|existing| {
                    if *existing != h {
                        *existing = None;
                    }
                })
                .or_insert(h);
        }
        let mut below: Vec<(&str, &[String])> = Vec::new();
        let mut places: HashMap<&str, usize> = HashMap::new();
        for cut in &rules.cuts {
            match places.get(cut.name.as_str()) {
                Some(&at) => below[at].1 = &cut.below,
                None => {
                    places.insert(&cut.name, below.len());
                    below.push((&cut.name, &cut.below));
                }
            }
        }
        let cut_layers = below
            .iter()
            .map(|(name, layers)| {
                Ok(matched_cuts::CutLayer {
                    name: (*name).to_owned(),
                    below: layers.to_vec(),
                    above: self.tech.cut(name)?.above.clone(),
                })
            })
            .collect::<Result<Vec<_>, Failure>>()?;
        let conductors = self.tech.conductors();
        let Some(top) = conductors.iter().position(|c| *c == STRAPS_TOP) else {
            return Err(Failure::Unread(
                "tuple.index(x): x not in tuple".to_string(),
            ));
        };
        let straps: Vec<String> = conductors[..top].iter().map(|&c| c.to_owned()).collect();
        let mut items: Vec<String> = held.iter().map(|f| item_of(&f.path, &f.device)).collect();
        items.extend(heads.iter().map(|(item, ..)| item.clone()));
        let mut devices: Vec<String> = Vec::new();
        let mut place: HashMap<String, usize> = HashMap::new();
        for item in &items {
            if !place.contains_key(item) {
                place.insert(item.clone(), devices.len());
                devices.push(item.clone());
            }
        }
        let owners: Vec<usize> = items.iter().map(|item| place[item]).collect();
        let channels: Vec<Rect> = held.iter().map(|f| f.channel).collect();
        let lands: Vec<Vec<matched_cuts::Land>> =
            heads.iter().map(|(_, lands, ..)| lands.clone()).collect();
        let found = matched_cuts::cuts_with_holders(
            &channels,
            &lands,
            &owners,
            &layers,
            Some(&channel_holders),
            Some(&layer_holders),
            &cut_layers,
            &straps,
            STRAPS_TOP,
        );
        let cuts = found
            .into_iter()
            .map(|cut| MatchedCut {
                device: devices[cut.owners[0]].clone(),
                layer: cut.layer,
                rect: cut.rect,
                net: cut.net,
                owners: cut.owners.iter().map(|&o| devices[o].clone()).collect(),
                external_fallback: cut.external_fallback,
            })
            .collect();
        Ok(MatchedCache {
            cuts,
            device_holders,
            cut_holders,
        })
    }

    /// The heads of the matched resistors (the Python's
    /// `_resistor_heads`), each device by its item with its heads, their
    /// layer, place and net as the cell names them, in the order of the
    /// items; or a StripError naming every problem.
    ///
    /// Each placement of the walk of the placed cells (`placed_passives::Walk`)
    /// is read once by its path, the last of a path kept. A placed cell whose
    /// record of the strips and plates that it draws has any entry, a
    /// plate's alone too, gives each strip the resistor that its record
    /// names at its body, as `recorded_heads` holds them, its record moved to
    /// where the path's last placement stands (`Walk::at_path`), looked up
    /// for such a cell alone. A placed cell whose record is empty
    /// finds a matched resistor's strips of a class that the
    /// PDK's layout draws by its nets, size and distinguishing body/strip
    /// markers, refusing one whose strips cannot be told apart from a
    /// parallel resistor in its module, whose matching strips overlap
    /// another body rectangle on the same layer, or whose matching strips
    /// don't match its multiplier.
    fn resistor_heads(
        &self,
        reading: &Reading<'_>,
        modules: &HashMap<&str, &Module>,
        matched: &HashMap<&str, BTreeSet<&str>>,
    ) -> Result<Vec<Heads>, Failure> {
        let rules: HashMap<&str, &ResistorLayout> = self
            .tech
            .pdk()
            .layout
            .resistors
            .iter()
            .map(|r| (r.cell.as_str(), r))
            .collect();
        let layers: HashSet<&str> = rules
            .values()
            .flat_map(|r| {
                [r.body.as_str(), r.head.as_str()]
                    .into_iter()
                    .chain(resistor_body_markers(r))
            })
            .collect();
        // Each placed cell, by its path, in the order of its first, the
        // last of a path kept, as the Python's dict held them; also tracks
        // its walk serial (cleared if two colliding paths have different
        // level-1 holders).
        let walk = Walk::of(&self.tree);
        let mut placed: Vec<(&Placement, Option<u64>)> = Vec::new();
        let mut at_path: HashMap<&str, usize> = HashMap::new();
        for placement in walk.placements() {
            let serial = placement.serial;
            match at_path.get(&*placement.path) {
                Some(&k) => {
                    let kept = match placed[k].1 {
                        Some(prev)
                            if self.holders.holder_of(&self.tree, prev)
                                != self.holders.holder_of(&self.tree, serial) =>
                        {
                            None
                        }
                        _ => Some(serial),
                    };
                    placed[k] = (placement, kept);
                }
                None => {
                    at_path.insert(&placement.path, placed.len());
                    placed.push((placement, Some(serial)));
                }
            }
        }
        let mut shapes: HashMap<&str, Vec<(&str, Rect, &str)>> = HashMap::new();
        for shape in &reading.shapes.flat {
            let message = shape.message(&self.tree);
            if layers.contains(message.layer.as_str()) {
                shapes.entry(&shape.path).or_default().push((
                    &message.layer,
                    shape.rect,
                    &message.net,
                ));
            }
        }
        let drawn: Vec<Vec<matched_cuts::Land>> = placed
            .iter()
            .map(|(placement, _)| {
                shapes
                    .get(&*placement.path)
                    .map(|found| {
                        found
                            .iter()
                            .map(|(l, r, n)| ((*l).to_owned(), *r, (*n).to_owned()))
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .collect();
        let mut asked: Vec<Asked<'_>> = Vec::new();
        let mut queries: Vec<matched_cuts::StripQuery> = Vec::new();
        for (at, &(placement, serial)) in placed.iter().enumerate() {
            let path: &str = &placement.path;
            let Some(module) = modules.get(self.tree.name(placement.cell)) else {
                continue;
            };
            let Some(netlist) = netlist_of(module) else {
                continue;
            };
            let Some(held) = matched.get(module.name.as_str()) else {
                continue;
            };
            let all_resistors: Vec<(&str, &PdkResistor, &ResistorLayout)> = sorted_by_natural(
                netlist
                    .devices
                    .iter()
                    .filter_map(|d| match &d.kind {
                        Some(device::Kind::PdkResistor(r)) => rules
                            .get(r.cell.as_str())
                            .map(|&rule| (d.name.as_str(), &**r, rule)),
                        _ => None,
                    })
                    .collect(),
                |d| d.0.to_string(),
            );
            if !all_resistors
                .iter()
                .any(|(name, _, _)| held.contains(*name))
            {
                continue;
            }
            let mut markers_by_cell: HashMap<&str, BTreeSet<&str>> = HashMap::new();
            let mut classes_by_layers: HashMap<(&str, &str), BTreeMap<&str, BTreeSet<&str>>> =
                HashMap::new();
            for &(_, device, rule) in &all_resistors {
                let markers = markers_by_cell
                    .entry(device.cell.as_str())
                    .or_insert_with(|| resistor_body_markers(rule))
                    .clone();
                classes_by_layers
                    .entry((rule.body.as_str(), rule.head.as_str()))
                    .or_default()
                    .entry(device.cell.as_str())
                    .or_insert(markers);
            }
            // The marker layers that tell apart the module's classes drawn
            // on each pair of layers.
            let distinguishing_by_layers: HashMap<(&str, &str), BTreeSet<&str>> =
                (classes_by_layers.into_iter())
                    .map(|(layer_pair, classes)| {
                        let competing: Vec<(&str, BTreeSet<&str>)> = classes.into_iter().collect();
                        (layer_pair, distinguishing_markers(&competing))
                    })
                    .collect();
            let query_of = |device: &PdkResistor, rule: &ResistorLayout| {
                let own_markers = &markers_by_cell[device.cell.as_str()];
                matched_cuts::StripQuery {
                    cell: at,
                    body: rule.body.clone(),
                    head: rule.head.clone(),
                    nets: [device.a.clone(), device.b.clone()],
                    size: (i128::from(device.width_nm), i128::from(device.length_nm)),
                    markers: distinguishing_by_layers[&(rule.body.as_str(), rule.head.as_str())]
                        .iter()
                        .map(|&layer| (layer.to_owned(), own_markers.contains(layer)))
                        .collect(),
                }
            };
            let held_resistor = |name: &str| {
                let item = item_of(path, name);
                let (holder, local_device) = match serial
                    .and_then(|s| self.holders.holder_of(&self.tree, s).map(|h| (s, h)))
                {
                    Some((s, inst_idx)) => {
                        let rel = self.holders.relative_segments(&self.tree, inst_idx, s);
                        (Some(inst_idx), signoff_items::device(&rel, name))
                    }
                    None => (None, item.clone()),
                };
                HeldResistor {
                    path,
                    item,
                    holder,
                    local_device,
                }
            };
            if placement.recorded {
                let passives = owned(walk.passives(placement, &walk.at_path(placement)?)?);
                let device_queries: Vec<matched_cuts::StripQuery> = all_resistors
                    .iter()
                    .map(|&(_, device, rule)| query_of(device, rule))
                    .collect();
                let layer_pairs: BTreeSet<(&str, &str)> = all_resistors
                    .iter()
                    .map(|(_, _, rule)| (rule.body.as_str(), rule.head.as_str()))
                    .collect();
                let on: Vec<matched_cuts::StripLayers> = (layer_pairs.into_iter())
                    .map(|(body, head)| matched_cuts::StripLayers {
                        cell: at,
                        body: body.to_owned(),
                        head: head.to_owned(),
                        markers: distinguishing_by_layers[&(body, head)]
                            .iter()
                            .map(|&layer| layer.to_owned())
                            .collect(),
                    })
                    .collect();
                let strips = matched_cuts::drawn_strips(&drawn, &on);
                let (heads, problems) = recorded_heads(
                    &passive_units::place(path, self.tree.name(placement.cell)),
                    &passives,
                    netlist,
                    (&all_resistors, &device_queries),
                    (&on, &strips),
                );
                asked.extend(problems.into_iter().map(Asked::Refused));
                for (&(name, _, _), heads) in all_resistors.iter().zip(heads) {
                    if held.contains(name) {
                        asked.push(Asked::Found {
                            held: held_resistor(name),
                            heads,
                        });
                    }
                }
                continue;
            }
            let mut by_identity: HashMap<StripIdentity<'_>, Vec<(usize, &str)>> = HashMap::new();
            for (idx, &(name, device, rule)) in all_resistors.iter().enumerate() {
                let identity = (
                    rule.body.as_str(),
                    rule.head.as_str(),
                    either_way(device.a.as_str(), device.b.as_str()),
                    (device.width_nm, device.length_nm),
                    markers_by_cell[device.cell.as_str()].clone(),
                );
                by_identity.entry(identity).or_default().push((idx, name));
            }
            for (idx, &(name, device, rule)) in all_resistors.iter().enumerate() {
                if !held.contains(name) {
                    continue;
                }
                let identity = (
                    rule.body.as_str(),
                    rule.head.as_str(),
                    either_way(device.a.as_str(), device.b.as_str()),
                    (device.width_nm, device.length_nm),
                    markers_by_cell[device.cell.as_str()].clone(),
                );
                let peers: Vec<String> = by_identity[&identity]
                    .iter()
                    .filter(|&&(other_idx, _)| other_idx != idx)
                    .map(|&(_, other)| item_of(path, other))
                    .collect();
                if !peers.is_empty() {
                    let noun = if peers.len() == 1 {
                        "resistor"
                    } else {
                        "resistors"
                    };
                    asked.push(Asked::Refused(format!(
                        "{}: cannot tell {} strips of {} ({} x {} nm) on {} and {} apart from \
                         parallel {noun} {}",
                        item_of(path, name),
                        rule.body,
                        device.cell,
                        device.width_nm,
                        device.length_nm,
                        device.a,
                        device.b,
                        join_names(&peers),
                    )));
                    continue;
                }
                let query = queries.len();
                queries.push(query_of(device, rule));
                asked.push(Asked::Query {
                    held: held_resistor(name),
                    rule,
                    device,
                    query,
                });
            }
        }
        let found_strips = matched_cuts::strips(&drawn, &queries);
        // By item, in the order of its first, as the Python's dict kept
        // them, each item's place among them by its name.
        let mut found: Vec<Heads> = Vec::new();
        let mut places: HashMap<String, usize> = HashMap::new();
        let mut missing: Vec<String> = Vec::new();
        for entry in asked {
            let (held, heads) = match entry {
                Asked::Refused(said) => {
                    missing.push(said);
                    continue;
                }
                Asked::Found { held, heads } => (held, heads),
                Asked::Query {
                    held,
                    rule,
                    device,
                    query,
                } => {
                    let item = &held.item;
                    let matched_strips = &found_strips[query];
                    if matched_strips.overlapping > 0 {
                        missing.push(format!(
                            "{item}: overlapping {} bodies of {} ({} x {} nm) whose heads are on \
                             {} and {} can't be counted",
                            rule.body,
                            device.cell,
                            device.width_nm,
                            device.length_nm,
                            device.a,
                            device.b,
                        ));
                        continue;
                    }
                    if matched_strips.count == 0 {
                        missing.push(format!(
                            "{item}: no {} strip of {} whose heads are on {} and {}",
                            rule.body, device.cell, device.a, device.b
                        ));
                        continue;
                    }
                    if usize::try_from(device.multiplier).ok() != Some(matched_strips.count) {
                        let noun = if matched_strips.count == 1 {
                            "strip"
                        } else {
                            "strips"
                        };
                        missing.push(format!(
                            "{item}: {} {} {noun} of {} ({} x {} nm) whose heads are on {} \
                             and {}, where the device has {}",
                            matched_strips.count,
                            rule.body,
                            device.cell,
                            device.width_nm,
                            device.length_nm,
                            device.a,
                            device.b,
                            device.multiplier,
                        ));
                        continue;
                    }
                    (held, matched_strips.heads.clone())
                }
            };
            let own = shapes.get(held.path).map_or(&[][..], Vec::as_slice);
            let lands: Vec<(String, Rect, String)> = heads
                .iter()
                .map(|&k| {
                    (
                        own[k].0.to_string(),
                        own[k].1,
                        reading.nets.net(held.path, own[k].2),
                    )
                })
                .collect();
            match places.get(&held.item) {
                Some(&at) => {
                    found[at].1.extend(lands);
                    if found[at].2 != held.holder || found[at].3 != held.local_device {
                        found[at].2 = None;
                    }
                }
                None => {
                    places.insert(held.item.clone(), found.len());
                    found.push((held.item, lands, held.holder, held.local_device));
                }
            }
        }
        if !missing.is_empty() {
            return Err(Failure::Strips(StripError {
                cell: self.tree.name(0).to_string(),
                problems: missing,
            }));
        }
        Ok(sorted_by_natural(found, |(item, ..)| item.clone()))
    }

    /// The statements of the cells that their matched devices' cuts keep
    /// their layers' own least enclosures (the Python's `declined`), in
    /// the order of the cells and of their statements, each cell's matched
    /// transistors and resistors sorted by name, as the Python sorted them
    /// of every cell.
    fn declined(&self) -> Result<Vec<DeclinedWithHolder>, Failure> {
        let modules = modules(self.package()?);
        let mut found = Vec::new();
        for (serial, (path, at)) in self.tree.walk(0, "").enumerate() {
            let serial = serial as u64;
            let name = self.tree.name(at);
            let mut devices: Vec<&str> = Vec::new();
            if let Some(module) = modules.get(name)
                && let Some(netlist) = netlist_of(module)
            {
                let members = circuit::intents::matched_members(module);
                let named: Vec<&str> = netlist
                    .devices
                    .iter()
                    .filter(|d| {
                        let drawn = match &d.kind {
                            Some(device::Kind::Mosfet(_) | device::Kind::PdkResistor(_)) => true,
                            Some(
                                device::Kind::PdkCapacitor(_)
                                | device::Kind::PdkDiode(_)
                                | device::Kind::IdealResistor(_)
                                | device::Kind::IdealCapacitor(_)
                                | device::Kind::IdealInductor(_)
                                | device::Kind::VoltageSource(_)
                                | device::Kind::CurrentSource(_)
                                | device::Kind::Vcvs(_)
                                | device::Kind::Vccs(_)
                                | device::Kind::Switch(_),
                            )
                            | None => false,
                        };
                        drawn && members.contains(d.name.as_str())
                    })
                    .map(|d| d.name.as_str())
                    .collect();
                devices = sorted_by_natural(named, |d| d.to_string());
            }
            let top_instance = self.holders.holder_of(&self.tree, serial);
            let rel_segs: Vec<&str> = match top_instance {
                Some(inst_idx) => self.holders.relative_segments(&self.tree, inst_idx, serial),
                None => Vec::new(),
            };
            let local_path = rel_segs.join("/");
            for statement in &self.tree.geometry(at).no_matched_enclosures {
                let names: Vec<&str> = if statement.devices.is_empty() {
                    devices.clone()
                } else {
                    statement.devices.iter().map(String::as_str).collect()
                };
                let local_devices = if top_instance.is_some() {
                    names
                        .iter()
                        .map(|n| signoff_items::device(&rel_segs, n))
                        .collect()
                } else {
                    Vec::new()
                };
                found.push(DeclinedWithHolder {
                    statement: Declined {
                        path: path.to_string(),
                        devices: names.iter().map(|n| item_of(&path, n)).collect(),
                        why: statement.why.clone().unwrap_or_default(),
                    },
                    top_instance,
                    local_path: local_path.clone(),
                    local_devices,
                });
            }
        }
        Ok(found)
    }

    /// Each matched cut's enclosures by each conductor that the answer names
    /// for its layer (the Python's `_measured`): the cut, the
    /// conductor, the figure, the value in nm (up to `REACH_NM`, -1 where it
    /// doesn't cover the cut), and the single direct holder across the cut and
    /// all contributing enclosing shapes, if any.
    fn measured(&self, hazard: &MatchedCuts) -> Result<Vec<MeasuredWithHolder>, Failure> {
        use pdk_rust_proto::ledare::matched_cuts::Answer;
        let read = self.matched_layers_read(Some(hazard));
        let reading = self.reading(Some(&read))?;
        let (layers, layer_holders) = reading.matched_layers_with_holders(&self.holders);
        let cache = self.matched_cache()?;
        let held = cache.cuts.clone();
        let mut rules: HashMap<&str, Vec<(&str, i64)>> = HashMap::new();
        if let Some(Answer::Limits(limits)) = &hazard.answer {
            for rule in &limits.enclosures {
                rules
                    .entry(&rule.cut)
                    .or_default()
                    .push((&rule.layer, rule.enclosure_nm));
            }
        }
        let mut asked = matched_cuts::Enclosures::with_holders(layers, layer_holders);
        let mut found = Vec::new();
        for cut in held {
            let cut_holder = if cut.external_fallback {
                None
            } else {
                cache
                    .cut_holders
                    .get(&(cut.layer.clone(), cut.rect))
                    .copied()
                    .flatten()
            };
            for (layer, figure) in rules.get(cut.layer.as_str()).map_or(&[][..], Vec::as_slice) {
                let (value, enc_holder) = asked
                    .enclosure_with_holder(&cut.rect, &cut.net, layer, true, cut_holder)
                    .ok_or(Failure::Overflow)?;
                found.push((
                    cut.clone(),
                    layer.to_string(),
                    *figure,
                    value.min(matched_cuts::REACH_NM),
                    enc_holder,
                ));
            }
        }
        Ok(found)
    }

    /// Every matched cut's measured enclosure for the deck's comparison,
    /// under the guideline of the package's deck that holds its cut's layer
    /// and conductor, `guidelines`, the last of a pair (the Python's
    /// `judgements`).
    pub fn matched_judgements(
        &self,
        hazard: &MatchedCuts,
        guidelines: &[(String, String, String)],
    ) -> Result<Vec<MatchedCutJudgement>, Failure> {
        use pdk_rust_proto::ledare::matched_cuts::Answer;
        let read = self.matched_layers_read(Some(hazard));
        let reading = self.reading(Some(&read))?;
        let layers = reading.matched_layers();
        // The figures by the cut's layer and the conductor's, each pair at
        // its first's place with its last's figure.
        let mut limits: Vec<((&str, &str), i64)> = Vec::new();
        let mut places: HashMap<(&str, &str), usize> = HashMap::new();
        if let Some(Answer::Limits(rules)) = &hazard.answer {
            for e in &rules.enclosures {
                let key = (e.cut.as_str(), e.layer.as_str());
                match places.get(&key) {
                    Some(&at) => limits[at].1 = e.enclosure_nm,
                    None => {
                        places.insert(key, limits.len());
                        limits.push((key, e.enclosure_nm));
                    }
                }
            }
        }
        let named: HashMap<(&str, &str), &str> = guidelines
            .iter()
            .map(|(cut, layer, output)| ((cut.as_str(), layer.as_str()), output.as_str()))
            .collect();
        let held = self.matched_cuts()?;
        let mut asked = matched_cuts::Enclosures::new(layers);
        let mut judged = Vec::new();
        for cut in held {
            for ((cut_layer, conductor), required) in &limits {
                if cut.layer != *cut_layer {
                    continue;
                }
                let Some(output) = named.get(&(*cut_layer, *conductor)) else {
                    continue;
                };
                let value = asked
                    .enclosure(&cut.rect, &cut.net, conductor, false)
                    .ok_or(Failure::Overflow)?;
                judged.push(MatchedCutJudgement {
                    device: cut.device.clone(),
                    output: output.to_string(),
                    cut: buffa::MessageField::some(super::proto_rect(&cut.rect)),
                    enclosure_nm: value,
                    required_nm: *required,
                    ..Default::default()
                });
            }
        }
        Ok(judged)
    }

    /// The matched cuts' findings (the Python's `findings`): each
    /// matched device's cut layer whose cuts the conductors that the PDK
    /// names enclose by less than its figure on some side, worst first, or,
    /// where none does, the one that comes nearest; none where the PDK
    /// doesn't answer the hazard by its figures, nor of the devices whose
    /// cuts the cells state keep their least enclosures. Each is of the
    /// device that its item names (`devices`), the matched device that
    /// holds its worst cut, a device of the circuit, as no dummy's finger
    /// is matched, so that the sign-off view can show it.
    #[allow(clippy::too_many_arguments)]
    fn matched_cut_part(
        &self,
        device: &str,
        item: &str,
        cut: &MatchedCut,
        conductor: &str,
        figure: i64,
        value: i64,
        enc_holder: Option<usize>,
        device_holders: &HashMap<String, (Option<usize>, String)>,
    ) -> FindingPart {
        let candidate = enc_holder.and_then(|inst_idx| {
            let owners: &[String] = if cut.owners.is_empty() {
                std::slice::from_ref(&cut.device)
            } else {
                &cut.owners
            };
            if !owners.iter().all(|owner| {
                device_holders
                    .get(owner)
                    .is_some_and(|(h, _)| *h == Some(inst_idx))
            }) {
                return None;
            }
            let (dev_holder, local_dev) = device_holders.get(device)?;
            if *dev_holder != Some(inst_idx) {
                return None;
            }
            let inv = self.holders.inverse(&self.tree, inst_idx)?;
            let local_rect = inv.checked_rect(&cut.rect)?;
            Some((
                inst_idx,
                signoff_checks::item_keys::format_device_cut(local_dev, &cut.layer),
                local_rect,
            ))
        });
        match candidate {
            Some((inst_idx, local_item, local_rect)) => FindingPart {
                instance: self.holders.instance_name(&self.tree, inst_idx).to_owned(),
                local_item,
                transform: buffa::MessageField::some(
                    self.holders.proto_transform(&self.tree, inst_idx),
                ),
                detail: Some(finding_part::Detail::MatchedCut(Box::new(MatchedCutPart {
                    cut_layer: cut.layer.clone(),
                    conductor: conductor.to_owned(),
                    cut: buffa::MessageField::some(proto_rect(&local_rect)),
                    enclosure_nm: value,
                    required_nm: figure,
                    ..Default::default()
                }))),
                ..Default::default()
            },
            None => FindingPart {
                instance: String::new(),
                local_item: item.to_owned(),
                detail: Some(finding_part::Detail::MatchedCut(Box::new(MatchedCutPart {
                    cut_layer: cut.layer.clone(),
                    conductor: conductor.to_owned(),
                    cut: buffa::MessageField::some(proto_rect(&cut.rect)),
                    enclosure_nm: value,
                    required_nm: figure,
                    ..Default::default()
                }))),
                ..Default::default()
            },
        }
    }

    pub fn matched_findings(&self, hazard: &MatchedCuts) -> Result<Vec<SignoffFinding>, Failure> {
        use pdk_rust_proto::ledare::matched_cuts::Answer;
        if !matches!(hazard.answer, Some(Answer::Limits(_))) {
            return Ok(Vec::new());
        }
        let excluded: HashSet<String> = self
            .declined()?
            .into_iter()
            .flat_map(|d| d.statement.devices)
            .collect();
        let measured = self.measured(hazard)?;
        let device_holders = &self.matched_cache()?.device_holders;
        // By item, in the order of its first, with its device: the worst
        // ratio, the value, the figure, the conductor, the cut, and its
        // enclosure holder; each item's place among them by its name, as the
        // Python's dict kept them.
        let mut worst: Vec<(String, String, Worst)> = Vec::new();
        let mut places: HashMap<String, usize> = HashMap::new();
        let mut failing_parts: HashMap<String, Vec<FindingPart>> = HashMap::new();
        for (cut, layer, figure, value, enc_holder) in measured {
            if waived(&cut, &excluded) {
                continue;
            }
            let ratio = if value > 0 {
                python_format::true_divide(figure, value)
            } else {
                f64::INFINITY
            };
            let device = held_by(&cut, &excluded).to_string();
            let item = signoff_checks::item_keys::format_device_cut(&device, &cut.layer);
            if ratio > 1.0 {
                let part = self.matched_cut_part(
                    &device,
                    &item,
                    &cut,
                    &layer,
                    figure,
                    value,
                    enc_holder,
                    device_holders,
                );
                failing_parts.entry(item.clone()).or_default().push(part);
            }
            let entry = (ratio, value, figure, layer, cut, enc_holder);
            match places.get(&item) {
                None => {
                    places.insert(item.clone(), worst.len());
                    worst.push((item, device, entry));
                }
                Some(&at) => {
                    let before = &mut worst[at].2;
                    // The worst, the first from the bottom left among the
                    // equally bad.
                    let lower =
                        (entry.4.rect.y0, entry.4.rect.x0) < (before.4.rect.y0, before.4.rect.x0);
                    if ratio > before.0 || (ratio == before.0 && lower) {
                        *before = entry;
                    }
                }
            }
        }
        let mut keyed: Vec<(Vec<signoff_items::NamePart>, SignoffFinding)> = worst
            .into_iter()
            .map(
                |(item, device, (ratio, value, figure, layer, cut, enc_holder))| {
                    let parts = if ratio > 1.0 {
                        let mut list = failing_parts.remove(&item).unwrap_or_default();
                        list.sort_by(|a, b| matched_part_key(a).cmp(&matched_part_key(b)));
                        list
                    } else {
                        vec![self.matched_cut_part(
                            &device,
                            &item,
                            &cut,
                            &layer,
                            figure,
                            value,
                            enc_holder,
                            device_holders,
                        )]
                    };
                    let found = SignoffFinding {
                        devices: vec![device],
                        parts,
                        ..finding(item, ratio, value, figure, &layer, &cut, hazard)
                    };
                    (natural(&found.item), found)
                },
            )
            .collect();
        keyed.sort_by(|(ka, a), (kb, b)| {
            (-a.ratio)
                .partial_cmp(&-b.ratio)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| ka.cmp(kb))
        });
        let mut measured: Vec<SignoffFinding> = keyed.into_iter().map(|(_, f)| f).collect();
        let falling: Vec<SignoffFinding> =
            measured.iter().filter(|f| f.ratio > 1.0).cloned().collect();
        if falling.is_empty() {
            measured.truncate(1);
            Ok(measured)
        } else {
            Ok(falling)
        }
    }

    /// The block's stated answers (the Python's `stated`): each
    /// statement of its cells that their matched devices' cuts keep their
    /// layers' own least enclosures, with how many cuts it waives that fall
    /// short of the PDK's figure, each cut once.
    pub fn matched_stated(&self, hazard: &MatchedCuts) -> Result<Vec<StatedMatchedCuts>, Failure> {
        use pdk_rust_proto::ledare::matched_cuts::Answer;
        if !matches!(hazard.answer, Some(Answer::Limits(_))) {
            return Ok(Vec::new());
        }
        let statements = self.declined()?;
        if statements.is_empty() {
            return Ok(Vec::new());
        }
        let measured = self.measured(hazard)?;
        let device_holders = &self.matched_cache()?.device_holders;
        let waived_cuts = stated_counts_with_holders(&statements, &measured, device_holders);
        statements
            .into_iter()
            .zip(waived_cuts)
            .map(|(decl, (cuts, all_in_holder))| {
                let count = i32::try_from(cuts)
                    .map_err(|_| Failure::Unread(format!("Value out of range: {cuts}")))?;
                let (instance, local_path, local_devices) = match decl.top_instance {
                    Some(inst_idx) if all_in_holder => (
                        self.holders.instance_name(&self.tree, inst_idx).to_owned(),
                        decl.local_path,
                        decl.local_devices,
                    ),
                    _ => (String::new(), String::new(), Vec::new()),
                };
                Ok(StatedMatchedCuts {
                    path: decl.statement.path,
                    devices: decl.statement.devices,
                    cuts: count,
                    why: decl.statement.why,
                    instance,
                    local_path,
                    local_devices,
                    ..Default::default()
                })
            })
            .collect()
    }

    /// What the passives' units read of the cells (passive_units.py's
    /// `placed`): each cell placed but those drawn elsewhere, its path, its
    /// name, whether its placement turns it a quarter, the plates whose turn
    /// it records, each where it is in the top with its device, and its
    /// shapes, flat; of a cell whose module the circuit hasn't, no plates
    /// nor shapes; and the n-wells of them all, as `placed_of` reads them.
    fn placed(
        &self,
        reading: &Reading<'_>,
        modules: &HashMap<&str, &Module>,
    ) -> Result<(Vec<passive_units::Placed>, Vec<Rect>), Failure> {
        let wells: Vec<Rect> = reading
            .on("nwell")
            .iter()
            .map(|&k| reading.shape(k).rect)
            .collect();
        let mut by_path: HashMap<&str, Vec<passive_units::Shape>> = HashMap::new();
        for shape in &reading.shapes.flat {
            let message = shape.message(&self.tree);
            by_path
                .entry(&shape.path)
                .or_default()
                .push(passive_units::Shape {
                    layer: message.layer.clone(),
                    rect: shape.rect,
                    net: message.net.clone(),
                });
        }
        Ok((placed_of(&self.tree, &by_path, modules)?, wells))
    }

    /// Every cell's record of the strips and plates that it draws held to
    /// its drawing ([`recorded_units_of`]), whatever the block's groups and
    /// the PDK's answers: what the sign-off holds of each record, once per
    /// cell, so that a record that no check reads is still held.
    pub fn recorded_units(&self) -> Result<(), Failure> {
        let rules = self.rules_read.then(|| &*self.tech.pdk().layout);
        recorded_units_of(&self.tree, &modules(self.package()?), rules)
    }

    /// The routing over resistors' findings (the routing over resistors' Python's
    /// `findings`): each resistor of a class that the answer names over or
    /// under whose strips another net's conductor lies, worst first; none
    /// where the PDK doesn't answer the hazard by its classes; the passives'
    /// UnitError where the cell's strips aren't its resistors'. Each is of
    /// its resistor (`devices`), its item, a device of the circuit, so that
    /// the sign-off view can show it; of no net, as the nets that cross it
    /// are what its words say of it.
    pub fn resistor_routing(
        &self,
        hazard: &RoutingOverResistors,
    ) -> Result<Vec<SignoffFinding>, Failure> {
        use signoff_rust_proto::ledare::routing_over_resistors::Answer;
        let Some(Answer::Limits(limits)) = &hazard.answer else {
            return Ok(Vec::new());
        };
        let classes: HashSet<&str> = limits.classes.iter().map(String::as_str).collect();
        let package = self.package()?;
        let mut resistors: HashMap<(&str, &str), &PdkResistor> = HashMap::new();
        for module in &package.modules {
            let Some(netlist) = netlist_of(module) else {
                continue;
            };
            for d in &netlist.devices {
                if let Some(device::Kind::PdkResistor(r)) = &d.kind
                    && classes.contains(r.device_class.as_str())
                {
                    resistors.insert((&module.name, &d.name), r);
                }
            }
        }
        if resistors.is_empty() {
            return Ok(Vec::new());
        }
        // Every layer, as the passives' units read each cell's shapes whole.
        let reading = self.reading(None)?;
        let mut layers: Vec<String> = UNDER_METALS.iter().map(|l| l.to_string()).collect();
        layers.extend(self.tech.wires().into_iter().map(str::to_string));
        let held_layers: HashSet<&str> = layers.iter().map(String::as_str).collect();
        let mut conductors: Vec<resistor_routing::Conductor> = Vec::new();
        let mut conductor_holders: Vec<Option<usize>> = Vec::new();
        let mut body_serials: HashMap<&str, HashMap<Rect, Option<u64>>> = HashMap::new();
        for shape in &reading.shapes.flat {
            let message = shape.message(&self.tree);
            let h = self.holders.holder_of(&self.tree, shape.serial);
            if message.net.is_empty() {
                body_serials
                    .entry(&shape.path)
                    .or_default()
                    .entry(shape.rect)
                    .and_modify(|existing| {
                        if let Some(prev) = *existing
                            && self.holders.holder_of(&self.tree, prev) != h
                        {
                            *existing = None;
                        }
                    })
                    .or_insert(Some(shape.serial));
            } else if held_layers.contains(message.layer.as_str()) {
                conductors.push(resistor_routing::Conductor {
                    layer: message.layer.clone(),
                    rect: shape.rect,
                    net: reading.nets.net(&shape.path, &message.net),
                });
                conductor_holders.push(h);
            }
        }
        let modules: HashMap<&str, &Module> = package
            .modules
            .iter()
            .map(|m| (m.name.as_str(), m))
            .collect();
        let (placed, wells) = self.placed(&reading, &modules)?;
        let rules = self.rules_read.then(|| &*self.tech.pdk().layout);
        let units = passive_units::units_of_with_modules(
            self.tree.name(0),
            &placed,
            &wells,
            &modules,
            rules,
        )
        .map_err(units_refused)?;
        let mut strips = Vec::new();
        let mut strip_holders: Vec<(Option<usize>, String)> = Vec::new();
        for unit in units {
            let Some(resistor) = resistors.get(&(unit.module.as_str(), unit.device.as_str()))
            else {
                continue;
            };
            if unit.kind != passive_units::Kind::Resistor {
                continue;
            }
            let item = item_of(&unit.path, &unit.device);
            let (holder, local_item) = match body_serials
                .get(unit.path.as_str())
                .and_then(|m| m.get(&unit.body).copied().flatten())
                .and_then(|serial| {
                    self.holders
                        .holder_of(&self.tree, serial)
                        .map(|h| (serial, h))
                }) {
                Some((serial, inst_idx)) => {
                    let rel = self.holders.relative_segments(&self.tree, inst_idx, serial);
                    (Some(inst_idx), signoff_items::device(&rel, &unit.device))
                }
                None => (None, item.clone()),
            };
            let own: BTreeSet<String> = [&resistor.a, &resistor.b, &resistor.body]
                .into_iter()
                .map(|n| reading.nets.net(&unit.path, n))
                .collect();
            strips.push(resistor_routing::Strip {
                item,
                body: unit.body,
                own,
            });
            strip_holders.push((holder, local_item));
        }
        let found = resistor_routing::findings_with_parts(
            &strips,
            &strip_holders,
            &conductors,
            &conductor_holders,
            &layers,
        )
        .map_err(|_| Failure::Area)?;
        Ok(found
            .into_iter()
            .map(|(f, covered_strips)| {
                let mut parts: Vec<FindingPart> = covered_strips
                    .into_iter()
                    .map(|cs| {
                        let transformed = cs.holder.and_then(|inst_idx| {
                            let inv = self.holders.inverse(&self.tree, inst_idx)?;
                            let body = inv.checked_rect(&cs.body)?;
                            let crossings: Option<Vec<(String, Rect)>> = cs
                                .crossings
                                .iter()
                                .map(|(l, r)| Some((l.clone(), inv.checked_rect(r)?)))
                                .collect();
                            Some((inst_idx, body, crossings?))
                        });
                        let (inst, instance, local_item, body, mut crossings) = match transformed {
                            Some((inst_idx, body, crossings)) => (
                                Some(inst_idx),
                                self.holders.instance_name(&self.tree, inst_idx).to_owned(),
                                cs.local_item,
                                body,
                                crossings,
                            ),
                            None => (None, String::new(), f.item.clone(), cs.body, cs.crossings),
                        };
                        crossings.sort_by(|(la, ra), (lb, rb)| {
                            la.cmp(lb)
                                .then_with(|| holders::rect_key(ra).cmp(&holders::rect_key(rb)))
                        });
                        crossings.dedup();
                        FindingPart {
                            instance,
                            local_item,
                            transform: inst
                                .map(|inst_idx| self.holders.proto_transform(&self.tree, inst_idx))
                                .into(),
                            detail: Some(finding_part::Detail::ResistorRouting(Box::new(
                                ResistorRoutingPart {
                                    body: buffa::MessageField::some(proto_rect(&body)),
                                    crossings: crossings
                                        .into_iter()
                                        .map(|(layer, r)| LayerRect {
                                            layer,
                                            rect: buffa::MessageField::some(proto_rect(&r)),
                                            ..Default::default()
                                        })
                                        .collect(),
                                    covered_area_nm2: cs.covered_area_nm2.to_string(),
                                    body_area_nm2: cs.body_area_nm2.to_string(),
                                    ..Default::default()
                                },
                            ))),
                            ..Default::default()
                        }
                    })
                    .collect();
                parts.sort_by(|a, b| resistor_part_key(a).cmp(&resistor_part_key(b)));
                SignoffFinding {
                    hazard: resistor_routing::HAZARD.to_string(),
                    devices: vec![f.item.clone()],
                    item: f.item,
                    x_um: Some(f.x_um),
                    y_um: Some(f.y_um),
                    source: hazard.source.clone(),
                    guideline: hazard.guideline,
                    context: f.context,
                    parts,
                    ..Default::default()
                }
            })
            .collect())
    }
}

type MatchedPartKey<'a> = (&'a str, &'a str, &'a str, (i64, i64, i64, i64), i64, i64);

fn matched_part_key(p: &FindingPart) -> MatchedPartKey<'_> {
    match &p.detail {
        Some(finding_part::Detail::MatchedCut(mc)) => {
            let r = mc
                .cut
                .as_option()
                .map_or((0, 0, 0, 0), |r| (r.y0, r.x0, r.y1, r.x1));
            (
                &p.instance,
                &mc.cut_layer,
                &mc.conductor,
                r,
                mc.enclosure_nm,
                mc.required_nm,
            )
        }
        _ => (&p.instance, "", "", (0, 0, 0, 0), 0, 0),
    }
}

fn resistor_part_key(p: &FindingPart) -> (&str, &str, (i64, i64, i64, i64)) {
    match &p.detail {
        Some(finding_part::Detail::ResistorRouting(rr)) => {
            let r = rr
                .body
                .as_option()
                .map_or((0, 0, 0, 0), |r| (r.y0, r.x0, r.y1, r.x1));
            (&p.instance, &p.local_item, r)
        }
        _ => (&p.instance, &p.local_item, (0, 0, 0, 0)),
    }
}

/// How many cuts each of `statements` waives of `measured` that fall short
/// of their figures, each cut once (the Python's `stated`): those that
/// every matched device whose metal they serve declines, and that one of
/// its devices serves, so that a cut that two statements waive together
/// counts for both.
#[cfg(test)]
fn stated_counts(statements: &[Declined], measured: &[Measured]) -> Vec<usize> {
    let covered: Vec<HashSet<&str>> = statements
        .iter()
        .map(|s| s.devices.iter().map(String::as_str).collect())
        .collect();
    let excluded: HashSet<String> = statements
        .iter()
        .flat_map(|s| s.devices.iter().cloned())
        .collect();
    let mut waived_cuts: Vec<HashSet<(&str, Rect)>> = vec![HashSet::new(); statements.len()];
    for (cut, _, figure, value) in measured {
        if !waived(cut, &excluded) || value >= figure {
            continue;
        }
        let owners: HashSet<&str> = if cut.owners.is_empty() {
            HashSet::from([cut.device.as_str()])
        } else {
            cut.owners.iter().map(String::as_str).collect()
        };
        for (devices, cuts) in covered.iter().zip(&mut waived_cuts) {
            if owners.iter().any(|o| devices.contains(o)) {
                cuts.insert((cut.layer.as_str(), cut.rect));
            }
        }
    }
    waived_cuts.iter().map(HashSet::len).collect()
}

/// As `stated_counts`, also returning whether every waived cut measurement of
/// each statement (including its enclosing metal and participating owners)
/// stays wholly within that statement's direct `top_instance`.
fn stated_counts_with_holders(
    statements: &[DeclinedWithHolder],
    measured: &[MeasuredWithHolder],
    device_holders: &HashMap<String, (Option<usize>, String)>,
) -> Vec<(usize, bool)> {
    let covered: Vec<HashSet<&str>> = statements
        .iter()
        .map(|s| s.statement.devices.iter().map(String::as_str).collect())
        .collect();
    let excluded: HashSet<String> = statements
        .iter()
        .flat_map(|s| s.statement.devices.iter().cloned())
        .collect();
    let mut waived_cuts: Vec<HashSet<(&str, Rect)>> = vec![HashSet::new(); statements.len()];
    let mut all_in_holder: Vec<bool> = statements
        .iter()
        .map(|s| s.top_instance.is_some())
        .collect();
    for (cut, _, figure, value, enc_holder) in measured {
        if !waived(cut, &excluded) || value >= figure {
            continue;
        }
        let owners: HashSet<&str> = if cut.owners.is_empty() {
            HashSet::from([cut.device.as_str()])
        } else {
            cut.owners.iter().map(String::as_str).collect()
        };
        for (idx, devices) in covered.iter().enumerate() {
            if owners.iter().any(|o| devices.contains(o)) {
                waived_cuts[idx].insert((cut.layer.as_str(), cut.rect));
                let target = statements[idx].top_instance;
                let owners_match = owners
                    .iter()
                    .all(|o| device_holders.get(*o).and_then(|(h, _)| *h) == target);
                if *enc_holder != target || !owners_match {
                    all_in_holder[idx] = false;
                }
            }
        }
    }
    waived_cuts
        .iter()
        .zip(all_in_holder)
        .map(|(cuts, ok)| (cuts.len(), ok))
        .collect()
}

/// Whether the statements waive `cut`: where they decline every matched
/// device whose metal it serves (the Python's `_waived`).
fn waived(cut: &MatchedCut, excluded: &HashSet<String>) -> bool {
    if cut.owners.is_empty() {
        excluded.contains(&cut.device)
    } else {
        cut.owners.iter().all(|o| excluded.contains(o))
    }
}

/// The device that holds `cut`: the first of its owners that no statement
/// declines (the Python's `_held_by`).
fn held_by<'c>(cut: &'c MatchedCut, excluded: &HashSet<String>) -> &'c str {
    let owners: &[String] = if cut.owners.is_empty() {
        std::slice::from_ref(&cut.device)
    } else {
        &cut.owners
    };
    owners
        .iter()
        .find(|o| !excluded.contains(*o))
        .map_or(cut.device.as_str(), String::as_str)
}

/// The finding of `item`, a device's cut layer, whose least enclosure,
/// `value` nm by `layer` around `cut`, holds against `figure` nm
/// (the Python's `_finding`).
fn finding(
    item: String,
    ratio: f64,
    value: i64,
    figure: i64,
    layer: &str,
    cut: &MatchedCut,
    hazard: &MatchedCuts,
) -> SignoffFinding {
    let context = if value < 0 {
        format!("{layer} doesn't cover a {}", cut.layer)
    } else {
        format!(
            "{layer} reaches {} um past a {} on its narrowest side",
            python_format::format_g(python_format::true_divide(value, 1000)),
            cut.layer
        )
    };
    SignoffFinding {
        hazard: "matched_cuts".to_string(),
        item,
        x_um: Some(python_format::true_divide(cut.rect.cx(), 1000)),
        y_um: Some(python_format::true_divide(cut.rect.cy(), 1000)),
        value: python_format::true_divide(value.max(0), 1000),
        limit: python_format::true_divide(figure, 1000),
        ratio,
        unit: "um".to_string(),
        at_least: true,
        may_equal: true,
        source: hazard.source.clone(),
        guideline: hazard.guideline,
        context,
        ..Default::default()
    }
}

/// `records`, as a placement's moved records ([`Walk::passives`]), each
/// device by a name of its own.
fn owned(records: Vec<(Rect, &str)>) -> Vec<(Rect, String)> {
    (records.into_iter())
        .map(|(rect, device)| (rect, device.to_owned()))
        .collect()
}

/// Each placement of the walk of `tree`'s placed cells
/// (`placed_passives::Walk`), as the passives' units read them
/// (passive_units.py's `placed`): its path, its cell's name, whether its
/// placement turns it a quarter, the plates whose turn it records and the
/// strips and plates that it records drawing, each where it is in the top
/// with its device by its name in the cell's module, and its shapes, flat,
/// of `by_path`; of a cell whose module the circuit hasn't, no records nor
/// shapes. Each is moved to where its path's last placement stands
/// (`Walk::at_path`), as `Cell.placements` keys them, looked up for every
/// placement; a composition or a rectangle past 64 bits refused.
fn placed_of(
    tree: &Tree,
    by_path: &HashMap<&str, Vec<passive_units::Shape>>,
    modules: &HashMap<&str, &Module>,
) -> Result<Vec<passive_units::Placed>, Failure> {
    let walk = Walk::of(tree);
    let mut held = Vec::new();
    for placement in walk.placements() {
        let name = tree.name(placement.cell);
        let transform = walk.at_path(placement)?;
        let read = modules.contains_key(name);
        let (turned, passives, shapes) = if read {
            (
                owned(walk.turned(placement, &transform)?),
                owned(walk.passives(placement, &transform)?),
                by_path.get(&*placement.path).cloned().unwrap_or_default(),
            )
        } else {
            (Vec::new(), Vec::new(), Vec::new())
        };
        held.push(passive_units::Placed {
            path: placement.path.to_string(),
            name: name.to_owned(),
            quarter: transform.rotation % 180 != 0,
            turned,
            passives,
            shapes,
        });
    }
    Ok(held)
}

/// Why the passives' units weren't found, as a failure of the cells: their
/// problems, or the layout rules, whose bytes don't read back.
fn units_refused(refused: passive_units::Refused) -> Failure {
    match refused {
        passive_units::Refused::Units(error) => Failure::Units(error),
        passive_units::Refused::Rules => Failure::Unread(
            "rules's bytes don't decode and encode back to themselves, as protobuf's \
             serializer writes them"
                .to_string(),
        ),
    }
}

/// Each cell of `tree` that records the strips and plates that it draws
/// (`Geometry.passives`) held to its drawing, once, by itself, in its own
/// frame, as the passives' units hold a placed cell's record wherever it
/// stands: each entry to a unit of its device, each unit to an entry, its
/// turned plates to the record, and each device to its multiplier, of its
/// own shapes and its module, of `modules` by name, by the PDK's layout
/// `rules` (refused, where they aren't read, at the first such cell of a
/// module of the circuit's). A cell that records none isn't read: its
/// record is optional, and its passives are read by their nets where a
/// check measures them. The error names each cell by its name, and its
/// rectangles in its own frame.
pub fn recorded_units_of(
    tree: &Tree,
    modules: &HashMap<&str, &Module>,
    rules: Option<&LayoutRules>,
) -> Result<(), Failure> {
    let recorded: Vec<passive_units::Placed> = (0..tree.cells().len())
        .filter(|&at| !tree.geometry(at).passives.is_empty())
        .map(|at| {
            let geometry = tree.geometry(at);
            let rects = &tree.cells()[at].rects;
            passive_units::Placed {
                path: String::new(),
                name: tree.name(at).to_owned(),
                quarter: false,
                turned: (geometry.turned.iter())
                    .flat_map(|t| {
                        (t.plates.iter()).map(|p| (cell_tree::rect(Some(p)), t.device.clone()))
                    })
                    .collect(),
                passives: (geometry.passives.iter())
                    .map(|u| (cell_tree::rect(u.rect.as_option()), u.device.clone()))
                    .collect(),
                shapes: (geometry.shapes.iter().zip(rects))
                    .map(|(s, &rect)| passive_units::Shape {
                        layer: s.layer.clone(),
                        rect,
                        net: s.net.clone(),
                    })
                    .collect(),
            }
        })
        .collect();
    if recorded.is_empty() {
        return Ok(());
    }
    passive_units::units_of_with_modules(tree.name(0), &recorded, &[], modules, rules)
        .map(drop)
        .map_err(units_refused)
}

/// The passives' units of `tree`'s top cell, the layout of `package`'s top
/// module, by the PDK's layout `rules`, as passive_units.py's `units` gave
/// them to the matching check: every shape's, flat, by its path, and the
/// n-wells, in their order; units that aren't the circuit's refused, in
/// the top's name (`Failure::Units`).
pub fn passive_units_of(
    tree: &Tree,
    package: &Package,
    rules: &LayoutRules,
) -> Result<Vec<passive_units::Unit>, Failure> {
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    passive_units_with_modules(tree, &modules, rules)
}

/// As [`passive_units_of`], reading the circuit's modules from `modules`, a
/// map by name holding the last module of each name in the package.
pub fn passive_units_with_modules(
    tree: &Tree,
    modules: &HashMap<&str, &Module>,
    rules: &LayoutRules,
) -> Result<Vec<passive_units::Unit>, Failure> {
    let mut paths: Vec<(std::rc::Rc<str>, passive_units::Shape)> = Vec::new();
    let mut wells = Vec::new();
    for shape in tree.flat(0) {
        let shape = shape?;
        let message = shape.message(tree);
        if message.layer == "nwell" {
            wells.push(shape.rect);
        }
        paths.push((
            shape.path.clone(),
            passive_units::Shape {
                layer: message.layer.clone(),
                rect: shape.rect,
                net: message.net.clone(),
            },
        ));
    }
    let mut by_path: HashMap<&str, Vec<passive_units::Shape>> = HashMap::new();
    for (path, shape) in &paths {
        by_path.entry(path).or_default().push(shape.clone());
    }
    let placed = placed_of(tree, &by_path, modules)?;
    passive_units::units_with_modules(tree.name(0), &placed, &wells, modules, rules)
        .map_err(Failure::Units)
}
