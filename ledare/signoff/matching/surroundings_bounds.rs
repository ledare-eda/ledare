// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The bounds of what a tree's cells draw, and the shapes near a rectangle,
//! found without flattening the tree (proposals/done/hierarchical_matching.md,
//! step 4): each cell's [`CellSummary`], the boxes of its subtree's shapes in
//! its own frame, of all of them and of each layer's, made once a cell from
//! the cells below it; a tree of the top cell's own shapes and one of its
//! instances' boxes, each built at the query that pays for it
//! (`static_bvh::LazyRectBvh`); and [`Bounds::shapes`], which walks only the
//! placements whose layers' boxes reach a query's rectangle and gives the
//! shapes that `Tree::flat` would give there, as it gives them: their paths,
//! cells, places among their cells' shapes, rectangles and serials, in its
//! order.
//!
//! It reads nothing of matching's, whose crate chooses the layers, the
//! rectangles and the placements left out, so that it moves to a crate of
//! its own when another check reads a tree so.

use std::collections::HashMap;
use std::convert::Infallible;
use std::ops::ControlFlow;
use std::rc::Rc;

use cell_flat::Placed;
use cell_tree::{Flat, Overflow, Tree};
use geometry::{Rect, Transform};
use static_bvh::{LazyRectBvh, StaticBvh};

/// The rectangle that every shape meets: a query of it reads every shape on
/// its layers.
pub const EVERYWHERE: Rect = Rect {
    x0: i64::MIN,
    y0: i64::MIN,
    x1: i64::MAX,
    y1: i64::MAX,
};

/// Why a query reads a placement that the bounds made: the tree refused a
/// turn of none of the four, and the bounds a shape past 64 bits.
const PLACED: &str = "the bounds held every shape of the tree in 64 bits at every level";

/// Some of the layers that a tree's shapes are on, by their places among
/// them ([`Bounds::layers`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layers(Vec<bool>);

impl Layers {
    fn has(&self, layer: u32) -> bool {
        self.0.get(layer as usize).copied().unwrap_or(false)
    }
}

/// What a cell and the cells below it draw, in its own frame: the box of
/// their shapes, and of each layer's shapes, none where they draw none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CellSummary {
    pub bbox: Option<Rect>,
    /// Each layer's box, by the layer's place, in the places' order.
    layers: Vec<(u32, Rect)>,
}

impl CellSummary {
    /// The box of the shapes on `layers`, none where there are none.
    pub fn on(&self, layers: &Layers) -> Option<Rect> {
        Rect::bounding(
            (self.layers.iter())
                .filter(|(layer, _)| layers.has(*layer))
                .map(|(_, rect)| *rect),
        )
    }
}

/// The shapes that a query reads, in the top cell's frame: those on
/// `layers` that share area with `region` where `overlap`
/// (`Rect::overlaps`), else that meet it, edges and corners included
/// (`Rect::meets`); none of the placement `excluding` or below it, given by
/// its instances' places from the top's down ([`Bounds::place_of`]), where
/// given, the empty place being the top's own, which leaves none.
#[derive(Clone, Copy, Debug)]
pub struct Query<'q> {
    pub region: Rect,
    pub overlap: bool,
    pub layers: &'q Layers,
    pub excluding: Option<&'q [usize]>,
}

impl Query<'_> {
    /// Whether `rect`, where it is in the top, is read: a box of shapes too,
    /// as a shape that it holds is read only where it is.
    fn reads(&self, rect: &Rect) -> bool {
        if self.overlap {
            rect.overlaps(&self.region)
        } else {
            rect.meets(&self.region)
        }
    }

    fn leaves(&self, place: &[usize]) -> bool {
        self.excluding == Some(place)
    }
}

/// A placement of a cell in the top, as `Tree::flat` names it: by its
/// instances' places from the top's down (`place`, empty for the top's own),
/// its path and its serial, as `Flat` holds them, and the cell placed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedCell {
    pub place: Vec<usize>,
    pub path: Rc<str>,
    pub cell: usize,
    pub serial: u64,
}

/// A shape that a query reads: the placement that it is in, its cell's
/// place among the cells made and its place among that cell's shapes, and
/// its rectangle in the top.
struct Hit<'w> {
    place: &'w [usize],
    names: &'w [&'w str],
    cell: usize,
    serial: u64,
    shape: usize,
    rect: Rect,
}

/// A placement that a walk has entered: its cell, where it puts what it
/// draws, its serial, its next instance and that instance's serial.
struct Frame {
    cell: usize,
    placed: Placed,
    serial: u64,
    next: usize,
    child: u64,
}

