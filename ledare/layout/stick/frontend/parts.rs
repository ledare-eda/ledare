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
//!
//! The calls are the tree: the block's own layout calls the subcells of
//! level 1, and a subcell of level k those of level k + 1, each subcell
//! called once in the file, which reading holds, so that its level is the
//! same in every variant that draws it ([`levels`]). The block's
//! `subcell_depth` bounds the levels ([`beyond`]).
//!
//! [`check_tree`] holds the call tree together in a variant: the block's
//! layout and its subcells draw each device and place each instance exactly
//! once between them; each net that crosses a cut is pinned or passed
//! through by the subcell, at every level, which pins no other; no pair is
//! split between two diagrams, and a subcell that draws one, itself or
//! through its callees, has a real axis; and what a subcell can't state
//! yet, or states for more than its own, is refused.

use std::collections::{BTreeMap, BTreeSet};

use buffa::Message;
use formulas::Diagnostic;
use part_rust_proto::ledare::stick::Part as PartMessage;

use crate::checks::all_straps;
use crate::document::{self as doc, Document, Span, Spanned};
use crate::edit::definitions_in;
use crate::evaluate::Switches;
use crate::facts::Facts;
use crate::variant::{self, Def, StatementKind, Variant};

/// A subcell's part in a variant: a cut of its block's circuit
/// (`ledare.stick.Part`, expansion/part.proto).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Part {
    /// The subcell's name, its `def`'s.
    pub name: String,
    /// The devices that it owns, sorted: those in its rows, and those that
    /// the subcells that it calls own.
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
    /// joins it.
    pub fn of(
        name: &str,
        variant: &Variant,
        callees: &[&Part],
        facts: &Facts,
        metal: &BTreeMap<String, String>,
    ) -> Part {
        let drawn = Drawn::of(variant);
        let mut devices: Vec<String> = drawn.devices.iter().map(|(d, _)| d.clone()).collect();
        let mut instances: Vec<String> = drawn.instances.iter().map(|(i, _)| i.clone()).collect();
        let mut subcells: Vec<String> = drawn.subcells.iter().map(|(s, _)| s.clone()).collect();
        let mut joined: BTreeSet<String> =
            metal_nets(variant).into_iter().map(String::from).collect();
        for callee in callees.iter().filter(|c| subcells.contains(&c.name)) {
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
        for name in drawn.devices.iter().chain(&drawn.instances).map(|(n, _)| n) {
            if let Some(device) = facts.devices.get(name) {
                joined.extend(device.nets().into_iter().map(String::from));
            }
        }
        let ports = joined
            .into_iter()
            .filter(|net| outside(net, &owned, facts, metal).is_some())
            .collect();
        Part {
            name: name.to_string(),
            devices,
            instances,
            subcells,
            ports,
            axis: axis(variant, callees),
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
            ..Default::default()
        }
    }

    /// The part that `bytes`, a binary `ledare.stick.Part`, holds.
    pub fn decode(bytes: &[u8]) -> Result<Part, String> {
        let message = PartMessage::decode_from_slice(bytes)
            .map_err(|e| format!("not a binary ledare.stick.Part: {e}"))?;
        Ok(Part {
            name: message.name,
            devices: message.devices,
            instances: message.instances,
            subcells: message.subcells,
            ports: message.ports,
            axis: message.axis,
        })
    }
}

