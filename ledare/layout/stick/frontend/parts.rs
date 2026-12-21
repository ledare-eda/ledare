// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A subcell's part, a cut of its block's circuit, and the checks across a
//! diagram's call tree (stick_format.md, "Subcells"; decisions/routing.md,
//! "A subcell's part is a cut of its block's circuit, ...").
//!
//! A subcell has no schematic of its own. Its part is what it owns of the
//! block's circuit, in a variant: the devices in its rows and the instances
//! in its rows of cells, and what the subcells that it calls own; and as
//! its ports, the nets that cross the cut, each net that something that it
//! owns joins, its devices, its instances, its own metal or its callees'
//! pins, where something on the other side joins it too: a device or an
//! instance that it doesn't own, the metal of a drawing outside it, the
//! block's own layout's or another subcell's that it doesn't call, or a
//! port of the block. It is never a circuit: its subcell is resolved
//! against the block's whole circuit, with the part's ports as the ports
//! that `pin`, `pass_through` and the pin checks read ([`Facts::of_part`]).
//! A capacitor that rows of capacitor units draw may stand in part in
//! several diagrams, each some of its units, as in a script: the part
//! counts the units that its subtree draws of it where they are fewer than
//! its multiplier ([`Part::units`]), and the capacitor stands outside its
//! cut too, as the rest of it does.
//!
//! The calls are the tree: the block's own layout calls the subcells of
//! level 1, and a subcell of level k those of level k + 1, each subcell
//! called once in the file, which reading holds, so that its level is the
//! same in every variant that draws it ([`levels`]). The block's
//! `subcell_depth` bounds the levels ([`beyond`]).
//!
//! [`check_tree`] holds the call tree together in a variant: the block's
//! layout and its subcells draw each device and place each instance exactly
//! once between them, but a capacitor drawn in part in rows of units, whose
//! units they draw as many of as its multiplier between them; each net that
//! crosses a cut is pinned or passed through by the subcell, at every
//! level, which pins no other; no pair is split between two diagrams, but
//! one drawn in tiles, and a subcell that draws one, itself or through its
//! callees, has a real axis; and what a subcell can't state yet, or states
//! for more than its own, is refused.
//!
//! Those rules, and the levels and their bound, are the crate `cuts`', which
//! a procedural layout's host shares, over a summary of each cut that this
//! module fills from the diagram's parse, each item at its place in the
//! text, with the ports that it finds from the metal on either side of the
//! cut ([`Part::of`]): [`calls_of`] and [`summary`]. This module checks
//! itself the placed blocks whose groups a statement names by path, which
//! it checks of a derived source too ([`unplaced_paths`]), and what is a
//! diagram's alone, the names that a subcell's derived source would bind
//! twice ([`bound_twice`]).

use std::collections::{BTreeMap, BTreeSet};

use formulas::Diagnostic;
use part_rust_proto::ledare::stick::{Part as PartMessage, Units as UnitsMessage};

use crate::checks::all_straps;
use crate::document::{self as doc, Document, Span, Spanned};
use crate::edit::definitions_in;
use crate::evaluate::Switches;
use crate::facts::Facts;
use crate::symmetry;
use crate::variant::{self, Def, StatementKind, SymmetryKind, Variant};

/// A subcell's part in a variant: a cut of its block's circuit
/// (`ledare.stick.Part`, model/part.proto).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Part {
    /// The subcell's name, its `def`'s.
    pub name: String,
    /// The devices that it owns, sorted: those in its rows, a capacitor of
    /// which its rows of capacitor units draw some units among them, and
    /// those that the subcells that it calls own.
    pub devices: Vec<String>,
    /// The instances that it owns, sorted: those in its rows of cells, and
    /// those that the subcells that it calls own.
    pub instances: Vec<String>,
    /// The subcells that it calls itself, sorted, the level below its own.
    pub subcells: Vec<String>,
    /// The nets that cross its cut, sorted: each that something that it
    /// owns joins, its devices, its instances, its own metal or the pins
    /// of the subcells that it calls, where something on the other side
    /// joins it too: a device or an instance that it doesn't own, the metal
    /// of a drawing outside it, or a port of the block.
    pub ports: Vec<String>,
    /// Whether it has a real axis, at its x = 0, which its rows align on:
    /// one frame, with a row whose pattern has a `|`, or a row of cells
    /// that calls a subcell whose part has one, which stands on the row's
    /// axis by its own ([`axis`]).
    pub axis: bool,
    /// Of each capacitor that its subtree draws in part, some of its units
    /// and not all, in rows of capacitor units, its own rows' and its
    /// callees' together, the capacitor and its count, sorted by the
    /// capacitor (`Part.units`): [`Part::devices`] names it too, and a
    /// device that it names without a count it draws whole
    /// ([`subtree_units`]).
    pub units: Vec<(String, i64)>,
    /// The members of each pair of the schematic's that its subtree draws
    /// in part, some units of a member, and pictures about its axis, both
    /// members, sorted (`Part.pictured`), which its placer credits it with
    /// ([`pictured`]).
    pub pictured: Vec<String>,
    /// Whether this subcell's own layout of one frame declares top-to-bottom
    /// fill / axis height (`Part.top_to_bottom`): a whole-frame `mirror_y`
    /// (without `within`), never inherited from a callee ([`top_to_bottom`]).
    pub top_to_bottom: bool,
    /// Owned devices verified to be pictured top to bottom under `mirror_y`
    /// (`Part.top_to_bottom_devices`), sorted: own pairs pictured by a checked
    /// whole-frame `mirror_y` (passive rows and transistor rows verified on
    /// placed geometry), plus verified `top_to_bottom_devices` composed
    /// device-by-device from lone callees turned 0 or 180.
    pub top_to_bottom_devices: Vec<String>,
    /// Owned devices and instances pictured left to right about vertical `|`
    /// (`Part.left_to_right_devices`), sorted: own pairs mirrored across `|`
    /// in single-frame rows, plus `left_to_right_devices` composed
    /// device-by-device from lone callees turned 0 or 180.
    pub left_to_right_devices: Vec<String>,
}

