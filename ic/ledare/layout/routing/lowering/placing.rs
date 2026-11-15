//! What the lowering's solve places, in Rust (proposals/lowering_in_rust.md,
//! step 5): placing.py's shapes as edges that are variables of the solve
//! plus offsets (`Expr`, `Footprint`), a wire's width, and the extent of a
//! lowering's solve. Each gives what the Python gives. A shape is the
//! lowering's own (`shapes::Shape`), which keeps its source and compares as
//! Python's `Shape` does, without it.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use exact::{Ordered, floor_div_wide};
use geometry::Rect;
use shapes::Shape;

/// `after - before >= distance`, in nm, with its reason and the routing
/// objects that it names, as the lowering's modules compute it before a
/// Constraints takes it (constraints.py's `Difference`, results.py's
/// `Edge`): its distance exact as the Python's int is, as one 64-bit edge
/// less another passes 64 bits. The Constraints refuse it where they would
/// hold it past their 64 bits (`Constraints::add`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wide {
    pub before: String,
    pub after: String,
    pub distance: i128,
    pub reason: String,
    pub names: Vec<String>,
}

impl Wide {
    pub fn new(before: &str, after: &str, distance: i128, reason: &str, names: &[&str]) -> Wide {
        Wide {
            before: before.into(),
            after: after.into(),
            distance,
            reason: reason.into(),
            names: names.iter().map(|n| n.to_string()).collect(),
        }
    }
}

/// A rectangle about a via's point, its edges exact as the Python's `Rect`
/// of ints: a region that the via's cuts fill (widths' `arrays`, via_rows'
/// `two_cuts`), or a square that a cut stands within (cuts' `matched_vias`,
/// via_rows' `within_two`), whose margins, of 64 bits each, may take it past
/// 64 bits, so it stays wide until the rules' `_core` takes it, which
/// refuses it past them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub x0: i128,
    pub y0: i128,
    pub x1: i128,
    pub y1: i128,
}

impl Region {
    /// A rectangle `w` by `h` about the origin, as the Python makes it,
    /// `Rect(-w // 2, -h // 2, w - w // 2, h - h // 2)`.
    pub fn about(w: i128, h: i128) -> Region {
        Region {
            x0: floor_div_wide(-w, 2),
            y0: floor_div_wide(-h, 2),
            x1: w - floor_div_wide(w, 2),
            y1: h - floor_div_wide(h, 2),
        }
    }

    /// `rect`, exact.
    pub fn of(rect: &Rect) -> Region {
        Region {
            x0: rect.x0.into(),
            y0: rect.y0.into(),
            x1: rect.x1.into(),
            y1: rect.y1.into(),
        }
    }

    pub fn width(&self) -> i128 {
        self.x1 - self.x0
    }

    pub fn height(&self) -> i128 {
        self.y1 - self.y0
    }

    /// The region grown by `by` on every side (`Rect.grown`); panics where
    /// it is then empty, where the Python's `Rect` raises ValueError, in
    /// its words.
    pub fn grown(&self, by: i128) -> Region {
        let grown = Region {
            x0: self.x0 - by,
            y0: self.y0 - by,
            x1: self.x1 + by,
            y1: self.y1 + by,
        };
        if grown.x0 >= grown.x1 || grown.y0 >= grown.y1 {
            panic!("empty rectangle {}", grown.text());
        }
        grown
    }

    /// Its edges in um, as the Python's `Rect.__str__` writes them.
    pub fn text(&self) -> String {
        let um = |nm: i128| python_format::format_g(exact::true_divide_wide(nm, 1000));
        format!(
            "({}, {})-({}, {}) um",
            um(self.x0),
            um(self.y0),
            um(self.x1),
            um(self.y1)
        )
    }

    /// The rectangle as the rules' `_core` takes it, None where an edge
    /// passes 64 bits.
    pub fn rect(&self) -> Option<Rect> {
        Some(Rect::new(
            self.x0.try_into().ok()?,
            self.y0.try_into().ok()?,
            self.x1.try_into().ok()?,
            self.y1.try_into().ok()?,
        ))
    }
}

/// A variable of the solve plus an offset (`Expr`). The offset is exact as
/// the Python's int is: a shape's edge less its row's or frame's offset may
/// pass 64 bits; it narrows where the Python's does, at the solve's arrays.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Expr {
    pub variable: String,
    pub offset: i128,
}

