// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows of cells that the drawing program places (proposals/done/
//! layout_in_rust.md, step 6b-2), as `Layout._row_children` found their
//! cells and `_draw_native` placed them: each instance that a row of cells
//! places, the cell that its block's own layout drew, of the children's
//! cells found by its module (model/'s `child_cells`), or a subcell's cell,
//! of the subcells given; placed in the cell where the placement put it;
//! and the cell as placed (`_RowCell`), its shapes at every depth named as
//! `_flat` names the layout's nets, and its box.

use cell_rust_proto::ledare::{
    DeviceRect, Library, Pin, Placement as PlacementMessage, Shape, cell,
};
use cell_tree::{Refusal, Tree};
use child_cells::Children;
use circuit_rust_proto::ledare::{Instance, Module, Package, intent, module};
use declarations_rust_proto::ledare::procedural::SchematicBindings;
use geometry::{Rect, Transform};
use placement_rust_proto::ledare::rows::{Declarations, Placed, Subcell};
use rows::declarations::{instances_repr, located};
use rows::messages::native_of;
use rows::native::Native;
use rows_placing::{Carried, Failed};
use std::collections::HashMap;

/// A cell that a row of cells placed (layout.py's `_RowCell`): its
/// instance's name, its row's, its shapes at every depth with the layout's
/// nets, in its own coordinates, and its box; and of a subcell's, the
/// fingers that it records drawing (cell.proto's `Geometry.fingers`), which
/// are the layout's own, a block's being its own cell's, and the axis
/// height about which it is its own image top to bottom, twice over, in its
/// own coordinates, or why its own drawing settled none (cell.proto's
/// `Geometry.twice_axis_y`, `axis_unsettled`), which a frame that relies on
/// it reads (strips.rs).
#[derive(Clone, Debug, PartialEq)]
pub struct RowCell {
    pub name: String,
    pub row: String,
    pub shapes: Vec<Shape>,
    pub bbox: Rect,
    pub fingers: Vec<DeviceRect>,
    pub own_axis: OwnAxis,
}

/// What a subcell's cell records of the height about which it is its own
/// image top to bottom ([`RowCell::own_axis`]).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum OwnAxis {
    /// No subcell's cell: a block's.
    #[default]
    Block,
    /// A subcell's cell, its height twice over where its own drawing
    /// settled one, and why it settled none where it asked for one but its
    /// sources gave none or several, "" where it asked for none; and what
    /// stands its height between two grid points, "" where nothing does.
    Subcell {
        twice_axis_y: Option<i64>,
        unsettled: String,
        off_grid: String,
    },
}

/// The netlist's instances of `module`, none where its body is another.
fn instances(module: &Module) -> &[Instance] {
    match &module.body {
        Some(module::Body::Netlist(netlist)) => &netlist.instances,
        _ => &[],
    }
}

/// Each instance of `module` by its name, and its module's name, as a dict
/// of them kept them, the last of a name.
fn modules_of(module: &Module) -> HashMap<&str, &str> {
    instances(module)
        .iter()
        .map(|i| (i.name.as_str(), i.module.as_str()))
        .collect()
}

/// Whether the subcell of `part`'s stands alone in its row of cells
/// (layout.py's `_stands_alone`): where it has an axis of its own, or draws
/// a member of a pair that `module` declares, symmetric or mirrored.
fn stands_alone(part: &part_rust_proto::ledare::stick::Part, module: &Module) -> bool {
    if part.axis {
        return true;
    }
    let owns = |name: &str| {
        part.devices
            .iter()
            .chain(&part.instances)
            .any(|n| n == name)
    };
    let Some(module::Body::Netlist(netlist)) = &module.body else {
        return false;
    };
    netlist.intents.iter().any(|i| match &i.kind {
        Some(intent::Kind::Symmetry(pair)) => owns(&pair.a) || owns(&pair.b),
        Some(intent::Kind::Mirrored(pair)) => owns(&pair.a) || owns(&pair.b),
        _ => false,
    })
}