/// What joins `net` on the other side of the cut of a part that owns
/// `owned`, in words: that it is a port of the block; or the first device or
/// instance by name that it doesn't own and that has a terminal on `net`; or
/// the drawing of the rest of the call tree that carries metal of `net`
/// first, of `metal` ([`metal_outside`]); `None` where nothing does.
fn outside(
    net: &str,
    owned: &BTreeSet<&str>,
    facts: &Facts,
    metal: &BTreeMap<String, String>,
) -> Option<String> {
    if facts.ports.contains_key(net) {
        return Some("it is a port of the block".to_string());
    }
    let device = facts
        .devices
        .iter()
        .find(|(name, device)| !owned.contains(name.as_str()) && device.nets().contains(net));
    if let Some((name, _)) = device {
        return Some(format!("{name:?}, which it doesn't own, joins it"));
    }
    metal
        .get(net)
        .map(|drawing| format!("{drawing} draws metal of it"))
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

/// What a layout draws in a variant, each with the range of the row that
/// draws it: the devices of its rows and passive rows, the instances of its
/// rows of cells, and the subcells that its rows of cells call.
struct Drawn {
    devices: Vec<(String, Span)>,
    instances: Vec<(String, Span)>,
    subcells: Vec<(String, Span)>,
}

impl Drawn {
    fn of(variant: &Variant) -> Drawn {
        let mut drawn = Drawn {
            devices: Vec::new(),
            instances: Vec::new(),
            subcells: Vec::new(),
        };
        for thing in &variant.things {
            let range = thing.range;
            match &thing.def {
                Def::Row(variant::Row { pattern, .. })
                | Def::Resistors(variant::Resistors { pattern, .. })
                | Def::Capacitors(variant::Capacitors { pattern, .. }) => drawn
                    .devices
                    .extend(pattern.devices().map(|d| (d.clone(), range))),
                Def::Cells(cells) => match &cells.subcell {
                    Some(subcell) => drawn.subcells.push((subcell.clone(), range)),
                    None => drawn
                        .instances
                        .extend(cells.pattern.devices().map(|d| (d.clone(), range))),
                },
                _ => {}
            }
        }
        drawn
    }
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
            | Def::Resistors(variant::Resistors { pattern, .. }) => pattern.right.is_some(),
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

/// Each subcell of `document` that its call tree reaches, by its name, and
/// its level, whatever the variant: 1 where the block's own layout calls
/// it, k + 1 where a subcell of level k does, and its call, where its
/// caller writes it. As reading holds each subcell called once and no
/// cycle of calls, the calls are a tree, and a subcell's level is the same
/// in every variant that draws it. A subcell that nothing calls isn't here.
pub fn levels(document: &Document) -> BTreeMap<String, (usize, Span)> {
    let mut found: BTreeMap<String, (usize, Span)> = BTreeMap::new();
    let mut pending: Vec<(&Spanned<String>, usize)> =
        calls(&document.layout).map(|name| (name, 1)).collect();
    while let Some((name, level)) = pending.pop() {
        if found.contains_key(&name.value) {
            continue;
        }
        found.insert(name.value.clone(), (level, name.range));
        if let Some(subcell) = document.subcell(&name.value) {
            pending.extend(calls(&subcell.layout).map(|callee| (callee, level + 1)));
        }
    }
    found
}

/// Each call of `document` whose subcell would stand at a level beyond
/// `depth`, the block's `subcell_depth`, which bounds the levels of its
/// subcells that its build draws (`ledare_block`): a diagnostic at the call,
/// naming the subcell, its caller and the depth that its block needs, in
/// every variant, as its level is the same in each ([`levels`]).
pub fn beyond(document: &Document, depth: usize) -> Vec<Diagnostic> {
    let levels = levels(document);
    let deepest = levels.values().map(|(level, _)| *level).max().unwrap_or(0);
    let mut found: Vec<Diagnostic> = Vec::new();
    for subcell in &document.subcells {
        for callee in calls(&subcell.layout) {
            let Some(&(level, _)) = levels.get(&callee.value) else {
                continue;
            };
            if level > depth {
                found.push(Diagnostic::new(
                    callee.range,
                    format!(
                        "`{}()` is called from the subcell `{}`, at level {level} of the \
                         block's subcells, but the block's `subcell_depth` is {depth}, the \
                         levels that its build draws: nesting {deepest} levels deep needs \
                         `subcell_depth = {deepest}` on the block (`ledare_block`)",
                        callee.value, subcell.name.value
                    ),
                ));
            }
        }
    }
    found.sort_by_key(|d| (d.range.start, d.range.end));
    found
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
    Drawn::of(variant)
        .subcells
        .into_iter()
        .map(|(name, _)| name)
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
///   layout's to state.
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
            facts,
        ));
    }
    found
}

