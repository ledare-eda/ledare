// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lowering's requests as the drawing step built them (routing/
//! lowered.py's `request_of`, `rows_of`, `objects_of` and `_drawing_of`,
//! encoded by lowering/messages.py): of the rows that the placement placed,
//! as Python's `NativeRows` read them of the placement's message (rows/
//! native.py's `_view`) and the lowering's messages wrote them again, so
//! that each request is the Python's, byte for byte.
//!
//! Reading the rows into Python's values kept each shape as its layer, its
//! rect and its net, of no source and no relaxed strip; a contact's shape as
//! its pin's; and each mapping by its key, a key given again keeping its
//! first place and taking its last value, as a dict does. A shape is a key
//! by its layer, rect, net and relaxed strip, as `Shape.__eq__` compares it,
//! not its source or its scope; the message names each by the first of the
//! rows' shapes of its value and its source.

use std::collections::HashMap;

use buffa::MessageField;
use cell_rust_proto::ledare::{Rect as RectMessage, Shape};
use graph_rust_proto::ledare::routing::Graph;
use lowering_rust_proto::ledare::lowering::request::Completion;
use lowering_rust_proto::ledare::lowering::{
    Circuit, Objects, PinPosition, Placed as PlacedMessage, PortEdge, Request,
};
use placed_rust_proto::ledare::rows::{
    Anchor, Contact, Edges, Frame, Object, Owner, Pin, Row, Rows, Space, Viewed, object,
};
use placement_rust_proto::ledare::rows::Placed;

/// A shape as Python's `Shape` compares and hashes it: its layer, its rect,
/// its net and whether it is a relaxed strip.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ShapeKey {
    layer: String,
    rect: (i64, i64, i64, i64),
    net: String,
    relaxed_strip: bool,
}

impl ShapeKey {
    pub fn of(shape: &Shape) -> ShapeKey {
        let r = shape.rect.as_option().cloned().unwrap_or_default();
        ShapeKey {
            layer: shape.layer.clone(),
            rect: (r.x0, r.y0, r.x1, r.y1),
            net: shape.net.clone(),
            relaxed_strip: shape.relaxed_strip,
        }
    }
}

/// A dict's entries in their order: a key given again keeps its first
/// place and takes its last value (`set`), or keeps its value
/// (`setdefault`).
#[derive(Clone, Debug)]
pub struct Ordered<K, V> {
    at: HashMap<K, usize>,
    entries: Vec<(K, V)>,
}

impl<K: Clone + Eq + std::hash::Hash, V> Default for Ordered<K, V> {
    fn default() -> Self {
        Ordered {
            at: HashMap::new(),
            entries: Vec::new(),
        }
    }
}

impl<K: Clone + Eq + std::hash::Hash, V> Ordered<K, V> {
    /// `dict[key] = value`.
    pub fn set(&mut self, key: K, value: V) {
        match self.at.get(&key) {
            Some(&i) => self.entries[i].1 = value,
            None => {
                self.at.insert(key.clone(), self.entries.len());
                self.entries.push((key, value));
            }
        }
    }

    /// `dict.setdefault(key, value)`.
    pub fn set_default(&mut self, key: K, value: V) {
        if !self.at.contains_key(&key) {
            self.set(key, value);
        }
    }

    pub fn get(&self, key: &K) -> Option<&V> {
        self.at.get(key).map(|&i| &self.entries[i].1)
    }

    pub fn contains(&self, key: &K) -> bool {
        self.at.contains_key(key)
    }

    pub fn entries(&self) -> &[(K, V)] {
        &self.entries
    }
}

/// `shape` as Python's `NativeRows` read it of the placement's message
/// (`_shape`): its layer, rect and net, of no source and no relaxed strip.
fn plain(shape: &Shape) -> Shape {
    Shape {
        layer: shape.layer.clone(),
        rect: shape.rect.clone(),
        net: shape.net.clone(),
        ..Default::default()
    }
}

/// `shape` as the lowering's messages write it (`shape_message`): its
/// layer, net, rect, source and relaxed strip, no scope.
pub fn shape_message(shape: &Shape) -> Shape {
    Shape {
        layer: shape.layer.clone(),
        net: shape.net.clone(),
        rect: shape.rect.clone(),
        source: shape.source,
        relaxed_strip: shape.relaxed_strip,
        ..Default::default()
    }
}