impl Part {
    /// The part of the subcell `name`, whose layout in the variant is
    /// `variant`, of the block whose circuit `facts` hold, given `callees`,
    /// the parts of the subcells that it calls, where `metal` holds the
    /// nets that the drawings outside it carry in the variant, the block's
    /// own layout's and those of the subcells that neither it nor its
    /// callees call, each with the drawing that carries it first
    /// ([`metal_outside`]). What it owns is its own drawing's and its
    /// callees'; a net that a callee joins inside it alone, no port of the
    /// callee's, crosses no cut of its own, as nothing outside the callee
    /// joins it. A capacitor that its subtree draws some units of and not
    /// all stands outside its cut too, as the rest of it does, so both of
    /// its nets cross it ([`outside`]).
    pub fn of(
        name: &str,
        variant: &Variant,
        callees: &[&Part],
        facts: &Facts,
        metal: &BTreeMap<String, String>,
    ) -> Part {
        // A drawing's place is where a refusal of the whole layout stands,
        // and finding the part refuses nothing.
        let drawn = drawing(variant, Span::default());
        let names = |items: &[cuts::Item<Span>]| -> Vec<String> {
            items.iter().map(|item| item.name.clone()).collect()
        };
        let mut devices = names(&drawn.devices);
        devices.extend(drawn.units.iter().map(|u| u.name.clone()));
        let mut instances = names(&drawn.instances);
        let mut subcells: Vec<String> = drawn.calls.iter().map(|c| c.subcell.clone()).collect();
        let mut joined: BTreeSet<String> =
            metal_nets(variant).into_iter().map(String::from).collect();
        // Its callees, each with its row's turn of it, in the order of its
        // rows.
        let called: Vec<(&Part, i64)> = (drawn.calls.iter())
            .filter_map(|call| {
                let callee = callees.iter().find(|c| c.name == call.subcell)?;
                Some((*callee, call.turn))
            })
            .collect();
        for (callee, _) in &called {
            devices.extend(callee.devices.iter().cloned());
            instances.extend(callee.instances.iter().cloned());
            joined.extend(callee.ports.iter().cloned());
        }
        for list in [&mut devices, &mut instances, &mut subcells] {
            list.sort();
            list.dedup();
        }
        let owned: BTreeSet<&str> = devices
            .iter()
            .chain(&instances)
            .map(String::as_str)
            .collect();
        let own = (drawn.devices.iter().chain(&drawn.instances))
            .map(|item| &item.name)
            .chain(drawn.units.iter().map(|u| &u.name));
        for name in own {
            if let Some(device) = facts.devices.get(name) {
                joined.extend(device.nets().into_iter().map(String::from));
            }
        }
        let units = subtree_units(&drawn, &called, facts);
        let partial: BTreeMap<&str, i64> = units.iter().map(|(d, n)| (d.as_str(), *n)).collect();
        let ports = joined
            .into_iter()
            .filter(|net| outside(net, &owned, &partial, facts, metal).is_some())
            .collect();
        let axis = axis(variant, callees);
        let pictured = pictured(variant, &drawn, axis, &units, &called, facts);
        let top_to_bottom = top_to_bottom(variant);
        let top_to_bottom_devices = top_to_bottom_devices(variant, &units, &called, facts);
        let left_to_right_devices = left_to_right_devices(variant, &called, facts);
        Part {
            name: name.to_string(),
            devices,
            instances,
            subcells,
            ports,
            axis,
            units,
            pictured,
            top_to_bottom,
            top_to_bottom_devices,
            left_to_right_devices,
        }
    }

    /// The parts in `directory`, which `stick_declarations` writes
    /// (`--subcells`), of the subcells of its first level, those that the
    /// block's own layout calls: each `level_1/<def>/part.binpb`, by the
    /// def's name. A directory that isn't there, or has no level 1, is one
    /// of no subcells, as the build gives none for a level that no subcell
    /// reaches. With [`Part::read`], the crate's functions that read files,
    /// for the tools that read a derived source.
    pub fn of_level(directory: &str) -> Result<Vec<Part>, String> {
        let level = std::path::Path::new(directory).join("level_1");
        let entries = match std::fs::read_dir(&level) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(format!("{}: {e}", level.display())),
        };
        let mut found = Vec::new();
        for entry in entries {
            let path = entry
                .map_err(|e| format!("{}: {e}", level.display()))?
                .path()
                .join("part.binpb");
            found.push(Part::read(&path.to_string_lossy())?);
        }
        found.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(found)
    }

    /// The part in the file `path`, a binary `ledare.stick.Part`, as
    /// `stick_declarations` writes each (`level_<k>/<def>/part.binpb`).
    pub fn read(path: &str) -> Result<Part, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
        Part::decode(&bytes).map_err(|e| format!("{path}: {e}"))
    }

    /// The callees of the subcell whose part this is, as a tool that reads
    /// its derived source is given them, a `--callee` each: each part of
    /// `callees`, its name one of [`Part::subcells`], once, and each of
    /// those given; or why they aren't, in a tool's words.
    pub fn callees_given(&self, callees: &[Part]) -> Result<(), String> {
        let given: Vec<&str> = callees.iter().map(|c| c.name.as_str()).collect();
        let mut sorted = given.clone();
        sorted.sort_unstable();
        sorted.dedup();
        if sorted.len() != given.len() || sorted != self.subcells {
            return Err(format!(
                "the subcell {} calls {:?}, whose parts are given a --callee each, but those \
                 given are of {given:?}",
                self.name, self.subcells
            ));
        }
        Ok(())
    }

    /// Whether it owns the device or instance `name`.
    pub fn owns(&self, name: &str) -> bool {
        self.devices
            .iter()
            .chain(&self.instances)
            .any(|d| d == name)
    }

    /// Its message, `ledare.stick.Part` (part.proto).
    pub fn message(&self) -> PartMessage {
        PartMessage {
            name: self.name.clone(),
            devices: self.devices.clone(),
            instances: self.instances.clone(),
            subcells: self.subcells.clone(),
            ports: self.ports.clone(),
            axis: self.axis,
            units: (self.units.iter())
                .map(|(device, count)| UnitsMessage {
                    device: device.clone(),
                    count: *count,
                    ..Default::default()
                })
                .collect(),
            pictured: self.pictured.clone(),
            top_to_bottom: self.top_to_bottom,
            top_to_bottom_devices: self.top_to_bottom_devices.clone(),
            left_to_right_devices: self.left_to_right_devices.clone(),
            ..Default::default()
        }
    }

    /// The part that `bytes`, a binary `ledare.stick.Part`, holds.
    pub fn decode(bytes: &[u8]) -> Result<Part, String> {
        let message = build_decode::decode::<PartMessage>(bytes)
            .map_err(|e| format!("not a binary ledare.stick.Part: {e}"))?;
        Ok(Part {
            name: message.name,
            devices: message.devices,
            instances: message.instances,
            subcells: message.subcells,
            ports: message.ports,
            axis: message.axis,
            units: (message.units.into_iter())
                .map(|u| (u.device, u.count))
                .collect(),
            pictured: message.pictured,
            top_to_bottom: message.top_to_bottom,
            top_to_bottom_devices: message.top_to_bottom_devices,
            left_to_right_devices: message.left_to_right_devices,
        })
    }

    /// What its subtree draws of `device`, of `whole` units: its count
    /// where it draws a capacitor in part ([`Part::units`]), every unit
    /// where it names it whole, or none, as the procedural host's guard
    /// reads a part (layout/procedural/centroids.rs, `subtree`).
    pub fn holds(&self, device: &str, whole: i64) -> i64 {
        match self.units.iter().find(|(d, _)| d == device) {
            Some(&(_, count)) => count,
            None if self.devices.iter().any(|d| d == device) => whole,
            None => 0,
        }
    }
}

