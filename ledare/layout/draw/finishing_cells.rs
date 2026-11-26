//! The drawn cell and the cells that it places, as `finish`'s checks read
//! them: the cell's own `Geometry`, and each placed cell's tree
//! (`cell_tree`), whose top is the cell placed. `_flattened` and `_flat` of
//! layout.py, a placed cell's box, `Cell.flat`, `Cell.cells`' cells of one
//! name, and `_draws`.

use std::collections::HashMap;

use buffa::Message;
use cell_rust_proto::ledare::{Geometry, Pin, cell};
use cell_tree::Tree;
use circuit_rust_proto::ledare::Module;
use geometry::{Rect, Transform};

use crate::{Placed, instances};

/// How many levels of cells within cells a walk reads, as row_cells.rs
/// bounds Python's recursion (its `LEVELS`).
const LEVELS: usize = 900;

/// A shape of the cell or of a cell placed in it, where it stands in the
/// cell, as `_flattened` gives it (layout.py's `Shape`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flat {
    pub layer: String,
    pub rect: Rect,
    pub net: String,
    pub source: i32,
    pub relaxed_strip: bool,
    pub scope: String,
}

/// A pin of a block placed in the cell, at any depth, where it stands in
/// the cell, as `_flattened` gives it (connectivity.py's `PlacedPin`): the
/// path of the block's instance, the pin's port, its net as the cell
/// names it, its layer and its rectangle, and whether the block was drawn
/// elsewhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinAt {
    pub path: String,
    pub port: String,
    pub net: String,
    pub layer: String,
    pub rect: Rect,
    pub external: bool,
}

/// What `_flattened` gives, its shapes and its placed pins, each in its
/// order.
#[derive(Clone, Debug, Default)]
pub struct Flattened {
    pub shapes: Vec<Flat>,
    pub pins: Vec<PinAt>,
}

/// Why a walk stopped: a coordinate past 64 bits, as Python's `Rect`
/// refused it; the recursion's limit; or an instance that its block lacks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unwalked {
    Overflow,
    Recursion,
    NoInstance(String, String),
}

/// The pins of the cell made at `at` of `tree`, as `Cell.pins` holds them:
/// its drawing's, or of a cell drawn elsewhere those of its message.
pub fn pins(tree: &Tree, at: usize) -> &[Pin] {
    match &tree.message(at).body {
        Some(cell::Body::Geometry(geometry)) => &geometry.pins,
        Some(cell::Body::ExternalGds(external)) => &external.pins,
        None => &[],
    }
}

/// Whether the cell made at `at` of `tree`, or a cell placed in it, draws a
/// shape on `layer` (`_draws`).
pub fn draws(tree: &Tree, at: usize, layer: &str) -> bool {
    let mut seen: HashMap<usize, bool> = HashMap::new();
    draws_in(tree, at, layer, &mut seen)
}

fn draws_in(tree: &Tree, at: usize, layer: &str, seen: &mut HashMap<usize, bool>) -> bool {
    if let Some(&known) = seen.get(&at) {
        return known;
    }
    let found = tree.geometry(at).shapes.iter().any(|s| s.layer == layer)
        || tree.cells()[at]
            .instances
            .iter()
            .any(|i| draws_in(tree, i.cell, layer, seen));
    seen.insert(at, found);
    found
}

/// The box of the cell made at `at` of `tree` (`Cell.bbox`): its shapes,
/// its pins and the cells that it places, where they stand; None of an
/// empty cell.
pub fn bounds(tree: &Tree, at: usize) -> Result<Option<Rect>, Unwalked> {
    bounds_in(tree, at, 0)
}

fn bounds_in(tree: &Tree, at: usize, depth: usize) -> Result<Option<Rect>, Unwalked> {
    if depth >= LEVELS {
        return Err(Unwalked::Recursion);
    }
    let made = &tree.cells()[at];
    let mut rects: Vec<Rect> = made.rects.clone();
    rects.extend(
        pins(tree, at)
            .iter()
            .map(|pin| cell_tree::rect(pin.rect.as_option())),
    );
    for instance in &made.instances {
        if let Some(inner) = bounds_in(tree, instance.cell, depth + 1)? {
            rects.push(
                instance
                    .transform
                    .checked_rect(&inner)
                    .ok_or(Unwalked::Overflow)?,
            );
        }
    }
    Ok(Rect::bounding(rects))
}