/// The rows that a request carries of the placement's result `placed`
/// (`rows_of` of the Python's `NativeRows`, written by `message_of`), and
/// the shapes of the cells that its rows of cells placed, `cells`, each
/// with its row, which join its shapes, each owned by its row where no
/// shape of its value is owned already, and, where frames stand side by
/// side, its row's frame's shapes.
pub fn request_rows(placed: &Placed, cells: &[(Shape, String)]) -> Rows {
    let none = Rows::default();
    let rows = placed.rows.as_option().unwrap_or(&none);
    let native: Vec<Shape> = rows.shapes.iter().map(plain).collect();
    let pins = pins_of(rows);
    let shape_at = |i: i32| -> Shape {
        usize::try_from(i)
            .ok()
            .and_then(|i| native.get(i))
            .cloned()
            .unwrap_or_default()
    };
    // The owners, each by the value of its shape, the cells' after the
    // rows' where none of their value is owned (`owners.setdefault`).
    let mut owners: Ordered<ShapeKey, (i32, String)> = Ordered::default();
    for owner in &rows.owners {
        let shape = shape_at(owner.shape);
        owners.set(
            ShapeKey::of(&shape),
            (shape.source.to_i32(), owner.row.clone()),
        );
    }
    for (shape, row) in cells {
        owners.set_default(ShapeKey::of(shape), (shape.source.to_i32(), row.clone()));
    }
    let mut edges: Ordered<ShapeKey, (_, _)> = Ordered::default();
    for edge in &rows.edges {
        edges.set(
            ShapeKey::of(&shape_at(edge.shape)),
            (edge.bottom.clone(), edge.top.clone()),
        );
    }
    // Of a mixed frame's shapes that no row owns, the rows whose views
    // each is read by (proposals/done/mosfet_classes.md, "Step 6 design").
    let mut viewed: Ordered<ShapeKey, Vec<String>> = Ordered::default();
    for v in &rows.viewed {
        viewed.set(ShapeKey::of(&shape_at(v.shape)), v.rows.clone());
    }
    let shapes: Vec<Shape> = native
        .iter()
        .cloned()
        .chain(cells.iter().map(|(shape, _)| shape_message(shape)))
        .collect();
    // Each shape's place by its value and its source, the first's.
    let mut index: HashMap<(ShapeKey, i32), i32> = HashMap::new();
    for (i, shape) in shapes.iter().enumerate() {
        index
            .entry((ShapeKey::of(shape), shape.source.to_i32()))
            .or_insert(i32::try_from(i).unwrap_or(i32::MAX));
    }
    let at = |key: &ShapeKey, source: i32| index.get(&(key.clone(), source)).copied();
    let mut anchors: Ordered<String, String> = Ordered::default();
    for anchor in &rows.anchors {
        anchors.set(anchor.name.clone(), anchor.row.clone());
    }
    // Each row's frame, by the row's name, of which a frame's rows of
    // cells' cells' shapes are its own too.
    let frame_of: HashMap<&str, &str> = (rows.rows.iter())
        .map(|r| (r.name.as_str(), r.frame.as_str()))
        .collect();
    let mut start = 0;
    let frames = rows
        .frames
        .iter()
        .map(|f| {
            let end = (start + f.shapes.len()).min(native.len());
            // Its rows' own shapes, then its rows of cells' cells', each
            // owned by its row, as `shapes` holds them, which the frames'
            // facing keeps apart from the other frames' as the rows'
            // placement does (rows/native.rs's `facing_frame`).
            let own = native[start.min(end)..end].iter().cloned();
            let placed = (cells.iter())
                .filter(|(_, row)| frame_of.get(row.as_str()) == Some(&f.name.as_str()))
                .map(|(shape, _)| shape_message(shape));
            let found = Frame {
                name: f.name.clone(),
                rows: f.rows.clone(),
                offset: f.offset,
                envelope: f.envelope.clone(),
                extent: f.extent.clone(),
                shapes: own.chain(placed).collect(),
                cells: f.cells.clone(),
                fill_markers: f.fill_markers.clone(),
                bridges: f.bridges.clone(),
                device_class: f.device_class.clone(),
                ..Default::default()
            };
            start = end;
            found
        })
        .collect();
    Rows {
        rows: rows
            .rows
            .iter()
            .map(|r| Row {
                name: r.name.clone(),
                offset: r.offset,
                envelope: r.envelope.clone(),
                frame: r.frame.clone(),
                rail: r
                    .rail
                    .as_option()
                    .map(|c| contact(c, &pins))
                    .map_or_else(MessageField::none, MessageField::some),
                contacts: r.contacts.iter().map(|c| contact(c, &pins)).collect(),
                clearance: r.clearance,
                markers: r.markers.clone(),
                ..Default::default()
            })
            .collect(),
        frames,
        pins: pins
            .entries()
            .iter()
            .map(|(name, shape)| Pin {
                name: name.clone(),
                shape: MessageField::some(shape.clone()),
                ..Default::default()
            })
            .collect(),
        objects: objects_of(placed),
        anchors: anchors
            .entries()
            .iter()
            .map(|(name, row)| Anchor {
                name: name.clone(),
                row: row.clone(),
                ..Default::default()
            })
            .collect(),
        owners: owners
            .entries()
            .iter()
            .filter_map(|(key, (source, row))| {
                Some(Owner {
                    shape: at(key, *source)?,
                    row: row.clone(),
                    ..Default::default()
                })
            })
            .collect(),
        edges: edges
            .entries()
            .iter()
            .filter_map(|(key, (bottom, top))| {
                Some(Edges {
                    shape: at(key, 0)?,
                    bottom: bottom.clone(),
                    top: top.clone(),
                    ..Default::default()
                })
            })
            .collect(),
        reaches: rows.reaches.clone(),
        stepped: rows.stepped.clone(),
        least: rows.least.clone(),
        beyond: rows.beyond.clone(),
        marker_bounds: rows.marker_bounds.clone(),
        viewed: viewed
            .entries()
            .iter()
            .filter_map(|(key, rows)| {
                Some(Viewed {
                    shape: at(key, 0)?,
                    rows: rows.clone(),
                    ..Default::default()
                })
            })
            .collect(),
        stated: rows.stated.clone(),
        frame_gaps: rows.frame_gaps.clone(),
        align: rows.align.clone(),
        shapes,
        matched_groups: rows.matched_groups.clone(),
        placed_channels: rows.placed_channels.clone(),
        ..Default::default()
    }
}

