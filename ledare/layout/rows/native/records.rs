// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A placed row and what a frame records of it: its contacts, their pins,
//! its objects with their layers and spaces, the owners of its shapes, and
//! its nets.

use std::collections::BTreeSet;

use circuit_rust_proto::ledare::Mosfet;
use devices::passives::Drawing;
use devices::{Rect, Shape};
use physical_interface_rust_proto::ledare::Axis;
use placed::{MatchedGroup, MatchedMember, PlacedChannels};
use tech::Tech;

use super::{ByName, ByShape, CellPlacement, Contact, Given, Native, Row};
use crate::checking::Devices;
use crate::declarations::{CellRow, Instances};
use crate::instances as cells;
use crate::{Error, Result};

/// What a frame's placement builds beside its rows' records: the pins, the
/// objects, the layers and anchors of each, and the shapes' owners.
#[derive(Default)]
pub(super) struct Records {
    pub(super) pins: ByName<Shape>,
    pub(super) objects: ByName<Rect>,
    pub(super) object_layers: ByName<Vec<String>>,
    pub(super) anchors: ByName<String>,
    pub(super) owners: ByShape<String>,
    /// A row of cells' objects' spaces of their own, by layer.
    pub(super) object_spaces: ByName<Vec<(String, i64)>>,
    /// A row of cells' cells' shapes' spaces from their own nets
    /// (`Placement::object_net_spaces`).
    pub(super) object_net_spaces: ByName<Vec<(String, i64)>>,
    /// A row of cells' bound's spaces between layers
    /// (`Placement::object_crosses`).
    pub(super) object_crosses: ByName<Vec<(String, String, i64)>>,
    /// A row of cells' bound's cells (`Placement::object_cells`).
    pub(super) object_cells: ByName<Vec<(String, Rect)>>,
    /// The objects that stand for no layer (`Placement::no_layers`).
    pub(super) no_layers: BTreeSet<String>,
    /// The rows of cells' blocks' matched groups and channels
    /// (`Placement::matched_groups`, `Placement::placed_channels`).
    pub(super) matched_groups: Vec<MatchedGroup>,
    pub(super) placed_channels: Vec<PlacedChannels>,
}

/// The nets of `rows` that their metal may cross where they are kept clear:
/// their devices' terminals and bulks, of `devices`, and their tap rows'
/// nets (`rows::native::own_nets`).
pub fn own_nets(rows: &[&CellRow], devices: &Devices) -> BTreeSet<String> {
    own_nets_of(
        rows.iter().map(|row| match row {
            CellRow::Taps(t) => Own::Taps(&t.net),
            CellRow::Transistors(t) => Own::Transistors(t.names().map(String::as_str).collect()),
        }),
        |name| devices.get(name),
    )
}

/// What `own_nets` reads of a row: a row of taps' net, or a row of
/// transistors' devices, left to right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Own<'a> {
    Taps(&'a str),
    Transistors(Vec<&'a str>),
}

/// `own_nets` of the rows as it reads them, each device of the schematic's
/// MOSFETs by its name (`device`), none where it has no such device; which
/// a caller that holds no declarations calls (the techniques' checks,
/// finish/techniques.rs).
pub fn own_nets_of<'a, 'm>(
    rows: impl IntoIterator<Item = Own<'a>>,
    device: impl Fn(&str) -> Option<&'m Mosfet>,
) -> BTreeSet<String> {
    let mut nets = BTreeSet::new();
    for row in rows {
        match row {
            Own::Taps(net) => {
                nets.insert(net.to_string());
            }
            Own::Transistors(names) => {
                for name in names {
                    if let Some(m) = device(name) {
                        nets.extend([m.d.clone(), m.g.clone(), m.s.clone(), m.b.clone()]);
                    }
                }
            }
        }
    }
    nets
}

/// The nets of a row of cells' instances' connections, sorted.
pub(super) fn instance_nets(given: &Given<'_>, declared: &Instances) -> BTreeSet<String> {
    declared
        .names()
        .iter()
        .filter_map(|n| given.children.instances.get(n))
        .flat_map(|i| i.connections.iter().map(|c| c.net.clone()))
        .collect()
}

/// The layers that `shapes` conduct on or join, sorted (native.py's
/// `_own_layers`).
pub(super) fn own_layers(tech: &Tech, shapes: &[Shape]) -> Vec<String> {
    let found: BTreeSet<String> = shapes
        .iter()
        .filter(|s| tech.is_conductor(&s.layer) || tech.is_cut(&s.layer))
        .map(|s| s.layer.clone())
        .collect();
    found.into_iter().collect()
}

/// Row `name`'s per-net "m1" bounding boxes, as objects, each with its net
/// (native.py's `_metal`).
pub(super) fn metal(
    name: &str,
    shapes: &[Shape],
    objects: &mut ByName<Rect>,
    anchors: &mut ByName<String>,
) -> Result<Vec<(String, String)>> {
    let nets: BTreeSet<&str> = shapes
        .iter()
        .filter(|s| s.layer == "m1" && !s.net.is_empty())
        .map(|s| s.net.as_str())
        .collect();
    let mut named = Vec::new();
    for net in nets {
        let lot = format!("metal.{name}.{net}");
        let rect = devices::bounding(
            shapes
                .iter()
                .filter(|s| s.layer == "m1" && s.net == net)
                .map(|s| s.rect),
        )?;
        objects.insert(&lot, rect);
        anchors.insert(&lot, name.to_string());
        named.push((lot, net.to_string()));
    }
    Ok(named)
}

pub(super) fn spacing_shapes(shapes: &[Shape]) -> Vec<spacing::Shape<'_>> {
    shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect()
}

