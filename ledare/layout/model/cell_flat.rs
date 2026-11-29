// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A cell's hierarchy walked flat, as cell.py's `Cell.flat` and `Cell.walk`
//! walked it (proposals/done/layout_in_rust.md, step 2): every shape of a cell
//! and of the cells below it, where it is in the top cell, with the path of
//! instances that it is in, or every cell with its path, depth first, in
//! the order that they were drawn and placed.
//!
//! The Python was a recursion of generators: each item passed up through a
//! generator for each level above it, and a shape was transformed again at
//! each. Here a walk keeps a stack of its own, so that a hierarchy of any
//! depth is walked within the Rust's stack, and each level's placement is
//! composed once, as the walk enters it (`Placed`), so that each shape is
//! placed once, however deep: the work is the shapes and the instances that
//! the walk meets, once each.
//!
//! The walk reads the cells through a `Reader`, each part when the Python
//! read it: a cell's shapes when the walk reaches them, its instances once
//! its shapes are done, each instance when the walk reaches it, as the
//! Python's loops read the lists, so that a list that changes as the walk
//! goes is read as the Python read it.

use geometry::{Rect, Transform, Unturned};
use std::collections::HashSet;

#[cfg(test)]
#[path = "cell_flat_tests.rs"]
mod tests;

/// The bounds of a coordinate that a `Rect` holds, its 64 bits.
const LOW: i128 = i64::MIN as i128;
const HIGH: i128 = i64::MAX as i128;

/// A transform's linear part, its mirror and its turn: where it puts the
/// unit vectors (1, 0) and (0, 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Linear {
    x: (i128, i128),
    y: (i128, i128),
}

impl Linear {
    const IDENTITY: Linear = Linear {
        x: (1, 0),
        y: (0, 1),
    };

    /// `transform`'s linear part, as geometry's `Transform::unit_images`
    /// gives it: its mirror then its turn, a turn of none of the four
    /// `Unturned`.
    fn of(transform: &Transform) -> Result<Linear, Unturned> {
        let [x, y] = transform.unit_images()?;
        Ok(Linear { x, y })
    }

    /// Where it puts (x, y), of coordinates of 64 bits or of a sum of a
    /// few, which 128 bits hold turned.
    fn apply(&self, x: i128, y: i128) -> (i128, i128) {
        (x * self.x.0 + y * self.y.0, x * self.x.1 + y * self.y.1)
    }

    /// Where its inverse puts (x, y): its transpose, as a turn and a
    /// mirror are undone by their transpose.
    fn undo(&self, x: i128, y: i128) -> (i128, i128) {
        (x * self.x.0 + y * self.x.1, x * self.y.0 + y * self.y.1)
    }

    /// This one after `inner`: where it puts `inner`'s images of the unit
    /// vectors.
    fn after(&self, inner: &Linear) -> Linear {
        Linear {
            x: self.apply(inner.x.0, inner.x.1),
            y: self.apply(inner.y.0, inner.y.1),
        }
    }
}

/// Where a cell that the walk has entered puts what it draws in the top
/// cell: the transforms of the instances on its path composed, exact in 128
/// bits, and the box of its own coordinates whose images hold 64 bits at
/// every level up the path, or None where no point's do.
///
/// The Python moved a shape level by level, each time a `Rect`, which an
/// edge past 64 bits refused (OverflowError), so that a shape whose own
/// edges fit and whose place in the top cell fits was still refused where
/// it passed 64 bits in some cell between. A turn and a mirror take a box
/// to a box, so the coordinates that fit at every level are a box, the
/// intersection of each level's 64 bits taken back to the cell's own; a
/// shape inside it is placed once, by the composed transform, and one
/// outside it is refused, exactly where the Python's were.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    linear: Linear,
    x: i128,
    y: i128,
    fits: Option<[i128; 4]>,
}

impl Placed {
    /// The top cell's own: where its own shapes are.
    pub const TOP: Placed = Placed {
        linear: Linear::IDENTITY,
        x: 0,
        y: 0,
        fits: Some([LOW, LOW, HIGH, HIGH]),
    };

