// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A parent's evaluation of the rules of a verified placement's groups that
//! its surroundings can change, scoped to what reaches them
//! (proposals/done/hierarchical_matching.md, step 4, "Evaluating triggered
//! rules"; decisions/signoff.md, "A parent measures a rule of a placed
//! block's group again only where its surroundings reach it, ...").
//!
//! For each verified direct placement `H`, the facts of the trigger table
//! about the shapes and nets outside it (`matching_surroundings`) decide
//! which of its groups' rules are measured again (`reuse::Reach`). The
//! metal rules are decided again for each group by the shapes over its own
//! array, so that a wire over one group of a block leaves the others'
//! inherited. A rule that nothing reaches is the block's own measurement
//! as it stands.
//!
//! A rule measured again along a group's frame `D` reads `D`'s cell by
//! itself (`local::devices`, once per cell however often placed), moved
//! where the parent places it (frame.rs's `placed`), and of the parent only
//! what the rule reads: the conductors that meet `D`'s box; the devices of
//! the placements whose own device shapes meet it, each cell's own read by
//! itself without the cells that it places; and every n-well, for the
//! wells' outlines and connected parts, built once for the report and lent
//! to every frame that reads them. That is what `frame::framed` keeps
//! of a reading of the whole parent, so the rule is measured as the
//! reference measures it. A transistor group's rules of its diffusion's
//! runs and contacts are measured on the parent read whole where active
//! shapes reach it (report.rs).
//!
//! Where a cell can't be read by itself, a cell around a frame failing its
//! recognition or a frame's place past 64 bits, the report reads the parent
//! whole as the reference does, and reports the reference's error.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use buffa::Message;
use cell_rust_proto::ledare::{Cell as CellMessage, cell as cell_body};
use cell_tree::{Flat, Nets, Tree};
use circuit_rust_proto::ledare::Module;
use geometry::Rect;
use matching_cell::frame::{self, Frame};
use matching_cell::local;
use matching_measures::{Devices, METALS, MIM, Measured, Shape, UNDER_METALS};
use matching_rules::in_words;
use matching_surroundings::Surroundings;
use matching_surroundings::bounds::PlacedCell;
use pdk_rust_proto::ledare::LayoutRules;

use crate::reuse::{self, Reach};
use crate::{Fault, Group, MeasuredRule, baselines, drawing, key_error, placement, subtree};

/// The same contact positions, whose transistor groups make joined ports
/// reopen their block's active rules.
const SAME_CONTACTS: &str = matching_measures::SAME_CONTACTS;

/// A checked group below a verified direct placement, as the plan reads it.
pub(crate) struct Placed<'g> {
    /// Its place among the report's groups.
    pub index: usize,
    /// The place of the instance that holds it among the top's.
    pub instance: usize,
    /// Its path in the report's cell.
    pub path: &'g str,
    /// Its frame's path in the report's cell (`GroupResult.frame`).
    pub frame: String,
    pub members: &'g [String],
    pub devices: Devices,
    /// The rules that the report gives it.
    pub rules: Vec<&'static str>,
    /// Its block's own measurement of it.
    pub alone: &'g baselines::Group,
}

/// What a frame's reading reads of the parent beside the frame's own
/// devices.
#[derive(Clone, Copy, Debug, Default)]
struct Needs {
    conductors: bool,
    devices: bool,
    wells: bool,
}

/// What lies over a group's array, of the shapes outside its placement: the
/// metal layers, of `METALS` in its order; whether any conductor lies over
/// or under it; and the metal layers that its same metal reads over it.
struct Array {
    layers: Vec<&'static str>,
    under: bool,
    read: Vec<&'static str>,
}

/// Which rules of each verified placement's groups the report measures
/// again, and the readings along their frames that it measures them on.
pub(crate) struct Plan<'t> {
    /// The rules measured again of each group, by its place among the
    /// report's groups, in the group's order.
    pub reopened: HashMap<usize, Vec<&'static str>>,
    pub readings: Readings<'t>,
}