/// What joins `net` on the other side of the cut of a part that owns
/// `owned`, in words: that it is a port of the block; or the first device or
/// instance by name that it doesn't own whole and that has a terminal on
/// `net`, a capacitor of which it draws some units and not all, of
/// `partial`, among them, as the rest of it stands outside; or the drawing
/// of the rest of the call tree that carries metal of `net` first, of
/// `metal` ([`metal_outside`]); `None` where nothing does.
fn outside(
    net: &str,
    owned: &BTreeSet<&str>,
    partial: &BTreeMap<&str, i64>,
    facts: &Facts,
    metal: &BTreeMap<String, String>,
) -> Option<String> {
    if facts.ports.contains_key(net) {
        return Some("it is a port of the block".to_string());
    }
    let device = facts.devices.iter().find(|(name, device)| {
        (!owned.contains(name.as_str()) || partial.contains_key(name.as_str()))
            && device.nets().contains(net)
    });
    if let Some((name, _)) = device {
        let drawn = partial.get(name.as_str());
        let multiplier = facts.capacitors.get(name).map(|c| c.multiplier);
        return Some(match (drawn, multiplier) {
            (Some(drawn), Some(multiplier)) => format!(
                "{name:?}, of whose {multiplier} units it draws {drawn}, the rest standing \
                 outside it, joins it"
            ),
            _ => format!("{name:?}, which it doesn't own, joins it"),
        });
    }
    metal
        .get(net)
        .map(|drawing| format!("{drawing} draws metal of it"))
}

/// Of each capacitor that the subtree of a layout draws in part, some of
/// its units and not all, in rows of capacitor units, the units that it
/// draws, sorted by the capacitor (`Part.units`): its own rows', of
/// `drawn`, its drawing, and those that its callees' parts, `called`,
/// count, a callee that names one whole all of its units, of `facts`'
/// multipliers. A capacitor that it draws every unit of, or more, has none,
/// as it stands whole in the cut; the call tree holds a capacitor's units to
/// its multiplier (`cuts::Tree::check`). The procedural host's plan counts
/// a script's subcell alike (procedural/plan.rs, `subtree_units`).
fn subtree_units(
    drawn: &cuts::Drawing<Span>,
    called: &[(&Part, i64)],
    facts: &Facts,
) -> Vec<(String, i64)> {
    // Each capacitor that its own rows of units or a callee's part counts.
    let mut counted: BTreeMap<&str, i64> = BTreeMap::new();
    for units in &drawn.units {
        let at = counted.entry(units.name.as_str()).or_default();
        *at = at.saturating_add(units.count);
    }
    for (callee, _) in called {
        for (device, count) in &callee.units {
            let at = counted.entry(device.as_str()).or_default();
            *at = at.saturating_add(*count);
        }
    }
    let mut found = Vec::new();
    for (device, mut count) in counted {
        let Some(capacitor) = facts.capacitors.get(device) else {
            continue;
        };
        // A callee that draws it whole, all of its units.
        for (callee, _) in called {
            let whole = !callee.units.iter().any(|(d, _)| d == device)
                && callee.devices.iter().any(|d| d == device);
            if whole {
                count = count.saturating_add(capacitor.multiplier);
            }
        }
        if count < capacitor.multiplier {
            found.push((device.to_string(), count));
        }
    }
    found
}

/// The members of each pair of `facts`' that the subtree of a layout,
/// `variant` and its drawing, `drawn`, of `axis` ([`axis`]), draws in part,
/// some units of a member (`units`, its part's), and pictures about its
/// axis, both members, sorted (`Part.pictured`): its own rows of capacitor
/// units that draw a member each have a `|`, and each callee, of `called`,
/// whose subtree draws one pictures the pair, turned no quarter, as a
/// diagram's subcell stands alone in its row of cells; at least one of the
/// two draws a member. Its placer credits it with the pair, and asks it of
/// every drawing that draws units of a member (rows/inputs.rs), and the call
/// tree that each draws as many of each member (`cuts::Tree::check`). The
/// procedural host's plan reads a script's subcell alike (procedural/plan.rs,
/// `pictured`).
fn pictured(
    variant: &Variant,
    drawn: &cuts::Drawing<Span>,
    axis: bool,
    units: &[(String, i64)],
    called: &[(&Part, i64)],
    facts: &Facts,
) -> Vec<String> {
    if !axis {
        return Vec::new();
    }
    // The capacitors of its own rows of units without a `|`, which picture
    // no pair.
    let unmirrored: BTreeSet<&str> = (variant.things.iter())
        .filter_map(|thing| match &thing.def {
            Def::CapacitorUnits(u) if u.pattern.right.is_none() => Some(u),
            _ => None,
        })
        .flat_map(|u| u.pattern.devices().map(String::as_str))
        .collect();
    let mut found = BTreeSet::new();
    for (a, b) in &facts.pairs {
        let members = [a.as_str(), b.as_str()];
        // Drawn in part here, some units of a member and not all.
        if !units.iter().any(|(d, _)| members.contains(&d.as_str())) {
            continue;
        }
        let own = (drawn.units.iter()).any(|u| members.contains(&u.name.as_str()));
        let own_pictures = !members.iter().any(|m| unmirrored.contains(m));
        let mut callees = 0;
        let mut callees_picture = true;
        for (callee, turn) in called {
            let draws = (callee.units.iter()).any(|(d, _)| members.contains(&d.as_str()))
                || (callee.devices.iter()).any(|d| members.contains(&d.as_str()));
            if !draws {
                continue;
            }
            callees += 1;
            let pictures = (members.iter()).all(|m| callee.pictured.iter().any(|p| p == m));
            callees_picture &= pictures && turn % 180 == 0;
        }
        if (own || callees > 0) && own_pictures && callees_picture {
            found.insert(a.clone());
            found.insert(b.clone());
        }
    }
    found.into_iter().collect()
}

