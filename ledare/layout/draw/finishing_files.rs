// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The files that `draw` writes of the finished cell (proposals/done/
//! layout_in_rust.md, steps 6d-4b and 6d-4d), as generate.py's `write` and
//! `write_cells` write them, in their order: of the block's own layout,
//! the GDS of the library, as gds.py's `write_library` writes it (the
//! crate `cell_gds`); the cells, a Library of the drawn cell and of every
//! cell that it reaches, as cell.py's `_library_bytes` writes it; the
//! golden test's Drawing of it, in its canonical form; and of the
//! block's own layout the circuit as drawn (`dummies.drawn`), of which an
//! action of its own writes LVS's netlist, and the circuit.
//!
//! A cell that the drawn cell places is the cell made at its place of the
//! tree that it was read of, written back as read (`cell_records`, step 2):
//! a block's cells, or a flattened subcell's children's; but a cell where
//! the library's merge changes a shape's source is written again with the
//! merged sources (`library`). The merge gives each shape the highest source
//! among the shapes alike to it but for their sources, in every object of
//! its cell's name, that cell's own included, so that two shapes alike in
//! one cell, one GENERATED and one BLOCK, are both written BLOCK.

use std::collections::{BTreeSet, HashMap};

use buffa::Message;
use cell_rust_proto::ledare::{Cell, cell};
use cell_tree::Tree;
use draw_inputs::Failure;
use draw_rows::strip_edges;
use geometry::Rect;
use golden_rust_proto::ledare::{DeviceDrawn, Drawing};

use crate::records::{Boxless, cell_box};
use crate::{Finishing, Stop};

/// What `draw` writes, by its flag, in the order written; and the failure
/// at which the writing stopped, after the files before it, as the
/// Python's step wrote them before it raised.
#[derive(Debug, Default, PartialEq)]
pub struct Written {
    pub files: Vec<(&'static str, Vec<u8>)>,
    pub failure: Option<Failure>,
}

/// A cell that the library reaches: the drawn cell, or the cell made at a
/// place of a tree that it places.
#[derive(Clone, Copy)]
enum Reached<'t> {
    Top,
    Placed(&'t Tree, usize),
}

/// A rectangle as cell.proto holds it.
fn rect_message(r: &Rect) -> cell_rust_proto::ledare::Rect {
    cell_rust_proto::ledare::Rect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    }
}

/// A message's bytes as protobuf writes them deterministically.
fn serialized<M: Message>(message: &M) -> Vec<u8> {
    message.encode_to_vec()
}

/// A rectangle's message's corners, a key that a sort compares in turn.
fn corners(rect: Option<&cell_rust_proto::ledare::Rect>) -> (i64, i64, i64, i64) {
    let r = cell_tree::rect(rect);
    (r.x0, r.y0, r.x1, r.y1)
}