/// The cells read by themselves for the frames that a report measures
/// along, and the readings along each frame made of them, each once.
pub(crate) struct Readings<'t> {
    tree: &'t Tree,
    modules: &'t HashMap<&'t str, &'t Module>,
    /// The PDK's layout rules by which the fingers and the passives' units
    /// are recognised.
    layout: &'t LayoutRules,
    /// Whether the passives' units are, of a circuit that has a passive.
    passives: bool,
    surroundings: Surroundings<'t>,
    /// The parent's nets, made with the first reading.
    nets: Option<Nets>,
    /// Every n-well of the parent's, their outline and connected parts,
    /// made with the first reading that reads them.
    wells: Option<local::Wells>,
    /// Each frame's cell's devices and those of the cells that it places,
    /// by the cell's place among the cells made.
    whole: HashMap<usize, Rc<local::Devices>>,
    /// Each cell's own devices, without those of the cells that it places,
    /// of the cells whose devices meet a frame's box.
    bare: HashMap<usize, Rc<local::Devices>>,
    /// What each frame's reading reads, and the placements whose devices
    /// meet its box, by the frame's path.
    needs: HashMap<String, Needs>,
    around: HashMap<String, Vec<PlacedCell>>,
    read: HashMap<String, Measured>,
}

/// Whether a block's own measurement of the no unrelated conductors found
/// any other net over or under its group, which joined ports can make the
/// members' own.
fn unrelated(alone: &MeasuredRule) -> bool {
    !alone.passed || alone.value != 0.0 || !alone.crossings.is_empty()
}

/// Whether `rule`, of a group of `devices`, is measured along the group's
/// frame where it is measured again.
pub(crate) fn along_frame(rule: &str, devices: Devices) -> bool {
    reuse::of_rule(rule, devices) == reuse::Reuse::Framed
}

