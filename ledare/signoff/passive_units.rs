// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The units of a cell's PDK resistors and MIM capacitors, each of a device
//! of its module, as passive_units.py found them (proposals/done/layout_in_rust.md,
//! step 15c), which passive_units.py calls through an extension of its own,
//! `ledare.signoff._passive_units`, and which the routing over resistors
//! reads; the matching test reads them through passive_units.py, which
//! keeps its API.
//!
//! A strip's device is the resistor of the cell's module between its
//! heads' nets; a plate's, the capacitor of the module from the top plate's
//! net to its bottom plate's. A unit is an error if no device of its module
//! is on its nets, or more than one is, but for dummies, devices whose two
//! ends are one net, which are told apart by their size, and pooled where
//! they are of one size. So is a device, or a pool of dummies, of which the
//! cell has other than its multipliers of units. The strips and plates are
//! the crate `passive_shapes`', of each placed cell's shapes as
//! passive_units.py gives them, flat, where they are in the top cell. A
//! strip's heads' cuts are found by where they lie, so that a cell of many
//! strips and cuts costs their counts, not their product
//! (`each_cut_is_held_to_the_heads_near_it`).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use circuit_rust_proto::ledare::{Module, Package, PdkCapacitor, PdkResistor, device, module};
use geometry::{Rect, Region, Within};
use passive_shapes::Direction;
use pdk_rust_proto::ledare::LayoutRules;

/// A unit's kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Resistor,
    Capacitor,
}

/// A shape as passive_units.py gives it: its layer, its rectangle where it
/// is in the top cell, and its net, "" for none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    pub layer: String,
    pub rect: Rect,
    pub net: String,
}

/// A cell placed in the top cell, at any level, the top's own among them,
/// as passive_units.py gives it of `Cell.walk`, but those drawn elsewhere:
/// its path, its name, whether its placement turns it a quarter, the
/// plates whose turn it records, each where it is in the top cell with its
/// device, and its shapes, flat.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Placed {
    pub path: String,
    pub name: String,
    pub quarter: bool,
    pub recorded: Vec<(Rect, String)>,
    pub shapes: Vec<Shape>,
}

/// A strip of a PDK resistor, or a top plate of a MIM capacitor, where it
/// is in the cell (passive_units.py's `Unit`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    pub path: String,
    pub module: String,
    pub device: String,
    pub kind: Kind,
    pub body: Rect,
    pub direction: Option<Direction>,
    /// The side of a strip's body that its device's terminal a is on:
    /// "left", "right", "bottom" or "top".
    pub a_side: Option<&'static str>,
    pub contacts: Vec<usize>,
    pub head: String,
    pub well: Within,
    pub region: Option<usize>,
    pub over: Option<Vec<String>>,
    pub dummy: bool,
}

/// Shapes of a cell that aren't units of one device, or devices with other
/// than their multiplier of units in the cell (passive_units.py's
/// `UnitError`): the cell, and each problem in its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitError {
    pub cell: String,
    pub problems: Vec<String>,
}

/// Why a cell's units can't be found: its problems, or the layout rules,
/// whose bytes don't decode and encode back to themselves, which the
/// Python's `passive_shapes` refused where it first read a placed cell's
/// passives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    Units(UnitError),
    Rules,
}

impl UnitError {
    /// Its words, as passive_units.py's `UnitError` wrote them.
    pub fn words(&self) -> String {
        format!(
            "{}: its passives aren't the schematic's resistors and capacitors:\n  {}",
            self.cell,
            self.problems.join("\n  ")
        )
    }
}

/// A problem of the cell at `where_`: its place, then `said`.
fn problem(where_: &str, said: String) -> String {
    format!("{where_}{said}")
}

/// A strip's ends, its start's first, by the way its current runs.
fn ends(direction: Direction) -> (&'static str, &'static str) {
    match direction {
        Direction::X => ("left", "right"),
        Direction::Y => ("bottom", "top"),
    }
}

