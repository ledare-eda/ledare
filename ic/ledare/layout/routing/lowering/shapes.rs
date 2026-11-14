//! The lowering's shape (proposals/lowering_in_rust.md, "Helpers outside
//! the package"): cell.py's `Shape` as the lowering holds it, a rectangle
//! on a layer, part of a net, with where it came from (`source`, cell.proto's
//! `Shape.Source`) and whether it is a relaxed strip. It compares and hashes
//! without its source, as Python's frozen dataclass does (`source` is
//! `compare=False`), so that it sits in sets and keys as the Python's does:
//! of two shapes that differ only in their source, a set holds the first,
//! and a mapping keeps the first as its key. The lowering's own, apart from
//! `joined::Shape`, which `_core` links and which has no source. With it,
//! cell.py's other values that the lowering's messages carry: a cell's edge
//! (`Edge`) and a cut that a via named in a statement of single cuts drew
//! (`NamedCut`).

use std::hash::{Hash, Hasher};

use geometry::Rect;

/// cell.proto's `Shape.Source` of a shape that came from nowhere known,
/// the Python's default (`UNKNOWN`).
pub const UNKNOWN: i32 = 0;

/// A rectangle on a layer, part of `net` ("" for wells, implants and
/// markers, and for diffusion under a gate), with its source and whether it
/// is a relaxed strip (cell.py's `Shape`).
#[derive(Clone, Debug)]
pub struct Shape {
    pub layer: String,
    pub rect: Rect,
    pub net: String,
    /// cell.proto's `Shape.Source`, by its number.
    pub source: i32,
    pub relaxed_strip: bool,
}

impl Shape {
    /// A shape of no known source and no relaxed strip, as the Python's
    /// `Shape(layer, rect, net)` is.
    pub fn new(layer: &str, rect: Rect, net: &str) -> Shape {
        Shape {
            layer: layer.into(),
            rect,
            net: net.into(),
            source: UNKNOWN,
            relaxed_strip: false,
        }
    }
}

impl PartialEq for Shape {
    fn eq(&self, other: &Shape) -> bool {
        self.layer == other.layer
            && self.rect == other.rect
            && self.net == other.net
            && self.relaxed_strip == other.relaxed_strip
    }
}

impl Eq for Shape {}

impl Hash for Shape {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.layer.hash(state);
        self.rect.hash(state);
        self.net.hash(state);
        self.relaxed_strip.hash(state);
    }
}

/// An edge of a cell (cell.py's `Edge`): one that a port declares, or one at
/// which the cell abuts its neighbours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

impl Edge {
    /// The edge as the Python names it.
    pub fn name(self) -> &'static str {
        match self {
            Edge::Top => "top",
            Edge::Bottom => "bottom",
            Edge::Left => "left",
            Edge::Right => "right",
        }
    }
}

/// A cut that a via that a statement of single cuts names drew, with the
/// via's name, as the lowering knew it (cell.py's `NamedCut`, cell.proto's).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedCut {
    pub via: String,
    pub cut: Shape,
}

#[cfg(test)]
#[path = "shapes_tests.rs"]
mod tests;