/// The rules of `placed`'s groups that the report measures again, and the
/// cells read by themselves that it measures them on, by the facts of
/// `tree`'s surroundings, whose modules are `modules`', of the PDK's
/// `layout` rules; the passives' units where `passives`, as the report's
/// own reading recognises them. None where a cell can't be read by itself,
/// so that the report reads the cell whole.
pub(crate) fn plan<'t>(
    tree: &'t Tree,
    modules: &'t HashMap<&'t str, &'t Module>,
    layout: &'t LayoutRules,
    passives: bool,
    placed: &[Placed<'_>],
) -> Option<Plan<'t>> {
    let surroundings = Surroundings::new(tree, modules, layout).ok()?;
    let mut readings = Readings {
        tree,
        modules,
        layout,
        passives,
        surroundings,
        nets: None,
        wells: None,
        whole: HashMap::new(),
        bare: HashMap::new(),
        needs: HashMap::new(),
        around: HashMap::new(),
        read: HashMap::new(),
    };
    // The placements whose transistor groups ask for the same contact
    // positions, whose active rules joined ports reopen.
    let contacts: HashSet<usize> = (placed.iter())
        .filter(|p| p.devices == Devices::Mosfets && p.rules.contains(&SAME_CONTACTS))
        .map(|p| p.instance)
        .collect();
    let mut facts = HashMap::new();
    let mut reopened: HashMap<usize, Vec<&'static str>> = HashMap::new();
    // The frames measured along, in the order first asked.
    let mut frames: Vec<String> = Vec::new();
    // The placements of which a rule is measured again, and of which one
    // is measured on the parent read whole, which a test counts.
    #[cfg(test)]
    let (mut touched, mut flat): (HashSet<usize>, HashSet<usize>) = Default::default();
    for p in placed {
        let at = (facts.entry(p.instance))
            .or_insert_with(|| readings.surroundings.of(p.instance))
            .clone();
        let mut again: Vec<&'static str> = Vec::new();
        // The rules that the shapes over the group's own array decide.
        let mut boxed: Vec<(&'static str, Reach)> = Vec::new();
        for &rule in &p.rules {
            let reach = reuse::reach_of_rule(rule, p.devices);
            let Some(alone) = p.alone.rules.get(rule) else {
                // Nothing of the block's to inherit: measured.
                if reach != Reach::Nothing {
                    again.push(rule);
                }
                continue;
            };
            let opened = match reach {
                Reach::Nothing => false,
                Reach::Everything => true,
                Reach::Active => at.active_fallback(contacts.contains(&p.instance)),
                Reach::Wells => at.nwell_halo,
                Reach::Devices => at.device_overlap,
                Reach::Conductors if at.aliased && unrelated(alone) => true,
                Reach::Conductors if at.under => {
                    boxed.push((rule, reach));
                    false
                }
                Reach::Metal if !at.metal_layers.is_empty() => {
                    boxed.push((rule, reach));
                    false
                }
                Reach::Mim if at.metal_layers.contains(&MIM) => {
                    boxed.push((rule, reach));
                    false
                }
                Reach::Conductors | Reach::Metal | Reach::Mim => false,
            };
            if opened {
                again.push(rule);
            }
        }
        if !boxed.is_empty() {
            let array = readings.array(p)?;
            for (rule, reach) in boxed {
                let opened = match (&array, reach) {
                    // No array to bound: measured, to its error.
                    (None, _) => true,
                    (Some(over), Reach::Metal) => {
                        over.read.iter().any(|metal| over.layers.contains(metal))
                    }
                    (Some(over), Reach::Mim) => over.layers.contains(&MIM),
                    (Some(over), _) => over.under,
                };
                if opened {
                    again.push(rule);
                }
            }
        }
        // The group's order, as its rules are measured.
        again.sort_by_key(|rule| p.rules.iter().position(|r| r == rule));
        let framed: Vec<&'static str> = (again.iter().copied())
            .filter(|rule| along_frame(rule, p.devices))
            .collect();
        if !framed.is_empty() {
            let held = readings.needs.entry(p.frame.clone()).or_insert_with(|| {
                frames.push(p.frame.clone());
                Needs::default()
            });
            for rule in framed {
                match reuse::reach_of_rule(rule, p.devices) {
                    Reach::Metal | Reach::Mim | Reach::Conductors => held.conductors = true,
                    Reach::Devices => held.devices = true,
                    Reach::Wells => held.wells = true,
                    Reach::Nothing | Reach::Active | Reach::Everything => {}
                }
            }
        }
        #[cfg(test)]
        {
            if !again.is_empty() {
                touched.insert(p.instance);
            }
            if again.iter().any(|rule| !along_frame(rule, p.devices)) {
                flat.insert(p.instance);
            }
        }
        reopened.insert(p.index, again);
    }
    // Every cell that a frame's reading reads, read now, so that a cell
    // that can't be read by itself reads the parent whole before anything
    // is measured.
    for path in &frames {
        readings.whole(path)?;
        if readings.needs[path].devices {
            readings.surrounded(path)?;
        }
    }
    #[cfg(test)]
    {
        let instances: HashSet<usize> = placed.iter().map(|p| p.instance).collect();
        crate::counted(|stats| {
            stats.placements += instances.len();
            stats.untouched += instances.len() - touched.len();
            stats.fallbacks += flat.len();
        });
    }
    Some(Plan { reopened, readings })
}

/// The cell made at `at` of `tree` by itself, without the cells that it
/// places: a reading of it finds its own devices alone, as a reading of
/// the whole tree finds them, by its cell's own shapes and module.
fn bare(tree: &Tree, at: usize) -> Option<Tree> {
    let mut cell = build_decode::decode::<CellMessage>(tree.bytes(at)).ok()?;
    if let Some(cell_body::Body::Geometry(geometry)) = &mut cell.body {
        geometry.placements.clear();
    }
    let library =
        cell_library::library(&[cell.encode_to_vec()], tree.name(at), &tree.library().pdk);
    Tree::read(library).ok()
}

