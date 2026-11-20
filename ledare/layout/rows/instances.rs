//! A row of cells (Stick's `cells`, declarations.proto's `Instances`): each
//! of the schematic's instances that it names placed as the cell that its
//! block's own layout drew, which the placement is given as data, by its
//! module (`PlaceRequest.cells`), and never draws again
//! (decisions/layout_library.md, "A placed block's cell is the one that its
//! own layout drew, ...").
//!
//! [`drawn`] places the row in its own coordinates: each cell mirrored left to
//! right where the row says, then turned counterclockwise where it says, in one
//! of the eight ways that a placement holds (cell.proto's convention mirrors
//! about the x axis and then turns, so that a cell mirrored left to right is
//! `mirror` with a turn of 180); the cells side by side from left to right,
//! their boxes' bottoms at y = 0, the first's left at x = 0, each as near the
//! cells before it as the rules between their shapes allow
//! (`spacing::clearance`, as `Layout.side_by_side` placed blocks) and each pair
//! of their shapes the largest space that any rule asks between their layers
//! ([`crate::seams`]), and on a cut layer whose PDK holds an array's cuts
//! further apart, where the cuts that would join across the seam could make an
//! array, further than its decks join two cuts into one cluster
//! ([`array_clearance`]), snapped to the grid; and the row's box's middle then
//! on the axis, x = 0, as a row of resistors' strips' is. A cell's box is its
//! shapes', its pins' and its placed cells', at every depth, as Python's
//! `Cell.bbox` gives it.
//!
//! Of each cell it gives its placement, its box, its pins, each on the
//! layout's net that the instance's connection of its port names and a
//! rail where it spans the cell from its left edge to its right in the
//! cell's own coordinates, and its shapes on the layers that it leaves open
//! ([`open_layers`]: those that `Layout.leave_open` names, and each cut
//! between two of them), each with the space that other shapes on its layer
//! keep from it. Its shapes' nets are the layout's that its
//! instance joins them to, or, of a net within the cell, the net's path,
//! "X1/n", "X1/X3/n" one level further down, read through the modules that
//! the request gives (`PlaceRequest.modules`). The cells' shapes, at every
//! depth, are what the stacking reads of the row ([`Drawn::drawing`]), and
//! no message carries them: they are the instances'.
//!
//! Not here yet (proposals/stick_hierarchy.md, step 2): a mirrored row's
//! halves about the axis, cells edge to edge where both abut there, a lone
//! cell with an axis of its own standing on the frame's, and a `meet`'s
//! place across. A row with an axis is refused.

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::{Library, cell};
use circuit_rust_proto::ledare::{Instance, Module, module};
use devices::passives::Drawing;
use devices::{Rect, Shape};
use geometry::Transform;
use pdk_rust_proto::ledare::Cut;
use python_format::repr;
use tech::{LeastRows, Tech};

use crate::declarations::{Instances, instances_repr, located};
use crate::stacking::reached;
use crate::{Error, Result, seams};

/// What the placement is given of the blocks that rows of cells place: the
/// layout's module's instances, by name; the cells that each block's own
/// layout drew, by the module that they lay out (`Library.top`), the first
/// given of each; the modules of which two different Libraries are given
/// (`differing`), which a row of cells that places one refuses, as a layout
/// holds one cell of a name, and no other; and the modules of the blocks,
/// and of those that they place, by name.
pub struct Children<'a> {
    pub instances: &'a BTreeMap<String, Instance>,
    pub cells: &'a BTreeMap<String, Library>,
    pub differing: &'a BTreeSet<String>,
    pub modules: &'a BTreeMap<String, Module>,
}

/// A placed cell's pin: its port, its metal where the row puts it on the
/// layout's net that the instance joins the port to, whether it is a rail,
/// spanning the cell from its left edge to its right in the cell's own
/// coordinates, and whether that rail runs bottom to top where the row puts
/// it, after a quarter turn (`upright`), whatever its metal's shape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    pub port: String,
    pub shape: Shape,
    pub rail: bool,
    pub upright: bool,
}

/// A placed cell's shape on a layer that it leaves open, where the row puts
/// it, on the layout's net, and the space that other shapes on its layer
/// keep from it (`spacing::obstacles_of`): its layer's drawn space, a wide
/// metal's at its width, or a MIM capacitor's bottom plate's; a wide
/// metal's where it is of a piece of wide metal ([`wide_metal`]), as a stub
/// of a wide plate is, or of one exactly as wide as sky130A's rule; and a
/// bottom plate's on the bottom plate's metal of a cell that draws a top
/// plate, a strip beside the plate's too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Open {
    pub shape: Shape,
    pub space: i64,
}

