// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the view shows of a schematic: its parts and nets as its scene
//! names them, and its intents as its file states them, each with the place
//! and the reason that the file gives it, grouped by kind.
//!
//! The scene (`ledare.schematic.Scene`) is the variant's resolved picture,
//! which every reader of a schematic's picture reads (decisions/schematics.md,
//! "A scene is what every reader of a schematic's picture reads, ..."). Which
//! intents exist in the variant are its declarations'
//! (`ledare.procedural.Declarations`), each with the place of its entry; what
//! an intent states and why are the `.schi` file's, as the format's reader
//! reads it ([`schematic_format::read_shape`]): an intent's doc is no part of
//! the circuit, whose content hash would change with a reason's words
//! (decisions/schematics.md, "The schematic view, `name_<pdk>_schematic_view`,
//! reads a drawn schematic's scene, its declarations and its `.schi` file,
//! ...").

use std::collections::{BTreeMap, BTreeSet};

use circuit_rust_proto::ledare::{Port as CircuitPort, port as circuit_port};
use declarations_rust_proto::ledare::procedural::{
    self as procedural, Declarations, DeclaredIntent,
};
use scene_rust_proto::ledare::schematic::{LabelKind, PortDirection, Scene, ScenePart};
use schematic_format::{Intent, IntentKind, PartKind, Spanned};
use symbol_rust_proto::ledare::schematic::GridBox;

/// One grid step in the drawing's SVG user units.
const PITCH: f64 = schematic_svg::GRID_PITCH;

/// How far an intent's box stands out of its part's, in grid steps.
const BOX_MARGIN: f64 = 0.45;

/// How far a pair's axis runs past its parts, in grid steps.
const AXIS_OVERHANG: f64 = 1.2;

/// What the view shows of one variant's schematic.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    /// The file's name, `strongarm.schi`, which each place names.
    pub file_name: String,
    /// The schematic's doc, as its file gives it.
    pub doc: String,
    /// The parts, in the scene's order.
    pub parts: Vec<Part>,
    /// The nets: the ports' first, in the order of their flags, then
    /// supplies and grounds, then the rest, each by name.
    pub nets: Vec<Net>,
    /// Declared ports and ordered port groups in declaration order, for the
    /// sidebar's Ports tab and inspector.
    pub port_items: Vec<PortItem>,
    /// Every intent of the file, in its order.
    pub intents: Vec<IntentView>,
    /// The intents by kind: each kind in the order in which it first comes
    /// in the file, the intents that the variant lacks last.
    pub groups: Vec<Group>,
    /// Where the drawing shows each net, part and pin, at which a host's
    /// annotation stands ([`anchors`]).
    pub anchors: Vec<(String, [f64; 2])>,
    /// Child parameter fields declared with a `when` guard in the `.schi`
    /// file, which may be absent from a variant's active instances without
    /// making a supplied child edge invalid.
    pub conditional_child_fields: BTreeSet<String>,
}

/// How a child instance links into the view's embedded module hierarchy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChildLink {
    /// A drawn child module embedded in the view, identified by its index in
    /// the view's module list (`1..`) and its display title.
    Drawn {
        /// Index of the child module in the view (`0` is the root).
        module_index: usize,
        /// The child target's title, e.g. `inverter` or `inverter_x3`.
        title: String,
    },
    /// A supplied child that has no drawing (such as a `.schi.star` script),
    /// shown with its reason in the parent's inspector.
    Undrawn {
        /// The child target's title, if supplied.
        title: String,
        /// Why this child cannot be descended into.
        reason: String,
    },
}

