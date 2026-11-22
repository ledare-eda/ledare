//! A subcell's part, a cut of its block's circuit, and the checks across a
//! diagram's call tree (stick_format.md, "Subcells"; decisions/routing.md,
//! "A subcell's part is a cut of its block's circuit, ...").
//!
//! A subcell has no schematic of its own. Its part is what it owns of the
//! block's circuit, in a variant: the devices in its rows and the instances
//! in its rows of cells; and as its ports, the nets that cross the cut,
//! each net that something that it owns joins, its devices, its instances
//! or its own metal, where something on the other side joins it too: a
//! device or an instance that it doesn't own, the metal of the block's own
//! layout or of another subcell, or a port of the block. It is never a
//! circuit: its subcell is resolved against the block's whole circuit, with
//! the part's ports as the ports that `pin`, `pass_through` and the pin
//! checks read ([`Facts::of_part`]).
//!
//! [`check_tree`] holds the call tree together in a variant: the block's
//! layout and its subcells draw each device and place each instance exactly
//! once between them; each net that crosses a cut is pinned or passed
//! through by the subcell, which pins no other; no pair is split between
//! two diagrams, and a subcell that draws one has a real axis; and what a
//! subcell can't state yet, or states for more than its own, is refused.

use std::collections::{BTreeMap, BTreeSet};

use buffa::Message;
use formulas::Diagnostic;
use part_rust_proto::ledare::stick::Part as PartMessage;

use crate::checks::all_straps;
use crate::document::{self as doc, Document, Span};
use crate::edit::definitions_in;
use crate::facts::Facts;
use crate::variant::{self, Def, StatementKind, Variant};

/// A subcell's part in a variant: a cut of its block's circuit
/// (`ledare.stick.Part`, expansion/part.proto).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Part {
    /// The subcell's name, its `def`'s.
    pub name: String,
    /// The devices that it owns, those in its rows, sorted.
    pub devices: Vec<String>,
    /// The instances that it owns, those in its rows of cells, sorted.
    pub instances: Vec<String>,
    /// The subcells that it calls itself, sorted: none at a depth of 1.
    pub subcells: Vec<String>,
    /// The nets that cross its cut, sorted: each that something that it
    /// owns joins, its devices, its instances or its own metal, where
    /// something on the other side joins it too: a device or an instance
    /// that it doesn't own, the metal of the block's own layout or of
    /// another subcell, or a port of the block.
    pub ports: Vec<String>,
    /// Whether it has a real axis, at its x = 0, which its rows align on:
    /// one frame, with a row whose pattern has a `|`.
    pub axis: bool,
}

impl Part {
    /// The part of the subcell `name`, whose layout in the variant is
    /// `variant`, of the block whose circuit `facts` hold, where `metal`
    /// holds the nets that the rest of the call tree's drawings carry in
    /// the variant, the block's own layout's and the other subcells', each
    /// with the drawing that carries it first ([`metal_outside`]).
    pub fn of(
        name: &str,
        variant: &Variant,
        facts: &Facts,
        metal: &BTreeMap<String, String>,
    ) -> Part {
        let drawn = Drawn::of(variant);
        let mut devices: Vec<String> = drawn.devices.iter().map(|(d, _)| d.clone()).collect();
        let mut instances: Vec<String> = drawn.instances.iter().map(|(i, _)| i.clone()).collect();
        let mut subcells: Vec<String> = drawn.subcells.iter().map(|(s, _)| s.clone()).collect();
        for list in [&mut devices, &mut instances, &mut subcells] {
            list.sort();
            list.dedup();
        }
        let owned: BTreeSet<&str> = devices
            .iter()
            .chain(&instances)
            .map(String::as_str)
            .collect();
        let mut joined: BTreeSet<&str> = metal_nets(variant);
        for name in &owned {
            if let Some(device) = facts.devices.get(*name) {
                joined.extend(device.nets());
            }
        }
        let ports = joined
            .into_iter()
            .filter(|net| outside(net, &owned, facts, metal).is_some())
            .map(String::from)
            .collect();
        Part {
            name: name.to_string(),
            devices,
            instances,
            subcells,
            ports,
            axis: axis(variant),
        }
    }

