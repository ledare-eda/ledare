//! Each transistor's diffusion, for its model, as extraction.py's
//! `_diffusions` figures it (its docstring says why each figure; and
//! decisions/verification.md, "A transistor's nrs and nrd are ..." and
//! "Each finger's sa and sb are ..."): its drain's and its source's squares
//! (nrd, nrs), Ledare's estimate of the spreading beside the wide-contact
//! reading (`strips`, `stretch`), and how far its active area runs from its
//! gate on each side (sa, sb), of the flat layout's diffusion, taps, poly
//! and contact cuts.
//!
//! gdstk's booleans are the regions' (regions.rs), exact on these shapes,
//! every one rectilinear on whole nm; each figure is Python's floating
//! point, its ints exact and their quotients true division, in its order of
//! operations. Where Python scanned every region, channel or cut for each
//! transistor, the figures find those near it by a grid of their boxes,
//! the same ones in their order.

use std::collections::{BTreeSet, HashMap};

use pdk_rust_proto::ledare::Pdk;

use crate::regions::{Box4, Component, NotRectilinear, Region};

/// What a transistor's line of the netlist writes of its diffusion
/// (extraction.py's `_Diffusion`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Diffusion {
    pub nrd: f64,
    pub nrs: f64,
    pub sa_nm: i64,
    pub sb_nm: i64,
    /// Whether its nrd or its nrs, as written, differs from what the
    /// wide-contact reading alone gives.
    pub estimated: bool,
    /// The squares that the estimate adds to a terminal beyond that
    /// reading, the larger of its drain's and its source's; 0 where it
    /// isn't estimated.
    pub beyond: f64,
}

const NONE: Diffusion = Diffusion {
    nrd: 0.0,
    nrs: 0.0,
    sa_nm: 0,
    sb_nm: 0,
    estimated: false,
    beyond: 0.0,
};

/// Why the diffusions weren't figured, as Python raised it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// eda.py's ToolError's words.
    Tool(String),
    /// What Python raised: its class and its words.
    Raised(String, String),
}

impl From<NotRectilinear> for Failure {
    fn from(refused: NotRectilinear) -> Failure {
        Failure::Raised(
            "refused".to_string(),
            format!(
                "a shape of the flat layout of {} points with an edge along neither axis, which \
                 the diffusions don't read",
                refused.0.len()
            ),
        )
    }
}

/// The GDS layers that a transistor's diffusion is read from, by their
/// names: "diff", "tap", "poly" and "contact", the cut that contacts
/// diffusion (extraction.py's `_diffusion_layers`), the last layer of a
/// name.
///
/// # Errors
///
/// Python's StopIteration where no cut contacts diffusion.
pub fn diffusion_layers(pdk: &Pdk) -> Result<HashMap<&'static str, (i32, i32)>, Failure> {
    let cut = (pdk.layout.cuts.iter())
        .find(|c| c.below.iter().any(|b| b == "diff"))
        .map(|c| c.name.as_str())
        .ok_or_else(|| Failure::Raised("StopIteration".to_string(), String::new()))?;
    let mut found = HashMap::new();
    for layer in &pdk.layout.layers {
        for (key, name) in [
            ("diff", "diff"),
            ("tap", "tap"),
            ("poly", "poly"),
            ("contact", cut),
        ] {
            if layer.name == name {
                found.insert(key, (layer.gds.layer, layer.gds.datatype));
            }
        }
    }
    Ok(found)
}

/// Shapes by their layers' names, each its vertices in nm.
pub type Shapes = HashMap<&'static str, Vec<Vec<(i64, i64)>>>;