/// A cell of a row of cells as placed: its instance, its cell (its
/// module's name), its placement, its box, its pins in its cell's order,
/// its shapes on the layers that it leaves open, at every depth, in the
/// order of its cell's shapes and placements, and those layers, cuts
/// between two of them among them ([`open_layers`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    pub instance: String,
    pub cell: String,
    pub transform: Transform,
    pub bbox: Rect,
    pub pins: Vec<Pin>,
    pub open: Vec<Open>,
    pub opened: BTreeSet<String>,
}

impl Placed {
    /// Moved by (dx, dy), everything of it.
    fn moved(&self, dx: i64, dy: i64) -> Placed {
        Placed {
            transform: self.transform.moved(dx, dy),
            bbox: self.bbox.moved(dx, dy),
            pins: self
                .pins
                .iter()
                .map(|p| Pin {
                    shape: moved(&p.shape, dx, dy),
                    ..p.clone()
                })
                .collect(),
            open: self
                .open
                .iter()
                .map(|o| Open {
                    shape: moved(&o.shape, dx, dy),
                    space: o.space,
                })
                .collect(),
            ..self.clone()
        }
    }
}

/// A row of cells as placed: its cells, left to right, every shape of
/// theirs, at every depth, on the layout's nets as [`Placed::open`]'s are,
/// and the spaces that its bound keeps from other shapes, by metal
/// ([`bound_spaces`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    pub cells: Vec<Placed>,
    pub shapes: Vec<Shape>,
    pub bound_spaces: Vec<(String, i64)>,
}

impl Drawn {
    /// Moved by (dx, dy), everything of it.
    pub fn moved(&self, dx: i64, dy: i64) -> Drawn {
        Drawn {
            cells: self.cells.iter().map(|c| c.moved(dx, dy)).collect(),
            shapes: self.shapes.iter().map(|s| moved(s, dx, dy)).collect(),
            bound_spaces: self.bound_spaces.clone(),
        }
    }

    /// The box of its cells' boxes.
    pub fn bbox(&self) -> Result<Rect> {
        Ok(devices::bounding(self.cells.iter().map(|c| c.bbox))?)
    }

    /// The row as the stacking reads a passive row's drawing: its cells'
    /// shapes, every one, by which it stands among the rows by the rules
    /// between its shapes and theirs, with no clearance of its own and no
    /// terminals, which its pins are instead.
    pub fn drawing(&self) -> Drawing {
        Drawing {
            shapes: self.shapes.clone(),
            terminals: Vec::new(),
            turnable: false,
            clearance: 0,
        }
    }
}

fn moved(shape: &Shape, dx: i64, dy: i64) -> Shape {
    Shape::new(&shape.layer, shape.rect.moved(dx, dy), &shape.net)
}

fn spacing_shapes(shapes: &[Shape]) -> Vec<spacing::Shape<'_>> {
    shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect()
}

/// The layers that a cell leaves open, of those that it states, `stated`
/// (`Layout.leave_open`): those, and each cut of the PDK that joins only
/// layers among them; the one set by which a row of cells' bound stands for
/// what its cells fill ([`bound_layers`]) and its cells' shapes on what they
/// leave open are objects, a cut's among them.
pub fn open_layers(tech: &Tech, stated: &BTreeSet<String>) -> BTreeSet<String> {
    let mut found = stated.clone();
    for cut in &tech.pdk().layout.cuts {
        let mut joined = cut.below.iter().chain(std::iter::once(&cut.above));
        if joined.all(|layer| stated.contains(layer)) {
            found.insert(cut.name.clone());
        }
    }
    found
}