/// Resolves one placed child instance against `children`, using `bindings`
/// (`SchematicBindings.instances -> child_field -> Children::of_field`)
/// whenever `bindings` is present and `children` carries explicit child-field
/// bindings; otherwise validates via `Children::of_module`.
pub fn resolve_child_instance(
    instance: &str,
    module: &str,
    pdk: &str,
    bindings: Option<&SchematicBindings>,
    children: &mut Children,
) -> Result<usize, String> {
    if let Some(bindings) = bindings {
        let Some(ib) = bindings.instances.iter().find(|ib| ib.name == instance) else {
            return Err(format!(
                "{instance} ({module}): schematic bindings do not declare an instance entry for \
                 `{instance}`"
            ));
        };
        if children.has_field_bindings() && !ib.child_field.is_empty() {
            return children.of_field(instance, &ib.child_field, module, pdk);
        }
    }
    children.of_module(instance, module, pdk)
}

/// Read-only lookup of one placed child instance against `children`, using
/// `bindings` (`SchematicBindings.instances -> child_field -> binding_of_field`)
/// whenever `bindings` is present and `children` carries explicit child-field
/// bindings; otherwise uses `Children::binding_of_module`.
pub fn resolve_child_instance_readonly(
    instance: &str,
    module: &str,
    pdk: &str,
    bindings: Option<&SchematicBindings>,
    children: &Children,
) -> Result<usize, String> {
    if let Some(bindings) = bindings {
        let Some(ib) = bindings.instances.iter().find(|ib| ib.name == instance) else {
            return Err(format!(
                "{instance} ({module}): schematic bindings do not declare an instance entry for \
                 `{instance}`"
            ));
        };
        if children.has_field_bindings() && !ib.child_field.is_empty() {
            let at = children.binding_of_field(instance, &ib.child_field)?;
            let child = children.child(at);
            if child.pdk() != pdk {
                return Err(format!(
                    "{instance} ({module}): the cells given of it, from {}, are drawn on {}, not \
                     on {pdk}",
                    child.label(),
                    child.pdk()
                ));
            }
            if child.top() != module {
                return Err(format!(
                    "{instance}: the cells given from {} are of {}, not of {module}",
                    child.label(),
                    child.top()
                ));
            }
            return Ok(at);
        }
    }
    children.binding_of_module(instance, module, pdk)
}

/// What the placement's request carries of the rows of cells that
/// `declarations` declare, the layout's module `module`'s, named `name`, as
/// `_row_children` found it: refused where a subcell that stands alone
/// stands among other cells, or where an instance's cells aren't given as
/// `Children::of_field` (when `bindings` is present) or `Children::of_module`
/// takes them, each after the row's source, in its words; the Libraries of the
/// cells of each instance that the rows place, each top's once, in the order
/// found; and, where any row of cells is, the modules below the circuit's top
/// and every subcell given.
pub fn carried(
    declarations: &Declarations,
    module: &Module,
    bindings: Option<&SchematicBindings>,
    children: &mut Children,
    subcells: &[Subcell],
    pdk: &str,
) -> Result<Carried, Failed> {
    let name = module.name.as_str();
    let modules = modules_of(module);
    let alone: Vec<&str> = subcells
        .iter()
        .filter_map(|s| s.part.as_option())
        .filter(|part| stands_alone(part, module))
        .map(|part| part.name.as_str())
        .collect();
    let mut found: Vec<(String, usize)> = Vec::new();
    let mut placed = false;
    for row in declarations.frames.iter().flat_map(|frame| &frame.rows) {
        let Native::Instances(cells) = native_of(row) else {
            continue;
        };
        placed = true;
        let names = cells.names();
        let among: Vec<&String> = names
            .iter()
            .filter(|n| alone.contains(&n.as_str()))
            .collect();
        if let Some(first) = among.first()
            && names.len() > 1
        {
            return Err(Failed::Refused(format!(
                "{name}: {}",
                located(
                    &cells.source,
                    &format!(
                        "{}: the subcell {first} {}",
                        instances_repr(&cells),
                        rows::instances::ALONE
                    )
                )
            )));
        }
        for instance in &names {
            let Some(&of) = modules.get(instance.as_str()) else {
                continue;
            };
            let at =
                resolve_child_instance(instance, of, pdk, bindings, children).map_err(|error| {
                    Failed::Refused(format!(
                        "{name}: {}",
                        located(
                            &cells.source,
                            &format!("{}: {error}", instances_repr(&cells))
                        )
                    ))
                })?;
            match found.iter_mut().find(|(n, _)| n == instance) {
                Some(entry) => entry.1 = at,
                None => found.push((instance.clone(), at)),
            }
        }
    }
    if !placed {
        return Ok(Carried::default());
    }
    let mut tops: Vec<(&str, &str, &Library)> = Vec::new();
    let mut cells = Vec::new();
    let mut child_interfaces = Vec::new();
    for (instance, at) in &found {
        let child = children.child(*at);
        let Some(library) = child.library() else {
            return Err(Failed::Unreadable(format!(
                "{}: its cells were refused",
                child.source()
            )));
        };
        if let Some(iface) = child.interface()
            && !iface.identity.as_option().is_none_or(|id| id.unchecked)
        {
            child_interfaces.push(placement_rust_proto::ledare::rows::ChildInterface {
                instance: instance.clone(),
                interface: buffa::MessageField::some(iface.clone()),
                ..Default::default()
            });
        }
        if let Some(&(_, prev_label, prev_lib)) = tops.iter().find(|(t, _, _)| *t == child.top()) {
            if prev_lib != library {
                return Err(Failed::Refused(format!(
                    "{name}: {instance}: the cells given of its module, {}, differ, from \
                     {prev_label} and from {}, and a layout holds one cell of a name: two \
                     different cells are named {}",
                    child.top(),
                    child.label(),
                    child.top()
                )));
            }
            continue;
        }
        tops.push((child.top(), child.label(), library));
        cells.push(library.clone());
    }
    child_interfaces.sort_by(|a, b| a.instance.cmp(&b.instance));
    Ok(Carried {
        cells,
        modules: true,
        subcells: subcells.to_vec(),
        child_interfaces,
    })
}