/// The shapes of the flat layout, a library of one cell, on `layers`, by
/// their names there, each its vertices but a last that repeats its first,
/// in nm (extraction.py's `_shapes`): a shape on a layer of two names is of
/// both.
///
/// # Errors
///
/// A library of another unit than 1 nm in µm, `gds` as its words name it,
/// as the flat copy refuses one (`flat::nanometre_units`): its integers
/// are read as nm.
pub fn shapes(
    library: &gds::Library,
    layers: &HashMap<&'static str, (i32, i32)>,
    gds: &str,
) -> Result<Shapes, Failure> {
    crate::flat::nanometre_units(library, gds)
        .map_err(|words| Failure::Raised("refused".to_string(), words))?;
    let mut found: Shapes = layers.keys().map(|&name| (name, Vec::new())).collect();
    let Some(top) = library.structures.first() else {
        return Ok(found);
    };
    for element in &top.elements {
        let (layer, datatype, points) = match &element.kind {
            gds::ElementKind::Boundary(b) => (b.layer, b.datatype, &b.points),
            gds::ElementKind::Box(b) => (b.layer, b.box_type, &b.points),
            _ => continue,
        };
        let mut open: Vec<(i64, i64)> = (points.iter())
            .map(|p| (i64::from(p.x), i64::from(p.y)))
            .collect();
        if open.len() > 1 && open.first() == open.last() {
            open.pop();
        }
        for (name, &gds) in layers {
            if gds == (i32::from(layer), i32::from(datatype)) {
                found
                    .get_mut(name)
                    .expect("a layer's shapes")
                    .push(open.clone());
            }
        }
    }
    Ok(found)
}

/// Boxes found by where they lie: a grid of cells `CELL` nm square, each
/// holding the boxes that meet it, by their indices.
struct Grid {
    cells: HashMap<(i64, i64), Vec<usize>>,
}

const CELL: i64 = 4096;

impl Grid {
    fn of(boxes: impl Iterator<Item = (usize, Box4)>) -> Grid {
        let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (k, b) in boxes {
            for cx in b.0.div_euclid(CELL)..=b.2.div_euclid(CELL) {
                for cy in b.1.div_euclid(CELL)..=b.3.div_euclid(CELL) {
                    cells.entry((cx, cy)).or_default().push(k);
                }
            }
        }
        Grid { cells }
    }

    /// The indices of the boxes in the cells that `query` meets, each once,
    /// in their order: those that may meet it.
    fn near(&self, query: Box4) -> BTreeSet<usize> {
        let mut found = BTreeSet::new();
        for cx in query.0.div_euclid(CELL)..=query.2.div_euclid(CELL) {
            for cy in query.1.div_euclid(CELL)..=query.3.div_euclid(CELL) {
                if let Some(held) = self.cells.get(&(cx, cy)) {
                    found.extend(held.iter().copied());
                }
            }
        }
        found
    }
}

/// The mean potential, times its length `g`, of a stretch of the width
/// that no cut covers, fed from each side that has some, `left` and
/// `right`, each its potential and its distance, through the piece's
/// depth (extraction.py's `_stretch`).
fn stretch(
    g: i64,
    left: Option<(f64, i64)>,
    right: Option<(f64, i64)>,
    depth: f64,
) -> Result<f64, Failure> {
    let (gf, g2, g3) = (
        g as f64,
        (i128::from(g) * i128::from(g)) as f64,
        (i128::from(g).pow(3)) as f64,
    );
    match (left, right) {
        (None, None) => Err(Failure::Raised(
            "ValueError".to_string(),
            "a stretch with no covered width on either side".to_string(),
        )),
        (Some((f, x)), None) | (None, Some((f, x))) => {
            let xg2 = (i128::from(x) * i128::from(g) * i128::from(g)) as f64;
            Ok(gf * f + xg2 / depth + g3 / (3.0 * depth))
        }
        (Some((f_left, x_left)), Some((f_right, x_right))) => {
            let xg = (i128::from(x_right) * i128::from(g)) as f64;
            let b = (f_right - f_left + xg / depth + g2 / (2.0 * depth))
                / ((i128::from(g) + i128::from(x_left) + i128::from(x_right)) as f64);
            Ok(gf * (f_left + x_left as f64 * b) + b * g2 / 2.0 - g3 / (6.0 * depth))
        }
    }
}