    /// The parts in `directory`, which `stick_declarations` writes
    /// (`--subcells`), of the subcells of its first level, those that the
    /// block's own layout calls: each `level_1/<def>/part.binpb`, by the
    /// def's name. A directory that isn't there, or has no level 1, is one
    /// of no subcells, as the build gives none for a level that no subcell
    /// reaches. The one function of the crate's that reads files, for the
    /// tools that read a block's derived source.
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
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            found.push(Part::decode(&bytes).map_err(|e| format!("{}: {e}", path.display()))?);
        }
        found.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(found)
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

/// The nets of the metal that the call tree's drawings other than the
/// subcell `name`'s carry in a variant, each with the drawing that carries
/// it first, in words: `block`, the block's own layout, first, then each of
/// `subcells`, by its name, in the order given. A net that the block's own
/// layout or another subcell draws, its tap rail, its wire or its strap,
/// crosses the subcell's cut where the subcell joins it, as the two pieces
/// of it are joined across the cut.
pub(crate) fn metal_outside(
    name: &str,
    block: &Variant,
    subcells: &[(&str, &Variant)],
) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let drawings = std::iter::once(("the block's own layout".to_string(), block)).chain(
        subcells
            .iter()
            .filter(|(other, _)| *other != name)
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
/// `|`. A layout of frames side by side has no one axis.
fn axis(variant: &Variant) -> bool {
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
            Def::Cells(cells) => cells.subcell.is_none() && cells.pattern.right.is_some(),
            _ => false,
        })
}

/// The subcells that `document`'s own layout calls in the variant of
/// `switches`, the block's own layout's: those whose row of cells exists
/// there, in a frame that exists. A subcell whose call a `when` drops isn't
/// drawn there, and nothing of it is evaluated or checked there, though the
/// file reads and types whole (stick_format.md, "Subcells").
pub(crate) fn active(document: &Document, switches: &formulas::Switches) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for frame in &document.layout.frames {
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
///   pins no other, as no parent would join it;
/// - no pair of the schematic's, symmetric or mirrored, is split between
///   two diagrams, which the rows' placement, checking each diagram's rows
///   alone, wouldn't see; and a subcell that draws a pair has a real axis
///   ([`Part::axis`]), as the rows' check of its pairs is silent without
///   one;
/// - a subcell states no `pins_at`, as its pins are its placer's to join,
///   at no edge of the block's; it isn't turned a quarter, which isn't
///   built yet, and one that draws a pair never; and it waives, by
///   `allow_unrelated_conductors`, only a matched group that it draws
///   whole: a group that several diagrams draw
///   is the block's own layout's to waive, as the block's cell is where
///   matching measures it;
/// - no name of a subcell's own, a formula's or a label's, is a top-level
///   formula that its formulas read (its `globals`), which its derived
///   source, printed apart, would bind twice ([`crate::print::derived`]).
///
/// Only the subcells that the block's layout calls in the variant are
/// checked there, as only they are drawn there.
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
    for subcell in subcells {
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
        let metal = metal_outside(&subcell.name, block, &drawings);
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
            found.push(Diagnostic::new(
                at,
                format!(
                    "the subcell `{}` draws the pair {a:?} and {b:?}, but has no axis: a subcell \
                     that draws a pair has a real one, at its x = 0, in its one frame, through a \
                     row whose pattern has a `|`, as the rows check its pairs about it",
                    subcell.name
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
                StatementKind::AllowUnrelatedConductors { devices } => {
                    let mut members = devices.clone();
                    members.sort();
                    let others: Vec<&String> = members.iter().filter(|d| !part.owns(d)).collect();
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
    // A subcell turned a quarter, in the block's own layout's row of cells:
    // one that draws a pair of the schematic's for good, as the turn would
    // lay the axis that it mirrors the pair about across the row's
    // (proposals/stick_hierarchy.md, "Symmetry across a cut"), any other,
    // one with an axis and no pair among them, until its quarter turns are
    // built.
    for thing in &block.things {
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
                found.push(Diagnostic::new(
                    thing.range,
                    if paired {
                        format!(
                            "the subcell `{subcell}` is turned {angle}, but draws a pair of the \
                             schematic's about its axis: a quarter turn would lay its axis across \
                             the row's, where it stands with that axis on the row's, about which \
                             the block's pairs and its fill are mirrored, so turn it 180, or not \
                             at all"
                        )
                    } else {
                        format!(
                            "the subcell `{subcell}` is turned {angle}: a subcell is turned 180, \
                             or not at all, as its quarter turns aren't built yet"
                        )
                    },
                ));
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