/// A net's name as `_flattened` names it, of `prefix` and `outer`: a
/// block's port by the net that it joins, its other nets by their path.
fn renamed(net: &str, prefix: &str, outer: &HashMap<String, String>) -> String {
    if net.is_empty() {
        String::new()
    } else {
        outer
            .get(net)
            .cloned()
            .unwrap_or_else(|| format!("{prefix}{net}"))
    }
}

/// The modules of `package`, by name.
pub fn blocks_of(package: &circuit_rust_proto::ledare::Package) -> HashMap<&str, &Module> {
    package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect()
}

/// The shapes and pins of `flat` from `from` and `pins` on moved by `t`,
/// each checked, as `transformed` moved each.
fn moved(flat: &mut Flattened, from: usize, pins: usize, t: &Transform) -> Result<(), Unwalked> {
    for s in &mut flat.shapes[from..] {
        s.rect = t.checked_rect(&s.rect).ok_or(Unwalked::Overflow)?;
    }
    for p in &mut flat.pins[pins..] {
        p.rect = t.checked_rect(&p.rect).ok_or(Unwalked::Overflow)?;
    }
    Ok(())
}

/// The block's instances' connections, each port's net named as
/// `_flattened` names it.
fn connections(
    block: &Module,
    prefix: &str,
    outer: &HashMap<String, String>,
) -> HashMap<String, HashMap<String, String>> {
    instances(block)
        .iter()
        .map(|i| {
            let ports = i
                .connections
                .iter()
                .map(|c| (c.port.clone(), renamed(&c.net, prefix, outer)))
                .collect();
            (i.name.clone(), ports)
        })
        .collect()
}

/// The modules of `block`'s instances, by name, the last of a name's, as
/// `Block.instance` finds one in its dict: read once a walk of the block,
/// not once an instance (Sol's review of !1310).
struct Children<'b> {
    block: &'b Module,
    modules: HashMap<&'b str, &'b str>,
}

impl<'b> Children<'b> {
    fn of(block: &'b Module) -> Children<'b> {
        let mut modules = HashMap::new();
        for i in instances(block) {
            modules.insert(i.name.as_str(), i.module.as_str());
        }
        Children { block, modules }
    }

    /// The module of the instance `name` (`Block.instance`).
    fn child<'m>(
        &self,
        name: &str,
        blocks: &HashMap<&str, &'m Module>,
    ) -> Result<&'m Module, Unwalked> {
        self.modules
            .get(name)
            .and_then(|module| blocks.get(module).copied())
            .ok_or_else(|| Unwalked::NoInstance(self.block.name.clone(), name.to_string()))
    }
}

/// What a walk reads of the cells: the blocks' modules by name, and
/// whether a subcell's shapes carry its scope.
struct Walking<'m> {
    blocks: &'m HashMap<&'m str, &'m Module>,
    scoped: bool,
}

impl Walking<'_> {
    /// `_flattened` of the cell made at `at` of `tree`, the cell of `block`'s
    /// layout, its nets named after `prefix` and `outer`, into `out`, in the
    /// cell's coordinates.
    #[allow(clippy::too_many_arguments)]
    fn tree(
        &self,
        tree: &Tree,
        at: usize,
        block: &Module,
        prefix: &str,
        outer: &HashMap<String, String>,
        scoped: bool,
        out: &mut Flattened,
        depth: usize,
    ) -> Result<(), Unwalked> {
        if depth >= LEVELS {
            return Err(Unwalked::Recursion);
        }
        let made = &tree.cells()[at];
        let geometry = tree.geometry(at);
        for (shape, rect) in geometry.shapes.iter().zip(&made.rects) {
            out.shapes.push(Flat {
                layer: shape.layer.clone(),
                rect: *rect,
                net: renamed(&shape.net, prefix, outer),
                source: shape.source.to_i32(),
                relaxed_strip: shape.relaxed_strip,
                scope: if scoped {
                    shape.scope.clone()
                } else {
                    String::new()
                },
            });
        }
        let external = tree.external(at).is_some();
        if !prefix.is_empty() {
            for pin in pins(tree, at) {
                out.pins.push(PinAt {
                    path: prefix[..prefix.len() - 1].to_string(),
                    port: pin.net.clone(),
                    net: renamed(&pin.net, prefix, outer),
                    layer: pin.layer.clone(),
                    rect: cell_tree::rect(pin.rect.as_option()),
                    external,
                });
            }
        }
        if external {
            for pin in pins(tree, at) {
                out.shapes.push(Flat {
                    layer: pin.layer.clone(),
                    rect: cell_tree::rect(pin.rect.as_option()),
                    net: renamed(&pin.net, prefix, outer),
                    source: 0,
                    relaxed_strip: false,
                    scope: String::new(),
                });
            }
        }
        let joined = connections(block, prefix, outer);
        let children = Children::of(block);
        for instance in &made.instances {
            let (shapes, pinned) = (out.shapes.len(), out.pins.len());
            if tree.geometry(instance.cell).subcell {
                self.tree(
                    tree,
                    instance.cell,
                    block,
                    prefix,
                    outer,
                    scoped,
                    out,
                    depth + 1,
                )?;
                moved(out, shapes, pinned, &instance.transform)?;
                if scoped {
                    for s in &mut out.shapes[shapes..] {
                        s.scope = within(&instance.name, &s.scope);
                    }
                }
                continue;
            }
            let module = children.child(&instance.name, self.blocks)?;
            let inner = joined.get(&instance.name).cloned().unwrap_or_default();
            self.tree(
                tree,
                instance.cell,
                module,
                &format!("{prefix}{}/", instance.name),
                &inner,
                false,
                out,
                depth + 1,
            )?;
            moved(out, shapes, pinned, &instance.transform)?;
        }
        Ok(())
    }
}