/// A device of a module as its units are matched to it: its ends' nets,
/// its cell, its width and length, and its multiplier.
struct Passive<'a> {
    a: &'a str,
    b: &'a str,
    cell: &'a str,
    size: (i128, i128),
    multiplier: i32,
}

fn resistor(r: &PdkResistor) -> Passive<'_> {
    Passive {
        a: &r.a,
        b: &r.b,
        cell: &r.cell,
        size: (i128::from(r.width_nm), i128::from(r.length_nm)),
        multiplier: r.multiplier,
    }
}

fn capacitor(c: &PdkCapacitor) -> Passive<'_> {
    Passive {
        a: &c.a,
        b: &c.b,
        cell: &c.cell,
        size: (i128::from(c.width_nm), i128::from(c.length_nm)),
        multiplier: c.multiplier,
    }
}

/// The dummies of `devices` that share their net and their size with
/// another, by name, each with the first of its pool by name, which stands
/// for them all.
fn pools<'a>(devices: &BTreeMap<&'a str, Passive<'a>>) -> HashMap<&'a str, &'a str> {
    let mut pools: BTreeMap<(&str, i128, i128), Vec<&str>> = BTreeMap::new();
    for (name, d) in devices {
        if d.a == d.b {
            pools
                .entry((d.a, d.size.0, d.size.1))
                .or_default()
                .push(name);
        }
    }
    pools
        .into_values()
        .filter(|names| names.len() > 1)
        .flat_map(|names| {
            let first = names[0];
            names.into_iter().map(move |name| (name, first))
        })
        .collect()
}

/// The devices of a kind of a module by the nets of their ends, as a unit
/// finds them, and the first of each nets' by its size, by name, so that a
/// unit reads its own, not every device of the module
/// (`each_unit_reads_its_own_devices`); and each one's cell and size.
struct Devices<'a> {
    by_nets: HashMap<(&'a str, &'a str), BTreeSet<&'a str>>,
    by_size: HashMap<SizedBy<'a>, &'a str>,
    made: HashMap<&'a str, (&'a str, (i128, i128))>,
    none: BTreeSet<&'a str>,
}

impl<'a> Devices<'a> {
    /// `devices` by `key`, the nets of a device's ends as a unit reads
    /// them.
    fn of(
        devices: &BTreeMap<&'a str, Passive<'a>>,
        key: impl Fn(&Passive<'a>) -> (&'a str, &'a str),
    ) -> Devices<'a> {
        let mut by_nets: HashMap<(&str, &str), BTreeSet<&str>> = HashMap::new();
        let mut by_size: HashMap<SizedBy, &str> = HashMap::new();
        let mut made: HashMap<&str, (&str, (i128, i128))> = HashMap::new();
        for (&name, d) in devices {
            by_nets.entry(key(d)).or_default().insert(name);
            by_size.entry((key(d), d.size)).or_insert(name);
            made.insert(name, (d.cell, d.size));
        }
        Devices {
            by_nets,
            by_size,
            made,
            none: BTreeSet::new(),
        }
    }