/// The nets of the metal that the call tree's drawings outside a subcell
/// carry in a variant, those but the drawings of `within`, the subcell and
/// the subcells that it calls, at every level ([`subtree`]), each with the
/// drawing that carries it first, in words: `block`, the block's own
/// layout, first, then each of `subcells`, by its name, in the order given.
/// A net that the block's own layout or another subcell draws, its tap
/// rail, its wire or its strap, crosses the subcell's cut where the subcell
/// joins it, as the two pieces of it are joined across the cut; one that
/// its callee draws is its own.
pub(crate) fn metal_outside(
    within: &BTreeSet<&str>,
    block: &Variant,
    subcells: &[(&str, &Variant)],
) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let drawings = std::iter::once(("the block's own layout".to_string(), block)).chain(
        subcells
            .iter()
            .filter(|(other, _)| !within.contains(other))
            .map(|(other, variant)| (format!("the subcell `{other}`"), *variant)),
    );
    for (drawing, variant) in drawings {
        for net in metal_nets(variant) {
            found
                .entry(net.to_string())
                .or_insert_with(|| drawing.clone());
        }
    }
    found
}

/// What a layout, written at `at`, draws itself in a variant, `variant`, as
/// the crate `cuts` reads it, each at the range of the row that draws it:
/// the devices of its rows and passive rows; the capacitors of its rows of
/// capacitor units, each with the units that they hold of it, every row's
/// together, and whether they turn them a quarter, at the first row that
/// holds one, as a capacitor may stand in part in several diagrams; the
/// instances of its rows of cells; and the subcells that its rows of cells
/// call, each with the row's turn of it.
fn drawing(variant: &Variant, at: Span) -> cuts::Drawing<Span> {
    let mut drawn = cuts::Drawing {
        at,
        devices: Vec::new(),
        units: Vec::new(),
        instances: Vec::new(),
        calls: Vec::new(),
    };
    for thing in &variant.things {
        let range = thing.range;
        match &thing.def {
            Def::Row(variant::Row { pattern, .. })
            | Def::Resistors(variant::Resistors { pattern, .. })
            | Def::Capacitors(variant::Capacitors { pattern, .. })
            | Def::Diodes(variant::Diodes { pattern, .. }) => drawn
                .devices
                .extend(pattern.devices().map(|d| cuts::Item::new(d, range))),
            // Each occupied place one unit, whatever its turn, the rows'
            // placement holding a layout's rows of a capacitor that isn't
            // square to one turn.
            Def::CapacitorUnits(units) => {
                let places = (units.pattern.devices())
                    .filter(|place| place.as_str() != rows::declarations::EMPTY_PLACE);
                for place in places {
                    match drawn.units.iter_mut().find(|held| held.name == *place) {
                        Some(held) => held.count = held.count.saturating_add(1),
                        None => drawn.units.push(cuts::Units {
                            name: place.clone(),
                            count: 1,
                            quarter: (units.turned.iter())
                                .find(|(name, _)| name == place)
                                .is_some_and(|&(_, angle)| angle.rem_euclid(180) == 90),
                            at: range,
                        }),
                    }
                }
            }
            Def::Cells(cells) => match &cells.subcell {
                // Its `turned` names the subcell alone, once, which
                // resolving holds.
                Some(subcell) => drawn.calls.push(cuts::Call {
                    subcell: subcell.clone(),
                    at: range,
                    turn: cells
                        .turned
                        .iter()
                        .find(|(name, _)| name == subcell)
                        .map_or(0, |&(_, angle)| angle),
                }),
                None => drawn
                    .instances
                    .extend(cells.pattern.devices().map(|d| cuts::Item::new(d, range))),
            },
            _ => {}
        }
    }
    drawn
}

/// The nets of a layout's own metal in a variant: its rails', its tracks'
/// wires', its columns' and its straps'.
fn metal_nets(variant: &Variant) -> BTreeSet<&str> {
    let mut nets: BTreeSet<&str> = variant
        .things
        .iter()
        .filter_map(|thing| match &thing.def {
            Def::Rail(variant::Rail { net, .. })
            | Def::Wire(variant::Wire { net, .. })
            | Def::Column(variant::Column { net, .. }) => Some(net.as_str()),
            _ => None,
        })
        .collect();
    nets.extend(all_straps(variant).map(|strap| strap.net.as_str()));
    nets
}

/// Whether a layout has a real axis in a variant, at its x = 0, which its
/// rows align on: it has one frame, whose rows the placement aligns on the
/// frame's axis, and a row, a passive row or a row of cells there has a
/// `|`, or a row of cells there calls a subcell whose part, of `callees`,
/// has one, and turns it no quarter, as the row stands a lone subcell with
/// an axis by its own on the row's, so that the callee's axis is the
/// layout's, composed level by level (rows/instances.rs). A layout of
/// frames side by side has no one axis.
fn axis(variant: &Variant, callees: &[&Part]) -> bool {
    let [frame] = variant.frames[..] else {
        return false;
    };
    variant
        .frame(frame)
        .rows
        .iter()
        .any(|&id| match &variant.thing(id).def {
            Def::Row(variant::Row { pattern, .. })
            | Def::Resistors(variant::Resistors { pattern, .. })
            | Def::CapacitorUnits(variant::CapacitorUnits { pattern, .. }) => {
                pattern.right.is_some()
            }
            Def::Cells(cells) => match &cells.subcell {
                None => cells.pattern.right.is_some(),
                Some(subcell) => {
                    callees.iter().any(|c| &c.name == subcell && c.axis)
                        && cells
                            .turned
                            .iter()
                            .all(|(name, angle)| name != subcell || angle % 180 == 0)
                }
            },
            _ => false,
        })
}

/// Whether this subcell's own layout of one frame declares top-to-bottom
/// fill / axis height (`Part.top_to_bottom`, proposals/done/frame_fill.md,
/// step 9): its one frame has a whole-frame `mirror_y` (without `within`). Never
/// inherited from a callee, and carries no pair credit by itself; a layout of
/// frames side by side has no single top-to-bottom axis.
fn top_to_bottom(variant: &Variant) -> bool {
    let [frame] = variant.frames[..] else {
        return false;
    };
    variant
        .frame(frame)
        .symmetry
        .iter()
        .any(|s| s.kind == SymmetryKind::MirrorY && s.within.is_none())
}