/// `cell`, a cell's message, in the golden tests' canonical form, which
/// they hash: whole, its repeated fields whose order means nothing sorted,
/// each by its key, a record by its bytes, a subcell scope's records by
/// their bytes, and its shapes without their sources (finishing_tests.rs).
pub(crate) fn canonical(mut cell: Cell) -> Cell {
    match &mut cell.body {
        Some(cell::Body::ExternalGds(external)) => {
            external
                .pins
                .sort_by_key(|p| (p.net.clone(), p.layer.clone(), corners(p.rect.as_option())));
        }
        Some(cell::Body::Geometry(g)) => {
            g.shapes.sort_by_key(|s| {
                (
                    s.layer.clone(),
                    s.net.clone(),
                    corners(s.rect.as_option()),
                    s.relaxed_strip,
                    s.scope.clone(),
                )
            });
            g.placements.sort_by_key(|p| p.name.clone());
            g.pins
                .sort_by_key(|p| (p.net.clone(), p.layer.clone(), corners(p.rect.as_option())));
            g.dummies.sort_by_key(|d| d.name.clone());
            g.single_cuts.sort_by_key(serialized);
            g.named_cuts.sort_by_key(serialized);
            g.sized_cuts.sort_by_key(serialized);
            g.passives.sort_by_key(serialized);
            g.fingers.sort_by_key(serialized);
            g.least_widths.sort_by_key(serialized);
            g.no_end_pads.sort_by_key(serialized);
            g.g13_lines.sort_by_key(serialized);
            g.end_pad_outcomes.sort_by_key(serialized);
            g.g13_outcomes.sort_by_key(serialized);
            g.guard_rings.sort_by_key(serialized);
            g.no_matched_enclosures.sort_by_key(serialized);
            g.least_rows.sort_by_key(serialized);
            g.tap_rows.sort_by_key(serialized);
            g.transistor_rows.sort_by_key(serialized);
            g.allow_unrelated_conductors.sort_by_key(serialized);
            g.partial_same_metal.sort_by_key(serialized);
            g.gaps_alike.sort_by_key(serialized);
            g.subcells.sort_by_key(|s| s.path.clone());
            for scope in &mut g.subcells {
                scope.transistor_rows.sort_by_key(serialized);
                scope.tap_rows.sort_by_key(serialized);
                scope.guard_rings.sort_by_key(serialized);
                scope.least_rows.sort_by_key(serialized);
                scope.gaps_alike.sort_by_key(serialized);
                scope.single_cuts.sort_by_key(serialized);
                scope.no_end_pads.sort_by_key(serialized);
                scope.least_widths.sort_by_key(serialized);
                scope.named_cuts.sort_by_key(serialized);
                scope.sized_cuts.sort_by_key(serialized);
                scope.allow_unrelated_conductors.sort_by_key(serialized);
            }
            for shape in &mut g.shapes {
                shape.source = Default::default();
            }
        }
        None => {}
    }
    cell
}

/// A cell that the library reaches, by object: its name, its message
/// without the library's sources (`Cell.proto`), whether it is a subcell's
/// own drawing's (`Cell.subcell`), and the cells that it places, each its
/// instance's name and its node, in their order. Node 0 is the drawn cell.
#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub(crate) name: String,
    pub(crate) message: Vec<u8>,
    pub(crate) subcell: bool,
    pub(crate) placed: Vec<(String, usize)>,
}

/// Why the cells reached can't be written: two different cells of one
/// name, as `CellError` refuses them; a shape's source of none of the
/// three, as Python's KeyError; or a cell's message that doesn't read.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Unwritten {
    Different(String),
    Source(i32),
    Malformed(String),
}

/// A shape's message as the library's crate reads one.
fn view(s: &cell_rust_proto::ledare::Shape) -> cell_library::Shape<'_> {
    let r = cell_tree::rect(s.rect.as_option());
    cell_library::Shape {
        layer: &s.layer,
        net: &s.net,
        rect: cell_library::Rect {
            x0: r.x0,
            y0: r.y0,
            x1: r.x1,
            y1: r.y1,
        },
        source: s.source.to_i32(),
        relaxed_strip: s.relaxed_strip,
        scope: &s.scope,
    }
}

fn placement_view(p: &cell_rust_proto::ledare::Placement) -> cell_library::Placement<'_> {
    cell_library::Placement {
        name: &p.name,
        cell: &p.cell,
        x: p.x,
        y: p.y,
        rotation: p.rotation,
        mirror: p.mirror,
    }
}

fn pin_view(p: &cell_rust_proto::ledare::Pin) -> cell_library::Pin<'_> {
    let r = cell_tree::rect(p.rect.as_option());
    cell_library::Pin {
        net: &p.net,
        layer: &p.layer,
        rect: cell_library::Rect {
            x0: r.x0,
            y0: r.y0,
            x1: r.x1,
            y1: r.y1,
        },
        scope: &p.scope,
    }
}

/// A node's cell read, refused by its name where it doesn't.
fn read(node: &Node) -> Result<Cell, Unwritten> {
    build_decode::decode::<Cell>(&node.message).map_err(|_| Unwritten::Malformed(node.name.clone()))
}