    /// Where a cell that this one places by `inner` puts what it draws:
    /// `inner`, then this one; the box that fits, this one's taken back by
    /// `inner` and held to 64 bits.
    pub fn placing(&self, inner: &Transform) -> Result<Placed, Unturned> {
        let linear = Linear::of(inner)?;
        let (ix, iy) = (i128::from(inner.x), i128::from(inner.y));
        let (ox, oy) = self.linear.apply(ix, iy);
        // An offset past 128 bits is a sum of more than 2^64 offsets, of a
        // path deeper than any memory holds, and no point fits it.
        let offset = ox.checked_add(self.x).zip(oy.checked_add(self.y));
        let fits = self.fits.and_then(|[x0, y0, x1, y1]| {
            let (ax, ay) = linear.undo(x0 - ix, y0 - iy);
            let (bx, by) = linear.undo(x1 - ix, y1 - iy);
            let fits = [
                ax.min(bx).max(LOW),
                ay.min(by).max(LOW),
                ax.max(bx).min(HIGH),
                ay.max(by).min(HIGH),
            ];
            (fits[0] <= fits[2] && fits[1] <= fits[3]).then_some(fits)
        });
        Ok(match offset {
            Some((x, y)) => Placed {
                linear: self.linear.after(&linear),
                x,
                y,
                fits,
            },
            None => Placed {
                linear: Linear::IDENTITY,
                x: 0,
                y: 0,
                fits: None,
            },
        })
    }

    /// `rect`, a rectangle of the cell's own, where it is in the top cell,
    /// the box of its two corners' images, as `Transform::checked_rect`
    /// put it at each level; None where it passes 64 bits at some level, as
    /// the Python's `Rect` refused it there.
    pub fn rect(&self, rect: &Rect) -> Option<Rect> {
        let [x0, y0, x1, y1] = self.fits?;
        let corners = [
            (i128::from(rect.x0), i128::from(rect.y0)),
            (i128::from(rect.x1), i128::from(rect.y1)),
        ];
        if corners
            .iter()
            .any(|&(x, y)| x < x0 || x > x1 || y < y0 || y > y1)
        {
            return None;
        }
        let [(ax, ay), (bx, by)] = corners.map(|(x, y)| {
            let (x, y) = self.linear.apply(x, y);
            (x + self.x, y + self.y)
        });
        let edge = |value: i128| i64::try_from(value).ok();
        Some(Rect::new(
            edge(ax.min(bx))?,
            edge(ay.min(by))?,
            edge(ax.max(bx))?,
            edge(ay.max(by))?,
        ))
    }
}

/// An instance as a walk reads it: its name, the cell that it places and
/// its transform.
pub type Instance<N, C> = (N, C, Transform);

/// An instance read of a list, if the list has one there, or the reader's
/// error.
pub type InstanceRead<N, C, E> = Result<Option<Instance<N, C>>, E>;

/// A shape that a walk gives, with the index of the frame of its cell, or
/// none once the walk is done, or why it stopped.
pub type Stepped<S, E> = Result<Option<(S, usize)>, Stop<E>>;

/// What a walk holds of a hierarchy: a cell, a path, and a cell's list of
/// shapes or of instances, each as the walk took it.
pub trait Tree {
    type Cell;
    type Path;
    type Shapes;
    type Instances;
}

/// How a walk reads a hierarchy, each part when the Python read it.
pub trait Reader<T: Tree> {
    type Shape;
    type Name;
    type Error;

    /// What tells `cell` apart from every other cell while the walk holds
    /// it: its object's identity.
    fn key(&self, cell: &T::Cell) -> usize;

    /// The cell's shapes, the list that it holds.
    fn shapes(&mut self, cell: &T::Cell) -> Result<T::Shapes, Self::Error>;

    /// The shape at `at` of `shapes`, as the list stands, if any.
    fn shape(&mut self, shapes: &T::Shapes, at: usize) -> Option<Self::Shape>;

    /// The cell's instances, the list that it holds.
    fn instances(&mut self, cell: &T::Cell) -> Result<T::Instances, Self::Error>;

