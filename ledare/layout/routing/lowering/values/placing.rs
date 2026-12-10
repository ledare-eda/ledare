// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the lowering's solve places: shapes as edges that are variables of
//! the solve plus offsets (`Expr`, `Footprint`), a wire's width, and the
//! extent of a lowering's solve. A shape is the lowering's own
//! (`shapes::Shape`), which keeps its source and compares without it.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use exact::{Ordered, floor_div_wide};
use geometry::Rect;
use shapes::Shape;

/// `after - before >= distance`, in nm, with its reason and the routing
/// objects that it names, as the lowering's modules compute it before a
/// Constraints takes it: its distance exact, in 128 bits, as one 64-bit
/// edge less another passes 64 bits. The Constraints refuse it where they
/// would hold it past their 64 bits (`Constraints::add`), as the request's
/// failure.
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

/// A rectangle about a via's point, its edges exact, in 128 bits: a region
/// that the via's cuts fill (widths' `arrays`, via_rows'
/// `two_cuts`), or a square that a cut stands within (cuts' `matched_vias`,
/// via_rows' `within_two`), whose margins, of 64 bits each, may take it past
/// 64 bits, so it stays wide until the rules take it, which refuse it
/// past them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub x0: i128,
    pub y0: i128,
    pub x1: i128,
    pub y1: i128,
}