/// The rows' pins by name, each its shape as `_shape` read it.
fn pins_of(rows: &Rows) -> Ordered<String, Shape> {
    let mut pins = Ordered::default();
    for pin in &rows.pins {
        let shape = pin.shape.as_option().map(plain).unwrap_or_default();
        pins.set(pin.name.clone(), shape);
    }
    pins
}

/// `c` as the lowering's `Contact` wrote it: its shape its pin's, as
/// `NativeContact` read it, and no scope. Checked child contacts keep their
/// exact placed site region and site identity metadata so lowering can enforce
/// exact nonrectangular site containment and produce exact diagnostics.
fn contact(c: &Contact, pins: &Ordered<String, Shape>) -> Contact {
    let mut out = Contact {
        name: c.name.clone(),
        shape: MessageField::some(pins.get(&c.name).cloned().unwrap_or_default()),
        region: c.region.clone(),
        kind: c.kind,
        up: c.up,
        matched: c.matched,
        upright: c.upright,
        no_cuts: c.no_cuts.clone(),
        ..Default::default()
    };
    if c.checked_site {
        out.device = c.device.clone();
        out.terminal = c.terminal.clone();
        out.site_key = c.site_key.clone();
        out.optional_site = c.optional_site;
        out.site_region = c.site_region.clone();
        out.site_orientation = c.site_orientation;
        out.checked_site = true;
        out.site_designated_rect = c.site_designated_rect.clone();
        out.site_origins = c.site_origins.clone();
        out.site_designated_orientation = c.site_designated_orientation;
        out.site_mating_ends = c.site_mating_ends.clone();
    }
    out
}