/// [`unrowed_same_metal`] of a derived source resolved alone
/// ([`crate::resolve::resolve_derived`]), `variant`, of the subcell named
/// `subcell`, or of the block's own layout where `None`, given `callees`,
/// the parts of the subcells that it calls, whose devices are the other
/// diagrams' that it may name, the block's own layout only.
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
    unrowed_in(&name, variant, &others, block, !callees.is_empty(), facts)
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
    let mut found: Vec<String> = Drawn::of(variant)
        .instances
        .into_iter()
        .map(|(instance, _)| instance)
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
/// block's own layout (`block`), and `tree` whether it has subcells.
fn unrowed_in(
    name: &str,
    variant: &Variant,
    others: &BTreeMap<&str, &str>,
    block: bool,
    tree: bool,
    facts: &Facts,
) -> Vec<Diagnostic> {
    let own: BTreeSet<&str> = rowed(variant).collect();
    let mut found = Vec::new();
    for statement in &variant.statements {
        let StatementKind::SameMetal { devices, .. } = &statement.kind else {
            continue;
        };
        for device in devices.iter().filter(|d| facts.devices.contains_key(*d)) {
            if own.contains(device.as_str()) {
                continue;
            }
            let message = match others.get(device.as_str()) {
                Some(_) if block => continue,
                Some(other) => format!(
                    "`same_metal` in {name} names {device:?}, which {other} draws: a subcell \
                     states the same metal of a group that its own rows draw whole, and one \
                     that other diagrams draw is the block's own layout's to state, as its \
                     cell holds every diagram's gates"
                ),
                None if block && tree => format!(
                    "{device:?} is in no row of transistors of the block's own layout or of \
                     its subcells"
                ),
                None => format!("{device:?} is in no row of transistors of the diagram"),
            };
            found.push(Diagnostic::new(statement.range, message));
        }
    }
    found
}