impl Region {
    /// A rectangle `w` by `h` about the origin, from `(-(w // 2), -(h // 2))`
    /// to `(w - w // 2, h - h // 2)`, `//` rounding down (`floor_div_wide`).
    /// This ideal bound is not snapped; drawing callers account for that
    /// displacement before adding an inset or enclosure.
    pub fn about(w: i128, h: i128) -> Region {
        Region {
            x0: -floor_div_wide(w, 2),
            y0: -floor_div_wide(h, 2),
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

    /// The region grown by `by` on every side, as `geometry::Rect::grown`
    /// grows a rectangle; panics where it is then empty, in the words in
    /// which `geometry::Rect::checked` refuses an empty rectangle.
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

    /// Its edges in um, as `geometry::Rect`'s text writes a rectangle's,
    /// past 64 bits too: where a refusal says a region past them, and where
    /// a region is empty.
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

    /// The rectangle as the rules take it, None where an edge passes 64
    /// bits.
    pub fn rect(&self) -> Option<Rect> {
        Some(Rect::new(
            self.x0.try_into().ok()?,
            self.y0.try_into().ok()?,
            self.x1.try_into().ok()?,
            self.y1.try_into().ok()?,
        ))
    }
}

/// The coordinates that a solve gives, by variable, exact as the
/// Constraints give them (`Constraints::settle`).
pub type Coordinates = HashMap<String, i128>;

/// A variable of the solve plus an offset (`Expr`). The offset is exact, in
/// 128 bits: a shape's edge less its row's or frame's offset may pass 64
/// bits; a value derived from it narrows to 64 only where a 64-bit type
/// takes it, which refuses one past them as the request's failure
/// (proposals/done/lowering_in_rust.md, "Exactness").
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
    /// variable.
    pub fn value(&self, coordinates: &Coordinates) -> i128 {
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
    /// Whether this footprint is a copper group's cover, whose `owner` is its
    /// own `$copper:<group>:<index>` identity (distinct from any via's pads or
    /// node's shapes) and whose declared node owner is held in `of`
    /// (`is_cover`).
    pub fn is_cover(&self) -> bool {
        self.owner.starts_with("$copper:")
    }

    /// The routing object that owns this footprint for orders, sides, extents,
    /// keep-off and drawing (`object`): a cover's declared node owner (`of[0]`),
    /// else `owner`.
    pub fn object(&self) -> &str {
        if self.is_cover() {
            self.of.first().map_or(self.owner.as_str(), String::as_str)
        } else {
            self.owner.as_str()
        }
    }

    /// The shape that it is at `coordinates`: refused, in its own words, at
    /// its first edge, of its left, bottom, right and top, past the 64 bits
    /// in which a shape holds its rectangle, as no message holds it and
    /// neither GDSII nor the decks take it; panics where its rectangle is
    /// empty, in the words in which `geometry::Rect::checked` refuses it.
    pub fn shape(&self, coordinates: &Coordinates) -> Result<Shape, String> {
        let edges = [&self.x0, &self.y0, &self.x1, &self.y1].map(|e| e.value(coordinates));
        let mut held = [0i64; 4];
        for ((side, edge), to) in ["left", "bottom", "right", "top"]
            .into_iter()
            .zip(edges)
            .zip(&mut held)
        {
            *to = i64::try_from(edge).map_err(|_| {
                format!(
                    "{} ({}) of {}: its {side} edge at {edge} nm, past the 64 bits in which a \
                     shape holds its rectangle",
                    self.layer, self.net, self.owner
                )
            })?;
        }
        let [x0, y0, x1, y1] = held;
        let rect = Rect::checked(x0, y0, x1, y1).unwrap_or_else(|e| panic!("{e}"));
        // Of no known source, as a footprint holds none.
        Ok(Shape::new(&self.layer, rect, &self.net))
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
/// where `pinned` (the proofs' pinned variables, `Constraints::pinned`)
/// doesn't hold the row, and with its frame across the frames where it
/// doesn't hold the frame (`moving`); its top with another row where
/// `shape_tops` gives one, the row whose offset `Rows.edges` stands its
/// top by, a guard ring's piece's the next row's of the ring, which the
/// piece reaches wherever the rows stand, as the placement draws it again
/// (decisions/routing.md, "A pad's side is stated by `side`, ...").
pub fn moving(
    pinned: &BTreeMap<String, i64>,
    owner: &str,
    shape: &Shape,
    shape_rows: &Ordered<Shape, String>,
    shape_tops: &Ordered<Shape, String>,
    rows_at: &Ordered<String, i64>,
    shape_frames: &Ordered<Shape, String>,
) -> Footprint {
    fn free<'a>(
        of: &'a Ordered<Shape, String>,
        shape: &Shape,
        pinned: &BTreeMap<String, i64>,
    ) -> Option<&'a String> {
        of.get(shape).filter(|v| !pinned.contains_key(*v))
    }
    let row = free(shape_rows, shape, pinned);
    // A top by a pinned row stands where it is, as a pinned row's shape.
    let top = if shape_tops.get(shape).is_some() {
        free(shape_tops, shape, pinned)
    } else {
        row
    };
    let frame = free(shape_frames, shape, pinned);
    if row.is_none() && top.is_none() && frame.is_none() {
        return fixed(owner, shape);
    }
    let r = shape.rect;
    // `rows_at` holds every row's and frame's offset
    // (`row_places::anchored`); a missing one is a bug.
    let offset = |variable: Option<&String>| {
        variable.map_or(0, |v| i128::from(*rows_at.get(v).expect("an offset")))
    };
    let (up, high, across) = (offset(row), offset(top), offset(frame));
    let [x0, y0, x1, y1] = [r.x0, r.y0, r.x1, r.y1].map(i128::from);
    let [x, y, y_top] = [frame, row, top].map(|v| v.map_or("$zero", String::as_str));
    Footprint {
        owner: owner.into(),
        layer: shape.layer.clone(),
        net: shape.net.clone(),
        x0: Expr::new(x, x0 - across),
        y0: Expr::new(y, y0 - up),
        x1: Expr::new(x, x1 - across),
        y1: Expr::new(y_top, y1 - high),
        joins: BTreeSet::new(),
        of: Vec::new(),
    }
}

/// A segment's width: its own, `width` (0 for none), or its layer's
/// least, rounded up to an even number of grid steps, so that it is centred
/// on its points (`wide`); exact, in 128 bits, as a width of 64 bits
/// rounded up may pass them.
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
/// the extent of what it draws on, twice round, and 0.1 mm (`big`), exact,
/// in 128 bits: an extent of 64-bit edges passes 64 bits.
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

/// The width at which an order reads each of the routing's shapes for its
/// wide metal's space (`PieceWidths::width`): its static width
/// ([`static_width`]), or, on a layer whose decks hold a stub of wide
/// metal to the wide metal's space whole (`Layer.wide_stubs`, gf180mcuD's
/// MT.2b), the widest static width of the routing's piece of metal that it
/// is of there, as the graph joins it: a segment's metal with the nodes'
/// at its ends on the segment's layer, and so on. Read before the solve,
/// as the orders are made: where a shape merges with another of its net
/// only as the two happen to stand, or with a shape drawn before the
/// routing, the proof reads the metal as drawn (`proofs::declared`), and
/// refuses what the orders didn't keep. Where the decks hold a stub within
/// a halo of the space (sky130A's m3.3c and its siblings), only a stub's
/// metal near the wide shape is held, which an order of whole footprints,
/// each one rectangle, doesn't tell, so a shape keeps its own width and the
/// proof measures the halo as drawn; where they space the opened wide region
/// alone, a stub
/// keeps the layer's space.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PieceWidths {
    by_layer: BTreeMap<String, BTreeMap<String, i128>>,
}

impl PieceWidths {
    /// The pieces of `footprints`, the routing's, by their owners on each
    /// layer whose decks hold a stub whole (`Layer.wide_stubs`), joined by
    /// `joins`, each a segment, the nodes at its ends and its layer, by
    /// their names, or a via, itself and the point that it stands at
    /// (`Via.at`); each owner the widest static width of its piece.
    pub fn new<'a>(
        tech: &tech::Tech,
        joins: impl IntoIterator<Item = (&'a str, &'a str, &'a str, &'a str)>,
        footprints: impl IntoIterator<Item = &'a Footprint>,
    ) -> Result<PieceWidths, tech::Error> {
        let mut read: HashMap<&'a str, bool> = HashMap::new();
        let mut reads = |layer: &'a str| -> Result<bool, tech::Error> {
            if let Some(&known) = read.get(layer) {
                return Ok(known);
            }
            let known = tech.wide_stubs(layer)? == tech::WideStubs::Whole;
            read.insert(layer, known);
            Ok(known)
        };
        let mut index: HashMap<(&'a str, &'a str), usize> = HashMap::new();
        let mut keys: Vec<(&'a str, &'a str)> = Vec::new();
        let mut widest: Vec<i128> = Vec::new();
        let mut id = |key: (&'a str, &'a str),
                      keys: &mut Vec<(&'a str, &'a str)>,
                      widest: &mut Vec<i128>| {
            *index.entry(key).or_insert_with(|| {
                keys.push(key);
                widest.push(0);
                keys.len() - 1
            })
        };
        let mut joined: Vec<(usize, usize)> = Vec::new();
        for f in footprints {
            if f.layer.is_empty() || !reads(&f.layer)? {
                continue;
            }
            let k = id((&f.owner, &f.layer), &mut keys, &mut widest);
            widest[k] = widest[k].max(static_width(f));
        }
        for (segment, start, end, layer) in joins {
            if !reads(layer)? {
                continue;
            }
            let k = id((segment, layer), &mut keys, &mut widest);
            for node in [start, end] {
                joined.push((k, id((node, layer), &mut keys, &mut widest)));
            }
        }
        fn root(parent: &mut [usize], mut i: usize) -> usize {
            while parent[i] != i {
                parent[i] = parent[parent[i]];
                i = parent[i];
            }
            i
        }
        let mut parent: Vec<usize> = (0..keys.len()).collect();
        for (a, b) in joined {
            let (a, b) = (root(&mut parent, a), root(&mut parent, b));
            parent[a] = b;
        }
        let mut most: HashMap<usize, i128> = HashMap::new();
        for (k, &width) in widest.iter().enumerate() {
            let r = root(&mut parent, k);
            let w = most.entry(r).or_insert(0);
            *w = (*w).max(width);
        }
        let mut by_layer: BTreeMap<String, BTreeMap<String, i128>> = BTreeMap::new();
        for (k, (owner, layer)) in keys.iter().enumerate() {
            let w = most[&root(&mut parent, k)];
            by_layer
                .entry((*layer).to_string())
                .or_default()
                .insert((*owner).to_string(), w);
        }
        Ok(PieceWidths { by_layer })
    }

    /// The width at which an order reads `f` for its wide metal's space:
    /// its piece's widest, where its layer reads pieces, else its own.
    pub fn width(&self, f: &Footprint) -> i128 {
        let own = static_width(f);
        self.by_layer
            .get(f.layer.as_str())
            .and_then(|owners| owners.get(f.owner.as_str()))
            .map_or(own, |&piece| piece.max(own))
    }

    /// Merge `other`'s per-owner piece widths into `self`, keeping the widest
    /// width per `(layer, owner)`.
    pub fn merge(&mut self, other: &PieceWidths) {
        for (layer, owners) in &other.by_layer {
            let entry = self.by_layer.entry(layer.clone()).or_default();
            for (owner, &width) in owners {
                entry
                    .entry(owner.clone())
                    .and_modify(|w| *w = (*w).max(width))
                    .or_insert(width);
            }
        }
    }
}