/// A placed passive row, its terminals and a resistor row's or a diode
/// row's tap's rail named as a row's contacts are, its bound its conductors and cuts
/// (native.py's `_passive_row`).
pub(super) fn passive_row(
    tech: &Tech,
    declaration: &Native,
    drawn: &Drawing,
    offset: i64,
    records: &mut Records,
    frame: &str,
) -> Result<Row> {
    let name = declaration.name();
    for s in &drawn.shapes {
        records.owners.insert(s, name.clone());
    }
    let mut contacts = Vec::new();
    let mut rail: Option<Contact> = None;
    for t in &drawn.terminals {
        if t.name == "body" {
            if rail.is_none() {
                rail = Some(Contact {
                    name: format!("{name}.rail"),
                    shape: t.shape.clone(),
                    region: t.shape.rect,
                    kind: "rail",
                    up: None,
                    matched: false,
                    upright: false,
                    no_cuts: Vec::new(),
                    scope: String::new(),
                    device: String::new(),
                    terminal: String::new(),
                    site_key: String::new(),
                    optional_site: false,
                    site_region: None,
                    site_orientation: Axis::AXIS_UNSPECIFIED,
                    site_designated_rect: None,
                    site_designated_orientation: Axis::AXIS_UNSPECIFIED,
                    site_mating_ends: Vec::new(),
                    site_origins: Vec::new(),
                    checked_site: false,
                });
            }
            continue;
        }
        let terminal = match declaration {
            Native::CapacitorUnits(_) => t
                .name
                .split_once('.')
                .map_or(t.name.as_str(), |(base, _)| base)
                .to_string(),
            _ => t.name.clone(),
        };
        contacts.push(Contact {
            name: format!("{name}.{}.{}", t.device, t.name),
            shape: t.shape.clone(),
            region: t.shape.rect,
            kind: "terminal",
            up: None,
            matched: t.matched,
            upright: false,
            no_cuts: Vec::new(),
            scope: String::new(),
            device: t.device.clone(),
            terminal,
            site_key: String::new(),
            optional_site: false,
            site_region: None,
            site_orientation: Axis::AXIS_UNSPECIFIED,
            site_designated_rect: None,
            site_designated_orientation: Axis::AXIS_UNSPECIFIED,
            site_mating_ends: Vec::new(),
            site_origins: Vec::new(),
            checked_site: false,
        });
    }
    if rail.is_none()
        != matches!(
            declaration,
            Native::Capacitors(_) | Native::CapacitorUnits(_)
        )
    {
        return Err(Error::Assertion(String::new()));
    }
    for c in contacts.iter().chain(rail.iter()) {
        records.pins.insert(&c.name, c.shape.clone());
        records.objects.insert(&c.obstacle(), c.region);
        records.anchors.insert(&c.name, name.clone());
        records.anchors.insert(&c.obstacle(), name.clone());
    }
    let layers = own_layers(tech, &drawn.shapes);
    let bound = devices::bounding(
        drawn
            .shapes
            .iter()
            .filter(|s| layers.contains(&s.layer))
            .map(|s| s.rect),
    )?;
    let mut all: BTreeSet<String> = layers.into_iter().collect();
    for o in spacing::plate_obstacles(tech, &spacing_shapes(&drawn.shapes)) {
        all.insert(o.layer.to_string());
    }
    let bound_name = format!("row.{name}");
    records.objects.insert(&bound_name, bound);
    records.anchors.insert(&bound_name, name.clone());
    records
        .object_layers
        .insert(&bound_name, all.into_iter().collect());
    let metal = metal(
        &name,
        &drawn.shapes,
        &mut records.objects,
        &mut records.anchors,
    )?;
    contacts.sort_by(|a, b| (a.shape.rect.cx(), &a.name).cmp(&(b.shape.rect.cx(), &b.name)));
    Ok(Row {
        declaration: declaration.clone(),
        name: name.clone(),
        active: bound,
        envelope: drawn.bbox()?,
        contacts,
        rail,
        nets: drawn
            .shapes
            .iter()
            .filter(|s| !s.net.is_empty())
            .map(|s| s.net.clone())
            .collect(),
        offset,
        frame: frame.to_string(),
        clearance: drawn.clearance,
        tap_distance: None,
        metal,
        plan: None,
        placements: Vec::new(),
        markers: Vec::new(),
        placed_instances: Vec::new(),
        subcell_twice_axis_y: None,
    })
}

