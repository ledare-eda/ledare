// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The cell read, as the rules see it, along the axes of a cell placed in
//! it (proposals/done/hierarchical_matching.md, "Canonical evaluation frame across
//! nested rotated hierarchies"): what a rule measured along the placed
//! cell's axes reads, the placed cell's own devices and those that meet its
//! box, and the conductors over and under its box, in the placed cell's own
//! coordinates, so that a parent measures a rule of a placed block's group
//! that its surroundings can change as the block's own report measured it,
//! the parent's shapes added, wherever and however turned the parent places
//! it.
//!
//! The devices are those that the cell's reading recognised where the cell
//! read places them, moved into the frame exactly, in 128 bits, and ordered
//! as a reading of the cell in the frame's coordinates orders them: each
//! finger by its path and its channel's lower left corner, its n-wells'
//! edges nearest first, and each unit by its path and its body's lower left
//! corner (fingers.rs's and passive_units.rs's sorts). A device that the
//! frame doesn't hold and that doesn't meet the box, which no rule measured
//! along the frame reads of a group inside it, is left out; so is a
//! conductor that doesn't meet the box, and one that does is clipped to it,
//! as every rule reads a conductor only over a unit inside the box. A
//! passive group's end dummies are so held to the units that the frame's
//! box meets: a unit beyond it can't come between two of the frame's, so it
//! could only heal a shortfall of the block's, never add one.
//!
//! `placed` moves the other way: a cell's devices read by themselves, in
//! its own coordinates (local.rs), to where the cell read places the cell,
//! so that a reading assembled of placed cells' devices is framed as a
//! reading of the whole cell is.

use cell_tree::Overflow;
use geometry::{Rect, Transform};
use matching_measures::{Axis, Edge, Finger, Measured, Shape, Side, Unit};

use crate::drawing;
use crate::local::Devices;

#[cfg(test)]
#[path = "frame_tests.rs"]
mod tests;

/// Where a cell placed in the cell read stands in it: the transform that
/// puts the placed cell's own coordinates where they are in the cell read,
/// its instances' transforms composed, and where its linear part, its
/// mirror then its turn, puts the unit vectors (`Transform::unit_images`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    transform: Transform,
    images: [(i128, i128); 2],
}

impl Frame {
    /// The frame of a cell placed by `transform`, of a turn of one of the
    /// four, as every cell's instances are.
    pub fn of(transform: Transform) -> Frame {
        let images = transform
            .unit_images()
            .expect("a turn of 0, 90, 180 or 270 degrees, as the tree's are");
        Frame { transform, images }
    }

    /// The transform that places the frame's cell.
    pub fn transform(&self) -> Transform {
        self.transform
    }

    /// Whether the frame's axes are the cell read's turned a quarter: its
    /// x along the cell read's y.
    pub fn turned(&self) -> bool {
        matches!(self.transform.rotation, 90 | 270)
    }

    /// Where the point (x, y) of the cell read is in the frame's own
    /// coordinates, exact: the transform undone, its offset taken away and
    /// its linear part transposed, as a turn and a mirror are undone.
    fn local(&self, x: i128, y: i128) -> (i128, i128) {
        let (dx, dy) = (
            x - i128::from(self.transform.x),
            y - i128::from(self.transform.y),
        );
        let [(ax, ay), (bx, by)] = self.images;
        (dx * ax + dy * ay, dx * bx + dy * by)
    }