    /// The devices whose ends are on `nets`, by name.
    fn on(&self, nets: (&'a str, &'a str)) -> &BTreeSet<&'a str> {
        looked();
        self.by_nets.get(&nets).unwrap_or(&self.none)
    }

    /// The device of a unit of `size` whose ends are on `nets`: the one;
    /// of dummies, whose ends are one net (`dummies`), the first of its
    /// size by name, or the first of its pool where several are; or what is
    /// wrong with it, to follow the unit's place in an error: of capacitors
    /// that it can't tell apart, all of one cell and size, what to write,
    /// one capacitor, which a layout may draw in several subcells and fill
    /// exclusions (docs/intents.md).
    fn matched(
        &self,
        nets: (&'a str, &'a str),
        pools: &HashMap<&'a str, &'a str>,
        size: (i128, i128),
        between: &str,
        kind: &str,
        dummies: bool,
    ) -> Result<&'a str, String> {
        let candidates = self.on(nets);
        match candidates.len() {
            0 => return Err(format!("{between} is no {kind} of the module")),
            1 => return Ok(candidates.iter().next().copied().expect("one candidate")),
            _ => {}
        }
        let names = || {
            candidates
                .iter()
                .copied()
                .collect::<Vec<&str>>()
                .join(" or ")
        };
        if !dummies {
            let made: BTreeSet<_> = candidates
                .iter()
                .filter_map(|name| self.made.get(name))
                .collect();
            let advice = if kind == "capacitor" && made.len() == 1 {
                let apart = if candidates.len() == 2 {
                    "the two"
                } else {
                    "them"
                };
                format!(
                    "; they are of one cell and size, so write one capacitor with their \
                     multipliers' sum, which a layout may draw in several subcells and fill \
                     exclusions, unless an intent needs {apart} apart"
                )
            } else {
                String::new()
            };
            return Err(format!(
                "{between} is {}, which are on the same nets: the units of parallel {kind}s \
                 can't be told apart{advice}",
                names()
            ));
        }
        let Some(&sized) = self.by_size.get(&(nets, size)) else {
            return Err(format!(
                "{between} is {}, none of them of its size",
                names()
            ));
        };
        Ok(pools.get(sized).copied().unwrap_or(sized))
    }
}

/// A device's ends' nets and its size, by which a dummy is found.
type SizedBy<'a> = ((&'a str, &'a str), (i128, i128));

/// The nets of a resistor's ends as a strip reads them, either way round.
fn either_way<'a>(a: &'a str, b: &'a str) -> (&'a str, &'a str) {
    if a <= b { (a, b) } else { (b, a) }
}

/// The conductors above each capacitor layout's top plate, by its layer,
/// bottom up: its cut's, and those that cuts join above it.
fn above(rules: &LayoutRules) -> HashMap<&str, Vec<String>> {
    let mut stack: Vec<&str> = Vec::new();
    for cut in &rules.cuts {
        if !stack.contains(&cut.above.as_str()) {
            stack.push(&cut.above);
        }
    }
    let mut found = HashMap::new();
    for c in &rules.capacitors {
        let top = rules
            .cuts
            .iter()
            .find(|cut| cut.name == c.plate_cut)
            .map_or("", |cut| cut.above.as_str());
        let over = match stack.iter().position(|layer| *layer == top) {
            Some(at) => stack[at..].iter().map(|s| (*s).to_owned()).collect(),
            None => Vec::new(),
        };
        found.insert(c.plate.as_str(), over);
    }
    found
}

/// The cuts of a cell's shapes that join a resistor's heads, by where
/// they start along x, so that those within a head, which start within
/// it, are found by a search.
struct Cuts {
    /// Each cut's rectangle and its index, by x0.
    by_x: Vec<(Rect, usize)>,
}

impl Cuts {
    fn of(shapes: &[Shape], layers: &BTreeSet<&str>) -> Cuts {
        let mut by_x: Vec<(Rect, usize)> = shapes
            .iter()
            .enumerate()
            .filter(|(_, s)| layers.contains(s.layer.as_str()))
            .map(|(k, s)| (s.rect, k))
            .collect();
        by_x.sort_by_key(|(r, k)| (r.x0, *k));
        Cuts { by_x }
    }

    /// How many cuts lie within any of `heads`: each counted once.
    fn within(&self, heads: &[Rect]) -> usize {
        let mut found = BTreeSet::new();
        for head in heads {
            let from = self.by_x.partition_point(|(r, _)| r.x0 < head.x0);
            for (cut, k) in &self.by_x[from..] {
                count();
                if cut.x0 > head.x1 {
                    break;
                }
                if head.contains(cut) {
                    found.insert(*k);
                }
            }
        }
        found.len()
    }
}