/// The root of `square`, a distance's square in nm², to the nearest whole
/// nm, exactly, in integers, as no root of a whole square is a half
/// (proposals/done/lowering_in_rust.md, "Exactness"). For every root below
/// 2^25 nm it is the float root rounded; past it, where no layout reaches,
/// the float's can differ, and this is the exact one.
pub fn rounded_root(square: u128) -> u128 {
    let root = square.isqrt();
    root + u128::from(square - root * root > root)
}

/// Why the rules can't give the space that metal of a width keeps: the
/// width past the 64 bits in which they take it, the lowering's refusal in
/// its words (a `LayoutError`), or the rules' own error.
#[derive(Clone, Debug, PartialEq)]
pub enum Wider {
    Layout(String),
    Rules(tech::Error),
}

/// The space that `layer`'s metal `width` wide keeps
/// (`tech::Tech::wide_space`), `what` that metal: refused where the width
/// passes the 64 bits in which the rules take it, before they take it, a
/// value derived from the request that the lowering doesn't take.
pub fn wide_space(tech: &tech::Tech, layer: &str, width: i128, what: &str) -> Result<i64, Wider> {
    wide_space_of(tech, layer, width, || what.to_string())
}

/// [`wide_space`], with what the metal is said only where its refusal
/// says it (`what`): a proof asks the space of each shape of every pair
/// that it holds apart, and words for each would cost more than the
/// rules' answer.
pub fn wide_space_of(
    tech: &tech::Tech,
    layer: &str,
    width: i128,
    what: impl FnOnce() -> String,
) -> Result<i64, Wider> {
    let Ok(taken) = i64::try_from(width) else {
        return Err(Wider::Layout(format!(
            "{}: {width} nm wide, past the 64 bits in which the rules take a width",
            what()
        )));
    };
    tech.wide_space(layer, taken).map_err(Wider::Rules)
}