/// The checks across `document`'s call tree in a variant (stick_format.md,
/// "Subcells", "Each variant checks"), of `block`, its own layout there,
/// and `subcells`, each subcell that it calls there with its layout and
/// its part, against `facts`, the block's:
///
/// - the block's layout and its subcells draw each device, and place each
///   instance, of the block's circuit in exactly one diagram: a device that
///   two draw is refused at the second's row, and one that none draws at
///   the block's layout (proposals/stick_hierarchy.md, "What a subcell is
///   drawn and checked against"). A diagram without subcells leaves that to
///   `Layout.finish`, which counts the devices that the cell draws, as
///   before;
/// - a subcell is named as no device or instance of the block's circuit, as
///   its row places it as an instance of its name, which the placement, the
///   drawing and the flatten would take for the circuit's;
/// - a subcell pins, or passes through, each net that crosses its cut, and
///   pins no other, as no parent would join it, at every level: a subcell
///   that a subcell calls is its placer's to join, as one that the block
///   calls is the block's;
/// - no pair of the schematic's, symmetric or mirrored, is split between
///   two diagrams, which the rows' placement, checking each diagram's rows
///   alone, wouldn't see, a subcell and one that it calls among them, as
///   each is solved apart; and a subcell that draws a pair, itself or
///   through the subcells that it calls, has a real axis ([`Part::axis`]),
///   composed level by level, as the rows' check of its pairs is silent
///   without one;
/// - a subcell states no `pins_at`, as its pins are its placer's to join,
///   at no edge of the block's; no row of cells, the block's or a
///   subcell's, turns a quarter one that draws a pair, itself or through
///   the subcells that it calls, never; and
///   it waives, by `allow_unrelated_conductors`, only a matched group that
///   it draws whole itself: a group that several diagrams draw, a subcell
///   and one that it calls among them, is the block's own layout's to
///   waive, as the block's cell is where matching measures it;
/// - no name of a subcell's own, a formula's or a label's, is a top-level
///   formula that its formulas read (its `globals`), which its derived
///   source, printed apart, would bind twice ([`crate::print::derived`]).
///
/// Only the subcells of the call tree in the variant are checked there
/// ([`active`]), as only they are drawn there.
pub(crate) fn check_tree(
    document: &Document,
    block: &Variant,
    subcells: &[variant::Subcell],
    facts: &Facts,
) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    // Each diagram's name, the block's own layout first.
    let names: Vec<String> = std::iter::once("the block's own layout".to_string())
        .chain(subcells.iter().map(|s| format!("the subcell `{}`", s.name)))
        .collect();
    let variants: Vec<&Variant> = std::iter::once(block)
        .chain(subcells.iter().map(|s| &s.variant))
        .collect();
    // Each device and instance, the diagram that draws it first and its row.
    let mut owner: BTreeMap<String, (usize, Span)> = BTreeMap::new();
    for (k, variant) in variants.iter().enumerate() {
        let drawn = Drawn::of(variant);
        for (what, list) in [("draws", &drawn.devices), ("places", &drawn.instances)] {
            for (name, range) in list {
                match owner.get(name) {
                    Some(&(first, _)) if first != k => found.push(Diagnostic::new(
                        *range,
                        format!(
                            "{name:?} is drawn by {} too: the block's layout and its subcells \
                             draw each device and place each instance once between them, and \
                             {} {what} it here",
                            names[first], names[k]
                        ),
                    )),
                    Some(_) => {}
                    None => {
                        owner.insert(name.clone(), (k, *range));
                    }
                }
            }
        }
    }
    if !document.subcells.is_empty() {
        for name in facts.devices.keys() {
            if !owner.contains_key(name) {
                found.push(Diagnostic::new(
                    document.layout.range,
                    format!(
                        "{name:?} is drawn by no diagram: a diagram with subcells draws each \
                         device and places each instance of its block's circuit exactly once, \
                         in the block's own layout or in a subcell that it calls"
                    ),
                ));
            }
        }
    }
    for (a, b) in &facts.pairs {
        let (Some(&(x, at_a)), Some(&(y, at_b))) = (owner.get(a), owner.get(b)) else {
            continue;
        };
        if x == y {
            continue;
        }
        // At the row of the later diagram's.
        let range = if y > x { at_b } else { at_a };
        found.push(Diagnostic::new(
            range,
            format!(
                "the pair {a:?} and {b:?} is split between {} and {}: a pair stands in one \
                 diagram, about its axis, as no statement holds a point of one solve against one \
                 of another",
                names[x.min(y)],
                names[x.max(y)]
            ),
        ));
    }
    let drawings: Vec<(&str, &Variant)> = subcells
        .iter()
        .map(|s| (s.name.as_str(), &s.variant))
        .collect();
    let parts: BTreeMap<&str, &Part> = subcells
        .iter()
        .map(|s| (s.name.as_str(), &s.part))
        .collect();
    for (k, subcell) in subcells.iter().enumerate() {
        // Its diagram's number, after the block's own layout's.
        let k = k + 1;
        let part = &subcell.part;
        let written = document.subcell(&subcell.name);
        let at = written.map_or(Span::new(0, 0), |s| s.name.range);
        if let Some(device) = facts.devices.get(&subcell.name) {
            found.push(Diagnostic::new(
                at,
                format!(
                    "the subcell `{0}` is named after {1} in the block's circuit, `{0}`: the row \
                     that calls it places it as an instance of its name, which the placement, \
                     the drawing and the flatten would take for the circuit's, so name the \
                     subcell otherwise",
                    subcell.name,
                    device.kind.what()
                ),
            ));
        }
        let metal = metal_outside(&subtree(&subcell.name, &parts), block, &drawings);
        let exports = subcell.variant.exports();
        let owned: BTreeSet<&str> = part
            .devices
            .iter()
            .chain(&part.instances)
            .map(String::as_str)
            .collect();
        for net in &part.ports {
            if exports.contains(net) {
                continue;
            }
            let why = outside(net, &owned, facts, &metal).unwrap_or_default();
            found.push(Diagnostic::new(
                at,
                format!(
                    "{net:?} crosses the cut of the subcell `{}`, as {why}: the subcell pins it, \
                     or passes it through (`pass_through`), and it does neither",
                    subcell.name
                ),
            ));
        }
        // Its wires', rails', columns' and straps' pins.
        let pins = subcell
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
            );
        for (net, pinned, range) in pins {
            if pinned && !part.ports.contains(net) {
                found.push(Diagnostic::new(
                    range,
                    format!(
                        "this pin is of {net:?}, which crosses no cut of the subcell `{}`: \
                         nothing on the other side joins {net:?}, no device that it doesn't \
                         own, no metal of the rest of the block's drawing and no port of the \
                         block, so no parent would join the pin",
                        subcell.name
                    ),
                ));
            }
        }
        if !part.axis
            && let Some((a, b)) = facts
                .pairs
                .iter()
                .find(|(a, b)| part.owns(a) && part.owns(b))
        {
            // Drawn by a subcell that it calls, at some level, rather than
            // by its own rows.
            let through = owner
                .get(a.as_str())
                .map(|&(o, _)| o)
                .filter(|&o| o != k)
                .map(|o| format!(", which {} draws,", names[o]))
                .unwrap_or_else(|| ",".to_string());
            found.push(Diagnostic::new(
                at,
                format!(
                    "the subcell `{}` draws the pair {a:?} and {b:?}{through} but has no axis: a \
                     subcell that draws a pair has a real one, at its x = 0, in its one frame, \
                     through a row whose pattern has a `|`{}, as the rows check its pairs about it",
                    subcell.name,
                    if through == "," {
                        ""
                    } else {
                        " or a row of cells that calls a subcell with one"
                    }
                ),
            ));
        }
        for statement in &subcell.variant.statements {
            match &statement.kind {
                StatementKind::PinsAt { .. } => found.push(Diagnostic::new(
                    statement.range,
                    format!(
                        "`pins_at` in the subcell `{}`: a subcell's pins are its placer's to \
                         join, at no edge of the block's, and the block's own layout places the \
                         block's pins",
                        subcell.name
                    ),
                )),
                // A placed block's group, which the block draws whole, is
                // the subcell's to waive where it places the block
                // ([`unplaced_paths`]).
                StatementKind::AllowUnrelatedConductors { devices }
                    if !devices.iter().any(|d| d.contains('/')) =>
                {
                    let mut members = devices.clone();
                    members.sort();
                    // A member that another diagram draws, a subcell that
                    // this one calls among them, whose drawing its waiver
                    // doesn't cover.
                    let others: Vec<&String> = members
                        .iter()
                        .filter(|d| owner.get(d.as_str()).map(|&(o, _)| o) != Some(k))
                        .collect();
                    if let Some(other) = others.first() {
                        let by = owner
                            .get(other.as_str())
                            .map_or("no diagram".to_string(), |&(o, _)| names[o].clone());
                        found.push(Diagnostic::new(
                            statement.range,
                            format!(
                                "`allow_unrelated_conductors` in the subcell `{}` waives a \
                                 matched group whose {other:?} {by} draws: a group that several \
                                 diagrams draw is waived by the block's own layout alone, as \
                                 matching measures it on the block's cell, and a subcell's \
                                 waiver covers its own drawing",
                                subcell.name
                            ),
                        ));
                    }
                }
                _ => {}
            }
        }
    }
    // The blocks whose groups each diagram's statements name by path: those
    // that it places, itself or through the subcells that it calls.
    let every: Vec<&Part> = parts.values().copied().collect();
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
    // A subcell turned a quarter, in a row of cells of the block's own
    // layout or of a subcell's, stands as a turned child block does, its
    // passives' turns composed with its own by its placer
    // (layout/subcells.py), but one that draws a pair of the schematic's,
    // itself or through the subcells that it calls, as its part owns what
    // they own, is refused for good, as the turn would lay the axis that it
    // mirrors the pair about across the row's (proposals/stick_hierarchy.md,
    // "Symmetry across a cut").
    for thing in variants.iter().flat_map(|variant| &variant.things) {
        if let Def::Cells(cells) = &thing.def
            && let Some(subcell) = &cells.subcell
        {
            for (name, angle) in &cells.turned {
                if name != subcell || (*angle != 90 && *angle != 270) {
                    continue;
                }
                let paired = subcells.iter().any(|s| {
                    &s.name == subcell
                        && facts
                            .pairs
                            .iter()
                            .any(|(a, b)| s.part.owns(a) && s.part.owns(b))
                });
                if paired {
                    found.push(Diagnostic::new(
                        thing.range,
                        format!(
                            "the subcell `{subcell}` is turned {angle}, but draws a pair of the \
                             schematic's about its axis: a quarter turn would lay its axis across \
                             the row's, where it stands with that axis on the row's, about which \
                             the block's pairs and its fill are mirrored, so turn it 180, or not \
                             at all"
                        ),
                    ));
                }
            }
        }
    }
    // A subcell's own name that its derived source would bind twice.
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