/// A part of the drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// Its name, `M1`.
    pub name: String,
    /// Its kind as the scene gives it, `nmos`, or `instance` for a block.
    pub kind: String,
    /// Its device class, `core`; empty for a block.
    pub class: String,
    /// Its size as the drawing writes it, `2/0.15 µm ×8`; empty for a block.
    pub size: String,
    /// The size's formula as the file writes it, where the file gives one
    /// that isn't its size's literal.
    pub formula: String,
    /// The module of a block that it places.
    pub module: String,
    /// For an `instance` part, the parent parameter field named by
    /// `child("<field>")` in the declarations (used to join child targets
    /// unambiguously even when two targets share a base module name).
    pub child_field: String,
    /// Optional hierarchy link supplied for this instance's child target.
    pub child: Option<ChildLink>,
    /// Child module port groups as wired on this instance, in child
    /// declaration order; empty for devices or children without port groups.
    pub port_groups: Vec<PartPortGroup>,
    /// Its doc.
    pub doc: String,
    /// Each of its pins and the net that it is on, in the symbol's order.
    pub pins: Vec<(String, String)>,
    /// The line of its entry in the file.
    pub line: u32,
    /// Its box in the drawing's user units: left, top, right, bottom.
    pub frame: [f64; 4],
    /// Its box and the room of its name and size together, which an
    /// intent's mark goes around, so that the mark crosses neither text.
    pub marked: [f64; 4],
}

/// What a net is to the block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum NetRole {
    /// A port that the block takes in.
    Input,
    /// A port that it drives.
    Output,
    /// A port both ways.
    Inout,
    /// A supply, drawn so.
    Supply,
    /// A ground, drawn so.
    Ground,
    /// A net within the block.
    Internal,
}

impl NetRole {
    /// The words that the view says it in.
    pub fn words(self) -> &'static str {
        match self {
            NetRole::Input => "input port",
            NetRole::Output => "output port",
            NetRole::Inout => "port",
            NetRole::Supply => "supply",
            NetRole::Ground => "ground",
            NetRole::Internal => "internal net",
        }
    }
}

/// A child module's ordered port group as wired on a placed instance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartPortGroup {
    /// The child port group's name.
    pub name: String,
    /// Ordered `(child_port, parent_net)` pairs in the group's declaration
    /// order; `parent_net` is empty when the pin is left open.
    pub members: Vec<(String, String)>,
}

/// One declared port shown in the view's Ports tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortView {
    /// The port's name, matching its net in the drawing.
    pub name: String,
    /// What the port is to the block.
    pub role: NetRole,
    /// The port group that holds it, or empty when ungrouped.
    pub group: String,
    /// The line of its declaration in the file, or `0` if none.
    pub line: u32,
}

/// A declared ordered port group shown in the view's Ports tab and inspector.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortGroupView {
    /// The group's name.
    pub name: String,
    /// The line of its `port_group(...)` declaration in the file, or `0` if
    /// none.
    pub line: u32,
    /// Its member ports in declaration order.
    pub ports: Vec<PortView>,
}

/// One top-level item in the Ports tab, in declaration order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PortItem {
    /// An ordered port group and its contiguous member ports.
    Group(PortGroupView),
    /// An ungrouped port.
    Port(PortView),
}

/// A net of the drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct Net {
    /// Its name.
    pub name: String,
    /// What it is to the block.
    pub role: NetRole,
    /// Whether this net is one of the module's declared ports (including
    /// supply/ground ports and label-only ports), which can bind to a parent
    /// net when viewed through an instance.
    pub is_port: bool,
    /// The port group that holds this port, or empty when ungrouped or not a
    /// port.
    pub group: String,
    /// The line of its port declaration in the file, or `0` when internal or
    /// unlocated.
    pub line: u32,
    /// The pins on it, each `part.pin`, by part in the scene's order.
    pub pins: Vec<(String, String)>,
}

/// One intent of the file.
#[derive(Clone, Debug, PartialEq)]
pub struct IntentView {
    /// Its word as the variant declares it, `symmetric`: of a
    /// `preset_match`, the preset that the variant's level chose.
    pub word: String,
    /// What the view calls its kind, `Symmetric pair`.
    pub kind: String,
    /// What it names, short, `M1 ⇄ M2`.
    pub label: String,
    /// Its declaration as the file states it, without its doc (and of a
    /// `forward_biased`, its `why` left out, which [`IntentView::reason`]
    /// gives).
    pub declaration: String,
    /// Why, as the file gives it: its doc, or a `forward_biased`'s `why`.
    pub reason: String,
    /// The parts that it marks in the drawing.
    pub parts: Vec<String>,
    /// The nets that it marks in the drawing.
    pub nets: Vec<String>,
    /// The parts and nets that it names and the drawing lacks.
    pub missing: Vec<String>,
    /// Whether the variant has it: one whose `when` fails in it doesn't.
    pub present: bool,
    /// Its `when` as the file writes it, where it has one.
    pub when: String,
    /// The line of its entry in the file.
    pub line: u32,
    /// A box around each of its parts, in the drawing's user units: left,
    /// top, width, height.
    pub boxes: Vec<[f64; 4]>,
    /// A pair's axis of symmetry: from x, y to x, y.
    pub axis: Option<[f64; 4]>,
}