/// The squares, times the width W = b1 - b0 squared, of a piece of
/// diffusion contacted by `cuts`, each its distance from the gate's edge
/// and its span along the width, `depth` nm deep (extraction.py's
/// `_strips`, which says why each term).
fn strips(cuts: &[(f64, i64, i64)], b0: i64, b1: i64, depth: f64) -> Result<f64, Failure> {
    let edges: BTreeSet<i64> = [b0, b1]
        .into_iter()
        .chain(cuts.iter().flat_map(|&(_, s, e)| [s, e]))
        .collect();
    let edges: Vec<i64> = edges.into_iter().collect();
    let mut pieces: Vec<(i64, i64, Option<f64>)> = Vec::new();
    for pair in edges.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        let nearest = (cuts.iter())
            .filter(|&&(_, s, e)| s <= start && e >= end)
            .map(|&(d, _, _)| d)
            .reduce(|a, b| if b < a { b } else { a });
        pieces.push((start, end, nearest));
    }
    let covered: Vec<(i64, i64, f64)> = (pieces.iter())
        .filter_map(|&(s, e, d)| d.map(|d| (s, e, d)))
        .collect();
    // The potential of the covered width below `at`, or above it, each
    // strip past the width's ends at most `cap`, and the distance to it.
    let fed = |at: i64, below: bool, cap: f64| -> Result<Option<(f64, i64)>, Failure> {
        let spans: Vec<(i64, i64, f64)> = (covered.iter())
            .filter(|&&(s, e, _)| if below { e <= at } else { s >= at })
            .map(|&(s, e, d)| {
                if below {
                    (at - e, at - s, if s >= b0 { d } else { d.min(cap) })
                } else {
                    (s - at, e - at, if e <= b1 { d } else { d.min(cap) })
                }
            })
            .collect();
        let Some(x) = spans.iter().map(|&(near, _, _)| near).min() else {
            return Ok(None);
        };
        if depth == 0.0 {
            // Python's int divided by the depth's int 0, a piece that the
            // area's filter left none of (`one`'s depth): it raises.
            return Err(Failure::Raised(
                "ZeroDivisionError".to_string(),
                "division by zero".to_string(),
            ));
        }
        let weights: Vec<(f64, f64)> = (spans.iter())
            .map(|&(near, far, d)| {
                let w = (-((near - x) as f64) / depth).exp() - (-((far - x) as f64) / depth).exp();
                (w, d)
            })
            .collect();
        Ok(Some((
            crate::floating::python_sum(weights.iter().map(|&(w, d)| w * d))
                / crate::floating::python_sum(weights.iter().map(|&(w, _)| w)),
            x,
        )))
    };
    let mut total = 0.0;
    for &(start, end, d) in &pieces {
        if end <= b0 || start >= b1 {
            continue;
        }
        if let Some(d) = d {
            total += (end - start) as f64 * d;
            continue;
        }
        let left = fed(start, true, f64::INFINITY)?;
        let right = fed(end, false, f64::INFINITY)?;
        let left_fed = match right {
            Some((f, _)) => fed(start, true, f)?,
            None => left,
        };
        let right_fed = match left {
            Some((f, _)) => fed(end, false, f)?,
            None => right,
        };
        total += stretch(end - start, left_fed, right_fed, depth)?;
    }
    Ok(total)
}

/// The channels', regions' and active area's components and boxes, read
/// once, which each transistor's figures read.
struct Layout {
    channels: Vec<Component>,
    channel_boxes: Vec<Box4>,
    channel_grid: Grid,
    regions: Vec<Component>,
    region_grid: Grid,
    active: Region,
    reach: i64,
    /// Of each region, the contact cuts on it and the channels beside it.
    found: Vec<(Vec<Box4>, Vec<usize>)>,
    /// The pieces of diffusion and of active area that have holes, each
    /// found by where its rectangles lie, and whether each region has one
    /// (`Component::has_hole`).
    holed_diffusion: Holed,
    holed_active: Holed,
    region_holed: Vec<bool>,
}

/// Pieces with holes, found by where they lie.
struct Holed {
    pieces: Vec<Component>,
    grid: Grid,
}

impl Holed {
    fn of(pieces: Vec<Component>) -> Holed {
        let pieces: Vec<Component> = pieces.into_iter().filter(Component::has_hole).collect();
        let grid = Grid::of(
            (pieces.iter().enumerate()).flat_map(|(k, p)| p.rects.iter().map(move |&b| (k, b))),
        );
        Holed { pieces, grid }
    }

    /// Whether a piece with a hole holds `point`, a point within no
    /// piece's edges.
    fn hold(&self, point: (f64, f64)) -> bool {
        let at = (point.0.floor() as i64, point.1.floor() as i64);
        (self.grid.near((at.0, at.1, at.0 + 1, at.1 + 1)).into_iter())
            .any(|k| self.pieces[k].contains(point))
    }
}