/// Owned devices and instances verified to be pictured top to bottom
/// (`Part.top_to_bottom_devices`), sorted: whole-owned pairs of `facts.pairs`
/// pictured top to bottom by a checked whole-frame `mirror_y` on `variant`'s
/// single frame (`symmetry::top_to_bottom_devices`), plus whole-owned
/// `top_to_bottom_devices` composed device-by-device from any lone callee
/// turned 0 or 180.
pub(crate) fn top_to_bottom_devices(
    variant: &Variant,
    units: &[(String, i64)],
    called: &[(&Part, i64)],
    facts: &Facts,
) -> Vec<String> {
    if variant.frames.len() != 1 {
        return Vec::new();
    }
    let partial = |d: &str| units.iter().any(|(u, _)| u == d);
    let mut found: BTreeSet<String> = symmetry::top_to_bottom_devices(variant, facts);
    for (callee, turn) in called {
        if turn % 180 != 0 {
            continue;
        }
        for d in &callee.top_to_bottom_devices {
            if !callee.units.iter().any(|(u, _)| u == d) {
                found.insert(d.clone());
            }
        }
    }
    found.retain(|d| !partial(d));
    found.into_iter().collect()
}

/// [`top_to_bottom_devices`] computed from `variant` and its callees' parts
/// `callees` (extracting each call's turn from `variant`).
pub(crate) fn checked_top_to_bottom_devices(
    variant: &Variant,
    callees: &[&Part],
    facts: &Facts,
) -> Vec<String> {
    let drawn = drawing(variant, Span::default());
    let called: Vec<(&Part, i64)> = drawn
        .calls
        .iter()
        .filter_map(|call| {
            let callee = callees.iter().find(|c| c.name == call.subcell)?;
            Some((*callee, call.turn))
        })
        .collect();
    let units = subtree_units(&drawn, &called, facts);
    top_to_bottom_devices(variant, &units, &called, facts)
}

/// Owned devices and instances pictured left to right about vertical `|`
/// (`Part.left_to_right_devices`), sorted: pairs of `facts.pairs` drawn by
/// this single-frame subcell (itself or through lone callees turned 0 or 180)
/// where every own occurrence of either member mirrors the pair across `|`
/// (never in an unmirrored row or mirrored to another name) and every callee
/// drawing either member stands alone, is turned 0 or 180, has `axis`, and
/// holds both members in its own `left_to_right_devices`.
fn left_to_right_devices(variant: &Variant, called: &[(&Part, i64)], facts: &Facts) -> Vec<String> {
    if variant.frames.len() != 1 {
        return Vec::new();
    }
    let mut own_rows: Vec<(&[String], Option<&[String]>)> = Vec::new();
    for thing in &variant.things {
        match &thing.def {
            Def::Row(variant::Row { pattern, .. })
            | Def::Resistors(variant::Resistors { pattern, .. })
            | Def::Capacitors(variant::Capacitors { pattern, .. })
            | Def::Diodes(variant::Diodes { pattern, .. })
            | Def::CapacitorUnits(variant::CapacitorUnits { pattern, .. }) => {
                own_rows.push((&pattern.left, pattern.right.as_deref()));
            }
            Def::Cells(cells) if cells.subcell.is_none() => {
                own_rows.push((&cells.pattern.left, cells.pattern.right.as_deref()));
            }
            _ => {}
        }
    }
    let mut found = BTreeSet::new();
    for (a, b) in &facts.pairs {
        if a == b {
            continue;
        }
        let is_member = |name: &str| name == a.as_str() || name == b.as_str();
        let mut own_draws = false;
        let mut own_ok = true;
        for &(left, right) in &own_rows {
            let row_has = left
                .iter()
                .chain(right.into_iter().flatten())
                .any(|name| is_member(name));
            if !row_has {
                continue;
            }
            own_draws = true;
            let Some(right) = right else {
                own_ok = false;
                break;
            };
            if left.len() != right.len() {
                own_ok = false;
                break;
            }
            for (x, y) in left.iter().zip(right.iter().rev()) {
                if is_member(x) || is_member(y) {
                    let opposite = (x == a.as_str() && y == b.as_str())
                        || (x == b.as_str() && y == a.as_str());
                    if !opposite {
                        own_ok = false;
                        break;
                    }
                }
            }
            if !own_ok {
                break;
            }
        }
        let mut callee_draws = false;
        let mut callees_ok = true;
        for &(callee, turn) in called {
            if !callee.owns(a) && !callee.owns(b) {
                continue;
            }
            callee_draws = true;
            let credits = callee.axis
                && turn % 180 == 0
                && callee.left_to_right_devices.iter().any(|d| d == a)
                && callee.left_to_right_devices.iter().any(|d| d == b);
            if !credits {
                callees_ok = false;
                break;
            }
        }
        if (own_draws || callee_draws) && own_ok && callees_ok {
            found.insert(a.clone());
            found.insert(b.clone());
        }
    }
    found.into_iter().collect()
}

/// The subcells that `layout`, the block's own or a subcell's, calls in the
/// variant of `switches`, its scope's: those whose row of cells exists
/// there, in a frame that exists.
pub(crate) fn called(layout: &doc::Layout, switches: &formulas::Switches) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for frame in &layout.frames {
        if switches.exists(frame.thing.entry.when.as_ref()) != Some(true) {
            continue;
        }
        for entry in &frame.thing.rows {
            if let doc::RowsEntry::Cells(cells) = entry
                && let doc::CellsOf::Subcell(name) = &cells.thing.of
                && switches.exists(cells.thing.entry.when.as_ref()) == Some(true)
            {
                found.insert(name.value.clone());
            }
        }
    }
    found
}

/// The subcells of `document`'s call tree in the variant of `switches`:
/// those that the block's own layout calls there ([`called`]), and those
/// that each of them calls there, by its own scope's switches, at every
/// level. A subcell whose call a `when` drops isn't drawn there, nor are
/// the subcells that it calls, and nothing of them is evaluated or checked
/// there, though the file reads and types whole (stick_format.md,
/// "Subcells").
pub(crate) fn active(document: &Document, switches: &Switches) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut pending: Vec<String> = called(&document.layout, switches.block())
        .into_iter()
        .collect();
    while let Some(name) = pending.pop() {
        if !found.insert(name.clone()) {
            continue;
        }
        if let Some(index) = document.subcells.iter().position(|s| s.name.value == name) {
            pending.extend(called(
                &document.subcells[index].layout,
                switches.subcell(index),
            ));
        }
    }
    found
}