/// Intents of one kind.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// The kind, `Symmetric pairs`.
    pub label: String,
    /// Its intents' indices in [`Model::intents`].
    pub intents: Vec<usize>,
}

/// What a group of the intents that the variant lacks is called.
pub const ABSENT_GROUP: &str = "Not in this variant";

/// The view's model of `scene`, whose variant's `declarations` say which of
/// the intents of `text`, its `.schi` file, named `file_name`, exist.
///
/// # Errors
///
/// Why the file doesn't read, or an intent of the declarations is none of
/// the file's: the three are of different variants or files.
pub fn model(
    scene: &Scene,
    declarations: &Declarations,
    text: &str,
    file_name: &str,
) -> Result<Model, String> {
    let document = schematic_format::read_shape(text).map_err(|diagnostics| {
        let mut message = format!("{file_name} doesn't read:");
        for diagnostic in diagnostics.iter().take(5) {
            let (line, column) = line_and_column(text, diagnostic.range.start as usize);
            message.push_str(&format!(
                "\n  {file_name}:{line}:{column}: {}",
                diagnostic.message
            ));
        }
        message
    })?;
    let instance_fields: BTreeMap<&str, &str> = declarations
        .parts
        .iter()
        .filter_map(|part| match &part.part {
            Some(procedural::part::Part::Instance(inst)) => {
                Some((part.name.as_str(), inst.child.as_str()))
            }
            _ => None,
        })
        .collect();
    let mut declared_ports: BTreeSet<&str> = BTreeSet::new();
    let mut port_meta: BTreeMap<&str, (&str, u32, NetRole)> = BTreeMap::new();
    for declared in &declarations.ports {
        if let Some(port) = declared.port.as_option() {
            declared_ports.insert(port.name.as_str());
            let line = declared
                .place
                .as_option()
                .and_then(|place| place.call.as_option())
                .map_or(0, |span| span.line);
            port_meta.insert(
                port.name.as_str(),
                (port.group.as_str(), line, port_role(port)),
            );
        }
    }
    let conditional_child_fields: BTreeSet<String> = document
        .schematic
        .parts
        .iter()
        .filter_map(|part| match (&part.kind, &part.when) {
            (PartKind::Instance(inst), Some(_)) => Some(inst.child.value.clone()),
            _ => None,
        })
        .collect();
    let parts: Vec<Part> = scene
        .parts
        .iter()
        .map(|part| {
            let field = instance_fields
                .get(part.name.as_str())
                .copied()
                .unwrap_or_default();
            self::part(scene, part, field)
        })
        .collect();
    let nets = nets(scene, &declared_ports, &port_meta);
    let port_items = port_items(declarations, &nets);

    // Each declared intent by where its call starts, which is where its
    // file's entry starts (schematic_format, `declare`).
    let mut declared: BTreeMap<(u32, u32), &DeclaredIntent> = BTreeMap::new();
    for intent in &declarations.intents {
        let Some(call) = intent
            .place
            .as_option()
            .and_then(|place| place.call.as_option())
        else {
            return Err("an intent of the declarations has no place".to_owned());
        };
        declared.insert((call.line, call.column), intent);
    }
    let part_names: BTreeMap<&str, &Part> = parts.iter().map(|p| (p.name.as_str(), p)).collect();
    let net_names: BTreeSet<&str> = nets.iter().map(|n| n.name.as_str()).collect();
    let mut intents = Vec::with_capacity(document.schematic.intents.len());
    for entry in &document.schematic.intents {
        let at = line_and_column(text, entry.range.start as usize);
        let found = declared.remove(&at);
        intents.push(intent(entry, found, text, at.0, &part_names, &net_names));
    }
    if let Some(((line, column), _)) = declared.into_iter().next() {
        return Err(format!(
            "the declarations hold an intent at {file_name}:{line}:{column}, where the file has \
             none: they are of another file or another version of it"
        ));
    }
    let groups = groups(&intents);
    Ok(Model {
        file_name: file_name.to_owned(),
        doc: scene.doc.trim().to_owned(),
        parts,
        nets,
        port_items,
        intents,
        groups,
        anchors: anchors(scene),
        conditional_child_fields,
    })
}