    /// The instance at `at` of `instances`, as the list stands, if any:
    /// its name, the cell that it places and its transform.
    fn instance(
        &mut self,
        instances: &T::Instances,
        at: usize,
    ) -> InstanceRead<Self::Name, T::Cell, Self::Error>;

    /// The path of a cell that the cell at `path` places as `name`.
    fn path(&mut self, path: &T::Path, name: Self::Name) -> Result<T::Path, Self::Error>;
}

/// Why a walk stopped: the reader's error; a cell met again on the walk's
/// own path, cells that place each other, where the Python's recursion
/// passed the interpreter's depth (RecursionError); or a transform of a
/// turn of none of the four, which no `Transform` holds.
#[derive(Debug, PartialEq, Eq)]
pub enum Stop<E> {
    Raised(E),
    Cycle,
    Unturned(Unturned),
}

/// A cell that the walk has entered: the cell, its path, where it puts
/// what it draws (`Placed::TOP` on a walk of cells, which places nothing),
/// and how far the walk has read its shapes and its instances, each list
/// held from when the walk took it until it is done with it.
pub struct Entered<T: Tree> {
    pub cell: T::Cell,
    key: usize,
    serial: u64,
    pub path: T::Path,
    pub placed: Placed,
    pub shapes: Option<T::Shapes>,
    next_shape: usize,
    shapes_done: bool,
    pub instances: Option<T::Instances>,
    next_instance: usize,
}

impl<T: Tree> Entered<T> {
    fn new(cell: T::Cell, key: usize, serial: u64, path: T::Path, placed: Placed) -> Entered<T> {
        Entered {
            cell,
            key,
            serial,
            path,
            placed,
            shapes: None,
            next_shape: 0,
            shapes_done: false,
            instances: None,
            next_instance: 0,
        }
    }

    /// Which entry of the walk's this is, counted from the top's, 0, so
    /// that two frames at one depth, of one cell, are told apart.
    pub fn serial(&self) -> u64 {
        self.serial
    }
}

/// A walk of a hierarchy, depth first, on a stack of its own: the cells
/// entered, from the top down to the one that it reads, each key on the
/// stack once, as a cell met again on its own path is a cycle; how many it
/// has entered; and the frame that it left last, held until the frame below
/// it reads its next instance, as the Python's loop held the instance that
/// it had walked until it took the next.
pub struct Walk<T: Tree> {
    frames: Vec<Entered<T>>,
    active: HashSet<usize>,
    begun: bool,
    entered: u64,
    left: Option<Entered<T>>,
}

impl<T: Tree> Default for Walk<T> {
    /// A walk that is done.
    fn default() -> Walk<T> {
        Walk {
            frames: Vec::new(),
            active: HashSet::new(),
            begun: true,
            entered: 0,
            left: None,
        }
    }
}

impl<T: Tree> Walk<T> {
    /// A walk of `top`, at `path`, whose key is `key`.
    pub fn new(top: T::Cell, path: T::Path, key: usize) -> Walk<T> {
        Walk {
            frames: vec![Entered::new(top, key, 0, path, Placed::TOP)],
            active: HashSet::from([key]),
            begun: false,
            entered: 1,
            left: None,
        }
    }

    /// The cells that the walk has entered and not left, the top first.
    pub fn frames(&self) -> &[Entered<T>] {
        &self.frames
    }

    /// Every frame that the walk holds: those entered and not left, and the
    /// one left last, which it holds still.
    pub fn held(&self) -> impl Iterator<Item = &Entered<T>> {
        self.frames.iter().chain(self.left.iter())
    }

    /// The walk ended, as a generator is once it has raised: what it holds
    /// given back, for its owner to let go of.
    pub fn end(&mut self) -> Vec<Entered<T>> {
        self.active.clear();
        self.begun = true;
        let mut held = std::mem::take(&mut self.frames);
        held.extend(self.left.take());
        held
    }