/// The calls that `layout` writes, each subcell's name at its call,
/// whatever the variant: a row of cells' pattern, in a frame's rows.
fn calls(layout: &doc::Layout) -> impl Iterator<Item = &Spanned<String>> {
    layout.frames.iter().flat_map(|frame| {
        frame.thing.rows.iter().filter_map(|entry| match entry {
            doc::RowsEntry::Cells(cells) => match &cells.thing.of {
                doc::CellsOf::Subcell(name) => Some(name),
                doc::CellsOf::Pattern(_) => None,
            },
            _ => None,
        })
    })
}

/// `document`'s call tree whatever the variant, as the crate `cuts` reads
/// it: the calls that the block's own layout writes, and each subcell's,
/// each the subcell's name at its call, in the order written.
fn calls_of(document: &Document) -> cuts::Calls<Span> {
    let items = |layout: &doc::Layout| -> Vec<cuts::Item<Span>> {
        calls(layout)
            .map(|name| cuts::Item::new(&name.value, name.range))
            .collect()
    };
    cuts::Calls {
        block: items(&document.layout),
        subcells: document
            .subcells
            .iter()
            .map(|subcell| cuts::Defined {
                name: subcell.name.value.clone(),
                calls: items(&subcell.layout),
            })
            .collect(),
    }
}

/// A refusal of the crate `cuts` as a diagnostic of the diagram, at its
/// place in the text.
fn diagnostic(refusal: cuts::Refusal<Span>) -> Diagnostic {
    Diagnostic::new(refusal.at, refusal.message)
}

/// Each subcell of `document` that its call tree reaches, by its name, and
/// its level, whatever the variant, with its call, where its caller writes
/// it (`cuts::Calls::levels`): 1 where the block's own layout calls it,
/// k + 1 where a subcell of level k does. As reading holds each subcell
/// called once and no cycle of calls, the calls are a tree, and a subcell's
/// level is the same in every variant that draws it. A subcell that nothing
/// calls isn't here.
pub fn levels(document: &Document) -> BTreeMap<String, (usize, Span)> {
    calls_of(document).levels()
}

/// Each call of `document` whose subcell would stand at a level beyond
/// `depth`, the block's `subcell_depth`, which bounds the levels of its
/// subcells that its build draws (`ledare_block`): a diagnostic at the call,
/// naming the subcell, its caller and the depth that its block needs, in
/// every variant, as its level is the same in each
/// (`cuts::Calls::beyond`).
pub fn beyond(document: &Document, depth: usize) -> Vec<Diagnostic> {
    calls_of(document)
        .beyond(depth)
        .into_iter()
        .map(diagnostic)
        .collect()
}

/// `name` and the subcells that it calls, at every level, of `parts`, by
/// their names: the drawings inside its cut.
pub(crate) fn subtree<'a>(name: &'a str, parts: &BTreeMap<&'a str, &'a Part>) -> BTreeSet<&'a str> {
    let mut found = BTreeSet::new();
    let mut pending = vec![name];
    while let Some(at) = pending.pop() {
        if found.insert(at)
            && let Some(part) = parts.get(at)
        {
            pending.extend(part.subcells.iter().map(String::as_str));
        }
    }
    found
}

/// The subcells that `variant`, a layout's in a variant, calls, in the
/// order of its rows.
pub(crate) fn callees(variant: &Variant) -> Vec<String> {
    drawing(variant, Span::default())
        .calls
        .into_iter()
        .map(|call| call.subcell)
        .collect()
}

/// The devices that each `same_metal` of `block`, its own layout in a
/// variant, and of `subcells`, each subcell that it calls there, names
/// outside the rows of transistors that it may name (stick_format.md,
/// "Same metal"; decisions/routing.md, "A statement of the same metal
/// ..."), each a refusal at the statement, but a name that is no device of
/// `facts`, the block's, which the statement's own check refuses:
///
/// - the block's own layout may name a device that a row of transistors of
///   any diagram of the call tree draws, its own or a subcell's at any
///   level, as the subcells' devices are the block's, on its nets, and its
///   cell, where `Layout.finish` checks the statement, holds them all;
/// - a subcell names only devices of its own rows, so a group that another
///   diagram draws, one that it calls among them, is the block's own
///   layout's to state whole;
/// - a subcell may name part of a group that other diagrams draw too,
///   every member that its own rows draw, where the block's own layout
///   states the whole group at coverage "none".
///
/// It runs whatever else is refused, unlike [`check_tree`], as it ran in
/// each diagram's own checks before the block could name its subcells'
/// devices. A derived source, resolved alone, holds the same rule by
/// [`unrowed_same_metal_derived`].
pub(crate) fn unrowed_same_metal(
    block: &Variant,
    subcells: &[variant::Subcell],
    facts: &Facts,
) -> Vec<Diagnostic> {
    // Each diagram's name, the block's own layout first, and its variant.
    let diagrams: Vec<(String, &Variant)> =
        std::iter::once(("the block's own layout".to_string(), block))
            .chain(
                subcells
                    .iter()
                    .map(|s| (format!("the subcell `{}`", s.name), &s.variant)),
            )
            .collect();
    let mut found = Vec::new();
    for (k, (name, variant)) in diagrams.iter().enumerate() {
        // Each device that another diagram's row of transistors draws, the
        // first such diagram's name.
        let mut others: BTreeMap<&str, &str> = BTreeMap::new();
        for (o, (other, drawing)) in diagrams.iter().enumerate() {
            if o != k {
                for device in rowed(drawing) {
                    others.entry(device).or_insert(other.as_str());
                }
            }
        }
        found.extend(unrowed_in(
            name,
            variant,
            &others,
            k == 0,
            !subcells.is_empty(),
            Some(stated_none(block)),
            facts,
        ));
    }
    found
}

/// The members of each `same_metal` of `variant`, the block's own layout,
/// at coverage "none", which a subcell's statement over part of a group
/// needs of the whole group.
fn stated_none(variant: &Variant) -> Vec<BTreeSet<&str>> {
    (variant.statements.iter())
        .filter_map(|statement| match &statement.kind {
            StatementKind::SameMetal {
                devices,
                coverage: variant::Coverage::None,
            } => Some(devices.iter().map(String::as_str).collect()),
            _ => None,
        })
        .collect()
}