/// How much further `right` must move right, from where it stands, for its
/// cuts to stand clear of `left`'s on each cut layer whose PDK holds the
/// cuts of an array further apart than others (`Cut::array_space_nm`,
/// GF180MCU's V*.2b), where the two sides' cuts would join across the seam,
/// as they stand, into a cluster that the PDK reads as an array
/// ([`joins_into_an_array`]): further apart than the reach at which its
/// decks join two cuts into one cluster (`array_reach_nm`), corner to corner
/// too, by a grid step, so that no cut of one cell joins a cluster of
/// another's; at least the array's space where the descriptor gives no
/// reach. Holding the array's space alone across the seam isn't enough: a
/// cluster of cuts at the ordinary space within the reach of another cell's
/// array joins it, and its cuts are then held to the array's space. Where
/// the cuts that would join are too few, or span too little either way, to
/// make an array, the ordinary space holds, which `spacing::clearance` keeps.
/// 0 where no cut asks for more; refused past [`crate::stacking::REACH`].
pub fn array_clearance(tech: &Tech, left: &[Shape], right: &[Shape]) -> Result<i64> {
    let w = i128::from;
    let mut need: i128 = 0;
    for cut in &tech.pdk().layout.cuts {
        if cut.array_space_nm <= 0 {
            continue;
        }
        let keep = w(if cut.array_reach_nm > 0 {
            cut.array_reach_nm + tech.grid()
        } else {
            cut.array_space_nm
        });
        let on = |shapes: &[Shape]| -> Vec<Rect> {
            shapes
                .iter()
                .filter(|s| s.layer == cut.name)
                .map(|s| s.rect)
                .collect()
        };
        let (before, after) = (on(left), on(right));
        if !joins_into_an_array(cut, &before, &after) {
            continue;
        }
        for a in &before {
            for b in &after {
                if w(b.y0) < w(a.y1) + keep && w(a.y0) < w(b.y1) + keep {
                    need = need.max(w(a.x1) + keep - w(b.x0));
                }
            }
        }
    }
    reached(need, "a cell clear of the cuts before it")
}

/// Of `shapes`, each one's wide space, 0 where it is of no wide metal, the
/// space that its object keeps on its layer where its cell leaves the layer
/// open ([`Open`]): on a layer with a
/// wide-metal rule (`Layer.wide_width_nm`), a piece of the shapes, those
/// that touch or overlap one another, corner to corner too, is wide metal
/// where its box spans [`wide_from`] or more both ways, and each of its
/// shapes keeps other metal on its layer the rule's `wide_space_nm`. The
/// box of a piece spans at least as much as any part of the merged metal
/// that the decks measure, so that a piece that holds a wide part is wide,
/// a stub of it too, as gf180mcuD's MT.2b holds a wide plate wide where a
/// short stub leaves it (drc/gf180mcuD/sections/metal.drc), though
/// `spacing::obstacles_of` sizes each rectangle by its own width; and a
/// piece that holds none, an L of narrow wires, is taken for wide metal
/// too where its box spans so much: more than the decks ask, never less.
fn wide_metal(tech: &Tech, shapes: &[Shape]) -> Result<Vec<i64>> {
    let mut spaces = vec![0; shapes.len()];
    let mut by_layer: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, s) in shapes.iter().enumerate() {
        by_layer.entry(s.layer.as_str()).or_default().push(i);
    }
    for (layer, at) in by_layer {
        let Some(least) = wide_from(tech, layer)? else {
            continue;
        };
        let space = tech.layer(layer)?.wide_space_nm;
        let rects: Vec<Rect> = at.iter().map(|&i| shapes[i].rect).collect();
        let piece = pieces(&rects);
        let mut boxes: BTreeMap<usize, Rect> = BTreeMap::new();
        for (k, rect) in rects.iter().enumerate() {
            let found = boxes.entry(piece[k]).or_insert(*rect);
            *found = Rect::bounding([*found, *rect]).expect("two rectangles' box");
        }
        let w = i128::from;
        for (k, &i) in at.iter().enumerate() {
            let b = boxes[&piece[k]];
            if w(b.x1) - w(b.x0) >= w(least) && w(b.y1) - w(b.y0) >= w(least) {
                spaces[i] = space;
            }
        }
    }
    Ok(spaces)
}

/// The least width, both ways, at which a row of cells takes `layer`'s
/// metal for wide ([`wide_metal`]): a grid step under the descriptor's
/// `wide_width_nm`, the least on the grid past the rule's "wider than", as
/// Magic's deck holds sky130A's metal of exactly 3.000 um wide
/// (drc/sky130A/sections/magic_metal.drc), and gf180mcuD's of exactly
/// 10 um, which its decks hold narrow, so too: more than they ask, never
/// less. None for a layer that isn't metal or has no wide-metal rule.
fn wide_from(tech: &Tech, layer: &str) -> Result<Option<i64>> {
    if !tech.is_metal(layer) {
        return Ok(None);
    }
    let width = tech.layer(layer)?.wide_width_nm;
    Ok((width > 0).then_some(width - tech.grid()))
}