    /// `rect`, a rectangle of the cell read, as the box of its corners in
    /// the frame's coordinates, exact.
    fn wide(&self, rect: &Rect) -> [i128; 4] {
        let (ax, ay) = self.local(rect.x0.into(), rect.y0.into());
        let (bx, by) = self.local(rect.x1.into(), rect.y1.into());
        [ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)]
    }

    /// `rect` in the frame's coordinates; an overflow where an edge passes
    /// 64 bits there.
    pub fn rect(&self, rect: &Rect) -> Result<Rect, Overflow> {
        narrow(self.wide(rect))
    }

    /// The axis of the frame along which `axis` of the cell read runs.
    pub fn axis(&self, axis: Axis) -> Axis {
        match (self.turned(), axis) {
            (false, axis) => axis,
            (true, Axis::X) => Axis::Y,
            (true, Axis::Y) => Axis::X,
        }
    }

    /// The side in the frame that `side` of the cell read faces.
    pub fn side(&self, side: Side) -> Side {
        let (x, y) = match side {
            Side::Left => (-1, 0),
            Side::Right => (1, 0),
            Side::Bottom => (0, -1),
            Side::Top => (0, 1),
        };
        let [(ax, ay), (bx, by)] = self.images;
        match (x * ax + y * ay, x * bx + y * by) {
            (-1, 0) => Side::Left,
            (1, 0) => Side::Right,
            (0, -1) => Side::Bottom,
            (0, 1) => Side::Top,
            other => unreachable!("a unit vector turned by quarters, not {other:?}"),
        }
    }

    /// An n-well's edge in the frame's coordinates, its ends in order.
    fn edge(&self, edge: &Edge) -> Result<Edge, Overflow> {
        let (ax, ay) = self.local(edge.x0.into(), edge.y0.into());
        let (bx, by) = self.local(edge.x1.into(), edge.y1.into());
        edge_of([ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)])
    }

    /// Where the point (x, y) of the frame's own coordinates is in the cell
    /// read, exact: the transform applied, its linear part then its offset.
    fn put(&self, x: i128, y: i128) -> (i128, i128) {
        let [(ax, ay), (bx, by)] = self.images;
        (
            x * ax + y * bx + i128::from(self.transform.x),
            x * ay + y * by + i128::from(self.transform.y),
        )
    }

    /// `rect`, of the frame's own coordinates, as the box of its corners in
    /// the cell read, exact.
    fn put_wide(&self, rect: &Rect) -> [i128; 4] {
        let (ax, ay) = self.put(rect.x0.into(), rect.y0.into());
        let (bx, by) = self.put(rect.x1.into(), rect.y1.into());
        [ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)]
    }

    /// `rect`, of the frame's own coordinates, in the cell read; an
    /// overflow where an edge passes 64 bits there.
    pub fn placed_rect(&self, rect: &Rect) -> Result<Rect, Overflow> {
        narrow(self.put_wide(rect))
    }

    /// The side in the cell read that `side` of the frame faces.
    fn placed_side(&self, side: Side) -> Side {
        let (x, y) = match side {
            Side::Left => (-1, 0),
            Side::Right => (1, 0),
            Side::Bottom => (0, -1),
            Side::Top => (0, 1),
        };
        let [(ax, ay), (bx, by)] = self.images;
        match (x * ax + y * bx, x * ay + y * by) {
            (-1, 0) => Side::Left,
            (1, 0) => Side::Right,
            (0, -1) => Side::Bottom,
            (0, 1) => Side::Top,
            other => unreachable!("a unit vector turned by quarters, not {other:?}"),
        }
    }

    /// An n-well's edge of the frame's own coordinates in the cell read.
    fn placed_edge(&self, edge: &Edge) -> Result<Edge, Overflow> {
        let (ax, ay) = self.put(edge.x0.into(), edge.y0.into());
        let (bx, by) = self.put(edge.x1.into(), edge.y1.into());
        edge_of([ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)])
    }
}

/// An edge of 128 bits; an overflow where an end passes 64 bits.
fn edge_of(wide: [i128; 4]) -> Result<Edge, Overflow> {
    let [x0, y0, x1, y1] = wide.map(|v| i64::try_from(v).map_err(|_| Overflow));
    Ok(Edge {
        x0: x0?,
        y0: y0?,
        x1: x1?,
        y1: y1?,
    })
}