impl Readings<'_> {
    /// The devices of the cell of the frame at `path`, read by itself, once
    /// per cell; None where they can't be.
    fn whole(&mut self, path: &str) -> Option<Rc<local::Devices>> {
        let (at, _, _) = placement(self.tree, path)?;
        if let Some(found) = self.whole.get(&at) {
            return Some(found.clone());
        }
        let cell = subtree(self.tree, at).ok()?;
        let found = Rc::new(local::devices(&cell, self.modules, self.layout, self.passives).ok()?);
        #[cfg(test)]
        crate::counted(|stats| stats.canonical.push(self.tree.name(at).to_string()));
        self.whole.insert(at, found.clone());
        Some(found)
    }

    /// The placements whose own device shapes meet the box of the frame at
    /// `path`, all but the frame's and those below it, each cell's own
    /// devices read by itself, once per cell; None where they can't be.
    fn surrounded(&mut self, path: &str) -> Option<()> {
        let (at, _, standing) = placement(self.tree, path)?;
        let names: Vec<&str> = path.split('/').collect();
        let bounds = self.surroundings.bounds();
        let place = bounds.place_of(&names)?;
        let found = match bounds.cell(at).bbox {
            Some(bbox) => {
                let region = standing?.checked_rect(&bbox)?;
                self.surroundings.devices(region, &place)
            }
            None => Vec::new(),
        };
        for placed in &found {
            if self.tree.external(placed.cell).is_some() || self.bare.contains_key(&placed.cell) {
                continue;
            }
            let cell = bare(self.tree, placed.cell)?;
            let own = local::devices(&cell, self.modules, self.layout, self.passives).ok()?;
            #[cfg(test)]
            crate::counted(|stats| stats.around.push(self.tree.name(placed.cell).to_string()));
            self.bare.insert(placed.cell, Rc::new(own));
        }
        self.around.insert(path.to_string(), found);
        Some(())
    }

    /// What lies over `placed`'s group's array, by its frame's devices read
    /// by itself: the first unit's layers over it of a passive group's, in
    /// the members' order, every metal over fingers or a strip, as the same
    /// metal reads them. Some(None) where the group has no array; None
    /// where its frame can't be read.
    fn array(&mut self, placed: &Placed<'_>) -> Option<Option<Array>> {
        let devices = self.whole(&placed.frame)?;
        let (_, _, standing) = placement(self.tree, &placed.frame)?;
        let frame = Frame::of(standing?);
        let within = if placed.path == placed.frame {
            ""
        } else {
            placed.path.get(placed.frame.len() + 1..)?
        };
        let ours =
            |path: &str, device: &str| path == within && placed.members.iter().any(|m| m == device);
        let rects: Vec<Rect> = match placed.devices {
            Devices::Mosfets => (devices.fingers.iter())
                .filter(|f| ours(&f.path, &f.device))
                .map(|f| f.channel)
                .collect(),
            Devices::Passives(_) => (devices.units.iter())
                .filter(|u| ours(&u.path, &u.device))
                .map(|u| u.body)
                .collect(),
        };
        let Some(array) = Rect::bounding(rects) else {
            return Some(None);
        };
        let array = frame.placed_rect(&array).ok()?;
        let over = match placed.devices {
            Devices::Mosfets => None,
            Devices::Passives(_) => (placed.members.iter())
                .find_map(|m| (devices.units.iter()).find(|u| u.path == within && u.device == *m))
                .and_then(|u| u.over.as_ref()),
        };
        let read: Vec<&'static str> = match over {
            Some(over) => (METALS.iter().copied())
                .filter(|metal| over.iter().any(|layer| layer == metal))
                .collect(),
            None => METALS.to_vec(),
        };
        let (layers, under) = self.surroundings.over(array, &[placed.instance]);
        Some(Some(Array {
            layers,
            under,
            read,
        }))
    }

    /// The reading along the frame at `path`, in the frame's coordinates,
    /// made the first time that `group`'s `rules` ask for it: the frame's
    /// devices, and of the parent what the frame's rules read, the
    /// conductors that meet its box, the devices of the placements around
    /// it and every n-well's facts, as `frame::framed` keeps a reading of
    /// the whole parent. The report's error, naming the group, its rules and
    /// the frame, where the frame's place or a device that it keeps passes
    /// 64 bits in its coordinates, as the reference reports it.
    pub(crate) fn reading(
        &mut self,
        path: &str,
        group: &Group<'_>,
        rules: &[&str],
    ) -> Result<(&Nets, &Measured), Fault> {
        if !self.read.contains_key(path) {
            let made = self.made(path, group, rules)?;
            #[cfg(test)]
            crate::counted(|stats| stats.frames += 1);
            self.read.insert(path.to_string(), made);
        }
        let nets = self.nets.as_ref().expect("made with the first reading");
        Ok((nets, &self.read[path]))
    }

    fn made(&mut self, path: &str, group: &Group<'_>, rules: &[&str]) -> Result<Measured, Fault> {
        let unmeasured = |why: &str| {
            Fault::Reported(format!(
                "{}: {} can't be measured along the axes of {path}, along which its block's own \
                 test measures it: {why}",
                group.name,
                in_words(rules)
            ))
        };
        let past = "a shape that it reads passes 64 bits there";
        let (at, _, standing) = placement(self.tree, path).ok_or_else(|| key_error(path))?;
        let transform = standing.ok_or_else(|| unmeasured("its place passes 64 bits"))?;
        let frame = Frame::of(transform);
        let needs = self.needs.get(path).copied().unwrap_or_default();
        let own = self
            .whole
            .get(&at)
            .cloned()
            .ok_or_else(|| key_error(path))?;
        let mut devices = frame::placed(&frame, &own, path).map_err(|_| unmeasured(past))?;
        if needs.devices {
            for placed in self.around.get(path).map(Vec::as_slice).unwrap_or_default() {
                let Some(own) = self.bare.get(&placed.cell) else {
                    continue;
                };
                let standing = (self.surroundings.bounds().transform(&placed.place))
                    .ok_or_else(|| unmeasured(past))?;
                let more = frame::placed(&Frame::of(standing), own, &placed.path)
                    .map_err(|_| unmeasured(past))?;
                devices.fingers.extend(more.fingers);
                devices.units.extend(more.units);
            }
        }
        if needs.wells {
            let surroundings = &self.surroundings;
            let wells = self.wells.get_or_insert_with(|| {
                #[cfg(test)]
                crate::counted(|stats| stats.wells += 1);
                local::Wells::new(surroundings.every_well().iter().map(|w| w.rect).collect())
            });
            local::rewell(&mut devices, wells);
        }
        let nets =
            (self.nets).get_or_insert_with(|| Nets::with_modules(self.tree, 0, self.modules));
        let bbox = self.surroundings.bounds().cell(at).bbox;
        let conductors = match bbox {
            Some(bbox) if needs.conductors => {
                let region = frame.placed_rect(&bbox).map_err(|_| unmeasured(past))?;
                self.surroundings.conductors_at(region)
            }
            _ => Vec::new(),
        };
        let (metal, under, names) = named(self.tree, nets, &conductors);
        let measured = Measured::new(
            devices.fingers,
            devices.units,
            metal,
            under,
            Vec::new(),
            Vec::new(),
            names,
        );
        frame::framed(&measured, &frame, path, bbox).map_err(|_| unmeasured(past))
    }
}