    /// The next shape of the top cell and the cells below it, as
    /// `Cell.flat` gave it: each cell's own shapes, then each cell that it
    /// places, in its instances' order, entered and walked in turn; with
    /// the index of its cell's frame, whose path and placement are its.
    /// None once the walk is done. The walk is ended where it stops.
    pub fn next_shape<R: Reader<T>>(&mut self, reader: &mut R) -> Stepped<R::Shape, R::Error> {
        self.begun = true;
        let found = self.shape_step(reader);
        if found.is_err() {
            self.end();
        }
        found
    }

    fn shape_step<R: Reader<T>>(&mut self, reader: &mut R) -> Stepped<R::Shape, R::Error> {
        loop {
            let depth = self.frames.len();
            let Some(frame) = self.frames.last_mut() else {
                // Done: the top let go of, as the Python's generator was.
                self.left = None;
                return Ok(None);
            };
            if !frame.shapes_done {
                let shapes = match frame.shapes.take() {
                    Some(shapes) => shapes,
                    None => reader.shapes(&frame.cell).map_err(Stop::Raised)?,
                };
                if let Some(shape) = reader.shape(&shapes, frame.next_shape) {
                    frame.next_shape += 1;
                    frame.shapes = Some(shapes);
                    return Ok(Some((shape, depth - 1)));
                }
                // The list let go of, as a list's iterator lets go of it
                // once it is exhausted.
                frame.shapes_done = true;
                drop(shapes);
            }
            if !self.descend(reader, true)? {
                self.leave();
            }
        }
    }

    /// The next cell of the walk, as `Cell.walk` gave it: the top cell
    /// first, then each cell that it places, in its instances' order,
    /// entered and walked in turn; as the index of its frame, whose cell
    /// and path are its. None once the walk is done. The walk is ended
    /// where it stops.
    pub fn next_cell<R: Reader<T>>(
        &mut self,
        reader: &mut R,
    ) -> Result<Option<usize>, Stop<R::Error>> {
        if !self.begun {
            self.begun = true;
            return Ok((!self.frames.is_empty()).then_some(0));
        }
        let found = self.cell_step(reader);
        if found.is_err() {
            self.end();
        }
        found
    }

    fn cell_step<R: Reader<T>>(&mut self, reader: &mut R) -> Result<Option<usize>, Stop<R::Error>> {
        loop {
            if self.frames.is_empty() {
                self.left = None;
                return Ok(None);
            }
            if self.descend(reader, false)? {
                return Ok(Some(self.frames.len() - 1));
            }
            self.leave();
        }
    }

    /// The next cell that the top frame's cell places, entered, its
    /// instances read first if they aren't yet: false where it has no
    /// more. Where `placing`, its placement is composed; a walk of cells
    /// places nothing.
    fn descend<R: Reader<T>>(
        &mut self,
        reader: &mut R,
        placing: bool,
    ) -> Result<bool, Stop<R::Error>> {
        let Some(frame) = self.frames.last_mut() else {
            return Ok(false);
        };
        let instances = match frame.instances.take() {
            Some(instances) => instances,
            None => reader.instances(&frame.cell).map_err(Stop::Raised)?,
        };
        let found = reader.instance(&instances, frame.next_instance);
        frame.instances = Some(instances);
        // The frame left last let go of once the next instance is read.
        self.left = None;
        let Some((name, cell, transform)) = found.map_err(Stop::Raised)? else {
            return Ok(false);
        };
        frame.next_instance += 1;
        let key = reader.key(&cell);
        if self.active.contains(&key) {
            return Err(Stop::Cycle);
        }
        let placed = if placing {
            frame.placed.placing(&transform).map_err(Stop::Unturned)?
        } else {
            Placed::TOP
        };
        let path = reader.path(&frame.path, name).map_err(Stop::Raised)?;
        self.active.insert(key);
        let serial = self.entered;
        self.entered += 1;
        self.frames
            .push(Entered::new(cell, key, serial, path, placed));
        Ok(true)
    }

    /// The top frame left, its cell no longer on the walk's path: its key
    /// is its cell's still, as the frame held the cell until now. The frame
    /// is held, until the frame below it reads its next instance.
    fn leave(&mut self) {
        if let Some(frame) = self.frames.pop() {
            self.active.remove(&frame.key);
            self.left = Some(frame);
        }
    }
}