/// Of `rects`, each one's piece, by the index of one rectangle of it: the
/// rectangles that touch or overlap, at an edge or a corner, join, as do
/// those that join one of a piece.
fn pieces(rects: &[Rect]) -> Vec<usize> {
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut parent: Vec<usize> = (0..rects.len()).collect();
    let mut order: Vec<usize> = (0..rects.len()).collect();
    order.sort_by_key(|&i| rects[i].x0);
    for (k, &i) in order.iter().enumerate() {
        for &j in &order[k + 1..] {
            if rects[j].x0 > rects[i].x1 {
                break;
            }
            if rects[j].y0 <= rects[i].y1 && rects[i].y0 <= rects[j].y1 {
                let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                parent[a] = b;
            }
        }
    }
    (0..rects.len()).map(|i| root(&mut parent, i)).collect()
}

/// How far `right` must move right from where it stands, `from`, the move that
/// `spacing::clearance` asks, or more, for its cuts to stand clear of `left`'s
/// arrays on every cut layer ([`array_clearance`]) at the place that it moves
/// to: each move widens the clusters that it doesn't part, which can make one
/// an array on another layer, as a 15 nm move that a via3 cluster asks for
/// widens a via2 cluster of 16 cuts from 1.81 um across to 1.825, whose cuts
/// across the seam still face 375 nm apart; so every cut layer is checked again
/// at each place, until none asks for more. It ends: a move that a layer asks
/// for stands every cut of `right` on it that faces one of `left`'s past the
/// reach, which further moves right only widen, so that the layer asks for
/// nothing again, and each move but the last settles one layer at least.
/// Refused past [`crate::stacking::REACH`].
fn clear_of_arrays(tech: &Tech, left: &[Shape], right: &[Shape], from: i64) -> Result<i64> {
    let ruled = tech
        .pdk()
        .layout
        .cuts
        .iter()
        .filter(|c| c.array_space_nm > 0)
        .count();
    let mut dx = from;
    for _ in 0..=ruled {
        let there: Vec<Shape> = right.iter().map(|s| moved(s, dx, 0)).collect();
        let further = array_clearance(tech, left, &there)?;
        if further == 0 {
            return Ok(dx);
        }
        dx = tech.snap_up(reached(
            i128::from(dx) + i128::from(further),
            "a cell clear of the cuts before it",
        )?)?;
    }
    unreachable!("each move settles a cut layer for good, and {ruled} have an array rule")
}

/// Whether cuts of `cut`'s layer, `left`'s and `right`'s as they stand, join
/// across the seam into a cluster that the PDK reads as an array, as its
/// decks read cuts (pdk.proto's `Cut`; drc/gf180mcuD/sections/cuts.drc):
/// two cuts join where they stand at most the reach apart along x and along
/// y, which joins diagonal neighbours that the decks join only where other
/// cuts fill between them too, so that it errs towards an array; and a
/// cluster that holds a cut of each side is an array where it holds
/// `array_cuts` squared cuts or more and spans `array_extent_nm` or more
/// both ways, where the descriptor gives it. A cluster of each side alone is
/// that cell's own, held by its own checks. It counts and spans a cluster
/// as it stands, without the decks' closing, which holds a cluster with
/// parts narrower than `array_narrow_nm` an array only in its cores
/// (cuts.drc's `cores`): a one-cut-wide L of 16 cuts across the seam, which
/// has no core, is taken for an array and kept the reach, more than either
/// deck asks, which is safe, where reading the closing again here could
/// fall short of the decks wherever it read them otherwise. Without a reach
/// in the descriptor, any two cuts nearer than the arrays' space join and
/// are taken for an array; a cut without the arrays' space
/// (`array_space_nm`, as every one of sky130A's) is never read here.
fn joins_into_an_array(cut: &Cut, left: &[Rect], right: &[Rect]) -> bool {
    let w = i128::from;
    let near = |a: &Rect, b: &Rect, by: i128| {
        let gap_x = (w(b.x0) - w(a.x1)).max(w(a.x0) - w(b.x1));
        let gap_y = (w(b.y0) - w(a.y1)).max(w(a.y0) - w(b.y1));
        gap_x <= by && gap_y <= by
    };
    if cut.array_reach_nm <= 0 {
        let space = w(cut.array_space_nm) - 1;
        return left.iter().any(|a| right.iter().any(|b| near(a, b, space)));
    }
    let reach = w(cut.array_reach_nm);
    let cuts: Vec<(&Rect, bool)> = left
        .iter()
        .map(|r| (r, false))
        .chain(right.iter().map(|r| (r, true)))
        .collect();
    let mut seen = vec![false; cuts.len()];
    for first in 0..cuts.len() {
        if seen[first] {
            continue;
        }
        // The cluster of `first`, by every cut that joins one of it.
        seen[first] = true;
        let mut cluster = vec![first];
        let mut next = 0;
        while next < cluster.len() {
            let at = cuts[cluster[next]].0;
            next += 1;
            for other in 0..cuts.len() {
                if !seen[other] && near(at, cuts[other].0, reach) {
                    seen[other] = true;
                    cluster.push(other);
                }
            }
        }
        let sides = (
            cluster.iter().any(|&k| !cuts[k].1),
            cluster.iter().any(|&k| cuts[k].1),
        );
        if sides != (true, true) {
            continue;
        }
        let count = i128::try_from(cluster.len()).unwrap_or(i128::MAX);
        let least = w(i64::from(cut.array_cuts));
        let Some(bbox) = Rect::bounding(cluster.iter().map(|&k| *cuts[k].0)) else {
            continue;
        };
        let extent = w(cut.array_extent_nm);
        let wide = |low: i64, high: i64| w(high) - w(low) >= extent;
        if count >= least * least && wide(bbox.x0, bbox.x1) && wide(bbox.y0, bbox.y1) {
            return true;
        }
    }
    false
}