/// The first node of each name that node 0 reaches, in the order that
/// `Cell.cells` walks them: depth first, in the instances' order; two
/// different nodes of one name refused where their fingerprints differ,
/// and either kept where they don't, the first.
pub(crate) fn walked(nodes: &[Node]) -> Result<Vec<usize>, Unwritten> {
    let mut found = Vec::new();
    let mut by_name: HashMap<&str, usize> = HashMap::new();
    let mut prints: Option<Vec<String>> = None;
    let mut stack = vec![0];
    while let Some(k) = stack.pop() {
        let name = nodes[k].name.as_str();
        if let Some(&known) = by_name.get(name) {
            if known != k {
                if prints.is_none() {
                    prints = Some(fingerprints(nodes)?);
                }
                let prints = prints.as_ref().expect("computed");
                if prints[known] != prints[k] {
                    return Err(Unwritten::Different(name.to_string()));
                }
            }
            continue;
        }
        by_name.insert(name, k);
        found.push(k);
        stack.extend(nodes[k].placed.iter().rev().map(|(_, child)| *child));
    }
    Ok(found)
}

/// cell.py's fingerprint of each node (`cell_library::fingerprint`): of
/// its message, then of the cells that it places, by their instances'
/// names, as Python sorts them; a walk of a stack, children first, each
/// node's found once.
pub(crate) fn fingerprints(nodes: &[Node]) -> Result<Vec<String>, Unwritten> {
    let mut prints: Vec<Option<String>> = vec![None; nodes.len()];
    for start in 0..nodes.len() {
        let mut stack = vec![(start, false)];
        while let Some((k, ready)) = stack.pop() {
            if prints[k].is_some() {
                continue;
            }
            if !ready {
                stack.push((k, true));
                stack.extend(
                    nodes[k]
                        .placed
                        .iter()
                        .filter(|(_, child)| prints[*child].is_none())
                        .map(|(_, child)| (*child, false)),
                );
                continue;
            }
            let print = {
                let mut named: Vec<&(String, usize)> = nodes[k].placed.iter().collect();
                named.sort_by(|a, b| a.0.cmp(&b.0));
                let children: Vec<&str> = named
                    .iter()
                    .map(|(_, child)| prints[*child].as_deref().unwrap_or_default())
                    .collect();
                cell_library::fingerprint(&nodes[k].message, &children)
                    .map_err(|_| Unwritten::Malformed(nodes[k].name.clone()))?
            };
            prints[k] = Some(print);
        }
    }
    Ok(prints.into_iter().map(Option::unwrap_or_default).collect())
}

/// The library's sources: every shape of every node that node 0 reaches,
/// each node once, by object, depth first, merged by its cell's name
/// (`_library_bytes`' second walk, `cell_library::Sources`).
pub(crate) fn sources(nodes: &[Node]) -> Result<cell_library::Sources, Unwritten> {
    let mut sources = cell_library::Sources::default();
    let mut seen = vec![false; nodes.len()];
    let mut stack = vec![0];
    while let Some(k) = stack.pop() {
        if std::mem::replace(&mut seen[k], true) {
            continue;
        }
        if let Some(cell::Body::Geometry(g)) = &read(&nodes[k])?.body {
            let shapes: Vec<cell_library::Shape<'_>> = g.shapes.iter().map(view).collect();
            sources
                .add(&nodes[k].name, &shapes)
                .map_err(|cell_library::UnknownSource(source)| Unwritten::Source(source))?;
        }
        stack.extend(nodes[k].placed.iter().rev().map(|(_, child)| *child));
    }
    Ok(sources)
}