impl Layout {
    fn of(shapes: &Shapes) -> Result<Layout, Failure> {
        let layer = |name: &str| -> Result<&Vec<Vec<(i64, i64)>>, Failure> {
            shapes
                .get(name)
                .ok_or_else(|| Failure::Raised("KeyError".to_string(), python_format::repr(name)))
        };
        let diff = layer("diff")?;
        let diffusion = Region::of_polygons(diff)?;
        let tap = shapes.get("tap").cloned().unwrap_or_default();
        let active = Region::of_polygons(&[diff.clone(), tap].concat())?;
        let poly = Region::of_polygons(layer("poly")?)?;
        let channels = diffusion.intersection(&poly).components();
        let regions = diffusion.difference(&poly).components();
        let cuts: Vec<Box4> = (layer("contact")?.iter())
            .map(|points| {
                (points.iter()).fold((i64::MAX, i64::MAX, i64::MIN, i64::MIN), |b, p| {
                    (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))
                })
            })
            .collect();
        let channel_boxes: Vec<Box4> = channels.iter().map(Component::bounding_box).collect();
        let active_pieces = active.components();
        let reach = (active_pieces.iter())
            .map(|c| {
                let b = c.bounding_box();
                (b.2 - b.0).max(b.3 - b.1)
            })
            .max()
            .unwrap_or(0);
        let holed_diffusion = Holed::of(diffusion.components());
        let holed_active = Holed::of(active_pieces);
        let region_holed: Vec<bool> = regions.iter().map(Component::has_hole).collect();
        let channel_grid = Grid::of(channel_boxes.iter().copied().enumerate());
        let region_grid = Grid::of(
            (regions.iter().enumerate()).flat_map(|(k, r)| r.rects.iter().map(move |&b| (k, b))),
        );
        // Each cut by its centre, doubled, so that a centre is whole.
        let cut_grid = Grid::of(
            cuts.iter()
                .map(|c| (c.0 + c.2, c.1 + c.3, c.0 + c.2, c.1 + c.3))
                .enumerate(),
        );
        let mut found = Vec::with_capacity(regions.len());
        for region in &regions {
            let (x0, y0, x1, y1) = region.bounding_box();
            let contacts: Vec<Box4> = (cut_grid.near((2 * x0, 2 * y0, 2 * x1, 2 * y1)).into_iter())
                .map(|k| cuts[k])
                .filter(|c| {
                    let (cx, cy) = ((c.0 + c.2) as f64 / 2.0, (c.1 + c.3) as f64 / 2.0);
                    x0 as f64 <= cx
                        && cx <= x1 as f64
                        && y0 as f64 <= cy
                        && cy <= y1 as f64
                        && region.contains((cx, cy))
                })
                .collect();
            let beside: Vec<usize> = (channel_grid
                .near((x0 - 1, y0 - 1, x1 + 1, y1 + 1))
                .into_iter())
            .filter(|&k| {
                let b = channel_boxes[k];
                region.meets((b.0 - 1, b.1 - 1, b.2 + 1, b.3 + 1))
            })
            .collect();
            found.push((contacts, beside));
        }
        Ok(Layout {
            channels,
            channel_boxes,
            channel_grid,
            regions,
            region_grid,
            active,
            reach,
            found,
            holed_diffusion,
            holed_active,
            region_holed,
        })
    }

    /// The regions that meet `strip` by some area, in their order.
    fn meeting(&self, strip: Box4) -> Vec<usize> {
        (self.region_grid.near(strip).into_iter())
            .filter(|&k| self.regions[k].meets(strip))
            .collect()
    }
}

/// Each transistor's diffusion for its model (`Diffusion`), by its name in
/// `points`, which gives a point of its channel, its lower left corner, as
/// extraction.py's `_diffusions` figures it of `shapes` (see the module's
/// documentation and the Python's docstring): a gate that bends or rings,
/// or has diffusion beside sides of both directions, none of these.
///
/// # Errors
///
/// eda.py's ToolError of a transistor in no channel; what Python raised of
/// a layer that `shapes` hasn't, a piece of no active area, or a depth of
/// 0 that it divides by; a shape with an edge along neither axis, which the
/// diffusions don't read; and a transistor whose figures read a polygon
/// with a hole through a later boolean, which may split its pieces along
/// the cut that links the hole in (`Component::has_hole`): its piece of
/// diffusion, its piece of active area, or a region beside it whose depth
/// they read.
pub fn diffusions(
    shapes: &Shapes,
    points: &[(String, i64, i64)],
) -> Result<Vec<(String, Diffusion)>, Failure> {
    let layout = Layout::of(shapes)?;
    let mut out: Vec<(String, Diffusion)> = Vec::with_capacity(points.len());
    for (name, x, y) in points {
        let point = (*x as f64 + 0.5, *y as f64 + 0.5);
        let index = (layout
            .channel_grid
            .near((*x, *y, *x + 1, *y + 1))
            .into_iter())
        .find(|&k| layout.channels[k].contains(point));
        let Some(index) = index else {
            return Err(Failure::Tool(format!(
                "transistor {name} at ({x}, {y}) is in no channel"
            )));
        };
        let holed = |what: &str| {
            Failure::Raised(
                "refused".to_string(),
                format!(
                    "transistor {name} at ({x}, {y}): {what} has a hole, which gdstk links into \
                     its outline by a cut of no width that may split what the diffusions read"
                ),
            )
        };
        // Its channel and the regions beside it are of its piece of
        // diffusion, which a cut may split, however it bends.
        if layout.holed_diffusion.hold(point) {
            return Err(holed("its piece of diffusion"));
        }
        out.push((name.clone(), one(&layout, index, point, &holed)?));
    }
    Ok(out)
}