/// The view's model of `scene` alone, a picture of no file and of no
/// declarations, as a bench's fixture is: its parts, its nets and its
/// anchors, and no intents.
#[must_use]
pub fn scene_model(scene: &Scene) -> Model {
    let declared_ports = BTreeSet::new();
    let port_meta = BTreeMap::new();
    Model {
        file_name: String::new(),
        doc: scene.doc.trim().to_owned(),
        parts: scene
            .parts
            .iter()
            .map(|part| self::part(scene, part, ""))
            .collect(),
        nets: nets(scene, &declared_ports, &port_meta),
        port_items: Vec::new(),
        intents: Vec::new(),
        groups: Vec::new(),
        anchors: anchors(scene),
        conditional_child_fields: BTreeSet::new(),
    }
}

/// Where the drawing shows each net, `net:<name>`, each part,
/// `part:<name>`, and each pin, `pin:<part>.<pin>`, in its user units: a
/// net at its first signal label, else at the middle of its first wire's
/// first segment, else at a pin on it, else at a supply or ground label; a
/// part at the middle of its box's top; a pin at its end.
#[must_use]
pub fn anchors(scene: &Scene) -> Vec<(String, [f64; 2])> {
    let mut found: Vec<(String, [f64; 2])> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut add = |key: String, x: f64, y: f64| {
        if seen.insert(key.clone()) {
            found.push((key, [x * PITCH, y * PITCH]));
        }
    };
    for label in &scene.labels {
        if label.kind.as_known() == Some(LabelKind::NET)
            && let Some(at) = label.at.as_option()
        {
            add(
                format!("net:{}", label.net),
                f64::from(at.x),
                f64::from(at.y),
            );
        }
    }
    for wire in &scene.wires {
        if let [first, second, ..] = wire.points.as_slice() {
            add(
                format!("net:{}", wire.net),
                f64::from(first.x + second.x) / 2.0,
                f64::from(first.y + second.y) / 2.0,
            );
        }
    }
    for part in &scene.parts {
        for pin in &part.pins {
            if let Some(at) = pin.at.as_option() {
                if !pin.net.is_empty() {
                    add(format!("net:{}", pin.net), f64::from(at.x), f64::from(at.y));
                }
                add(
                    format!("pin:{}.{}", part.name, pin.name),
                    f64::from(at.x),
                    f64::from(at.y),
                );
            }
        }
    }
    for label in &scene.labels {
        if let Some(at) = label.at.as_option() {
            add(
                format!("net:{}", label.net),
                f64::from(at.x),
                f64::from(at.y),
            );
        }
    }
    for part in &scene.parts {
        if let Some(bounds) = part.r#box.as_option() {
            add(
                format!("part:{}", part.name),
                f64::from(bounds.min_x + bounds.max_x) / 2.0,
                f64::from(bounds.min_y),
            );
        }
    }
    found
}

/// Checks that every supplied `(field, child_key)` edge on `parent` names a
/// child field placed by at least one active instance in `model` (or a
/// `when`-guarded `instance(child("<field>"))` in its `.schi` file).
///
/// # Errors
///
/// Names the parent module and the unplaced field on the first mismatch.
pub fn validate_child_fields(
    model: &Model,
    parent: &str,
    edges: &[(String, String)],
) -> Result<(), String> {
    if edges.is_empty() {
        return Ok(());
    }
    let placed: BTreeSet<&str> = model
        .parts
        .iter()
        .filter(|part| part.kind == "instance" && !part.child_field.is_empty())
        .map(|part| part.child_field.as_str())
        .collect();
    for (field, _) in edges {
        if !placed.contains(field.as_str())
            && !model.conditional_child_fields.contains(field.as_str())
        {
            return Err(format!(
                "{parent}: no instance places child field `{field}`"
            ));
        }
    }
    Ok(())
}

