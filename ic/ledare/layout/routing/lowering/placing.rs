//! What the lowering's solve places, in Rust (proposals/lowering_in_rust.md,
//! step 5): placing.py's shapes as edges that are variables of the solve
//! plus offsets (`Expr`, `Footprint`), a wire's width, and the extent of a
//! lowering's solve. Each gives what the Python gives. A shape is the
//! lowering's own (`shapes::Shape`), which keeps its source and compares as
//! Python's `Shape` does, without it.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use exact::floor_div;
use geometry::Rect;
use shapes::Shape;

/// A variable of the solve plus an offset (`Expr`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Expr {
    pub variable: String,
    pub offset: i64,
}

impl Expr {
    pub fn new(variable: &str, offset: i64) -> Expr {
        Expr {
            variable: variable.into(),
            offset,
        }
    }

    /// Its value at `coordinates`; panics where they don't hold its
    /// variable, where the Python raises KeyError.
    pub fn value(&self, coordinates: &HashMap<String, i64>) -> i64 {
        coordinates[&self.variable] + self.offset
    }
}

/// A shape as edges of the solve (`Footprint`): its owner, layer and net,
/// each edge, the objects whose shapes it joins, and for a fill the
/// routing objects whose shapes it joins (`of`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Footprint {
    pub owner: String,
    pub layer: String,
    pub net: String,
    pub x0: Expr,
    pub y0: Expr,
    pub x1: Expr,
    pub y1: Expr,
    pub joins: BTreeSet<String>,
    pub of: Vec<String>,
}

impl Footprint {
    /// The shape that it is at `coordinates` (`Footprint.shape`); panics
    /// where its rectangle is empty, where the Python's `Rect` raises
    /// ValueError.
    pub fn shape(&self, coordinates: &HashMap<String, i64>) -> Shape {
        let rect = Rect::checked(
            self.x0.value(coordinates),
            self.y0.value(coordinates),
            self.x1.value(coordinates),
            self.y1.value(coordinates),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        // Of no known source, as the Python's `Shape(layer, rect, net)`.
        Shape::new(&self.layer, rect, &self.net)
    }
}

/// `shape` at `point`, its edges the point's coordinates plus the shape's
/// own (`at`).
pub fn at(owner: &str, point: &str, shape: &Shape, joins: BTreeSet<String>) -> Footprint {
    let (x, y) = (format!("{point}.x"), format!("{point}.y"));
    let r = shape.rect;
    Footprint {
        owner: owner.into(),
        layer: shape.layer.clone(),
        net: shape.net.clone(),
        x0: Expr::new(&x, r.x0),
        y0: Expr::new(&y, r.y0),
        x1: Expr::new(&x, r.x1),
        y1: Expr::new(&y, r.y1),
        joins,
        of: Vec::new(),
    }
}

/// `shape` where it is, from the origin (`fixed`).
pub fn fixed(owner: &str, shape: &Shape) -> Footprint {
    let r = shape.rect;
    Footprint {
        owner: owner.into(),
        layer: shape.layer.clone(),
        net: shape.net.clone(),
        x0: Expr::new("$zero", r.x0),
        y0: Expr::new("$zero", r.y0),
        x1: Expr::new("$zero", r.x1),
        y1: Expr::new("$zero", r.y1),
        joins: BTreeSet::new(),
        of: Vec::new(),
    }
}

/// `shape` where it is, but moving with its native row across the rows
/// where `pinned` (the proofs' pinned variables, `Constraints.pinned`)
/// doesn't hold the row, and with its frame across the frames where it
/// doesn't hold the frame (`moving`).
pub fn moving(
    pinned: &BTreeMap<String, i64>,
    owner: &str,
    shape: &Shape,
    shape_rows: &HashMap<Shape, String>,
    rows_at: &HashMap<String, i64>,
    shape_frames: &HashMap<Shape, String>,
) -> Footprint {
    let row = shape_rows.get(shape).filter(|r| !pinned.contains_key(*r));
    let frame = shape_frames.get(shape).filter(|f| !pinned.contains_key(*f));
    if row.is_none() && frame.is_none() {
        return fixed(owner, shape);
    }
    let r = shape.rect;
    let up = row.map_or(0, |row| rows_at[row]);
    let across = frame.map_or(0, |frame| rows_at[frame]);
    let x = frame.map_or("$zero", String::as_str);
    let y = row.map_or("$zero", String::as_str);
    Footprint {
        owner: owner.into(),
        layer: shape.layer.clone(),
        net: shape.net.clone(),
        x0: Expr::new(x, r.x0 - across),
        y0: Expr::new(y, r.y0 - up),
        x1: Expr::new(x, r.x1 - across),
        y1: Expr::new(y, r.y1 - up),
        joins: BTreeSet::new(),
        of: Vec::new(),
    }
}

/// A segment's width: its own, `width` (0 for none), or its layer's
/// least, rounded up to an even number of grid steps, so that it is centred
/// on its points (`wide`).
pub fn wide(tech: &tech::Tech, width: i64, layer: &str) -> Result<i64, tech::Error> {
    let wide = if width != 0 {
        width
    } else {
        tech.width(layer)?
    };
    let step = 2 * tech.grid();
    Ok(-floor_div(-wide, step) * step)
}

/// More than any distance between two coordinates of a lowering's solve:
/// the extent of what it draws on, twice round, and 0.1 mm (`big`).
pub fn big(shapes: &[Shape]) -> i64 {
    match Rect::bounding(shapes.iter().map(|s| s.rect)) {
        None => 100_000,
        Some(r) => 2 * (r.width() + r.height()) + 100_000,
    }
}

/// A footprint's narrowest extent that the solve doesn't move: a wire's
/// width, a pad's size; 0 where it has none (`static_width`).
pub fn static_width(f: &Footprint) -> i64 {
    [(&f.x0, &f.x1), (&f.y0, &f.y1)]
        .into_iter()
        .filter(|(low, high)| low.variable == high.variable)
        .map(|(low, high)| high.offset - low.offset)
        .min()
        .unwrap_or(0)
}

/// The root of `square`, a distance's square in nm², to the nearest whole
/// nm, exactly, as no root of a whole square is a half: placing.py's
/// `rounded_root`. For every root below 2^25 nm it is Python's `round` of
/// the float root; past it, where no layout reaches, the float's can differ,
/// and this is the exact one.
pub fn rounded_root(square: u128) -> u128 {
    let root = square.isqrt();
    root + u128::from(square - root * root > root)
}

#[cfg(test)]
#[path = "placing_tests.rs"]
mod tests;