/// The diffusion of the transistor of the channel `index`, `point` within
/// it; `holed` the refusal of what it reads that has a hole.
fn one(
    layout: &Layout,
    index: usize,
    point: (f64, f64),
    holed: &dyn Fn(&str) -> Failure,
) -> Result<Diffusion, Failure> {
    let (x0, y0, x1, y1) = layout.channel_boxes[index];
    let strips_of = [
        ("left", (x0 - 1, y0, x0, y1)),
        ("right", (x1, y0, x1 + 1, y1)),
        ("bottom", (x0, y0 - 1, x1, y0)),
        ("top", (x0, y1, x1, y1 + 1)),
    ];
    let beside: HashMap<&str, Vec<usize>> = (strips_of.iter())
        .map(|&(side, strip)| (side, layout.meeting(strip)))
        .collect();
    let upright = !beside["left"].is_empty() || !beside["right"].is_empty();
    let box_area = (i128::from(x1 - x0) * i128::from(y1 - y0)) as f64;
    if (upright && (!beside["bottom"].is_empty() || !beside["top"].is_empty()))
        || (layout.channels[index].area() as f64) < box_area - 1.0
    {
        // A gate that bends or rings has no one length and width.
        return Ok(NONE);
    }
    // Along the channel's length (a) and its width (b).
    let (a0, a1, b0, b1) = if upright {
        (x0, x1, y0, y1)
    } else {
        (y0, y1, x0, x1)
    };
    let (low, high) = if upright {
        ("left", "right")
    } else {
        ("bottom", "top")
    };
    let width = b1 - b0;
    let span = |b: Box4| -> Box4 {
        if upright {
            (b.0, b.2, b.1, b.3)
        } else {
            (b.1, b.3, b.0, b.2)
        }
    };
    let band = |start: i64, end: i64| -> Box4 {
        if upright {
            (start, b0, end, b1)
        } else {
            (b0, start, b1, end)
        }
    };
    let reach = layout.reach;
    // How far the pieces of diffusion on `side` run from the gate's edge,
    // within the channel's width.
    let depth = |side: &str| -> Result<i64, Failure> {
        if beside[side].iter().any(|&k| layout.region_holed[k]) {
            // gdstk's pieces of the region within the window, split along
            // a cut, may leave some of no area that the filter drops.
            return Err(holed("a region of diffusion beside it"));
        }
        let (near, far) = if side == low {
            (a0 - reach, a0)
        } else {
            (a1, a1 + reach)
        };
        let window = band(near, far);
        let clipped: Vec<Box4> = (beside[side].iter())
            .flat_map(|&k| layout.regions[k].rects.iter())
            .filter_map(|r| clip(*r, window))
            .collect();
        let ends: Vec<Box4> = (Region::of_rects(&clipped).components().iter())
            .filter(|p| p.area() > 1)
            .map(|p| span(p.bounding_box()))
            .collect();
        Ok(if side == low {
            a0 - ends.iter().map(|e| e.0).min().unwrap_or(a0)
        } else {
            ends.iter().map(|e| e.1).max().unwrap_or(a1) - a1
        })
    };
    // The side's squares, and what the wide-contact reading alone gives.
    let squares = |side: &str| -> Result<(f64, f64), Failure> {
        let contacts: Vec<Box4> = (beside[side].iter())
            .flat_map(|&k| layout.found[k].0.iter().map(|&c| span(c)))
            .collect();
        let gates: Vec<Box4> = (beside[side].iter())
            .flat_map(|&k| layout.found[k].1.iter())
            .filter(|&&g| g != index)
            .map(|&g| span(layout.channel_boxes[g]))
            .filter(|g| g.2 < b1 && g.3 > b0)
            .collect();
        let (mut spaced, gate): (Vec<(i64, Box4)>, Option<i64>) = if side == low {
            (
                contacts
                    .iter()
                    .filter(|c| c.1 <= a0)
                    .map(|&c| (a0 - c.1, c))
                    .collect(),
                gates.iter().filter(|g| g.1 <= a0).map(|g| a0 - g.1).min(),
            )
        } else {
            (
                contacts
                    .iter()
                    .filter(|c| c.0 >= a1)
                    .map(|&c| (c.0 - a1, c))
                    .collect(),
                gates.iter().filter(|g| g.0 >= a1).map(|g| g.0 - a1).min(),
            )
        };
        if let Some(gate) = gate {
            spaced.retain(|&(d, _)| d <= gate);
        }
        let half = gate.map_or(0.0, |gate| gate as f64 / 2.0 / width as f64);
        if spaced.is_empty() {
            return Ok((half, half));
        }
        // A gate is never at 0, as one at the channel's edge within its
        // width would be of its channel; the depth may be 0 (`strips`).
        let deep = match gate {
            Some(gate) => gate as f64 / 2.0,
            None => depth(side)? as f64,
        };
        let cuts: Vec<(f64, i64, i64)> =
            spaced.iter().map(|&(d, c)| (d as f64, c.2, c.3)).collect();
        let inside = (spaced.iter())
            .filter(|(_, c)| c.2 < b1 && c.3 > b0)
            .map(|&(d, _)| d)
            .min();
        let wide = inside.map_or(half, |d| d as f64 / width as f64);
        let squared = (i128::from(width) * i128::from(width)) as f64;
        Ok((strips(&cuts, b0, b1, deep)? / squared, wide))
    };
    // How far the active area as wide as the channel runs from its gate's
    // edge on its low side and on its high side.
    let lengths = || -> Result<(i64, i64), Failure> {
        // Of its piece of active area, which a cut may split.
        if layout.holed_active.hold(point) {
            return Err(holed("its piece of active area"));
        }
        let window = band(a0 - reach, a1 + reach);
        let pieces = Region::of_rects(&layout.active.clipped(window)).components();
        let middle = ((x0 + x1) as f64 / 2.0, (y0 + y1) as f64 / 2.0);
        let Some(piece) = pieces.iter().find(|p| p.contains(middle)) else {
            return Err(Failure::Raised("StopIteration".to_string(), String::new()));
        };
        let (mut start, mut end, ..) = span(piece.bounding_box());
        let held = Region::of_rects(&piece.rects);
        let missing = Region::of_rects(&[band(start, end)]).difference(&held);
        for gap in missing.components().iter().filter(|m| m.area() > 1) {
            let (g0, g1, ..) = span(gap.bounding_box());
            if g1 <= a0 {
                start = start.max(g1);
            } else if g0 >= a1 {
                end = end.min(g0);
            }
        }
        Ok((a0 - start, end - a1))
    };
    let (sa, sb) = lengths()?;
    let ((nrd, wide_nrd), (nrs, wide_nrs)) = (squares(high)?, squares(low)?);
    let written = |v: f64| python_format::format_general(v, 6);
    let estimated = written(nrd) != written(wide_nrd) || written(nrs) != written(wide_nrs);
    let beyond = if estimated {
        let (d, s) = (nrd - wide_nrd, nrs - wide_nrs);
        // Python's `max`: the first where neither is greater.
        if s > d { s } else { d }
    } else {
        0.0
    };
    Ok(Diffusion {
        nrd,
        nrs,
        sa_nm: sa,
        sb_nm: sb,
        estimated,
        beyond,
    })
}

/// `rect` clipped to `window`, none where they share no area.
fn clip(rect: Box4, window: Box4) -> Option<Box4> {
    let clipped = (
        rect.0.max(window.0),
        rect.1.max(window.1),
        rect.2.min(window.2),
        rect.3.min(window.3),
    );
    (clipped.0 < clipped.2 && clipped.1 < clipped.3).then_some(clipped)
}