/// A box of 128 bits as a rectangle; an overflow where an edge passes 64
/// bits.
fn narrow(wide: [i128; 4]) -> Result<Rect, Overflow> {
    let [x0, y0, x1, y1] = wide.map(|v| i64::try_from(v).map_err(|_| Overflow));
    Ok(Rect::new(x0?, y0?, x1?, y1?))
}

/// Whether the box `wide` meets `bbox`: shares area, a stretch of edge or
/// a corner (`Rect::meets`).
fn meets(wide: &[i128; 4], bbox: &Rect) -> bool {
    let [x0, y0, x1, y1] = *wide;
    x0 <= i128::from(bbox.x1)
        && i128::from(bbox.x0) <= x1
        && y0 <= i128::from(bbox.y1)
        && i128::from(bbox.y0) <= y1
}

/// Whether `path`, a device's, is `frame`'s or below it.
fn holds(frame: &str, path: &str) -> bool {
    path == frame || (path.starts_with(frame) && path.as_bytes().get(frame.len()) == Some(&b'/'))
}

/// The square of the distance from `edge` to `rect`, as fingers.rs orders
/// a channel's edges nearest first by it.
fn squared(edge: &Edge, rect: &Rect) -> i128 {
    let dx = (i128::from(edge.x0) - i128::from(rect.x1))
        .max(i128::from(rect.x0) - i128::from(edge.x1))
        .max(0);
    let dy = (i128::from(edge.y0) - i128::from(rect.y1))
        .max(i128::from(rect.y0) - i128::from(edge.y1))
        .max(0);
    dx * dx + dy * dy
}

/// `finger` in `frame`'s coordinates, its n-wells' edges nearest first, as
/// fingers.rs orders them, of equal distance by their ends.
fn finger(frame: &Frame, finger: &Finger) -> Result<Finger, Overflow> {
    let channel = frame.rect(&finger.channel)?;
    let mut wells = (finger.wells.iter())
        .map(|edge| frame.edge(edge))
        .collect::<Result<Vec<Edge>, Overflow>>()?;
    wells.sort_by_key(|e| (squared(e, &channel), e.x0, e.y0, e.x1, e.y1));
    Ok(Finger {
        path: finger.path.clone(),
        device: finger.device.clone(),
        channel,
        direction: frame.axis(finger.direction),
        source: finger.source.map(|side| frame.side(side)),
        diffusion: frame.rect(&finger.diffusion)?,
        well: finger.well,
        region: finger.region,
        wells,
        dummy: finger.dummy,
    })
}

/// `unit` in `frame`'s coordinates.
fn unit(frame: &Frame, unit: &Unit) -> Result<Unit, Overflow> {
    Ok(Unit {
        path: unit.path.clone(),
        device: unit.device.clone(),
        kind: unit.kind,
        body: frame.rect(&unit.body)?,
        direction: unit.direction.map(|axis| frame.axis(axis)),
        a_side: unit.a_side.map(|side| frame.side(side)),
        contacts: unit.contacts.clone(),
        well: unit.well,
        region: unit.region,
        over: unit.over.clone(),
        dummy: unit.dummy,
    })
}

/// Each layer's conductors of `layers` that meet `bbox` in `frame`'s
/// coordinates, clipped to it, each layer kept in its order, as the cell's
/// reading orders them, none of a frame that draws nothing.
fn conductors(
    frame: &Frame,
    layers: &[(String, Vec<Shape>)],
    bbox: Option<&Rect>,
) -> Vec<(String, Vec<Shape>)> {
    (layers.iter())
        .map(|(layer, shapes)| {
            let clipped = (shapes.iter())
                .filter_map(|shape| {
                    let bbox = bbox?;
                    let [x0, y0, x1, y1] = frame.wide(&shape.rect);
                    let within = [
                        x0.max(bbox.x0.into()),
                        y0.max(bbox.y0.into()),
                        x1.min(bbox.x1.into()),
                        y1.min(bbox.y1.into()),
                    ];
                    let rect = (within[0] <= within[2] && within[1] <= within[3])
                        .then(|| narrow(within).expect("within the box"))?;
                    Some(Shape { rect, ..*shape })
                })
                .collect();
            (layer.clone(), clipped)
        })
        .collect()
}