/// The narrower of `r`'s width and height, exact: a rectangle of 64-bit
/// edges may be wider than 64 bits.
pub fn narrowest(r: &Rect) -> i128 {
    let span = |low: i64, high: i64| i128::from(high) - i128::from(low);
    span(r.x0, r.x1).min(span(r.y0, r.y1))
}

/// How far apart two rectangles face each other along x or along y, under
/// a space: the gap, the strip between their facing edges within their
/// common extent across them, and that extent, exact (connectivity.py's
/// `Facing`), as two rectangles of 64-bit edges may share more than 64
/// bits across.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facing {
    pub gap: i64,
    pub strip: Rect,
    pub across: i128,
}

/// How far apart `a` and `b` face each other along x or along y, under
/// `space`, along x first; None where they don't so face: connectivity.py's
/// `facing_gap`, copied (proposals/done/lowering_in_rust.md, Decided 03),
/// as `geometry::Rect::facing_gap` narrows the common extent to 64 bits and
/// panics past them, where the lowering goes on, to refuse a value past
/// them as the request's failure only where a 64-bit type takes it. The
/// gap, under `space`, and the strip's edges, the rectangles', never pass
/// 64 bits.
pub fn facing_gap(a: &Rect, b: &Rect, space: i64) -> Option<Facing> {
    let wide = |v: i64| i128::from(v);
    let across_y = (a.y0.max(b.y0), a.y1.min(b.y1));
    let across_x = (a.x0.max(b.x0), a.x1.min(b.x1));
    if across_y.1 > across_y.0 {
        let (left, right) = if a.x0 <= b.x0 { (a, b) } else { (b, a) };
        let gap = wide(right.x0) - wide(left.x1);
        if 0 < gap && gap < wide(space) {
            return Some(Facing {
                gap: i64::try_from(gap).expect("a gap under a 64-bit space"),
                strip: Rect::new(left.x1, across_y.0, right.x0, across_y.1),
                across: wide(across_y.1) - wide(across_y.0),
            });
        }
    }
    if across_x.1 > across_x.0 {
        let (low, high) = if a.y0 <= b.y0 { (a, b) } else { (b, a) };
        let gap = wide(high.y0) - wide(low.y1);
        if 0 < gap && gap < wide(space) {
            return Some(Facing {
                gap: i64::try_from(gap).expect("a gap under a 64-bit space"),
                strip: Rect::new(across_x.0, low.y1, across_x.1, high.y0),
                across: wide(across_x.1) - wide(across_x.0),
            });
        }
    }
    None
}

/// `nm` in um, as the refusals say a length, Python's `f"{nm / 1000:g}"`:
/// the float nearest the exact quotient, past 64 bits too.
pub fn um(nm: i128) -> String {
    python_format::format_g(exact::true_divide_wide(nm, 1000))
}

#[cfg(test)]
#[path = "placing_tests.rs"]
mod tests;