/// The objects of the placement's result `placed` as the lowering's
/// records (lowered.py's `objects_of`), by name, as `NativeRows` read them:
/// each its rect, the layers that it stands for, its spaces, those from its
/// own net, its anchor, and its role and net as the rows say them, a row's
/// bound, its rail, its contacts' supports and its boxes of one net's
/// metal, a later saying replacing one before. A row of cells' cells
/// (`Object.cells`), which the layout view draws and the lowering doesn't
/// read, it leaves out.
pub fn objects_of(placed: &Placed) -> Vec<Object> {
    let none = Rows::default();
    let rows = placed.rows.as_option().unwrap_or(&none);
    let pins = pins_of(rows);
    let mut kinds: Ordered<String, (object::Role, String)> = Ordered::default();
    for (r, extra) in rows.rows.iter().zip(&placed.placed_rows) {
        kinds.set(
            format!("row.{}", r.name),
            (object::Role::BOUND, String::new()),
        );
        let net = |c: &Contact| pins.get(&c.name).map(|s| s.net.clone()).unwrap_or_default();
        if let Some(rail) = r.rail.as_option() {
            kinds.set(
                format!("native.{}", rail.name),
                (object::Role::RAIL, net(rail)),
            );
        }
        for c in &r.contacts {
            kinds.set(
                format!("native.{}", c.name),
                (object::Role::SUPPORT, net(c)),
            );
        }
        for metal in &extra.metal {
            kinds.set(
                metal.object.clone(),
                (object::Role::METAL, metal.net.clone()),
            );
        }
    }
    let mut rects = Ordered::default();
    let mut layers: Ordered<String, Vec<String>> = Ordered::default();
    let mut spaces: Ordered<String, Ordered<String, i64>> = Ordered::default();
    let mut crosses: Ordered<String, Vec<_>> = Ordered::default();
    let mut net_spaces: Ordered<String, Vec<_>> = Ordered::default();
    let mut anchors: Ordered<String, String> = Ordered::default();
    let mut no_layers = std::collections::HashSet::new();
    for anchor in &rows.anchors {
        anchors.set(anchor.name.clone(), anchor.row.clone());
    }
    for o in &rows.objects {
        rects.set(o.name.clone(), o.rect.clone());
        if !o.layers.is_empty() {
            layers.set(o.name.clone(), o.layers.clone());
        }
        if !o.spaces.is_empty() {
            let mut by_layer = Ordered::default();
            for space in &o.spaces {
                by_layer.set(space.layer.clone(), space.nm);
            }
            spaces.set(o.name.clone(), by_layer);
        }
        if o.no_layers {
            no_layers.insert(o.name.clone());
        }
        if !o.crosses.is_empty() {
            crosses.set(o.name.clone(), o.crosses.clone());
        }
        if !o.net_spaces.is_empty() {
            net_spaces.set(o.name.clone(), o.net_spaces.clone());
        }
    }
    rects
        .entries()
        .iter()
        .map(|(name, rect)| {
            let (role, net) = kinds
                .get(name)
                .cloned()
                .unwrap_or((object::Role::NONE, String::new()));
            Object {
                name: name.clone(),
                rect: rect.clone(),
                layers: layers.get(name).cloned().unwrap_or_default(),
                spaces: spaces
                    .get(name)
                    .map(|s| {
                        s.entries()
                            .iter()
                            .map(|(layer, nm)| Space {
                                layer: layer.clone(),
                                nm: *nm,
                                ..Default::default()
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                row: anchors.get(name).cloned().unwrap_or_default(),
                role: role.into(),
                net,
                no_layers: no_layers.contains(name),
                crosses: crosses.get(name).cloned().unwrap_or_default(),
                net_spaces: net_spaces.get(name).cloned().unwrap_or_default(),
                ..Default::default()
            }
        })
        .collect()
}

/// `graph` of the fields that graph.proto knows alone, as graph_messages.py
/// writes the graph that its `graph_of_message` read: each field that it
/// doesn't know dropped, at every depth.
pub fn known(mut graph: Graph) -> Graph {
    use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
    graph.__buffa_unknown_fields.clear();
    for node in &mut graph.nodes {
        node.__buffa_unknown_fields.clear();
        match &mut node.kind {
            Some(Kind::Pin(pin)) => pin.__buffa_unknown_fields.clear(),
            Some(Kind::Junction(junction)) => junction.__buffa_unknown_fields.clear(),
            Some(Kind::Via(via)) => {
                via.__buffa_unknown_fields.clear();
                if let Some(on) = via.on.as_option_mut() {
                    on.__buffa_unknown_fields.clear();
                }
            }
            Some(Kind::Boundary(boundary)) => boundary.__buffa_unknown_fields.clear(),
            None => {}
        }
    }
    for correspondence in &mut graph.correspondences {
        correspondence.__buffa_unknown_fields.clear();
        for pair in &mut correspondence.pairs {
            pair.__buffa_unknown_fields.clear();
        }
        if let Some(about) = correspondence.about.as_option_mut() {
            about.__buffa_unknown_fields.clear();
        }
    }
    graph
        .segments
        .iter_mut()
        .for_each(|s| s.__buffa_unknown_fields.clear());
    graph
        .orders
        .iter_mut()
        .for_each(|o| o.__buffa_unknown_fields.clear());
    graph
        .exports
        .iter_mut()
        .for_each(|e| e.__buffa_unknown_fields.clear());
    graph
        .accesses
        .iter_mut()
        .for_each(|a| a.__buffa_unknown_fields.clear());
    graph
        .spacings
        .iter_mut()
        .for_each(|s| s.__buffa_unknown_fields.clear());
    graph
        .widths
        .iter_mut()
        .for_each(|w| w.__buffa_unknown_fields.clear());
    graph
        .same_metals
        .iter_mut()
        .for_each(|s| s.__buffa_unknown_fields.clear());
    graph
        .withins
        .iter_mut()
        .for_each(|w| w.__buffa_unknown_fields.clear());
    graph
        .distances
        .iter_mut()
        .for_each(|d| d.__buffa_unknown_fields.clear());
    graph
}

/// What a snapshot of the drawing holds that the first request reads
/// (`Snapshot`): the PDK's descriptor, the schematic's name and module,
/// the edges that its ports declare, the ports of a subcell's own drawing,
/// the statements as their messages, every shape drawn so far and their
/// extent, the edges at which the cell abuts, as numbers, the pins'
/// places, and the rows' placement with the cells that its rows of cells
/// placed, where they stand.
pub struct Snapshot<'a> {
    pub rules: &'a pdk_rust_proto::ledare::Pdk,
    pub name: &'a str,
    pub module: &'a circuit_rust_proto::ledare::Module,
    pub edges: Vec<(String, i32)>,
    pub ports: Option<&'a [String]>,
    pub stated: Vec<statements_rust_proto::ledare::Statement>,
    pub shapes: Vec<Shape>,
    pub extent: Option<RectMessage>,
    pub abutting: Vec<i32>,
    pub positions: Vec<(String, i64)>,
    pub placed: Option<&'a Placed>,
    /// The rows whose pins and objects the caller gives the lowering, as
    /// the Python drawing's `draw` gave those of the rows that the placement
    /// placed (`native.pins`, `objects_of(native)`), which statements of
    /// single cuts may have placed again since.
    pub given: Option<&'a Placed>,
    pub cells: Vec<(Shape, String)>,
}

/// The first request of a lowering of `graph` on `snapshot`
/// (`request_of`, written by `message_of`): the rows' pins and objects
/// the lowering's, it may widen the rows' gaps, its completion the IR's
/// rule.
pub fn first(snapshot: &Snapshot<'_>, graph: &graph_rust_proto::ledare::routing::Graph) -> Request {
    let mut module = snapshot.module.clone();
    let mut edges = snapshot.edges.clone();
    if let Some(ports) = snapshot.ports {
        let given: Vec<_> = std::mem::take(&mut module.ports);
        module.ports = ports
            .iter()
            .map(|name| match given.iter().find(|p| &p.name == name) {
                Some(port) => circuit_rust_proto::ledare::Port {
                    edge: Default::default(),
                    ..port.clone()
                },
                None => circuit_rust_proto::ledare::Port {
                    name: name.clone(),
                    ..Default::default()
                },
            })
            .collect();
        edges.clear();
    }
    let rows = snapshot
        .placed
        .map(|placed| request_rows(placed, &snapshot.cells));
    let (pins, objects) = match snapshot.given {
        Some(placed) => {
            let none = Rows::default();
            let rows = placed.rows.as_option().unwrap_or(&none);
            let pins = pins_of(rows)
                .entries()
                .iter()
                .map(|(name, shape)| Pin {
                    name: name.clone(),
                    shape: MessageField::some(shape.clone()),
                    ..Default::default()
                })
                .collect();
            (pins, Some(objects_of(placed)))
        }
        None => (Vec::new(), None),
    };
    Request {
        rules: MessageField::some(snapshot.rules.clone()),
        circuit: MessageField::some(Circuit {
            name: snapshot.name.to_string(),
            module: MessageField::some(module),
            edges: edges
                .into_iter()
                .map(|(port, edge)| PortEdge {
                    port,
                    edge: edge.into(),
                    ..Default::default()
                })
                .collect(),
            cut: snapshot.ports.is_some(),
            ..Default::default()
        }),
        stated: snapshot.stated.clone(),
        placed: MessageField::some(PlacedMessage {
            shapes: snapshot.shapes.iter().map(shape_message).collect(),
            extent: snapshot
                .extent
                .clone()
                .map_or_else(MessageField::none, MessageField::some),
            abutting: snapshot.abutting.iter().map(|&e| e.into()).collect(),
            pin_positions: snapshot
                .positions
                .iter()
                .map(|(port, at)| PinPosition {
                    port: port.clone(),
                    at: *at,
                    ..Default::default()
                })
                .collect(),
            frozen: false,
            native_rows: rows.map_or_else(MessageField::none, MessageField::some),
            ..Default::default()
        }),
        graph: MessageField::some(graph.clone()),
        pins,
        objects: objects.map_or_else(MessageField::none, |objects| {
            MessageField::some(Objects {
                objects,
                ..Default::default()
            })
        }),
        widen: true,
        completion: Completion::RULE.into(),
        ..Default::default()
    }
}

#[cfg(test)]
#[path = "lowering_request_tests.rs"]
mod tests;