/// `devices`, read in the coordinates of `frame`'s cell, placed at `path` in
/// the cell read, as a reading of the cell read has them: in its
/// coordinates, exact, each device's path the placement's before its own,
/// so that `framed` takes them back to the frame's exactly. An overflow
/// where one passes 64 bits there.
pub fn placed(frame: &Frame, devices: &Devices, path: &str) -> Result<Devices, Overflow> {
    let fingers = (devices.fingers.iter())
        .map(|f| {
            Ok(Finger {
                path: drawing(path, &f.path),
                device: f.device.clone(),
                channel: frame.placed_rect(&f.channel)?,
                direction: frame.axis(f.direction),
                source: f.source.map(|side| frame.placed_side(side)),
                diffusion: frame.placed_rect(&f.diffusion)?,
                well: f.well,
                region: f.region,
                wells: (f.wells.iter())
                    .map(|edge| frame.placed_edge(edge))
                    .collect::<Result<Vec<Edge>, Overflow>>()?,
                dummy: f.dummy,
            })
        })
        .collect::<Result<Vec<Finger>, Overflow>>()?;
    let units = (devices.units.iter())
        .map(|u| {
            Ok(Unit {
                path: drawing(path, &u.path),
                body: frame.placed_rect(&u.body)?,
                direction: u.direction.map(|axis| frame.axis(axis)),
                a_side: u.a_side.map(|side| frame.placed_side(side)),
                ..u.clone()
            })
        })
        .collect::<Result<Vec<Unit>, Overflow>>()?;
    Ok(Devices { fingers, units })
}

/// `measured`, the cell read as the rules see it, along the axes of
/// `frame`, the cell placed at `path` in it, whose shapes and those below it
/// lie within `bbox` in its own coordinates, None where they draw nothing:
/// in those coordinates, the devices whose paths are `path` or below it and
/// those whose channel or body meets `bbox`, ordered as a reading in those
/// coordinates orders them; each conductor that meets `bbox` clipped to it;
/// and no diffusion with a net or contact, which no rule measured along a
/// frame reads. An overflow where a device kept passes 64 bits in the
/// frame's coordinates.
pub fn framed(
    measured: &Measured,
    frame: &Frame,
    path: &str,
    bbox: Option<Rect>,
) -> Result<Measured, Overflow> {
    let kept = |own: &str, rect: &Rect| {
        holds(path, own) || bbox.is_some_and(|bbox| meets(&frame.wide(rect), &bbox))
    };
    let mut fingers = (measured.fingers.iter())
        .filter(|f| kept(&f.path, &f.channel))
        .map(|f| finger(frame, f))
        .collect::<Result<Vec<Finger>, Overflow>>()?;
    fingers.sort_by(|a, b| {
        (a.path.as_str(), a.channel.y0, a.channel.x0).cmp(&(
            b.path.as_str(),
            b.channel.y0,
            b.channel.x0,
        ))
    });
    let mut units = (measured.units.iter())
        .filter(|u| kept(&u.path, &u.body))
        .map(|u| unit(frame, u))
        .collect::<Result<Vec<Unit>, Overflow>>()?;
    units.sort_by(|a, b| (&a.path, a.body.y0, a.body.x0).cmp(&(&b.path, b.body.y0, b.body.x0)));
    Ok(Measured::new(
        fingers,
        units,
        conductors(frame, &measured.metal, bbox.as_ref()),
        conductors(frame, &measured.under, bbox.as_ref()),
        Vec::new(),
        Vec::new(),
        measured.names.clone(),
    ))
}