/// [`unrowed_same_metal`] of a derived source resolved alone
/// ([`crate::resolve::resolve_derived`]), `variant`, of the subcell named
/// `subcell`, or of the block's own layout where `None`, given `callees`,
/// the parts of the subcells that it calls, whose devices are the other
/// diagrams' that it may name, the block's own layout only. A subcell's
/// statement over part of a group isn't held to the block's own statement
/// of it whole, which a derived source alone doesn't know, and which the
/// whole file's check and the block's `Layout.finish` hold.
pub(crate) fn unrowed_same_metal_derived(
    variant: &Variant,
    subcell: Option<&str>,
    callees: &[Part],
    facts: &Facts,
) -> Vec<Diagnostic> {
    let names: Vec<String> = callees
        .iter()
        .map(|part| format!("the subcell `{}`", part.name))
        .collect();
    let mut others: BTreeMap<&str, &str> = BTreeMap::new();
    for (part, name) in callees.iter().zip(&names) {
        for device in &part.devices {
            others.entry(device.as_str()).or_insert(name.as_str());
        }
    }
    let name = subcell.map_or("the block's own layout".to_string(), |s| {
        format!("the subcell `{s}`")
    });
    let block = subcell.is_none();
    unrowed_in(
        &name,
        variant,
        &others,
        block,
        !callees.is_empty(),
        None,
        facts,
    )
}

/// The statements of the diagram called `diagram` in diagnostics ("the
/// subcell `core`", "the block's own layout"), whose layout in a variant is
/// `variant` and which places `instances` there, by its own rows of cells
/// or through the subcells that it calls ([`placed`]), that name a matched
/// group of a block that it doesn't place by its members' paths ("XC/M1"),
/// each a refusal at the statement: a statement covers its own drawing's
/// routing, so it names a group of a block that its drawing places, as a
/// diagram that names another's block would hold a group that its routing
/// may never reach, and a placed block whose rows the layout never draws.
pub(crate) fn unplaced_paths(
    diagram: &str,
    variant: &Variant,
    instances: &[String],
) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for statement in &variant.statements {
        let (devices, word) = match &statement.kind {
            StatementKind::SameMetal { devices, .. } => (devices, "same_metal"),
            StatementKind::AllowUnrelatedConductors { devices } => {
                (devices, "allow_unrelated_conductors")
            }
            _ => continue,
        };
        let blocks: BTreeSet<&str> = (devices.iter())
            .filter_map(|d| d.split_once('/').map(|(block, _)| block))
            .collect();
        for block in blocks {
            if !instances.iter().any(|i| i == block) {
                found.push(Diagnostic::new(
                    statement.range,
                    format!(
                        "`{word}` in {diagram} names a group of {block:?}, which it doesn't \
                         place: a statement covers its own drawing, and names a group of a \
                         block that its rows of cells place, or those of a subcell that it \
                         calls"
                    ),
                ));
            }
        }
    }
    found
}

/// The instances that `variant`, a diagram's layout in a variant, places:
/// those in its own rows of cells, and those that the subcells that it calls
/// own, of `parts`, which own their own callees'.
pub(crate) fn placed(variant: &Variant, parts: &[&Part]) -> Vec<String> {
    let mut found: Vec<String> = drawing(variant, Span::default())
        .instances
        .into_iter()
        .map(|instance| instance.name)
        .collect();
    let called = callees(variant);
    for part in parts.iter().filter(|p| called.contains(&p.name)) {
        found.extend(part.instances.iter().cloned());
    }
    found.sort();
    found.dedup();
    found
}

/// The devices in `variant`'s rows of transistors.
fn rowed(variant: &Variant) -> impl Iterator<Item = &str> {
    variant.things.iter().flat_map(|thing| match &thing.def {
        Def::Row(row) => row.pattern.devices().map(String::as_str).collect(),
        _ => Vec::new(),
    })
}

/// The refusals of [`unrowed_same_metal`] of one diagram, `variant`, named
/// `name`: `others` is each device that another diagram of the call tree
/// draws, by that diagram's name, which `variant` may name where it is the
/// block's own layout (`block`), `tree` whether it has subcells, and
/// `block_none` the members of each of the block's own layout's
/// statements of the same metal at coverage "none", None where unknown.
/// The rule is the crate `cuts`' (`same_metal_refused`), which a procedural
/// layout's host shares, over this diagram's rows of transistors and the
/// schematic's matched groups that ask for the same metal.
fn unrowed_in(
    name: &str,
    variant: &Variant,
    others: &BTreeMap<&str, &str>,
    block: bool,
    tree: bool,
    block_none: Option<Vec<BTreeSet<&str>>>,
    facts: &Facts,
) -> Vec<Diagnostic> {
    let rowed = cuts::Rowed {
        name,
        own: rowed(variant).collect(),
        others: others.clone(),
        block,
        tree,
        groups: (facts.groups.iter())
            .map(|g| cuts::MatchedGroup {
                members: g.members.iter().map(String::as_str).collect(),
                same_metal: g.equal_metal_coverage,
            })
            .collect(),
        block_none,
    };
    let statements: Vec<cuts::SameMetal<Span>> = (variant.statements.iter())
        .filter_map(|statement| match &statement.kind {
            StatementKind::SameMetal { devices, coverage } => Some(cuts::SameMetal {
                members: devices.clone(),
                none: *coverage == variant::Coverage::None,
                at: statement.range,
            }),
            _ => None,
        })
        .collect();
    let circuit = |device: &str| facts.devices.contains_key(device);
    cuts::same_metal_refused(&rowed, &statements, circuit, cuts::Words::Diagram)
        .into_iter()
        .map(diagnostic)
        .collect()
}