/// Conductors on a layer, each layer in the order of its first shape.
type Layers = Vec<(String, Vec<Shape>)>;

/// `shapes`, conductors of `tree` as `Tree::flat` gives them, as the
/// report's reading of the whole tree holds them: metal, and the conductors
/// under it that have a net, by layer, each with its net as `nets` names it
/// and its drawing's path, by their indices among the names.
fn named(tree: &Tree, nets: &Nets, shapes: &[Flat]) -> (Layers, Layers, Vec<String>) {
    let mut layers: [Layers; 2] = [Vec::new(), Vec::new()];
    let mut at: [HashMap<String, usize>; 2] = [HashMap::new(), HashMap::new()];
    let mut names: Vec<String> = Vec::new();
    let mut ids: HashMap<String, u32> = HashMap::new();
    let mut id = |name: String| -> u32 {
        if let Some(&found) = ids.get(&name) {
            return found;
        }
        let found = names.len() as u32;
        ids.insert(name.clone(), found);
        names.push(name);
        found
    };
    for shape in shapes {
        let message = shape.message(tree);
        let layer = message.layer.as_str();
        let kind = if METALS.contains(&layer) {
            0
        } else if UNDER_METALS.contains(&layer) && !message.net.is_empty() {
            1
        } else {
            continue;
        };
        let net = id(nets.net(&shape.path, &message.net));
        let scope = id(drawing(&shape.path, &message.scope));
        let k = *at[kind].entry(layer.to_string()).or_insert_with(|| {
            layers[kind].push((layer.to_string(), Vec::new()));
            layers[kind].len() - 1
        });
        layers[kind][k].1.push(Shape {
            rect: shape.rect,
            net,
            scope,
        });
    }
    let [metal, under] = layers;
    (metal, under, names)
}