/// The path within the cell placed as `instance` of the drawing at `path`
/// in it (subcells.py's `within`).
pub fn within(instance: &str, path: &str) -> String {
    if path.is_empty() {
        instance.to_string()
    } else {
        format!("{instance}/{path}")
    }
}

/// `_flattened` of the drawn cell, `geometry`, of the block `block`, the
/// cells that it places `placed`: its own shapes, then each placed cell's,
/// a subcell's transparent, where they stand in it; and the placed blocks'
/// pins. Where `scoped`, each shape that a subcell drew carries the
/// subcell's scope, and the cell's own and its blocks' theirs or "".
pub fn flattened(
    geometry: &Geometry,
    placed: &[Placed<'_>],
    block: &Module,
    blocks: &HashMap<&str, &Module>,
    scoped: bool,
) -> Result<Flattened, Unwalked> {
    let walking = Walking { blocks, scoped };
    let mut out = Flattened::default();
    for shape in &geometry.shapes {
        out.shapes.push(Flat {
            layer: shape.layer.clone(),
            rect: cell_tree::rect(shape.rect.as_option()),
            net: shape.net.clone(),
            source: shape.source.to_i32(),
            relaxed_strip: shape.relaxed_strip,
            scope: if scoped {
                shape.scope.clone()
            } else {
                String::new()
            },
        });
    }
    let empty = HashMap::new();
    let joined = connections(block, "", &empty);
    let children = Children::of(block);
    for p in placed {
        let (shapes, pinned) = (out.shapes.len(), out.pins.len());
        if p.subcell() {
            walking.tree(p.tree, 0, block, "", &empty, walking.scoped, &mut out, 1)?;
            moved(&mut out, shapes, pinned, &p.transform)?;
            if scoped {
                for s in &mut out.shapes[shapes..] {
                    s.scope = within(&p.name, &s.scope);
                }
            }
            continue;
        }
        let module = children.child(&p.name, blocks)?;
        let inner = joined.get(&p.name).cloned().unwrap_or_default();
        walking.tree(
            p.tree,
            0,
            module,
            &format!("{}/", p.name),
            &inner,
            false,
            &mut out,
            1,
        )?;
        moved(&mut out, shapes, pinned, &p.transform)?;
    }
    Ok(out)
}

/// A shape of `Cell.flat`: its instance's path ("" for the cell's own),
/// its layer, its rectangle where it stands and its net as its cell names
/// it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plain {
    pub path: String,
    pub layer: String,
    pub rect: Rect,
    pub net: String,
}

/// The shapes of the placed cell `p` as `Cell.flat` of the cell that places
/// it gives them: each of its tree's, its path after its instance's, where
/// it stands.
pub fn placed_flat(p: &Placed<'_>) -> Result<Vec<Plain>, Unwalked> {
    let mut found = Vec::new();
    for item in p.tree.flat(0) {
        let item = item.map_err(|_| Unwalked::Overflow)?;
        let message = item.message(p.tree);
        found.push(Plain {
            path: within(&p.name, &item.path),
            layer: message.layer.clone(),
            rect: p
                .transform
                .checked_rect(&item.rect)
                .ok_or(Unwalked::Overflow)?,
            net: message.net.clone(),
        });
    }
    Ok(found)
}