/// The cells file (`_library_bytes`): each of `found` by name, each
/// shape's source the library's merged one of its cell's name; a cell
/// whose sources so merged are its own written as read, and another
/// written again, its drawing of its shapes so merged and its records as
/// cell.py writes them; node 0 its top, with the PDK's name.
pub(crate) fn library(nodes: &[Node], found: &[usize], pdk: &str) -> Result<Vec<u8>, Unwritten> {
    let sources = sources(nodes)?;
    let mut named: Vec<(&str, Vec<u8>)> = Vec::with_capacity(found.len());
    for &k in found {
        let node = &nodes[k];
        let mut cell = read(node)?;
        let message = match &mut cell.body {
            Some(cell::Body::Geometry(g)) => {
                let merged: Vec<i32> = g
                    .shapes
                    .iter()
                    .map(|s| {
                        sources
                            .merged(&node.name, &view(s))
                            .unwrap_or(s.source.to_i32())
                    })
                    .collect();
                if merged
                    .iter()
                    .zip(&g.shapes)
                    .all(|(m, s)| *m == s.source.to_i32())
                {
                    node.message.clone()
                } else {
                    let shapes: Vec<cell_library::Shape<'_>> = g
                        .shapes
                        .iter()
                        .zip(&merged)
                        .map(|(s, m)| cell_library::Shape {
                            source: *m,
                            ..view(s)
                        })
                        .collect();
                    let placements: Vec<cell_library::Placement<'_>> =
                        g.placements.iter().map(placement_view).collect();
                    let pins: Vec<cell_library::Pin<'_>> = g.pins.iter().map(pin_view).collect();
                    let drawn = cell_library::drawn(&shapes, &placements, &pins);
                    let mut records = (**g).clone();
                    let records = cell_records::records(&mut records)
                        .map_err(|_| Unwritten::Malformed(node.name.clone()))?;
                    cell_library::cell(&node.name, &drawn, &records)
                }
            }
            _ => node.message.clone(),
        };
        named.push((&node.name, message));
    }
    named.sort_by(|a, b| a.0.cmp(b.0));
    let cells: Vec<Vec<u8>> = named.into_iter().map(|(_, message)| message).collect();
    Ok(cell_library::library(&cells, &nodes[0].name, pdk))
}

/// The paths of the subcells' own drawings' cells that the nodes place, at
/// every level, as `cell.walk()` names them: an instance's name in the
/// drawn cell, and below it its path, a slash and its name; sorted.
pub(crate) fn placed_subcells(nodes: &[Node]) -> Vec<String> {
    let mut found = Vec::new();
    let mut stack: Vec<(String, usize)> = vec![(String::new(), 0)];
    while let Some((path, k)) = stack.pop() {
        for (name, child) in &nodes[k].placed {
            let at = if path.is_empty() {
                name.clone()
            } else {
                format!("{path}/{name}")
            };
            if nodes[*child].subcell {
                found.push(at.clone());
            }
            stack.push((at, *child));
        }
    }
    found.sort();
    found
}