/// A placed row of cells, `drawn` where the rows stand, as a passive row
/// is made of its drawing ([`passive_row`]), but owning no shape, as its
/// cells' shapes are the instances': its cells' pins as its contacts,
/// `<row>.<instance>.<port>`, `.<k>` after it where a port has several (k
/// from 0 in the cell's order), each a rail where it spans its cell edge to
/// edge (`instances::Pin::rail`) and else a terminal, its window the pin's
/// metal; its bound the box of its cells, standing for the layers below
/// the routing's metals and those that the decks can't tell from what its
/// cells draw there (`instances::Drawn::layers`), and for none where those
/// are none (`Placement::no_layers`); and each cell's shapes on `m1` to
/// `m5` and the cuts between them (`instances::object_layers`), objects
/// of their nets and their layers, `metal.<row>.<instance>.<k>` (k from 0
/// in the cell's order of those), a metal's with the space that other
/// shapes on its layer keep from it as its own (`object_spaces`), as the
/// wide-metal rule asks more of a wide shape, and with the less that shapes
/// of its own net keep, where less (`object_net_spaces`), each standing too
/// for the routing's layers that the decks can't tell from its own or ask
/// more of than the rules, with their spaces (`instances::Open::also`). Its
/// nets are its instances' connections'. Its bound gives its cells too,
/// each its instance and its box, a subcell's as any other's, which the
/// layout view draws (`Placement::object_cells`). And it records its
/// cells' blocks' matched groups and channels where the row stands them,
/// each named by the row (`Placement::matched_groups`,
/// `Placement::placed_channels`), each member's channels and each cell's
/// from the bottom left.
pub(super) fn instance_row(
    tech: &Tech,
    declaration: &Native,
    drawn: &cells::Drawn,
    offset: i64,
    records: &mut Records,
    frame: &str,
    nets: BTreeSet<String>,
) -> Result<Row> {
    let name = declaration.name();
    let mut contacts = Vec::new();
    for cell in &drawn.cells {
        for (k, pin) in cell.pins.iter().enumerate() {
            let base = format!("{name}.{}.{}", cell.instance, pin.port);
            let key = if pin.checked_site {
                if pin.site_key.is_empty() {
                    base
                } else {
                    format!("{base}.{}", pin.site_key)
                }
            } else {
                let of_port: Vec<usize> = (0..cell.pins.len())
                    .filter(|&j| cell.pins[j].port == pin.port)
                    .collect();
                if of_port.len() > 1 {
                    let place = of_port
                        .iter()
                        .position(|&j| j == k)
                        .expect("a pin of its port");
                    format!("{base}.{place}")
                } else {
                    base
                }
            };
            contacts.push(Contact {
                name: key,
                shape: pin.shape.clone(),
                region: pin.shape.rect,
                kind: if pin.rail { "rail" } else { "terminal" },
                up: None,
                matched: false,
                upright: pin.upright,
                no_cuts: pin.no_cuts.clone(),
                scope: pin.scope.clone(),
                device: cell.instance.clone(),
                terminal: pin.port.clone(),
                site_key: pin.site_key.clone(),
                optional_site: pin.optional_site,
                site_region: pin.site_region.clone(),
                site_orientation: pin.site_orientation,
                site_designated_rect: pin.site_designated_rect,
                site_designated_orientation: pin.site_designated_orientation,
                site_mating_ends: pin.site_mating_ends.clone(),
                site_origins: pin.site_origins.clone(),
                checked_site: pin.checked_site,
            });
        }
    }
    for c in &contacts {
        records.pins.insert(&c.name, c.shape.clone());
        records.objects.insert(&c.obstacle(), c.region);
        records.anchors.insert(&c.name, name.clone());
        records.anchors.insert(&c.obstacle(), name.clone());
    }
    let bound = drawn.bbox()?;
    let bound_name = format!("row.{name}");
    records.objects.insert(&bound_name, bound);
    records.anchors.insert(&bound_name, name.clone());
    let layers = drawn.layers.clone();
    if layers.is_empty() {
        records.no_layers.insert(bound_name.clone());
    }
    records.object_layers.insert(&bound_name, layers);
    if !drawn.bound_spaces.is_empty() {
        records
            .object_spaces
            .insert(&bound_name, drawn.bound_spaces.clone());
    }
    if !drawn.crosses.is_empty() {
        records
            .object_crosses
            .insert(&bound_name, drawn.crosses.clone());
    }
    // Each cell with its box, which the layout view draws.
    let cells = drawn
        .cells
        .iter()
        .map(|c| (c.instance.clone(), c.bbox))
        .collect();
    records.object_cells.insert(&bound_name, cells);
    // Each cell's records, where the row stands it, its row named.
    for c in &drawn.cells {
        records.matched_groups.extend(c.matched.iter().map(|g| {
            MatchedGroup {
                held: g
                    .held
                    .iter()
                    .map(|m| MatchedMember {
                        row: name.clone(),
                        channels: bottom_left(&m.channels),
                        ..m.clone()
                    })
                    .collect(),
                ..g.clone()
            }
        }));
        records
            .placed_channels
            .extend(c.channels.iter().map(|found| PlacedChannels {
                row: name.clone(),
                channels: bottom_left(&found.channels),
                ..found.clone()
            }));
    }
    let mut metal = Vec::new();
    for cell in &drawn.cells {
        for (k, open) in cell.open.iter().enumerate() {
            let s = &open.shape;
            let lot = format!("metal.{name}.{}.{k}", cell.instance);
            records.objects.insert(&lot, s.rect);
            records.anchors.insert(&lot, name.clone());
            let mut layers = vec![s.layer.clone()];
            layers.extend(open.also.iter().map(|(l, _)| l.clone()));
            records.object_layers.insert(&lot, layers);
            let mut spaces: Vec<(String, i64)> = Vec::new();
            if tech.is_metal(&s.layer) {
                spaces.push((s.layer.clone(), open.space));
            }
            spaces.extend(open.also.iter().cloned());
            if !spaces.is_empty() {
                records.object_spaces.insert(&lot, spaces);
            }
            // Of its own net, the space that the decks ask whatever the
            // nets, where it is less than its own, as gf180mcuD's relaxed
            // space is more than the least.
            if tech.is_metal(&s.layer) && open.net_space < open.space {
                records
                    .object_net_spaces
                    .insert(&lot, vec![(s.layer.clone(), open.net_space)]);
            }
            metal.push((lot, s.net.clone()));
        }
    }
    contacts.sort_by(|a, b| (a.shape.rect.cx(), &a.name).cmp(&(b.shape.rect.cx(), &b.name)));
    Ok(Row {
        declaration: declaration.clone(),
        name: name.clone(),
        active: bound,
        envelope: bound,
        contacts,
        rail: None,
        nets,
        offset,
        frame: frame.to_string(),
        clearance: 0,
        tap_distance: None,
        metal,
        plan: None,
        placements: drawn
            .cells
            .iter()
            .map(|c| CellPlacement {
                name: c.instance.clone(),
                cell: c.cell.clone(),
                transform: c.transform,
            })
            .collect(),
        markers: Vec::new(),
        placed_instances: drawn
            .cells
            .iter()
            .filter_map(|c| c.interface_info.clone())
            .collect(),
        subcell_twice_axis_y: match drawn.cells.as_slice() {
            [cell] => cell.subcell_twice_axis_y,
            _ => None,
        },
    })
}

/// `channels` from the bottom left, by (y0, x0, y1, x1).
fn bottom_left(channels: &[Rect]) -> Vec<Rect> {
    let mut found = channels.to_vec();
    found.sort_by_key(|r| (r.y0, r.x0, r.y1, r.x1));
    found
}

/// `groups` and `channels`, the records of rows of cells, in the orders that
/// the placement gives them: the groups by name, the channels by the cell
/// that holds them.
pub(super) fn sorted_records(
    mut groups: Vec<MatchedGroup>,
    mut channels: Vec<PlacedChannels>,
) -> (Vec<MatchedGroup>, Vec<PlacedChannels>) {
    groups.sort_by(|a, b| a.group.cmp(&b.group));
    channels.sort_by(|a, b| a.instance.cmp(&b.instance));
    (groups, channels)
}

#[cfg(test)]
#[path = "records_tests.rs"]
mod tests;