/// `Cell.flat` of the drawn cell: its own shapes, then each placed cell's.
pub fn cell_flat(geometry: &Geometry, placed: &[Placed<'_>]) -> Result<Vec<Plain>, Unwalked> {
    let mut found: Vec<Plain> = geometry
        .shapes
        .iter()
        .map(|s| Plain {
            path: String::new(),
            layer: s.layer.clone(),
            rect: cell_tree::rect(s.rect.as_option()),
            net: s.net.clone(),
        })
        .collect();
    for p in placed {
        found.extend(placed_flat(p)?);
    }
    Ok(found)
}

/// The layers that the cell made at `at` of `tree` leaves open
/// (`Cell.opened`): those that its statements name, sorted.
pub fn opened(tree: &Tree, at: usize) -> Vec<String> {
    opened_of(&tree.geometry(at).open_layers)
}

/// The layers that `statements` leave open, sorted, each once.
pub fn opened_of(statements: &[cell_rust_proto::ledare::OpenLayers]) -> Vec<String> {
    let mut found: Vec<String> = statements
        .iter()
        .flat_map(|o| o.layers.iter().cloned())
        .collect();
    found.sort();
    found.dedup();
    found
}

/// A cell that the walk of `Cell.cells` meets: the drawn cell, or a cell
/// of a placed cell's tree, by the tree's place and the cell's.
type Met = Option<(usize, usize)>;

/// Of the drawn cell of name `top`, `geometry`, and the cells that it
/// places, `placed`, each its tree and its instance's name, the name of a
/// cell that two different cells have, the first that the walk of
/// `Cell.cells` meets, depth first in the instances' order; None where
/// each name is one cell's.
pub fn different(
    top: &str,
    geometry: &Geometry,
    placed: &[(&Tree, String)],
) -> Result<Option<String>, String> {
    let mut by_name: HashMap<String, Met> = HashMap::new();
    let mut fingerprints: HashMap<Met, String> = HashMap::new();
    by_name.insert(top.to_string(), None);
    let mut stack: Vec<(usize, usize)> = (0..placed.len()).rev().map(|k| (k, 0)).collect();
    while let Some((k, at)) = stack.pop() {
        let tree = placed[k].0;
        let name = tree.name(at).to_string();
        if let Some(known) = by_name.get(&name).copied() {
            let same = match known {
                Some((j, b)) => std::ptr::eq(placed[j].0, tree) && b == at,
                None => false,
            };
            if !same {
                let a = fingerprint(placed, known, top, geometry, &mut fingerprints)?;
                let b = fingerprint(placed, Some((k, at)), top, geometry, &mut fingerprints)?;
                if a != b {
                    return Ok(Some(name));
                }
            }
            continue;
        }
        by_name.insert(name, Some((k, at)));
        let made = &tree.cells()[at];
        stack.extend(made.instances.iter().rev().map(|i| (k, i.cell)));
    }
    Ok(None)
}

/// cell.py's fingerprint of a cell of the walk (`cell_library::fingerprint`):
/// of its message, as read, and its placed cells', in their instances'
/// names' order; the drawn cell's of its message as written.
fn fingerprint(
    placed: &[(&Tree, String)],
    cell: Met,
    top: &str,
    geometry: &Geometry,
    known: &mut HashMap<Met, String>,
) -> Result<String, String> {
    if let Some(found) = known.get(&cell) {
        return Ok(found.clone());
    }
    let mut children: Vec<(String, String)> = Vec::new();
    let message = match cell {
        None => {
            for (k, (_, name)) in placed.iter().enumerate() {
                let found = fingerprint(placed, Some((k, 0)), top, geometry, known)?;
                children.push((name.clone(), found));
            }
            crate::cell_message(top, geometry).encode_to_vec()
        }
        Some((k, at)) => {
            let tree = placed[k].0;
            for i in &tree.cells()[at].instances {
                let found = fingerprint(placed, Some((k, i.cell)), top, geometry, known)?;
                children.push((i.name.clone(), found));
            }
            tree.bytes(at).to_vec()
        }
    };
    children.sort_by(|a, b| a.0.cmp(&b.0));
    let held: Vec<&str> = children.iter().map(|(_, f)| f.as_str()).collect();
    let found = cell_library::fingerprint(&message, &held)
        .map_err(|_| "ValueError: a cell's message is malformed".to_string())?;
    known.insert(cell, found.clone());
    Ok(found)
}