/// The placement that mirrors a cell left to right where `mirrored`, then
/// turns it counterclockwise by `turn` degrees, at the origin: of
/// cell.proto's, which mirrors about the x axis and then turns, a mirror
/// left to right is the mirror with a turn of 180 more.
pub fn oriented(mirrored: bool, turn: i64) -> Transform {
    let turn = if mirrored { turn + 180 } else { turn };
    Transform {
        x: 0,
        y: 0,
        rotation: i32::try_from(turn.rem_euclid(360)).expect("a turn within 360"),
        mirror: mirrored,
    }
}

/// A cell of the row in its own coordinates, its module's name, its shapes
/// at every depth on the layout's nets, its pins with their ports, its box
/// and the layers that it leaves open, as it states them.
struct Own {
    cell: String,
    shapes: Vec<Shape>,
    pins: Vec<(String, Shape)>,
    bbox: Rect,
    opened: BTreeSet<String>,
}

/// A rectangle of a cell's message, or what is wrong with it: unset or
/// empty.
fn rect_of(
    found: &buffa::MessageField<
        cell_rust_proto::ledare::Rect,
        buffa::Inline<cell_rust_proto::ledare::Rect>,
    >,
    what: &str,
) -> std::result::Result<Rect, String> {
    let r = found.as_option().cloned().unwrap_or_default();
    Rect::checked(r.x0, r.y0, r.x1, r.y1).map_err(|empty| format!("{what}: {empty}"))
}

/// A placement's turn as a cell's message holds it, or what is wrong with
/// it: none of the four.
fn turn_of(rotation: i32, what: &str) -> std::result::Result<i32, String> {
    if [0, 90, 180, 270].contains(&rotation) {
        return Ok(rotation);
    }
    Err(format!(
        "{what} is turned by {rotation} degrees, not 0, 90, 180 or 270"
    ))
}

/// What [`flat`] reads beside a cell: the cells, the modules, and the
/// cells that place the one that it reads, in turn, which it may not
/// place again.
struct Flattening<'a> {
    library: &'a Library,
    modules: &'a BTreeMap<String, Module>,
    path: Vec<String>,
    shapes: Vec<Shape>,
    rects: Vec<Rect>,
}

