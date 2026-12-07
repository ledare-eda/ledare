// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Bounding box of a validated `cell.proto` `Library`'s top cell (`Cell.bbox`
//! on `from_library(library)`).
//!
//! Expects a `Library` that the caller has already read and validated: it
//! checks the structural invariants needed to compute the bounding box
//! (missing cells, duplicate placement names, cycles, invalid rectangles,
//! empty cells, and 64-bit coordinate overflow) and does not repeat all of
//! `from_library`'s record validation (for example, turned-device plate
//! checks).
//!
//! Minimal copy of `geometry::{Rect, Transform}`, `cell_tree::Tree::made`, and
//! `block_golden::cell_box`, kept local because `//ledare/layout/model`'s
//! visibility excludes `//ledare/spec/dut`. To be folded into the shared
//! `cell_tree` bounding box (such as `ledare/spec/dut/places/bbox.rs`) when
//! assembling the program.

use std::collections::{HashMap, HashSet};
use std::fmt;

use cell_rust_proto::ledare::{Geometry, Library, Rect as RectMessage, cell};

/// An axis-aligned rectangle in integer nanometres, `x0 < x1` and `y0 < y1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rect {
    pub(crate) x0: i64,
    pub(crate) y0: i64,
    pub(crate) x1: i64,
    pub(crate) y1: i64,
}

impl Rect {
    fn checked(x0: i64, y0: i64, x1: i64, y1: i64) -> Result<Rect, CellError> {
        let rect = Rect { x0, y0, x1, y1 };
        if x0 < x1 && y0 < y1 {
            Ok(rect)
        } else {
            Err(CellError::Empty(rect))
        }
    }

    fn union(&self, other: &Rect) -> Rect {
        Rect {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }

    fn bounding(rects: impl IntoIterator<Item = Rect>) -> Option<Rect> {
        rects.into_iter().reduce(|a, b| a.union(&b))
    }
}

impl fmt::Display for Rect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let um = |nm: i64| python_format::format_g(python_format::true_divide(nm, 1000));
        write!(
            f,
            "({}, {})-({}, {}) um",
            um(self.x0),
            um(self.y0),
            um(self.x1),
            um(self.y1)
        )
    }
}

/// A placement transform: mirror about the x axis if `mirror`, rotate
/// counterclockwise by `rotation` (0, 90, 180, or 270), then translate by
/// `(x, y)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Transform {
    x: i64,
    y: i64,
    rotation: i32,
    mirror: bool,
}

impl Transform {
    fn checked(x: i64, y: i64, rotation: i64, mirror: bool) -> Result<Transform, CellError> {
        match rotation {
            0 | 90 | 180 | 270 => Ok(Transform {
                x,
                y,
                rotation: rotation as i32,
                mirror,
            }),
            other => Err(CellError::Unturned(other)),
        }
    }

    fn checked_point(&self, x: i64, y: i64) -> Option<(i64, i64)> {
        let x = i128::from(x);
        let y = if self.mirror {
            i128::from(y).checked_neg()?
        } else {
            i128::from(y)
        };
        let (rx, ry) = match self.rotation {
            0 => (x, y),
            90 => (y.checked_neg()?, x),
            180 => (x.checked_neg()?, y.checked_neg()?),
            270 => (y, x.checked_neg()?),
            other => unreachable!("checked rotation {other}"),
        };
        let tx = rx.checked_add(i128::from(self.x))?;
        let ty = ry.checked_add(i128::from(self.y))?;
        Some((i64::try_from(tx).ok()?, i64::try_from(ty).ok()?))
    }

    fn checked_rect(&self, rect: &Rect) -> Option<Rect> {
        let (ax, ay) = self.checked_point(rect.x0, rect.y0)?;
        let (bx, by) = self.checked_point(rect.x1, rect.y1)?;
        Some(Rect {
            x0: ax.min(bx),
            y0: ay.min(by),
            x1: ax.max(bx),
            y1: ay.max(by),
        })
    }
}

/// Why a library's top cell has no bounding box, matching `cell.py`'s
/// `from_library` and `Cell.bbox` refusals.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CellError {
    /// A cell that the library places or names as its top is absent.
    NoCell(String),
    /// A shape's or pin's rectangle is empty (`x0 >= x1` or `y0 >= y1`).
    Empty(Rect),
    /// A cell places two instances with the same name.
    Twice { cell: String, name: String },
    /// A placement's rotation is not 0, 90, 180, or 270.
    Unturned(i64),
    /// Cells place each other cyclically.
    Cycle,
    /// A cell has no shapes, pins, or placements.
    EmptyCell(String),
    /// A transformed coordinate overflows 64 bits.
    Overflow,
}

impl fmt::Display for CellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CellError::NoCell(name) => write!(f, "the library has no cell {name}"),
            CellError::Empty(rect) => write!(f, "empty rectangle {rect}"),
            CellError::Twice { cell, name } => write!(f, "{cell} already has an instance {name}"),
            CellError::Unturned(rotation) => {
                write!(f, "rotation must be a multiple of 90, not {rotation}")
            }
            CellError::Cycle => write!(f, "maximum recursion depth exceeded"),
            CellError::EmptyCell(name) => write!(f, "{name} is empty"),
            CellError::Overflow => write!(
                f,
                "a coordinate past the 64 bits that a Rect or a Transform holds"
            ),
        }
    }
}