/// The bounds of what `tree`'s cells draw, and its top's trees of its own
/// shapes and of its instances' boxes.
pub struct Bounds<'t> {
    tree: &'t Tree,
    /// Each layer's place, of those that the tree's shapes are on.
    places: HashMap<&'t str, u32>,
    /// Each cell's shapes' layers' places, in its shapes' order.
    shape_layers: Vec<Vec<u32>>,
    cells: Vec<CellSummary>,
    /// How many placements each cell's walk enters, its own counted: what
    /// a walk's serial passes over to the cell's next sibling.
    entered: Vec<u64>,
    /// Each of the top's instances' box in the top, and its serial.
    placed: Vec<Option<Rect>>,
    serials: Vec<u64>,
    top_shapes: LazyRectBvh,
    placements: LazyRectBvh,
}

impl<'t> Bounds<'t> {
    /// The bounds of `tree`, each cell's made once, after the cells that it
    /// places, of its own shapes and its instances' summaries, each layer's
    /// box moved by the instance's transform (`Transform::checked_rect`), as
    /// `Tree::flat` moves each shape level by level: an overflow wherever
    /// `flat` would give one, a box's edge being some shape's.
    pub fn of(tree: &'t Tree) -> Result<Bounds<'t>, Overflow> {
        let mut places: HashMap<&'t str, u32> = HashMap::new();
        let shape_layers: Vec<Vec<u32>> = (0..tree.cells().len())
            .map(|at| {
                (tree.geometry(at).shapes.iter())
                    .map(|shape| {
                        let next = places.len() as u32;
                        *places.entry(shape.layer.as_str()).or_insert(next)
                    })
                    .collect()
            })
            .collect();
        let (cells, entered) = summaries(tree, &shape_layers, places.len())?;
        let top = &tree.cells()[0];
        let placed: Vec<Option<Rect>> = (top.instances.iter())
            .map(|instance| {
                (cells[instance.cell].bbox)
                    .map(|bbox| instance.transform.checked_rect(&bbox).expect(PLACED))
            })
            .collect();
        let mut serials = Vec::with_capacity(top.instances.len());
        let mut serial: u64 = 1;
        for instance in &top.instances {
            serials.push(serial);
            serial = serial.saturating_add(entered[instance.cell]);
        }
        Ok(Bounds {
            tree,
            places,
            shape_layers,
            cells,
            entered,
            placed,
            serials,
            top_shapes: LazyRectBvh::default(),
            placements: LazyRectBvh::default(),
        })
    }

    /// `names`' layers, of those that the tree's shapes are on.
    pub fn layers<'n>(&self, names: impl IntoIterator<Item = &'n str>) -> Layers {
        let mut found = vec![false; self.places.len()];
        for name in names {
            if let Some(&place) = self.places.get(name) {
                found[place as usize] = true;
            }
        }
        Layers(found)
    }

    /// The summary of the cell made at `at`.
    pub fn cell(&self, at: usize) -> &CellSummary {
        &self.cells[at]
    }

    /// The box in the top of what the top's instance at `instance` draws,
    /// none where it draws nothing.
    pub fn placed(&self, instance: usize) -> Option<Rect> {
        self.placed[instance]
    }

    /// The place of the placement named `names`, its instances' names from
    /// the top's down, each of the cell that the one before places; none
    /// where a cell has no instance of a name.
    pub fn place_of(&self, names: &[&str]) -> Option<Vec<usize>> {
        let mut cell = 0;
        let mut place = Vec::with_capacity(names.len());
        for name in names {
            let instances = &self.tree.cells()[cell].instances;
            let at = instances.iter().position(|i| i.name == *name)?;
            place.push(at);
            cell = instances[at].cell;
        }
        Some(place)
    }

    /// Where the placement at `place` stands in the top: its instances'
    /// transforms composed from the top's down, as `Tree::standing` composes
    /// them; none where a composition's offset passes 64 bits.
    pub fn transform(&self, place: &[usize]) -> Option<Transform> {
        let mut cell = 0;
        let mut found = Transform {
            x: 0,
            y: 0,
            rotation: 0,
            mirror: false,
        };
        for &at in place {
            let instance = &self.tree.cells()[cell].instances[at];
            found = instance.transform.checked_then(&found)?;
            cell = instance.cell;
        }
        Some(found)
    }