/// Every resistor's strip and capacitor's top plate of the cell `cell`
/// and of the cells placed in it, `placed`, flat, by path and then from the
/// bottom left; `wells` the cell's n-wells, flat, `package` the circuit,
/// whose modules the cells are named after, and `rules` the PDK's layout
/// rules. A [`UnitError`] lists every shape that isn't a unit of exactly
/// one device or pool of dummies, and every device or pool of a cell whose
/// units there are other than its multipliers.
pub fn units(
    cell: &str,
    placed: &[Placed],
    wells: &[Rect],
    package: &Package,
    rules: &LayoutRules,
) -> Result<Vec<Unit>, UnitError> {
    units_of(cell, placed, wells, package, Some(rules)).map_err(|refused| match refused {
        Refused::Units(error) => error,
        Refused::Rules => unreachable!("the rules are read"),
    })
}

/// As [`units`], reading the circuit's modules from `modules`, a map by
/// name holding the last module of each name in the package.
pub fn units_with_modules(
    cell: &str,
    placed: &[Placed],
    wells: &[Rect],
    modules: &HashMap<&str, &Module>,
    rules: &LayoutRules,
) -> Result<Vec<Unit>, UnitError> {
    units_of_with_modules(cell, placed, wells, modules, Some(rules)).map_err(
        |refused| match refused {
            Refused::Units(error) => error,
            Refused::Rules => unreachable!("the rules are read"),
        },
    )
}

/// [`units`] of `rules` where they could be read, else None: refused
/// ([`Refused::Rules`]) at the first placed cell whose module the circuit
/// has, as the Python's `passive_shapes` refused them there.
pub fn units_of(
    cell: &str,
    placed: &[Placed],
    wells: &[Rect],
    package: &Package,
    read: Option<&LayoutRules>,
) -> Result<Vec<Unit>, Refused> {
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    units_of_with_modules(cell, placed, wells, &modules, read)
}