impl Expr {
    pub fn new(variable: &str, offset: i128) -> Expr {
        Expr {
            variable: variable.into(),
            offset,
        }
    }

    /// Its value at `coordinates`; panics where they don't hold its
    /// variable, where the Python raises KeyError.
    pub fn value(&self, coordinates: &HashMap<String, i64>) -> i128 {
        i128::from(coordinates[&self.variable]) + self.offset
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
    /// ValueError, and where an edge passes 64 bits, where the Python's shape
    /// holds it until its message, which can't.
    pub fn shape(&self, coordinates: &HashMap<String, i64>) -> Shape {
        let edge = |e: &Expr| {
            i64::try_from(e.value(coordinates))
                .expect("a shape's edge of 64 bits, as its message's")
        };
        let rect = Rect::checked(
            edge(&self.x0),
            edge(&self.y0),
            edge(&self.x1),
            edge(&self.y1),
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
        x0: Expr::new(&x, r.x0.into()),
        y0: Expr::new(&y, r.y0.into()),
        x1: Expr::new(&x, r.x1.into()),
        y1: Expr::new(&y, r.y1.into()),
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
        x0: Expr::new("$zero", r.x0.into()),
        y0: Expr::new("$zero", r.y0.into()),
        x1: Expr::new("$zero", r.x1.into()),
        y1: Expr::new("$zero", r.y1.into()),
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
    shape_rows: &Ordered<Shape, String>,
    rows_at: &Ordered<String, i64>,
    shape_frames: &Ordered<Shape, String>,
) -> Footprint {
    let row = shape_rows.get(shape).filter(|r| !pinned.contains_key(*r));
    let frame = shape_frames.get(shape).filter(|f| !pinned.contains_key(*f));
    if row.is_none() && frame.is_none() {
        return fixed(owner, shape);
    }
    let r = shape.rect;
    // Python's KeyError where `rows_at` doesn't hold the row: every row's
    // and frame's offset is there (`row_places.anchored`).
    let offset = |variable: &str| i128::from(*rows_at.get(variable).expect("an offset"));
    let up = row.map_or(0, |row| offset(row));
    let across = frame.map_or(0, |frame| offset(frame));
    let [x0, y0, x1, y1] = [r.x0, r.y0, r.x1, r.y1].map(i128::from);
    let x = frame.map_or("$zero", String::as_str);
    let y = row.map_or("$zero", String::as_str);
    Footprint {
        owner: owner.into(),
        layer: shape.layer.clone(),
        net: shape.net.clone(),
        x0: Expr::new(x, x0 - across),
        y0: Expr::new(y, y0 - up),
        x1: Expr::new(x, x1 - across),
        y1: Expr::new(y, y1 - up),
        joins: BTreeSet::new(),
        of: Vec::new(),
    }
}

/// A segment's width: its own, `width` (0 for none), or its layer's
/// least, rounded up to an even number of grid steps, so that it is centred
/// on its points (`wide`); exact as the Python's int is.
pub fn wide(tech: &tech::Tech, width: i64, layer: &str) -> Result<i128, tech::Error> {
    let wide = i128::from(if width != 0 {
        width
    } else {
        tech.width(layer)?
    });
    let step = 2 * i128::from(tech.grid());
    Ok(-floor_div_wide(-wide, step) * step)
}

/// More than any distance between two coordinates of a lowering's solve:
/// the extent of what it draws on, twice round, and 0.1 mm (`big`), exact
/// as the Python's int is: an extent of 64-bit edges passes 64 bits.
pub fn big(shapes: &[Shape]) -> i128 {
    match Rect::bounding(shapes.iter().map(|s| s.rect)) {
        None => 100_000,
        Some(r) => {
            let span = |low: i64, high: i64| i128::from(high) - i128::from(low);
            2 * (span(r.x0, r.x1) + span(r.y0, r.y1)) + 100_000
        }
    }
}

/// A footprint's narrowest extent that the solve doesn't move: a wire's
/// width, a pad's size; 0 where it has none (`static_width`).
pub fn static_width(f: &Footprint) -> i128 {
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

/// `nm` in um, as the refusals say a length (`um`, `f"{nm / 1000:g}"`),
/// exact as Python's division of ints, past 64 bits too.
pub fn um(nm: i128) -> String {
    python_format::format_g(exact::true_divide_wide(nm, 1000))
}

#[cfg(test)]
#[path = "placing_tests.rs"]
mod tests;