/// The shapes of cell `name` of the library and of the cells that it
/// places, at every depth, where `place` puts each, each on the net that
/// `net` names its own by; and the rectangles of its box, its shapes' and
/// its pins'; or what is wrong with them.
fn flat(
    found: &mut Flattening<'_>,
    name: &str,
    place: &dyn Fn(&Rect) -> Rect,
    net: &dyn Fn(&str) -> String,
) -> std::result::Result<(), String> {
    let library = found.library;
    let Some(cell) = library.cells.iter().find(|c| c.name == name) else {
        return Err(format!(
            "its cells, of {}, hold none named {}",
            library.top,
            repr(name)
        ));
    };
    let geometry = match &cell.body {
        Some(cell::Body::Geometry(geometry)) => geometry,
        Some(cell::Body::ExternalGds(_)) => {
            return Err(format!(
                "its cell {name} is drawn elsewhere, a GDS, whose shapes the rows' placement \
                 doesn't read"
            ));
        }
        None => return Err(format!("its cell {name} has no body")),
    };
    if found.path.iter().any(|c| c == name) {
        return Err(format!(
            "its cell {name} places itself, through {}",
            found.path.join(", ")
        ));
    }
    found.path.push(name.to_string());
    for (k, s) in geometry.shapes.iter().enumerate() {
        let rect = place(&rect_of(&s.rect, &format!("{name}'s shapes[{k}]"))?);
        let on = if s.net.is_empty() {
            String::new()
        } else {
            net(&s.net)
        };
        found.shapes.push(Shape::new(&s.layer, rect, &on));
        found.rects.push(rect);
    }
    for (k, p) in geometry.pins.iter().enumerate() {
        found
            .rects
            .push(place(&rect_of(&p.rect, &format!("{name}'s pins[{k}]"))?));
    }
    if !geometry.placements.is_empty() {
        let Some(module) = found.modules.get(name) else {
            return Err(format!(
                "its cell {name} places cells, but the request gives no module {name}, whose \
                 instances' connections their nets are read through"
            ));
        };
        let instances: BTreeMap<&str, &Instance> = match &module.body {
            Some(module::Body::Netlist(netlist)) => netlist
                .instances
                .iter()
                .map(|i| (i.name.as_str(), i))
                .collect(),
            _ => BTreeMap::new(),
        };
        for p in &geometry.placements {
            let Some(instance) = instances.get(p.name.as_str()) else {
                return Err(format!(
                    "its cell {name} places {}, which is no instance of its module",
                    repr(&p.name)
                ));
            };
            let inner = Transform {
                x: p.x,
                y: p.y,
                rotation: turn_of(p.rotation, &format!("{name}'s {}", p.name))?,
                mirror: p.mirror,
            };
            let connections: BTreeMap<&str, &str> = instance
                .connections
                .iter()
                .map(|c| (c.port.as_str(), c.net.as_str()))
                .collect();
            let placed = |r: &Rect| place(&inner.rect(r));
            let within = |n: &str| match connections.get(n) {
                Some(outer) => net(outer),
                None => net(&format!("{}/{n}", p.name)),
            };
            flat(found, &p.cell, &placed, &within)?;
        }
    }
    found.path.pop();
    Ok(())
}

/// The cell of instance `name` of the row, in its own coordinates, or what
/// is wrong with it.
fn own(tech: &Tech, children: &Children<'_>, name: &str) -> std::result::Result<Own, String> {
    let instance = &children.instances[name];
    let module = &instance.module;
    if children.differing.contains(module) {
        return Err(format!(
            "the request's cells hold two different Libraries of {name}'s module, {module}, \
             and a layout holds one cell of a name: two different cells are named {module}"
        ));
    }
    let Some(library) = children.cells.get(module) else {
        return Err(format!(
            "no cells are given of {name}'s module, {module}: the request's cells are the \
             children's, each the Library that its block's own layout drew"
        ));
    };
    if library.pdk != tech.name() {
        return Err(format!(
            "the cells given of {name}'s module, {module}, are drawn on {}, not on {}",
            repr(&library.pdk),
            tech.name()
        ));
    }
    let connections: BTreeMap<&str, &str> = instance
        .connections
        .iter()
        .map(|c| (c.port.as_str(), c.net.as_str()))
        .collect();
    let net = |n: &str| match connections.get(n) {
        Some(outer) => outer.to_string(),
        None => format!("{name}/{n}"),
    };
    let mut found = Flattening {
        library,
        modules: children.modules,
        path: Vec::new(),
        shapes: Vec::new(),
        rects: Vec::new(),
    };
    flat(&mut found, module, &|r: &Rect| *r, &net)?;
    let Some(bbox) = Rect::bounding(found.rects.iter().copied()) else {
        return Err(format!("its cell, {module}, draws nothing"));
    };
    let geometry = library
        .cells
        .iter()
        .find_map(|c| match (&c.body, c.name == *module) {
            (Some(cell::Body::Geometry(geometry)), true) => Some(geometry),
            _ => None,
        })
        .expect("a cell that `flat` read");
    let mut pins = Vec::with_capacity(geometry.pins.len());
    for (k, p) in geometry.pins.iter().enumerate() {
        let Some(outer) = connections.get(p.net.as_str()) else {
            return Err(format!(
                "its cell has a pin of {}, which is no port of its module, {module}",
                repr(&p.net)
            ));
        };
        let rect = rect_of(&p.rect, &format!("{module}'s pins[{k}]"))?;
        pins.push((p.net.clone(), Shape::new(&p.layer, rect, outer)));
    }
    let opened = geometry
        .open_layers
        .iter()
        .flat_map(|o| o.layers.iter().cloned())
        .collect();
    Ok(Own {
        cell: module.clone(),
        shapes: found.shapes,
        pins,
        bbox,
        opened,
    })
}