/// The line and the column, from 1 and in characters, of the byte `offset`
/// of `text`, as the declarations' places count them.
pub(crate) fn line_and_column(text: &str, offset: usize) -> (u32, u32) {
    let offset = offset.min(text.len());
    let before = &text[..offset];
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let line = before.matches('\n').count() + 1;
    let column = before[line_start..].chars().count() + 1;
    (
        u32::try_from(line).unwrap_or(u32::MAX),
        u32::try_from(column).unwrap_or(u32::MAX),
    )
}

fn part(scene: &Scene, part: &ScenePart, child_field: &str) -> Part {
    let size = schematic_svg::part_size(scene, part);
    let formula = part.size_formula.trim();
    let to_units = |b: &GridBox| -> [f64; 4] {
        [
            f64::from(b.min_x) * PITCH,
            f64::from(b.min_y) * PITCH,
            f64::from(b.max_x) * PITCH,
            f64::from(b.max_y) * PITCH,
        ]
    };
    let frame = part.r#box.as_option().map_or([0.0; 4], to_units);
    let marked = part.text_room.as_option().map_or(frame, |room| {
        let [x0, y0, x1, y1] = to_units(room);
        [
            frame[0].min(x0),
            frame[1].min(y0),
            frame[2].max(x1),
            frame[3].max(y1),
        ]
    });
    Part {
        name: part.name.clone(),
        kind: part.kind.clone(),
        class: part.device_class.clone(),
        size,
        // A formula that is no more than its size's literal says nothing
        // more.
        formula: if formula == part.size_text.trim() {
            String::new()
        } else {
            formula.to_owned()
        },
        module: part.child_module.clone(),
        child_field: child_field.to_owned(),
        child: None,
        port_groups: Vec::new(),
        doc: part.doc.trim().to_owned(),
        pins: part
            .pins
            .iter()
            .map(|pin| (pin.name.clone(), pin.net.clone()))
            .collect(),
        line: part.source.as_option().map_or(0, |span| span.line),
        frame,
        marked,
    }
}

/// The role of a declared circuit port, used as a fallback when a port has no
/// flag or label in the drawing (such as a `no_connect = True` port).
fn port_role(port: &CircuitPort) -> NetRole {
    match port.role.as_known() {
        Some(circuit_port::Role::SUPPLY) => return NetRole::Supply,
        Some(circuit_port::Role::GROUND) => return NetRole::Ground,
        _ => {}
    }
    match port.direction.as_known() {
        Some(circuit_port::Direction::INPUT) => NetRole::Input,
        Some(circuit_port::Direction::OUTPUT) => NetRole::Output,
        _ => NetRole::Inout,
    }
}

/// The nets of `scene`'s pins, wires, labels and flags, plus any declared
/// ports absent from the drawing (such as `no_connect = True` ports), each
/// with what it is, its port metadata and the pins on it.
fn nets(
    scene: &Scene,
    declared_ports: &BTreeSet<&str>,
    port_meta: &BTreeMap<&str, (&str, u32, NetRole)>,
) -> Vec<Net> {
    let mut roles: BTreeMap<&str, NetRole> = BTreeMap::new();
    let mut ports: Vec<&str> = Vec::new();
    for flag in &scene.flags {
        let role = match flag.direction.as_known() {
            Some(PortDirection::INPUT) => NetRole::Input,
            Some(PortDirection::OUTPUT) => NetRole::Output,
            _ => NetRole::Inout,
        };
        if roles.insert(&flag.port, role).is_none() {
            ports.push(&flag.port);
        }
    }
    for label in &scene.labels {
        let role = match label.kind.as_known() {
            Some(LabelKind::SUPPLY) => NetRole::Supply,
            Some(LabelKind::GROUND) => NetRole::Ground,
            _ => continue,
        };
        roles.entry(&label.net).or_insert(role);
    }
    for (&name, &(_, _, role)) in port_meta {
        roles.entry(name).or_insert(role);
    }
    let mut pins: BTreeMap<&str, Vec<(String, String)>> = BTreeMap::new();
    for part in &scene.parts {
        for pin in &part.pins {
            if pin.net.is_empty() {
                continue;
            }
            pins.entry(&pin.net)
                .or_default()
                .push((part.name.clone(), pin.name.clone()));
        }
    }
    let mut names: BTreeSet<&str> = pins.keys().copied().collect();
    names.extend(scene.wires.iter().map(|wire| wire.net.as_str()));
    names.extend(scene.labels.iter().map(|label| label.net.as_str()));
    names.extend(ports.iter().copied());
    names.extend(declared_ports.iter().copied());
    names.remove("");
    let net = |name: &str| {
        let role = roles.get(name).copied().unwrap_or(NetRole::Internal);
        let (group, line) = port_meta
            .get(name)
            .map_or(("", 0), |&(group, line, _)| (group, line));
        Net {
            name: name.to_owned(),
            role,
            is_port: declared_ports.contains(name) || role != NetRole::Internal,
            group: group.to_owned(),
            line,
            pins: pins.get(name).cloned().unwrap_or_default(),
        }
    };
    let mut nets: Vec<Net> = ports.iter().map(|name| net(name)).collect();
    let mut rest: Vec<Net> = names
        .into_iter()
        .filter(|name| !ports.contains(name))
        .map(net)
        .collect();
    rest.sort_by(|a, b| (a.role, &a.name).cmp(&(b.role, &b.name)));
    nets.extend(rest);
    nets
}