/// The checks across `document`'s call tree in a variant (stick_format.md,
/// "Subcells", "Each variant checks"), of `block`, its own layout there,
/// and `subcells`, each subcell that it calls there with its layout and
/// its part, against `facts`, the block's: the rules of the crate `cuts`
/// (`cuts::Tree::check`) over the call tree's [`summary`], each refusal at
/// its place in the text, then the front end's own: the placed blocks whose
/// groups each diagram's statements name by path, which it must place
/// ([`unplaced_paths`]), as a derived source's are checked too, and the
/// names that a subcell's derived source would bind twice
/// ([`bound_twice`]).
///
/// The rules: the block's layout and its subcells draw each device, and
/// place each instance, of the block's circuit exactly once between them,
/// but a capacitor that rows of capacitor units alone draw, which may stand
/// in part in several, each some of its units, as many in all as its
/// multiplier and, where it isn't square, all turned a quarter in the
/// block's frame or none; no pair is split between two diagrams, but one
/// whose members rows of units alone draw, of which each diagram that draws
/// units of a member draws as many of the other; a subcell is named after no
/// device or instance of the circuit; it pins, or passes through, each net
/// that crosses its cut, and pins no other, at every level; one that draws
/// a pair, itself or through its callees, has a real axis ([`Part::axis`])
/// and is turned no quarter; and it states no `pins_at`, and waives only a
/// matched group that it draws whole itself.
///
/// Only the subcells of the call tree in the variant are checked there
/// ([`active`]), as only they are drawn there.
pub(crate) fn check_tree(
    document: &Document,
    block: &Variant,
    subcells: &[variant::Subcell],
    facts: &Facts,
) -> Vec<Diagnostic> {
    let mut found: Vec<Diagnostic> = summary(document, block, subcells, facts)
        .check()
        .into_iter()
        .map(diagnostic)
        .collect();
    // The blocks whose groups each diagram's statements name by path: those
    // that it places, itself or through the subcells that it calls.
    let every: Vec<&Part> = subcells.iter().map(|s| &s.part).collect();
    found.extend(unplaced_paths(
        "the block's own layout",
        block,
        &placed(block, &every),
    ));
    for subcell in subcells {
        found.extend(unplaced_paths(
            &format!("the subcell `{}`", subcell.name),
            &subcell.variant,
            &subcell.part.instances,
        ));
    }
    found.extend(bound_twice(document, subcells));
    found
}

/// `document`'s call tree in a variant as the crate `cuts` reads it, of
/// `block`, its own layout there, and `subcells`, each subcell that it calls
/// there with its layout and its part, against `facts`, the block's
/// circuit: each layout's drawing, each item at its place in the text, and
/// each subcell's cut, its ports its part's, each with what joins it on the
/// other side of the cut, that the block's circuit or the metal of the
/// drawings outside it shows ([`metal_outside`]).
fn summary(
    document: &Document,
    block: &Variant,
    subcells: &[variant::Subcell],
    facts: &Facts,
) -> cuts::Tree<Span> {
    let drawings: Vec<(&str, &Variant)> = subcells
        .iter()
        .map(|s| (s.name.as_str(), &s.variant))
        .collect();
    let parts: BTreeMap<&str, &Part> = subcells
        .iter()
        .map(|s| (s.name.as_str(), &s.part))
        .collect();
    let cut = |subcell: &variant::Subcell| -> cuts::Cut<Span> {
        let part = &subcell.part;
        let at = document
            .subcell(&subcell.name)
            .map_or(Span::new(0, 0), |s| s.name.range);
        let metal = metal_outside(&subtree(&subcell.name, &parts), block, &drawings);
        let owned: BTreeSet<&str> = part
            .devices
            .iter()
            .chain(&part.instances)
            .map(String::as_str)
            .collect();
        let partial: BTreeMap<&str, i64> = (part.units.iter())
            .map(|(device, count)| (device.as_str(), *count))
            .collect();
        let ports = part
            .ports
            .iter()
            .map(|net| cuts::Port {
                net: net.clone(),
                why: outside(net, &owned, &partial, facts, &metal).unwrap_or_default(),
            })
            .collect();
        // Its wires', rails', columns', straps', and explicit `interface(...)` ports' pins.
        let mut pins: Vec<cuts::Item<Span>> = subcell
            .variant
            .things
            .iter()
            .filter_map(|thing| match &thing.def {
                Def::Wire(w) => Some((&w.net, w.pin.is_some(), thing.range)),
                Def::Rail(r) => Some((&r.net, r.pin.is_some(), thing.range)),
                Def::Column(c) => Some((&c.net, c.pin.is_some(), thing.range)),
                _ => None,
            })
            .chain(
                all_straps(&subcell.variant)
                    .map(|strap| (&strap.net, strap.pin.is_some(), strap.range)),
            )
            .filter(|&(_, pinned, _)| pinned)
            .map(|(net, _, range)| cuts::Item::new(net, range))
            .collect();
        if let Some(iface) = &subcell.variant.interface {
            for port in &iface.ports {
                pins.push(cuts::Item::new(&port.name, port.range));
            }
        }
        let mut pass_throughs = Vec::new();
        let mut statements = Vec::new();
        for statement in &subcell.variant.statements {
            match &statement.kind {
                StatementKind::PassThrough { ports, .. } => pass_throughs.extend(
                    ports
                        .iter()
                        .map(|port| cuts::Item::new(port, statement.range)),
                ),
                StatementKind::PinsAt { .. } => {
                    statements.push(cuts::Statement::PinsAt(statement.range))
                }
                StatementKind::AllowUnrelatedConductors { devices } => {
                    statements.push(cuts::Statement::Waiver {
                        members: devices.clone(),
                        at: statement.range,
                    })
                }
                _ => {}
            }
        }
        cuts::Cut {
            name: subcell.name.clone(),
            drawing: drawing(&subcell.variant, at),
            ports,
            pins,
            pass_throughs,
            axis: part.axis,
            left_to_right_devices: part.left_to_right_devices.iter().cloned().collect(),
            top_to_bottom_devices: part.top_to_bottom_devices.iter().cloned().collect(),
            statements,
        }
    };
    cuts::Tree {
        has_subcells: !document.subcells.is_empty(),
        devices: facts
            .devices
            .iter()
            .map(|(name, device)| (name.clone(), device.kind.what().to_string()))
            .collect(),
        capacitors: facts.capacitors.clone(),
        pairs: facts.pairs.clone(),
        block: drawing(block, document.layout.range),
        subcells: subcells.iter().map(cut).collect(),
    }
}

/// Each name of a subcell's own of `subcells`, a formula's or a label's,
/// that is a top-level formula that its top-level formulas read (its
/// `globals`), which its derived source, printed apart, would bind twice
/// ([`crate::print::derived`]): a diagnostic at the name.
fn bound_twice(document: &Document, subcells: &[variant::Subcell]) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    let called = subcells.iter().filter_map(|s| document.subcell(&s.name));
    for subcell in called {
        let own = subcell
            .formulas
            .iter()
            .map(|b| (b.name.value.clone(), b.name.range))
            .chain(
                definitions_in(&subcell.layout)
                    .into_iter()
                    .map(|(name, _, range)| (name, range)),
            );
        for (name, range) in own {
            if subcell.globals.contains(&name) {
                found.push(Diagnostic::new(
                    range,
                    format!(
                        "`{name}` is the subcell `{}`'s own, and a top-level formula that its \
                         top-level formulas read: printed apart, as its derived source, the \
                         subcell would bind `{name}` twice, so rename its own",
                        subcell.name.value
                    ),
                ));
            }
        }
    }
    found
}