    /// The shapes that `query` reads, each as `Tree::flat` gives it, in its
    /// order.
    pub fn shapes(&self, query: &Query<'_>) -> Vec<Flat> {
        let mut found = Vec::new();
        let mut held: Option<(u64, Rc<str>)> = None;
        let _ = self.walk(query, &mut |hit: Hit<'_>| {
            let path = match &held {
                Some((serial, path)) if *serial == hit.serial => path.clone(),
                _ => {
                    let path = flat_path(hit.names);
                    held = Some((hit.serial, path.clone()));
                    path
                }
            };
            found.push(Flat {
                path,
                cell: hit.cell,
                shape: hit.shape,
                rect: hit.rect,
                serial: hit.serial,
            });
            ControlFlow::<Infallible>::Continue(())
        });
        found
    }

    /// Whether `query` reads any shape, the walk ended at the first.
    pub fn any(&self, query: &Query<'_>) -> bool {
        self.walk(query, &mut |_| ControlFlow::Break(())).is_break()
    }

    /// The placements of whose own shapes `query` reads any, each once, in
    /// the order of `Tree::flat`'s shapes.
    pub fn cells(&self, query: &Query<'_>) -> Vec<PlacedCell> {
        let mut found: Vec<PlacedCell> = Vec::new();
        let _ = self.walk(query, &mut |hit: Hit<'_>| {
            if found.last().is_none_or(|last| last.serial != hit.serial) {
                found.push(PlacedCell {
                    place: hit.place.to_vec(),
                    path: flat_path(hit.names),
                    cell: hit.cell,
                    serial: hit.serial,
                });
            }
            ControlFlow::<Infallible>::Continue(())
        });
        found
    }

    /// Each shape that `query` reads, given to `visit` in `Tree::flat`'s
    /// order: the top's own, of its tree, then each instance's whose box
    /// meets the region, of its tree, in their order, each walked depth
    /// first on a stack of its own, and a placement passed over where it is
    /// left out or its box of the query's layers isn't read.
    fn walk<B>(
        &self,
        query: &Query<'_>,
        visit: &mut dyn FnMut(Hit<'_>) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        if query.leaves(&[]) {
            return ControlFlow::Continue(());
        }
        let top = &self.tree.cells()[0];
        let rects = &top.rects;
        let near = hits(&self.top_shapes, rects.len(), query.region, |at| {
            Some(rects[at])
        });
        for shape in near {
            let rect = rects[shape];
            if query.layers.has(self.shape_layers[0][shape]) && query.reads(&rect) {
                visit(Hit {
                    place: &[],
                    names: &[],
                    cell: 0,
                    serial: 0,
                    shape,
                    rect,
                })?;
            }
        }
        let near = hits(&self.placements, self.placed.len(), query.region, |at| {
            self.placed[at]
        });
        let mut place: Vec<usize> = Vec::new();
        let mut names: Vec<&str> = Vec::new();
        for at in near {
            let instance = &top.instances[at];
            place.push(at);
            let placed = Placed::TOP.placing(&instance.transform).expect(PLACED);
            if !query.leaves(&place) && self.reaches(instance.cell, &placed, query) {
                names.push(&instance.name);
                let frame = Frame {
                    cell: instance.cell,
                    placed,
                    serial: self.serials[at],
                    next: 0,
                    child: self.serials[at].saturating_add(1),
                };
                self.descend(frame, query, &mut place, &mut names, visit)?;
                names.pop();
            }
            place.pop();
        }
        ControlFlow::Continue(())
    }

    /// The shapes that `query` reads of the placement `frame` and below it,
    /// at `place`, named `names`, depth first on a stack of its own, each
    /// placement's own shapes first, then its instances', in their order.
    fn descend<'w, B>(
        &'w self,
        frame: Frame,
        query: &Query<'_>,
        place: &mut Vec<usize>,
        names: &mut Vec<&'w str>,
        visit: &mut dyn FnMut(Hit<'_>) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        let depth = place.len();
        self.own(&frame, query, place, names, visit)?;
        let mut stack = vec![frame];
        while let Some(frame) = stack.last_mut() {
            let Some(instance) = self.tree.cells()[frame.cell].instances.get(frame.next) else {
                stack.pop();
                if place.len() > depth {
                    place.pop();
                    names.pop();
                }
                continue;
            };
            place.push(frame.next);
            frame.next += 1;
            let serial = frame.child;
            frame.child = frame.child.saturating_add(self.entered[instance.cell]);
            let placed = frame.placed.placing(&instance.transform).expect(PLACED);
            if query.leaves(place) || !self.reaches(instance.cell, &placed, query) {
                place.pop();
                continue;
            }
            names.push(&instance.name);
            let child = Frame {
                cell: instance.cell,
                placed,
                serial,
                next: 0,
                child: serial.saturating_add(1),
            };
            self.own(&child, query, place, names, visit)?;
            stack.push(child);
        }
        ControlFlow::Continue(())
    }

    /// The shapes that `query` reads of the placement `frame`'s own.
    fn own<B>(
        &self,
        frame: &Frame,
        query: &Query<'_>,
        place: &[usize],
        names: &[&str],
        visit: &mut dyn FnMut(Hit<'_>) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        let rects = &self.tree.cells()[frame.cell].rects;
        for (shape, layer) in self.shape_layers[frame.cell].iter().enumerate() {
            if !query.layers.has(*layer) {
                continue;
            }
            let rect = frame.placed.rect(&rects[shape]).expect(PLACED);
            if query.reads(&rect) {
                visit(Hit {
                    place,
                    names,
                    cell: frame.cell,
                    serial: frame.serial,
                    shape,
                    rect,
                })?;
            }
        }
        ControlFlow::Continue(())
    }

    /// Skip a subtree when the query lies between disjoint layer boxes.
    fn reaches(&self, cell: usize, placed: &Placed, query: &Query<'_>) -> bool {
        self.cells[cell].layers.iter().any(|(layer, bbox)| {
            query.layers.has(*layer) && query.reads(&placed.rect(bbox).expect(PLACED))
        })
    }
}