/// Ordered port items (groups and ungrouped ports) in declaration order.
///
/// When `declarations.ports` is populated, follows its exact order and
/// contiguous `Port.group` runs (with line numbers from `declarations.ports`
/// and `declarations.port_groups`). Otherwise (in minimal unit fixtures that
/// leave `declarations.ports` empty), lists the scene's port nets flat.
fn port_items(declarations: &Declarations, nets: &[Net]) -> Vec<PortItem> {
    if declarations.ports.is_empty() {
        return nets
            .iter()
            .filter(|net| net.is_port)
            .map(|net| {
                PortItem::Port(PortView {
                    name: net.name.clone(),
                    role: net.role,
                    group: String::new(),
                    line: net.line,
                })
            })
            .collect();
    }
    let roles: BTreeMap<&str, NetRole> = nets
        .iter()
        .map(|net| (net.name.as_str(), net.role))
        .collect();
    let group_lines: BTreeMap<&str, u32> = declarations
        .port_groups
        .iter()
        .map(|group| {
            let line = group
                .place
                .as_option()
                .and_then(|place| place.call.as_option())
                .map_or(0, |span| span.line);
            (group.name.as_str(), line)
        })
        .collect();

    let mut items: Vec<PortItem> = Vec::new();
    for declared in &declarations.ports {
        let Some(port) = declared.port.as_option() else {
            continue;
        };
        let line = declared
            .place
            .as_option()
            .and_then(|place| place.call.as_option())
            .map_or(0, |span| span.line);
        let role = roles
            .get(port.name.as_str())
            .copied()
            .unwrap_or_else(|| port_role(port));
        let view = PortView {
            name: port.name.clone(),
            role,
            group: port.group.clone(),
            line,
        };
        if port.group.is_empty() {
            items.push(PortItem::Port(view));
        } else if let Some(PortItem::Group(current)) = items.last_mut()
            && current.name == port.group
        {
            current.ports.push(view);
        } else {
            items.push(PortItem::Group(PortGroupView {
                name: port.group.clone(),
                line: group_lines.get(port.group.as_str()).copied().unwrap_or(0),
                ports: vec![view],
            }));
        }
    }
    items
}

/// What the view calls the kind of the intents of `word`, one of them and
/// several.
fn kind(word: &str) -> (String, String) {
    let (one, several) = match word {
        "symmetric" => ("Symmetric pair", "Symmetric pairs"),
        "mirrored" => ("Mirrored pair", "Mirrored pairs"),
        "differential_pair" => ("Differential pair", "Differential pairs"),
        "precise_match" => ("Matched group, precise", "Matched, precise"),
        "moderate_match" => ("Matched group, moderate", "Matched, moderate"),
        "minimal_match" => ("Matched group, minimal", "Matched, minimal"),
        "preset_match" => (
            "Matched group, at its variant's level",
            "Matched, at the variant's level",
        ),
        "parasitic_symmetry" => ("Parasitic symmetry", "Parasitic symmetry"),
        "aging_critical" => ("Aging-critical device", "Aging-critical devices"),
        "sensitive" => ("Sensitive net", "Sensitive nets"),
        "aggressor" => ("Aggressor net", "Aggressor nets"),
        "speed_critical" => ("Speed-critical net", "Speed-critical nets"),
        "resistance_critical" => ("Resistance-critical net", "Resistance-critical nets"),
        "forward_biased" => ("Forward-biased junction", "Forward-biased junctions"),
        "dummy_switch" => ("Dummy switch", "Dummy switches"),
        // A group's property, `common_centroid`.
        other => {
            let mut words = other.replace('_', " ");
            if let Some(first) = words.get(..1) {
                let upper = first.to_uppercase();
                words.replace_range(..1, &upper);
            }
            return (words.clone(), words);
        }
    };
    (one.to_owned(), several.to_owned())
}