/// The row of cells `row` in its own coordinates, its cells left to right
/// (the module's opening): of `children`, on `tech`'s rules at the rows'
/// figures that `least` keeps at the least; refused, a `RowsError` after
/// the row's source and its code, where it has an axis, names no instance
/// of the schematic, or its cells aren't given or don't read, and where a
/// cell or the row would stand past [`crate::stacking::REACH`].
pub fn drawn(
    tech: &Tech,
    least: LeastRows,
    children: &Children<'_>,
    row: &Instances,
) -> Result<Drawn> {
    let code = located(&row.source, &instances_repr(row));
    let refused = |words: String| Error::Rows(format!("{code}: {words}"));
    let names = row.names();
    let unknown: Vec<&str> = names
        .iter()
        .filter(|n| !children.instances.contains_key(*n))
        .map(String::as_str)
        .collect();
    if !unknown.is_empty() {
        return Err(refused(format!(
            "{} {} of the schematic",
            unknown.join(", "),
            if unknown.len() == 1 {
                "is no instance"
            } else {
                "are no instances"
            }
        )));
    }
    if row.right.is_some() {
        return Err(refused(
            "a row of cells with an axis, \"|\", isn't placed yet: its halves would be mirror \
             images about it; write its cells side by side, without \"|\""
                .to_string(),
        ));
    }
    let mut cells: Vec<Placed> = Vec::with_capacity(names.len());
    let mut shapes: Vec<Shape> = Vec::new();
    // Each cell's metal on a layer that it fills, with the space that other
    // shapes keep from it.
    let mut filled: Vec<Shape> = Vec::new();
    let mut right: Option<i64> = None;
    for name in &names {
        let own = own(tech, children, name).map_err(refused)?;
        let far = [own.bbox.x0, own.bbox.y0, own.bbox.x1, own.bbox.y1];
        for at in far {
            reached(i128::from(at), &format!("{name}'s cell's edge"))?;
        }
        let mirrored = row.mirrored.contains(name);
        let turn = row
            .turned
            .iter()
            .find(|(n, _)| n == name)
            .map_or(0, |(_, d)| *d);
        let orientation = oriented(mirrored, turn);
        let at = orientation.rect(&own.bbox);
        let left = right.unwrap_or(0);
        let start = reached(i128::from(left) - i128::from(at.x0), "a cell")?;
        let mut transform = orientation.moved(start, -at.y0);
        let mut placed: Vec<Shape> = own
            .shapes
            .iter()
            .map(|s| Shape::new(&s.layer, transform.rect(&s.rect), &s.net))
            .collect();
        let wide_spaces = wide_metal(tech, &placed)?;
        if right.is_some() {
            // Each pair of shapes across the seam the largest space that any
            // rule asks between their layers (`seams`), and as near as the
            // rules between the shapes allow, a top plate's no-straddle
            // layers among them; then further where the cuts that would
            // join across the seam there could make an array.
            let ordinary = tech.snap_up(
                spacing::clearance(
                    tech,
                    &spacing_shapes(&shapes),
                    &spacing_shapes(&placed),
                    least,
                )?
                .max(seams::clearance(tech, least, &shapes, &placed)?),
            )?;
            let dx = clear_of_arrays(tech, &shapes, &placed, ordinary)?;
            reached(i128::from(start) + i128::from(dx), "a cell")?;
            transform = transform.moved(dx, 0);
            placed = placed.iter().map(|s| moved(s, dx, 0)).collect();
        }
        let bbox = transform.rect(&own.bbox);
        right = Some(reached(i128::from(bbox.x1), "a cell's right edge")?);
        let opened = open_layers(tech, &own.opened);
        let obstacles = spacing::obstacles_of(tech, &spacing_shapes(&placed), least)?;
        // A MIM capacitor's bottom plate metal, in a cell that draws its
        // top plate, keeps the capacitor's space from other metal, every
        // shape of it, as the decks measure the plate merged
        // (`capacitor_spaces` gives it only where a shape overlaps the top
        // plate).
        let drawn_layers: BTreeSet<&str> = placed.iter().map(|s| s.layer.as_str()).collect();
        let bottom = |layer: &str| -> i64 {
            tech.pdk()
                .layout
                .capacitors
                .iter()
                .filter(|c| c.bottom == layer && drawn_layers.contains(c.plate.as_str()))
                .map(|c| c.space_nm)
                .max()
                .unwrap_or(0)
        };
        filled.extend(
            placed
                .iter()
                .filter(|s| tech.is_metal(&s.layer) && !opened.contains(&s.layer))
                .cloned(),
        );
        let open = placed
            .iter()
            .zip(&obstacles)
            .zip(&wide_spaces)
            .filter(|((s, _), _)| opened.contains(&s.layer) && !s.net.is_empty())
            .map(|((s, o), wide)| Open {
                shape: s.clone(),
                space: o.space.max(*wide).max(bottom(&s.layer)),
            })
            .collect();
        // A quarter turn stands a rail that runs left to right upright; a
        // mirror, about x, keeps its way.
        let quarter = transform.rotation % 180 == 90;
        let pins = own
            .pins
            .iter()
            .map(|(port, s)| {
                let rail = s.rect.x0 == own.bbox.x0 && s.rect.x1 == own.bbox.x1;
                Pin {
                    port: port.clone(),
                    shape: Shape::new(&s.layer, transform.rect(&s.rect), &s.net),
                    rail,
                    upright: rail && quarter,
                }
            })
            .collect();
        shapes.extend(placed);
        cells.push(Placed {
            instance: name.clone(),
            cell: own.cell,
            transform,
            bbox,
            pins,
            open,
            opened,
        });
    }
    let bbox = devices::bounding(cells.iter().map(|c| c.bbox))?;
    let drawn: BTreeSet<&str> = shapes.iter().map(|s| s.layer.as_str()).collect();
    let bound_spaces = bound_spaces(tech, least, &filled, &drawn, &bbox)?;
    let row = Drawn {
        cells,
        shapes,
        bound_spaces,
    };
    let dx = -tech.snap_down(devices::floor(bbox.x0 + bbox.x1, 2)?)?;
    Ok(row.moved(dx, 0))
}