/// The places, in order, of the items of a list of `len` that may meet
/// `region`, each item's rectangle `rect` of its place: of the list's tree,
/// where its queries have paid for it (`LazyRectBvh::amortized`), else of a
/// scan of the list.
fn hits(
    lazy: &LazyRectBvh,
    len: usize,
    region: Rect,
    rect: impl Fn(usize) -> Option<Rect>,
) -> Vec<usize> {
    let items = || -> Vec<(Rect, usize)> {
        (0..len)
            .filter_map(|at| rect(at).map(|found| (found, at)))
            .collect()
    };
    let tree: Option<&StaticBvh<Rect, usize>> = lazy.amortized(len, items);
    let mut found = Vec::new();
    match tree {
        Some(tree) => {
            let _ = tree.collect_dfs_with_charge(
                |bbox: &Rect| bbox.meets(&region),
                &mut found,
                &mut |_| Ok::<(), Infallible>(()),
            );
            found.retain(|&at| rect(at).is_some_and(|r| r.meets(&region)));
            found.sort_unstable();
        }
        None => found.extend((0..len).filter(|&at| rect(at).is_some_and(|r| r.meets(&region)))),
    }
    found
}

/// The path of the shapes of a placement whose instances are named `names`
/// from the top's down, as `Tree::flat` names it: the names up to the last
/// that isn't "", joined by "/".
fn flat_path(names: &[&str]) -> Rc<str> {
    let named = names
        .iter()
        .rposition(|name| !name.is_empty())
        .map_or(0, |at| at + 1);
    Rc::from(names[..named].join("/"))
}

/// Each cell's summary of `tree`, whose cells' shapes' layers are
/// `shape_layers`, of `layers` layers in all, and how many placements each
/// cell's walk enters, by a walk after the cells that each places, on a
/// stack of its own; an overflow where a layer's box placed passes 64 bits.
fn summaries(
    tree: &Tree,
    shape_layers: &[Vec<u32>],
    layers: usize,
) -> Result<(Vec<CellSummary>, Vec<u64>), Overflow> {
    let count = tree.cells().len();
    let mut found: Vec<Option<CellSummary>> = vec![None; count];
    let mut entered = vec![0u64; count];
    // Each layer's box of the cell being summarized, reused.
    let mut boxes: Vec<Option<Rect>> = vec![None; layers];
    let mut stack: Vec<(usize, usize)> = vec![(0, 0)];
    while let Some((at, next)) = stack.last_mut() {
        let made = &tree.cells()[*at];
        if let Some(instance) = made.instances.get(*next) {
            *next += 1;
            if found[instance.cell].is_none() {
                stack.push((instance.cell, 0));
            }
            continue;
        }
        let at = *at;
        stack.pop();
        if found[at].is_some() {
            continue;
        }
        let mut walked: u64 = 1;
        let mut put = |layer: u32, rect: Rect| {
            let slot = &mut boxes[layer as usize];
            *slot = Some(slot.map_or(rect, |held| held.union(&rect)));
        };
        for (rect, layer) in made.rects.iter().zip(&shape_layers[at]) {
            put(*layer, *rect);
        }
        for instance in &made.instances {
            let child = found[instance.cell].as_ref().expect("summarized first");
            for (layer, rect) in &child.layers {
                put(
                    *layer,
                    instance.transform.checked_rect(rect).ok_or(Overflow)?,
                );
            }
            walked = walked.saturating_add(entered[instance.cell]);
        }
        let layers: Vec<(u32, Rect)> = (boxes.iter_mut().enumerate())
            .filter_map(|(layer, slot)| slot.take().map(|rect| (layer as u32, rect)))
            .collect();
        let bbox = Rect::bounding(layers.iter().map(|(_, rect)| *rect));
        found[at] = Some(CellSummary { bbox, layers });
        entered[at] = walked;
    }
    let cells = found
        .into_iter()
        .map(|summary| summary.expect("every cell made is the top's or below it"))
        .collect();
    Ok((cells, entered))
}

#[cfg(test)]
#[path = "surroundings_bounds_tests.rs"]
pub(crate) mod tests;