/// The word of `entry` as its file states it.
fn written_word(entry: &Intent) -> &'static str {
    match &entry.kind {
        IntentKind::Preset { word, .. } => word.word().word,
        IntentKind::PresetMatch { .. } => "preset_match",
        IntentKind::Pair { word, .. } => word.word().word,
        IntentKind::ParasiticSymmetry { .. } => schematic_words::PARASITIC_SYMMETRY.word,
        IntentKind::AgingCritical { .. } => schematic_words::AGING_CRITICAL.word,
        IntentKind::Net { word, .. } => word.word().word,
        IntentKind::ForwardBiased { .. } => schematic_words::FORWARD_BIASED.word,
        IntentKind::DummySwitch { .. } => schematic_words::DUMMY_SWITCH.word,
        IntentKind::Group { word, .. } => word.word,
    }
}

fn values(names: &[Spanned<String>]) -> Vec<String> {
    names.iter().map(|name| name.value.clone()).collect()
}

/// The view of `entry`, the file's intent at `line`, which `declared`
/// declares where the variant has it.
fn intent(
    entry: &Intent,
    declared: Option<&DeclaredIntent>,
    text: &str,
    line: u32,
    parts: &BTreeMap<&str, &Part>,
    nets: &BTreeSet<&str>,
) -> IntentView {
    let word = declared
        .and_then(|declared| declared.intent.as_ref())
        .map_or_else(
            || written_word(entry).to_owned(),
            |made| schematic_words::word_of(made).to_owned(),
        );
    let (kind, _) = self::kind(&word);
    // What it names: parts, nets, and a label of them.
    let (named_parts, named_nets, label): (Vec<String>, Vec<String>, String) = match &entry.kind {
        IntentKind::Preset { members, .. }
        | IntentKind::PresetMatch { members, .. }
        | IntentKind::Group { members, .. } => {
            let members = values(members);
            let label = members.join(" ");
            (members, Vec::new(), label)
        }
        IntentKind::Pair { a, b, .. } => (
            vec![a.value.clone(), b.value.clone()],
            Vec::new(),
            format!("{} \u{21c4} {}", a.value, b.value),
        ),
        IntentKind::ParasiticSymmetry { nets: listed, .. } => {
            let listed = values(listed);
            let label = if listed.is_empty() {
                "every net".to_owned()
            } else {
                listed.join(" ")
            };
            (Vec::new(), listed, label)
        }
        IntentKind::AgingCritical { device } => {
            (vec![device.value.clone()], Vec::new(), device.value.clone())
        }
        IntentKind::Net { net, .. } => (Vec::new(), vec![net.value.clone()], net.value.clone()),
        IntentKind::ForwardBiased {
            device, terminal, ..
        } => {
            // The terminal's net, which the junction is on.
            let net = parts
                .get(device.value.as_str())
                .and_then(|part| {
                    part.pins
                        .iter()
                        .find(|(pin, _)| *pin == terminal.value)
                        .map(|(_, net)| net.clone())
                })
                .into_iter()
                .collect();
            (
                vec![device.value.clone()],
                net,
                format!("{}.{}", device.value, terminal.value),
            )
        }
        IntentKind::DummySwitch {
            dummy,
            switch,
            node,
            ..
        } => (
            vec![dummy.value.clone(), switch.value.clone()],
            vec![node.value.clone()],
            format!("{} for {}", dummy.value, switch.value),
        ),
    };
    let present = declared.is_some();
    let mut missing = Vec::new();
    let mut marked_parts = Vec::new();
    for name in named_parts {
        if parts.contains_key(name.as_str()) {
            if !marked_parts.contains(&name) {
                marked_parts.push(name);
            }
        } else if present {
            missing.push(name);
        }
    }
    let mut marked_nets = Vec::new();
    for name in named_nets {
        if nets.contains(name.as_str()) {
            if !marked_nets.contains(&name) {
                marked_nets.push(name);
            }
        } else if present {
            missing.push(name);
        }
    }
    // An intent that the variant lacks marks nothing: its parts may be
    // there, and are not what it constrains here.
    if !present {
        marked_parts.clear();
        marked_nets.clear();
    }
    let frames: Vec<[f64; 4]> = marked_parts
        .iter()
        .filter_map(|name| parts.get(name.as_str()).map(|part| part.frame))
        .collect();
    let margin = BOX_MARGIN * PITCH;
    let boxes = marked_parts
        .iter()
        .filter_map(|name| parts.get(name.as_str()).map(|part| part.marked))
        .map(|[x0, y0, x1, y1]| {
            [
                x0 - margin,
                y0 - margin,
                x1 - x0 + 2.0 * margin,
                y1 - y0 + 2.0 * margin,
            ]
        })
        .collect();
    let axis = match (&entry.kind, frames.as_slice()) {
        (
            IntentKind::Pair {
                word: schematic_words::PairWord::Symmetric | schematic_words::PairWord::Mirrored,
                ..
            },
            [a, b],
        ) => Some(pair_axis(*a, *b)),
        _ => None,
    };
    // The declaration without its doc, which `reason` gives beside it, and
    // a `forward_biased`'s `why` written as an ellipsis, for the same.
    let mut bare = entry.clone();
    bare.doc = None;
    let mut reason = entry
        .doc
        .as_ref()
        .map(|doc| doc.value.clone())
        .unwrap_or_default();
    if let IntentKind::ForwardBiased { why, .. } = &mut bare.kind {
        if reason.is_empty() {
            reason = why.value.clone();
        } else {
            reason = format!("{}\n\n{reason}", why.value);
        }
        why.value = "\u{2026}".to_owned();
    }
    let when = entry
        .when
        .as_ref()
        .map(|when| {
            text.get(when.range.start as usize..when.range.end as usize)
                .unwrap_or_default()
                .to_owned()
        })
        .unwrap_or_default();
    IntentView {
        word,
        kind,
        label,
        declaration: schematic_format::print_intent(&bare),
        reason: reason.trim().to_owned(),
        parts: marked_parts,
        nets: marked_nets,
        missing,
        present,
        when,
        line,
        boxes,
        axis,
    }
}