/// The spaces that a row of cells' bound, `bbox`, keeps from other shapes on
/// the metals that its cells fill, by layer, sorted (`bound_spaces`): on
/// each, the seam's space between that layer and itself
/// ([`seams::space`]), the largest that any rule asks of the layer against
/// itself, whatever widths, nets or merging, with `drawn` the layers that
/// the row's cells draw, which a route on the layer faces as a cell beside
/// the row would, less how far within the bound the cells' metal there
/// (`filled`) comes nearest an edge, so that a route outside the bound
/// keeps from that metal what any rule may ask of it, a stub of a wide
/// plate too; and none on a layer where that is no more than the least
/// that an order keeps a shape of the layer from a bound that stands for
/// it, the space between the layer and itself (`spacing::layer_space`, its
/// least space, not its drawn space, as no relaxed space holds against a
/// bound, which has no layer of its own). What the table
/// asks between two layers, or of a cut, which the bound's spaces can't
/// hold (`Object.spaces` holds a space on a metal alone), the orders keep
/// by the rules' spaces between the layers (`spacing::layer_space`).
fn bound_spaces(
    tech: &Tech,
    least: LeastRows,
    filled: &[Shape],
    drawn: &BTreeSet<&str>,
    bbox: &Rect,
) -> Result<Vec<(String, i64)>> {
    let mut nearest: BTreeMap<&str, i64> = BTreeMap::new();
    for s in filled {
        let r = &s.rect;
        let within = (r.x0 - bbox.x0)
            .min(bbox.x1 - r.x1)
            .min(r.y0 - bbox.y0)
            .min(bbox.y1 - r.y1)
            .max(0);
        let at = nearest.entry(s.layer.as_str()).or_insert(within);
        *at = (*at).min(within);
    }
    let mut found = Vec::new();
    for (layer, within) in nearest {
        let asked = seams::space(tech, least, layer, layer, drawn)?.saturating_sub(within);
        if asked > spacing::layer_space(tech, layer, layer)? {
            found.push((layer.to_string(), asked));
        }
    }
    Ok(found)
}

/// The layers that a row of cells' bound stands for (`row.<name>`), sorted:
/// each conductor and each cut of the PDK that a cell of the row doesn't
/// leave open ([`Placed::opened`], by [`open_layers`]), so that a layout's
/// wire passes over the row on a layer that every cell of it leaves open,
/// and nowhere else. None where every cell leaves every one open.
pub fn bound_layers(tech: &Tech, cells: &[Placed]) -> Vec<String> {
    let cuts = tech.pdk().layout.cuts.iter().map(|c| c.name.as_str());
    let found: BTreeSet<&str> = tech
        .conducting()
        .chain(cuts)
        .filter(|layer| cells.iter().any(|c| !c.opened.contains(*layer)))
        .collect();
    found.into_iter().map(str::to_string).collect()
}

#[cfg(test)]
#[path = "instances_tests.rs"]
mod tests;