/// Why a cell can't be placed: a refusal's words before the drawing
/// step's opening, as the Python drawing's `place` raised a
/// ValueError, or the class and the words of another of the Python's.
pub enum Unplaced {
    Refused(String),
    Raised(&'static str, String),
}

impl From<Refusal> for Unplaced {
    fn from(refusal: Refusal) -> Unplaced {
        match refusal.kind() {
            "CellError" | "ValueError" => Unplaced::Refused(refusal.to_string()),
            kind => Unplaced::Raised(kind, refusal.to_string()),
        }
    }
}

/// The cells that `placed`'s rows of cells place, each where the placement
/// put it, as `_draw_native` placed them in the cell: its instance in
/// `placements`, of the cell given of its module among `children`, or of
/// its subcell's cells among `subcells`, each named by its top cell's
/// name; and each as placed, a `RowCell`, its shapes named as `_flat`
/// names them, a block's by the nets of its instance's connections in the
/// layout's module `module`, of `package`.
pub fn placed_cells(
    placed: &Placed,
    package: &Package,
    module: &Module,
    bindings: Option<&SchematicBindings>,
    children: &mut Children,
    subcells: &[Subcell],
    pdk: &str,
) -> Result<Vec<(PlacementMessage, RowCell)>, Unplaced> {
    let blocks: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let modules = modules_of(module);
    let connections: HashMap<&str, HashMap<String, String>> = instances(module)
        .iter()
        .map(|i| {
            let ports = i
                .connections
                .iter()
                .map(|c| (c.port.clone(), c.net.clone()))
                .collect();
            (i.name.as_str(), ports)
        })
        .collect();
    let Some(rows) = placed.rows.as_option() else {
        return Ok(Vec::new());
    };
    let mut found: Vec<(PlacementMessage, RowCell)> = Vec::new();
    for (row, extra) in rows.rows.iter().zip(&placed.placed_rows) {
        for at in &extra.placements {
            let transform = Transform {
                x: at.x,
                y: at.y,
                rotation: at.rotation,
                mirror: at.mirror,
            };
            let subcell = subcells
                .iter()
                .find(|s| s.part.as_option().is_some_and(|p| p.name == at.name));
            let (shapes, bbox, cell, fingers, own_axis) = match subcell {
                Some(subcell) => {
                    use buffa::Message;
                    let library = subcell.cells.as_option().cloned().unwrap_or_default();
                    let tree = Tree::read(library.encode_to_vec())?;
                    let shapes = flattened(&tree, 0, module, "", &HashMap::new(), &blocks, 0)?;
                    let top = tree.name(0).to_string();
                    // What its top cell records of its fingers and its own
                    // axis.
                    let geometry = (library.cells.iter()).find_map(|c| match &c.body {
                        Some(cell::Body::Geometry(g)) if c.name == top => Some(g),
                        _ => None,
                    });
                    let own_axis = OwnAxis::Subcell {
                        twice_axis_y: geometry.and_then(|g| g.twice_axis_y),
                        unsettled: geometry
                            .map(|g| g.axis_unsettled.clone())
                            .unwrap_or_default(),
                        off_grid: geometry
                            .map(|g| g.axis_off_grid.clone())
                            .unwrap_or_default(),
                    };
                    let fingers = geometry.map(|g| g.fingers.clone()).unwrap_or_default();
                    (shapes, bounds(&tree, 0, 0)?, top, fingers, own_axis)
                }
                None => {
                    let of = modules.get(at.name.as_str()).copied().unwrap_or_default();
                    let child = resolve_child_instance(&at.name, of, pdk, bindings, children)
                        .map_err(Unplaced::Refused)?;
                    let block = blocks.get(of).copied().ok_or_else(|| {
                        Unplaced::Raised("KeyError", format!("no module named {of}"))
                    })?;
                    let outer = connections
                        .get(at.name.as_str())
                        .cloned()
                        .unwrap_or_default();
                    let tree = children.tree(child)?;
                    let prefix = format!("{}/", at.name);
                    let shapes = flattened(tree, 0, block, &prefix, &outer, &blocks, 0)?;
                    (
                        shapes,
                        bounds(tree, 0, 0)?,
                        tree.name(0).to_string(),
                        Vec::new(),
                        OwnAxis::Block,
                    )
                }
            };
            found.push((
                PlacementMessage {
                    name: at.name.clone(),
                    cell,
                    x: transform.x,
                    y: transform.y,
                    rotation: transform.rotation,
                    mirror: transform.mirror,
                    ..Default::default()
                },
                RowCell {
                    name: at.name.clone(),
                    row: row.name.clone(),
                    shapes,
                    bbox,
                    fingers,
                    own_axis,
                },
            ));
        }
    }
    Ok(found)
}

/// How many levels of cells within cells the program walks of a cell that
/// a row of cells places: Python's `_flattened` recursed a frame a level,
/// to its recursion limit of 1,000 frames, those of its callers among them,
/// so that a hierarchy past about 950 levels ended it in a RecursionError,
/// at a depth that its callers' frames move. The program refuses one of
/// this many, fewer, by its walk's own count, at the same depth in every
/// form, as no block nests so deep: of the 104 libraries that the build's
/// blocks' and fixtures' drawings place, children's and subcells', the
/// deepest nests one level (2026-11-26), a cell that places cells that
/// place none.
pub const LEVELS: usize = 300;

/// The level below `depth`, the walk refused at `LEVELS` in the words of
/// Python's RecursionError.
fn deeper(depth: usize) -> Result<usize, Unplaced> {
    let below = depth + 1;
    if below >= LEVELS {
        return Err(Unplaced::Raised(
            "RecursionError",
            "maximum recursion depth exceeded".to_string(),
        ));
    }
    Ok(below)
}

/// A cell placed past the 64 bits of a coordinate, as the Python's
/// `Shape.transformed` and `Cell.bbox` raised it (`cell_tree::Overflow`).
fn overflow() -> Unplaced {
    Unplaced::Raised("OverflowError", cell_tree::Overflow.to_string())
}

/// The shapes of the cell made at `at` of `tree`, `depth` levels below the
/// cell that the row places, and of the cells placed in it, where they are
/// in it, with nets named as in the layout's cell
/// (layout.py's `_flattened`, its shapes): a block's ports, of `outer`, by
/// the nets that they are connected to, its other nets by their path after
/// `prefix`; a cell drawn elsewhere's pins as shapes of it, which the
/// rows' placement refuses before, as it reads no such cell; a subcell
/// placed in it transparent, its shapes the cell's own, its blocks at their
/// own paths; and each block placed in it named by its instance's
/// connections in `block`, the module of the block that the cell lays out,
/// of `blocks`.
fn flattened(
    tree: &Tree,
    at: usize,
    block: &Module,
    prefix: &str,
    outer: &HashMap<String, String>,
    blocks: &HashMap<&str, &Module>,
    depth: usize,
) -> Result<Vec<Shape>, Unplaced> {
    let name = |net: &str| -> String {
        if net.is_empty() {
            String::new()
        } else {
            outer
                .get(net)
                .cloned()
                .unwrap_or_else(|| format!("{prefix}{net}"))
        }
    };
    let made = &tree.cells()[at];
    let geometry = tree.geometry(at);
    let mut found = Vec::new();
    for (shape, rect) in geometry.shapes.iter().zip(&made.rects) {
        found.push(Shape {
            layer: shape.layer.clone(),
            net: name(&shape.net),
            rect: rect_message(rect),
            source: shape.source,
            relaxed_strip: shape.relaxed_strip,
            ..Default::default()
        });
    }
    if tree.external(at).is_some() {
        for pin in pins(tree, at) {
            found.push(Shape {
                layer: pin.layer.clone(),
                net: name(&pin.net),
                rect: rect_message(&cell_tree::rect(pin.rect.as_option())),
                ..Default::default()
            });
        }
    }
    let connections: HashMap<&str, HashMap<String, String>> = instances(block)
        .iter()
        .map(|i| {
            let ports = i
                .connections
                .iter()
                .map(|c| (c.port.clone(), name(&c.net)))
                .collect();
            (i.name.as_str(), ports)
        })
        .collect();
    let children = modules_of(block);
    for instance in &made.instances {
        let inner = if tree.geometry(instance.cell).subcell {
            flattened(
                tree,
                instance.cell,
                block,
                prefix,
                outer,
                blocks,
                deeper(depth)?,
            )?
        } else {
            let unknown = || {
                let mut known: Vec<&str> = children.keys().copied().collect();
                known.sort_unstable();
                let known = if known.is_empty() {
                    "none".to_string()
                } else {
                    known.join(", ")
                };
                Unplaced::Refused(format!(
                    "{} has no instance {} (its instances: {known})",
                    block.name,
                    ledare_literals::quoted(&instance.name)
                ))
            };
            let of = children.get(instance.name.as_str()).ok_or_else(unknown)?;
            let child = blocks.get(of).copied().ok_or_else(unknown)?;
            let ports = connections
                .get(instance.name.as_str())
                .ok_or_else(unknown)?;
            let path = format!("{prefix}{}/", instance.name);
            flattened(
                tree,
                instance.cell,
                child,
                &path,
                ports,
                blocks,
                deeper(depth)?,
            )?
        };
        for mut shape in inner {
            let rect = cell_tree::rect(shape.rect.as_option());
            let moved = instance
                .transform
                .checked_rect(&rect)
                .ok_or_else(overflow)?;
            shape.rect = rect_message(&moved);
            found.push(shape);
        }
    }
    Ok(found)
}

/// The pins of the cell made at `at` of `tree`, as `Cell.pins` holds them:
/// its drawing's, or, of a cell drawn elsewhere, those that its GDS's
/// message states (`ExternalGds.pins`).
fn pins(tree: &Tree, at: usize) -> &[Pin] {
    match &tree.message(at).body {
        Some(cell::Body::Geometry(geometry)) => &geometry.pins,
        Some(cell::Body::ExternalGds(external)) => &external.pins,
        None => &[],
    }
}

/// `rect` as a shape's message holds it.
fn rect_message(
    rect: &Rect,
) -> buffa::MessageField<cell_rust_proto::ledare::Rect, buffa::Inline<cell_rust_proto::ledare::Rect>>
{
    buffa::MessageField::some(cell_rust_proto::ledare::Rect {
        x0: rect.x0,
        y0: rect.y0,
        x1: rect.x1,
        y1: rect.y1,
        ..Default::default()
    })
}

/// The box of the cell made at `at` of `tree` (`Cell.bbox`), `depth`
/// levels below the cell that the row places: of its shapes, its pins and
/// the cells that it places, where they are; refused where a cell holds
/// none, as `CellError` refused it.
fn bounds(tree: &Tree, at: usize, depth: usize) -> Result<Rect, Unplaced> {
    let made = &tree.cells()[at];
    let mut rects: Vec<Rect> = made.rects.clone();
    rects.extend(
        pins(tree, at)
            .iter()
            .map(|pin| cell_tree::rect(pin.rect.as_option())),
    );
    for instance in &made.instances {
        let inner = bounds(tree, instance.cell, deeper(depth)?)?;
        rects.push(
            instance
                .transform
                .checked_rect(&inner)
                .ok_or_else(overflow)?,
        );
    }
    Rect::bounding(rects).ok_or_else(|| Unplaced::Refused(format!("{} is empty", tree.name(at))))
}

#[cfg(test)]
#[path = "row_cells_tests.rs"]
mod tests;