/// The axis of the pair of parts in the boxes `a` and `b`: between their
/// centres, across the line that joins them, past both.
fn pair_axis(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    let centre = |[x0, y0, x1, y1]: [f64; 4]| ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (ax, ay) = centre(a);
    let (bx, by) = centre(b);
    let overhang = AXIS_OVERHANG * PITCH;
    if (ax - bx).abs() >= (ay - by).abs() {
        let x = (ax + bx) / 2.0;
        [x, a[1].min(b[1]) - overhang, x, a[3].max(b[3]) + overhang]
    } else {
        let y = (ay + by) / 2.0;
        [a[0].min(b[0]) - overhang, y, a[2].max(b[2]) + overhang, y]
    }
}

/// The intents by kind, each kind in the order in which it first comes, and
/// those that the variant lacks last, in one group.
fn groups(intents: &[IntentView]) -> Vec<Group> {
    let mut groups: Vec<(String, Group)> = Vec::new();
    let mut absent = Vec::new();
    for (index, intent) in intents.iter().enumerate() {
        if !intent.present {
            absent.push(index);
            continue;
        }
        if let Some((_, group)) = groups.iter_mut().find(|(word, _)| *word == intent.word) {
            group.intents.push(index);
        } else {
            groups.push((
                intent.word.clone(),
                Group {
                    label: kind(&intent.word).1,
                    intents: vec![index],
                },
            ));
        }
    }
    let mut groups: Vec<Group> = groups.into_iter().map(|(_, group)| group).collect();
    if !absent.is_empty() {
        groups.push(Group {
            label: ABSENT_GROUP.to_owned(),
            intents: absent,
        });
    }
    groups
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