impl<'t> Finishing<'_, 't> {
    /// What `draw` writes of the finished cell (`generate.write`, or of a
    /// subcell's own drawing `write_cells`), each in turn, until one fails.
    pub fn written(&mut self) -> Written {
        let mut written = Written::default();
        if let Err(failure) = self.write(&mut written) {
            written.failure = Some(match failure {
                Stop::Failed(failure) => failure,
                // The files' refusals name no class: a caller takes a
                // failure of the files as a fault of Ledare's.
                Stop::RaisedAs(_, words) | Stop::Refused(words) => Failure::Refused(words),
            });
        }
        written
    }

    fn write(&mut self, written: &mut Written) -> Result<(), Stop> {
        self.spanned_strips()?;
        let (nodes, reached) = self.nodes()?;
        let unwritten = |failure: Unwritten| match failure {
            Unwritten::Different(name) => Stop::Failed(Failure::Refused(format!(
                "two different cells are named {name}"
            ))),
            Unwritten::Source(source) => self.raised("KeyError", &source.to_string()),
            Unwritten::Malformed(name) => {
                Stop::Failed(Failure::Unread(format!("{name}: a malformed cell")))
            }
        };
        let found = walked(&nodes).map_err(unwritten)?;
        let pdk = self.inputs.tech.pdk().name.clone();
        let cells = library(&nodes, &found, &pdk).map_err(unwritten)?;
        // The block's GDS first, of the library, before any other file, so
        // that what it refuses, as a subcell's cell that a child places or a
        // pin on a layer of no pin layers, is refused with nothing written,
        // as `generate.write` refuses it.
        if self.part().is_none() {
            let gds = self.gds(&cells)?;
            written.files.push(("--gds", gds));
        }
        written.files.push(("--cells", cells));
        let drawing = self.drawing(&nodes, &found)?;
        written.files.push(("--drawing", drawing));
        let drawing_bindings = self.drawing.provenance.to_drawing_bindings(
            &self.cell_name(),
            &pdk,
            &self.drawing.cell,
        );
        written
            .files
            .push(("--drawing-bindings", drawing_bindings.encode_to_vec()));
        if self.part().is_none() {
            let found: Vec<(String, Reached<'t>)> = found
                .iter()
                .map(|&k| (nodes[k].name.clone(), reached[k]))
                .collect();
            let drawn = self.drawn_circuit(&found)?;
            written.files.push(("--drawn-circuit", drawn));
            written
                .files
                .push(("--circuit", self.inputs.package.encode_to_vec()));
        }
        Ok(())
    }

    /// The GDS file of `cells`, the library's bytes, as gds.py's
    /// `write_library` writes it (the crate `cell_gds`), refusing external
    /// cells with polygons past `cell_gds::FRACTURED` vertices: refused as the
    /// Python refused it, a ValueError after the step's banner, the rules'
    /// failure as the `Tech` raised it, and an OverflowError, which the step
    /// didn't catch, a traceback.
    fn gds(&self, cells: &[u8]) -> Result<Vec<u8>, Stop> {
        let library = cell_gds::read(cells).map_err(|error| {
            Stop::Failed(Failure::Refused(format!("the cells' Library: {error}")))
        })?;
        cell_gds::write(&library, &self.inputs.tech, cell_gds::FRACTURED).map_err(|refusal| {
            match refusal {
                cell_gds::Refusal::Raised(error) => self.rules_failed(error),
                cell_gds::Refusal::Value(words) => Stop::Failed(Failure::Refused(words)),
                cell_gds::Refusal::Overflow(words) => self.raised("OverflowError", &words),
            }
        })
    }

    /// The cells that the drawn cell reaches, each object once, node 0 the
    /// drawn cell, each with what it is: the drawn cell's message its
    /// drawing and its records, a placed cell's its bytes as read.
    fn nodes(&mut self) -> Result<(Vec<Node>, Vec<Reached<'t>>), Stop> {
        let top = self.top_message()?;
        let mut nodes = vec![Node {
            name: self.cell_name(),
            message: top,
            subcell: self.drawing.cell.subcell,
            placed: Vec::new(),
        }];
        let mut reached = vec![Reached::Top];
        let mut at: HashMap<(usize, usize), usize> = HashMap::new();
        let mut stack = vec![0];
        while let Some(k) = stack.pop() {
            let children: Vec<(String, &'t Tree, usize)> = match reached[k] {
                Reached::Top => self
                    .drawing
                    .cell
                    .placements
                    .iter()
                    .zip(&self.cells)
                    .map(|(p, &(tree, a))| (p.name.clone(), tree, a))
                    .collect(),
                Reached::Placed(tree, a) => tree.cells()[a]
                    .instances
                    .iter()
                    .map(|i| (i.name.clone(), tree, i.cell))
                    .collect(),
            };
            let mut placed = Vec::with_capacity(children.len());
            for (name, tree, a) in children {
                let key = (std::ptr::from_ref(tree) as usize, a);
                let index = match at.get(&key) {
                    Some(&index) => index,
                    None => {
                        let index = nodes.len();
                        at.insert(key, index);
                        nodes.push(Node {
                            name: tree.name(a).to_string(),
                            message: tree.bytes(a).to_vec(),
                            subcell: tree.geometry(a).subcell,
                            placed: Vec::new(),
                        });
                        reached.push(Reached::Placed(tree, a));
                        stack.push(index);
                        index
                    }
                };
                placed.push((name, index));
            }
            nodes[k].placed = placed;
        }
        Ok((nodes, reached))
    }

    /// The drawn cell's message, as `Cell.proto` writes it: its drawing and
    /// its records.
    fn top_message(&mut self) -> Result<Vec<u8>, Stop> {
        let name = self.cell_name();
        let geometry = &self.drawing.cell;
        let shapes: Vec<cell_library::Shape<'_>> = geometry.shapes.iter().map(view).collect();
        let placements: Vec<cell_library::Placement<'_>> =
            geometry.placements.iter().map(placement_view).collect();
        let pins: Vec<cell_library::Pin<'_>> = geometry.pins.iter().map(pin_view).collect();
        let drawn = cell_library::drawn(&shapes, &placements, &pins);
        let records = cell_records::records(&mut self.drawing.cell)
            .map_err(|error| Failure::Unread(format!("{name}: the records: {error}")))?;
        Ok(cell_library::cell(&name, &drawn, &records))
    }

    /// The golden test's Drawing of the finished cell, in its canonical
    /// form: refused where a cell places a subcell's, each by its
    /// path; each cell of `found` in its canonical form, by name; what was
    /// drawn of each device, by name; the cell's box; and its rows'
    /// description.
    fn drawing(&mut self, nodes: &[Node], found: &[usize]) -> Result<Vec<u8>, Stop> {
        let placed = placed_subcells(nodes);
        if !placed.is_empty() {
            return Err(Stop::Failed(Failure::Refused(format!(
                "{}: it places the subcell {}, which its `finish` holds placed through its \
                 checks and then flattens, so no golden drawing holds it placed \
                 (stick_format.md, \"Subcells\")",
                self.cell_name(),
                placed.join(", ")
            ))));
        }
        let mut cells: Vec<(String, Cell)> = Vec::with_capacity(found.len());
        for &k in found {
            let node = &nodes[k];
            let read = build_decode::decode::<Cell>(&node.message)
                .map_err(|error| Failure::Unread(format!("{}: {error}", node.name)))?;
            cells.push((node.name.clone(), canonical(read)));
        }
        cells.sort_by(|a, b| a.0.cmp(&b.0));
        let mut devices: Vec<(String, i64)> = self
            .drawing
            .own
            .drawn
            .entries()
            .iter()
            .map(|(device, count)| (device.clone(), *count))
            .collect();
        devices.sort_by(|a, b| a.0.cmp(&b.0));
        let mut drawn = Vec::with_capacity(devices.len());
        for (device, count) in devices {
            let count = i32::try_from(count).map_err(|_| {
                Stop::Failed(Failure::Refused(format!("Value out of range: {count}")))
            })?;
            drawn.push(DeviceDrawn {
                device,
                count,
                ..Default::default()
            });
        }
        let bbox = self.drawn_box()?;
        Ok(Drawing {
            cells: cells.into_iter().map(|(_, c)| c).collect(),
            devices: drawn,
            bbox: buffa::MessageField::some(rect_message(&bbox)),
            description: self.drawing.rows.descriptions.join("\n\n"),
            ..Default::default()
        }
        .encode_to_vec())
    }

    /// A layout of several frames' strips (`Cell.strips`, draw/strips.rs),
    /// stood again across the finished cell's box: the drawing cut them
    /// across the box as the lowering left it, and `finish` draws past it,
    /// as GF180MCU's NDMY over a stated area's members' box stands 60 nm
    /// beyond a row of capacitor units, where the fill reads the box of the
    /// cell as written. The first starts at its left edge and the last ends
    /// at its right, and each seam stands where a frame mirrored left to
    /// right needs it of those edges (draw_rows/strip_edges.rs), so that the
    /// box's margin leaves no part of its strip unmirrored. Nothing of a
    /// cell with no strips.
    fn spanned_strips(&mut self) -> Result<(), Stop> {
        if self.drawing.cell.strips.is_empty() {
            return Ok(());
        }
        let found = self.drawn_box()?;
        let unread = |what: String| Stop::Failed(Failure::Unread(what));
        let placed = (self.drawing.rows.native.as_ref())
            .and_then(|native| native.placed())
            .ok_or_else(|| unread("the strips' rows: no rows placed".to_string()))?
            .map_err(|error| unread(format!("the strips' rows: {error}")))?;
        let rows = placed.rows.as_option().cloned().unwrap_or_default();
        let grid = self.inputs.tech.grid();
        strip_edges::span(
            &mut self.drawing.cell.strips,
            &rows,
            found.x0,
            found.x1,
            grid,
        )
        .map_err(unread)
    }

    /// The drawn cell's box (`Cell.bbox`): its shapes', its pins' and the
    /// cells' that it places, where they stand; refused of a cell of
    /// nothing drawn, by its name.
    fn drawn_box(&self) -> Result<Rect, Stop> {
        let cell = &self.drawing.cell;
        let mut rects: Vec<Rect> = cell
            .shapes
            .iter()
            .map(|s| cell_tree::rect(s.rect.as_option()))
            .chain(
                cell.pins
                    .iter()
                    .map(|p| cell_tree::rect(p.rect.as_option())),
            )
            .collect();
        for (p, &(tree, at)) in cell.placements.iter().zip(&self.cells) {
            let inner = cell_box(tree, at).map_err(|boxless| match boxless {
                Boxless::Empty(name) => Stop::Failed(Failure::Refused(format!("{name} is empty"))),
                Boxless::Overflow => self.overflow(),
            })?;
            rects.push(
                crate::transform_of(p)
                    .checked_rect(&inner)
                    .ok_or_else(|| self.overflow())?,
            );
        }
        Rect::bounding(rects)
            .ok_or_else(|| Stop::Failed(Failure::Refused(format!("{} is empty", self.cell_name()))))
    }

    /// The circuit as drawn (`dummies.drawn`): each module's netlist with
    /// its cell's dummies, by the cells that the drawn cell reaches, and
    /// the capacitors that its cell turns a quarter, by the library's
    /// cells (`turned.by_module`), swapped.
    fn drawn_circuit(&mut self, found: &[(String, Reached<'t>)]) -> Result<Vec<u8>, Stop> {
        let mut dummies: Vec<(String, Vec<circuit_rust_proto::ledare::Device>)> = Vec::new();
        for (name, cell) in found {
            let held = match cell {
                Reached::Top => &self.drawing.cell.dummies,
                Reached::Placed(tree, at) => &tree.geometry(*at).dummies,
            };
            if !held.is_empty() {
                dummies.push((name.clone(), held.clone()));
            }
        }
        // The library's cells by name, each one's turned devices, of a cell
        // drawn here.
        let mut sorted: Vec<&(String, Reached<'t>)> = found.iter().collect();
        sorted.sort_by(|a, b| a.0.cmp(&b.0));
        let turned_of: Vec<(String, Option<Vec<String>>)> = sorted
            .iter()
            .map(|(name, cell)| {
                let devices = match cell {
                    Reached::Top => Some(
                        self.drawing
                            .cell
                            .turned
                            .iter()
                            .map(|t| t.device.clone())
                            .collect(),
                    ),
                    Reached::Placed(tree, at) => match &tree.message(*at).body {
                        Some(cell::Body::Geometry(g)) => {
                            Some(g.turned.iter().map(|t| t.device.clone()).collect())
                        }
                        _ => None,
                    },
                };
                (name.clone(), devices)
            })
            .collect();
        let read: Vec<(&str, Option<Vec<&str>>)> = turned_of
            .iter()
            .map(|(name, devices)| {
                (
                    name.as_str(),
                    devices
                        .as_ref()
                        .map(|d| d.iter().map(String::as_str).collect()),
                )
            })
            .collect();
        let turned: Vec<(String, BTreeSet<String>)> = turned::by_module(&read);
        let named: Vec<Vec<&str>> = turned
            .iter()
            .map(|(_, devices)| devices.iter().map(String::as_str).collect())
            .collect();
        let turned: Vec<(&str, &[&str])> = turned
            .iter()
            .zip(&named)
            .map(|((name, _), devices)| (name.as_str(), &devices[..]))
            .collect();
        let dummies: Vec<(&str, &[circuit_rust_proto::ledare::Device])> = dummies
            .iter()
            .map(|(name, devices)| (name.as_str(), &devices[..]))
            .collect();
        let drawn = ::dummies::drawn(&self.inputs.package, &dummies, &turned)
            .map_err(|::dummies::Refusal(words)| Stop::Failed(Failure::Refused(words)))?;
        Ok(drawn.encode_to_vec())
    }
}