/// As [`units_of`], reading the circuit's modules from `modules`, a map by
/// name holding the last module of each name in the package.
pub fn units_of_with_modules(
    cell: &str,
    placed: &[Placed],
    wells: &[Rect],
    modules: &HashMap<&str, &Module>,
    read: Option<&LayoutRules>,
) -> Result<Vec<Unit>, Refused> {
    let unread = LayoutRules::default();
    let rules = read.unwrap_or(&unread);
    let wells = Region::new(wells.to_vec());
    let heads: BTreeSet<&str> = rules.resistors.iter().map(|r| r.head.as_str()).collect();
    let cut_layers: BTreeSet<&str> = rules
        .cuts
        .iter()
        .filter(|c| c.below.iter().any(|b| heads.contains(b.as_str())))
        .map(|c| c.name.as_str())
        .collect();
    let above = above(rules);
    let resistor_layers: Vec<(&str, &str)> = rules
        .resistors
        .iter()
        .map(|r| (r.body.as_str(), r.head.as_str()))
        .collect();
    let capacitor_layers: Vec<(&str, &str)> = rules
        .capacitors
        .iter()
        .map(|c| (c.plate.as_str(), c.bottom.as_str()))
        .collect();
    let mut found: Vec<Unit> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    for at in placed {
        let where_: String = if at.path.is_empty() {
            at.name.clone()
        } else {
            format!("{} ({})", at.path, at.name)
        };
        let recorded: HashMap<Rect, &str> =
            at.recorded.iter().map(|(r, d)| (*r, d.as_str())).collect();
        let Some(module) = modules.get(at.name.as_str()).copied() else {
            problems.push(problem(
                &where_,
                format!(": the circuit has no module {}", at.name),
            ));
            continue;
        };
        if read.is_none() {
            return Err(Refused::Rules);
        }
        let devices = match &module.body {
            Some(module::Body::Netlist(netlist)) => netlist.devices.as_slice(),
            _ => &[],
        };
        let mut resistors: BTreeMap<&str, Passive> = BTreeMap::new();
        let mut capacitors: BTreeMap<&str, Passive> = BTreeMap::new();
        // Each kind's devices in the netlist's order, for the counts.
        let mut ordered: Vec<(&str, i32)> = Vec::new();
        let mut ordered_capacitors: Vec<(&str, i32)> = Vec::new();
        for d in devices {
            match &d.kind {
                Some(device::Kind::PdkResistor(r)) => {
                    resistors.insert(&d.name, resistor(r));
                }
                Some(device::Kind::PdkCapacitor(c)) => {
                    capacitors.insert(&d.name, capacitor(c));
                }
                Some(
                    device::Kind::Mosfet(_)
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
                | None => {}
            }
        }
        for (name, r) in &resistors {
            ordered.push((name, r.multiplier));
        }
        for (name, c) in &capacitors {
            ordered_capacitors.push((name, c.multiplier));
        }
        let mut pools = pools(&resistors);
        pools.extend(self::pools(&capacitors));
        let resistors_by = Devices::of(&resistors, |r| either_way(r.a, r.b));
        let capacitors_by = Devices::of(&capacitors, |c| (c.a, c.b));
        let shapes = &at.shapes;
        let view: Vec<passive_shapes::Shape> = shapes
            .iter()
            .map(|s| passive_shapes::Shape {
                layer: &s.layer,
                rect: s.rect,
                net: &s.net,
            })
            .collect();
        let cuts = Cuts::of(shapes, &cut_layers);
        let mut own: Vec<Unit> = Vec::new();
        let (strips, wrong) = passive_shapes::strips(&view, &resistor_layers);
        for (k, p) in wrong {
            problems.push(problem(
                &where_,
                format!(": resistor body at {}: {p}", shapes[k].rect),
            ));
        }
        for strip in strips {
            let body = shapes[strip.body].rect;
            let (a, b) = (
                shapes[strip.start[0]].net.as_str(),
                shapes[strip.end[0]].net.as_str(),
            );
            // Of 128 bits, as Python's ints held a strip's sides past 64.
            let (width, height) = body.spans();
            let size = match strip.direction {
                Direction::X => (height, width),
                Direction::Y => (width, height),
            };
            let name = match resistors_by.matched(
                either_way(a, b),
                &pools,
                size,
                &format!(" (between {a} and {b})"),
                "resistor",
                a == b,
            ) {
                Ok(name) => name,
                Err(wrong) => {
                    problems.push(problem(
                        &where_,
                        format!(": resistor body at {body}{wrong}"),
                    ));
                    continue;
                }
            };
            let r = &resistors[name];
            let (first, second) = ends(strip.direction);
            let a_side = (r.a != r.b).then_some(if a == r.a { first } else { second });
            let heads_of =
                |end: &[usize]| -> Vec<Rect> { end.iter().map(|&h| shapes[h].rect).collect() };
            let contacts = vec![
                cuts.within(&heads_of(&strip.start)),
                cuts.within(&heads_of(&strip.end)),
            ];
            let (well, region) = wells.lying(&body);
            own.push(Unit {
                path: at.path.clone(),
                module: at.name.clone(),
                device: name.to_owned(),
                kind: Kind::Resistor,
                body,
                direction: Some(strip.direction),
                a_side,
                contacts,
                head: shapes[strip.start[0]].layer.clone(),
                well,
                region,
                over: None,
                dummy: r.a == r.b,
            });
        }
        // Every pair of plate and bottom layers that the PDK declares reads
        // each shape of its plate layer, and a pair under which a shape is
        // no capacitor's is refused, even where another pair finds it one.
        // `finish` reserves a rectangle only for a pair that matches a pool
        // (layout/draw/finishing_units.rs, `Pools::plates`), so the two agree
        // only where a PDK declares one bottom layer for each plate layer, as
        // both shipped PDKs do (decisions/layout_library.md, "A layout
        // flattens each subcell of its stick diagram as `finish`'s last step,
        // ...").
        let (plates, wrong) = passive_shapes::plates(&view, &capacitor_layers);
        for (k, p) in wrong {
            problems.push(problem(
                &where_,
                format!(
                    ": top plate of {} at {} is {p}",
                    shapes[k].net, shapes[k].rect
                ),
            ));
        }
        for plate in plates {
            let (top, bottom) = (&shapes[plate.top], &shapes[plate.bottoms[0]]);
            let across = recorded.contains_key(&top.rect) != at.quarter;
            let (w, h) = top.rect.spans();
            let sized = if across { (h, w) } else { (w, h) };
            let name = match capacitors_by.matched(
                (top.net.as_str(), bottom.net.as_str()),
                &pools,
                sized,
                &format!(" (from {} to {})", top.net, bottom.net),
                "capacitor",
                top.net == bottom.net,
            ) {
                Ok(name) => name,
                Err(wrong) => {
                    problems.push(problem(
                        &where_,
                        format!(": top plate at {}{wrong}", top.rect),
                    ));
                    continue;
                }
            };
            let misread = recorded
                .get(&top.rect)
                .copied()
                .filter(|&named| pools.get(named).copied().unwrap_or(named) != name);
            if let Some(named) = misread {
                problems.push(problem(
                    &where_,
                    format!(
                        ": top plate at {} is {named}'s, as the cell records its turn, but is \
                         read as {name}'s, of another size in its own frame",
                        top.rect
                    ),
                ));
                continue;
            }
            let (well, region) = wells.lying(&top.rect);
            let c = &capacitors[name];
            own.push(Unit {
                path: at.path.clone(),
                module: at.name.clone(),
                device: name.to_owned(),
                kind: Kind::Capacitor,
                body: top.rect,
                direction: None,
                a_side: None,
                contacts: Vec::new(),
                head: String::new(),
                well,
                region,
                over: Some(above.get(top.layer.as_str()).cloned().unwrap_or_default()),
                dummy: c.a == c.b,
            });
        }
        problems.extend(miscounted(
            &where_,
            &own,
            ordered.iter().chain(&ordered_capacitors),
            &pools,
        ));
        found.extend(own);
    }
    if !problems.is_empty() {
        return Err(Refused::Units(UnitError {
            cell: cell.to_owned(),
            problems,
        }));
    }
    found.sort_by(|a, b| (&a.path, a.body.y0, a.body.x0).cmp(&(&b.path, b.body.y0, b.body.x0)));
    Ok(found)
}

/// The devices of a cell, each pool of dummies as one, whose units in
/// `own` are other than their multipliers, each in words.
fn miscounted<'a>(
    where_: &str,
    own: &[Unit],
    devices: impl Iterator<Item = &'a (&'a str, i32)>,
    pools: &HashMap<&str, &str>,
) -> Vec<String> {
    let mut counts: HashMap<&str, i64> = HashMap::new();
    for unit in own {
        *counts.entry(unit.device.as_str()).or_default() += 1;
    }
    let mut expected: BTreeMap<&str, i64> = BTreeMap::new();
    let mut members: HashMap<&str, Vec<&str>> = HashMap::new();
    for &(name, multiplier) in devices {
        let first = pools.get(name).copied().unwrap_or(name);
        *expected.entry(first).or_default() += i64::from(multiplier);
        members.entry(first).or_default().push(name);
    }
    let mut problems = Vec::new();
    for (name, multiplier) in expected {
        let count = counts.get(name).copied().unwrap_or(0);
        if count != multiplier {
            let what = if multiplier == 1 { "unit" } else { "units" };
            let mut who = members[name].clone();
            who.sort_unstable();
            let has = if who.len() > 1 { "have" } else { "has" };
            problems.push(problem(
                where_,
                format!(
                    ": {} {has} {multiplier} {what} in the schematic but {count} in the cell",
                    who.join(" and ")
                ),
            ));
        }
    }
    problems
}

#[cfg(test)]
thread_local! {
    /// How many cuts have been held to a head, for
    /// `each_cut_is_held_to_the_heads_near_it`.
    static COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many times a unit has looked its devices up, for
    /// `each_unit_reads_its_own_devices`.
    static LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn count() {
    #[cfg(test)]
    COUNT.with(|c| c.set(c.get() + 1));
}

fn looked() {
    #[cfg(test)]
    LOOKED.with(|c| c.set(c.get() + 1));
}

#[cfg(test)]
#[path = "passive_units_tests.rs"]
mod tests;