impl std::error::Error for CellError {}

struct MadeInstance {
    cell: usize,
    transform: Transform,
}

struct MadeCell<'a> {
    name: &'a str,
    rects: Vec<Rect>,
    instances: Vec<MadeInstance>,
}

struct BuildFrame<'a> {
    at: usize,
    name: &'a str,
    geometry: Option<&'a Geometry>,
    next: usize,
    named: HashSet<&'a str>,
}

fn rect_of(rect: Option<&RectMessage>) -> Result<Rect, CellError> {
    let (x0, y0, x1, y1) = rect.map_or((0, 0, 0, 0), |r| (r.x0, r.y0, r.x1, r.y1));
    Rect::checked(x0, y0, x1, y1)
}

fn begin_cell<'a>(
    library: &'a Library,
    messages: &HashMap<&'a str, usize>,
    made: &mut Vec<MadeCell<'a>>,
    name: &'a str,
) -> Result<BuildFrame<'a>, CellError> {
    let Some(&index) = messages.get(name) else {
        return Err(CellError::NoCell(name.to_string()));
    };
    let cell = &library.cells[index];
    let (geometry, pins) = match &cell.body {
        Some(cell::Body::ExternalGds(external)) => (None, external.pins.as_slice()),
        Some(cell::Body::Geometry(geometry)) => (Some(&**geometry), geometry.pins.as_slice()),
        None => (None, &[][..]),
    };
    let shape_count = geometry.map_or(0, |g| g.shapes.len());
    let mut rects = Vec::with_capacity(pins.len() + shape_count);
    for pin in pins {
        rects.push(rect_of(pin.rect.as_option())?);
    }
    if let Some(geometry) = geometry {
        for shape in &geometry.shapes {
            rects.push(rect_of(shape.rect.as_option())?);
        }
    }
    let at = made.len();
    made.push(MadeCell {
        name,
        rects,
        instances: Vec::new(),
    });
    Ok(BuildFrame {
        at,
        name,
        geometry,
        next: 0,
        named: HashSet::new(),
    })
}

/// The bounding box of `library`'s top cell over every shape, pin and placed
/// block, matching `from_library(library).bbox` for a `Library` that the
/// caller has already read and validated.
pub(crate) fn top_bbox(library: &Library) -> Result<Rect, CellError> {
    let mut messages: HashMap<&str, usize> = HashMap::new();
    for (at, cell) in library.cells.iter().enumerate() {
        messages.insert(cell.name.as_str(), at);
    }
    let mut made: Vec<MadeCell<'_>> = Vec::new();
    let mut done: HashMap<&str, usize> = HashMap::new();
    let mut active: HashSet<&str> = HashSet::new();
    let top = library.top.as_str();
    let mut build_stack = vec![begin_cell(library, &messages, &mut made, top)?];
    active.insert(top);
    while let Some(frame) = build_stack.last_mut() {
        let placement = frame
            .geometry
            .and_then(|geometry| geometry.placements.get(frame.next));
        let Some(placement) = placement else {
            let Some(frame) = build_stack.pop() else {
                break;
            };
            active.remove(frame.name);
            done.insert(frame.name, frame.at);
            continue;
        };
        let child = placement.cell.as_str();
        let Some(&placed) = done.get(child) else {
            if !active.insert(child) {
                return Err(CellError::Cycle);
            }
            let begun = begin_cell(library, &messages, &mut made, child)?;
            build_stack.push(begun);
            continue;
        };
        if !frame.named.insert(placement.name.as_str()) {
            return Err(CellError::Twice {
                cell: frame.name.to_string(),
                name: placement.name.clone(),
            });
        }
        let transform = Transform::checked(
            placement.x,
            placement.y,
            i64::from(placement.rotation),
            placement.mirror,
        )?;
        made[frame.at].instances.push(MadeInstance {
            cell: placed,
            transform,
        });
        frame.next += 1;
    }

    struct BoxFrame {
        at: usize,
        next: usize,
        rects: Vec<Rect>,
    }
    let mut found: HashMap<usize, Rect> = HashMap::new();
    let mut stack = vec![BoxFrame {
        at: 0,
        next: 0,
        rects: made[0].rects.clone(),
    }];
    while let Some(frame) = stack.last_mut() {
        if let Some(instance) = made[frame.at].instances.get(frame.next) {
            if let Some(inner) = found.get(&instance.cell) {
                let moved = instance
                    .transform
                    .checked_rect(inner)
                    .ok_or(CellError::Overflow)?;
                frame.rects.push(moved);
                frame.next += 1;
            } else {
                stack.push(BoxFrame {
                    at: instance.cell,
                    next: 0,
                    rects: made[instance.cell].rects.clone(),
                });
            }
            continue;
        }
        let Some(ended) = stack.pop() else {
            break;
        };
        let bounds = Rect::bounding(ended.rects)
            .ok_or_else(|| CellError::EmptyCell(made[ended.at].name.to_string()))?;
        found.insert(ended.at, bounds);
    }
    Ok(found[&0])
}
