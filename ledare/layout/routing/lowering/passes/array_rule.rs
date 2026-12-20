// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The arrays' rule in the one solve (decisions/routing.md, "Where
//! the lowering's cuts, with those drawn before the routing, make a cluster
//! ..."): the pairs of vias that it holds apart, selected in the decide
//! pass's discovery problem (`selected`), and the checks of the drawn cuts
//! that the PDK's decks would read as an array (`check_clusters`, and the
//! test-only `unspaced_arrays`), on the crate `raster`'s closing. It
//! compares the distance between two cuts with a space by their squares, in
//! integers, exactly, as a root in floats would round where the two are
//! equal; its proofs of two vias apart are the differences' and the
//! metric's (`proofs::separated`), in a stated order, as each bound that
//! the metric solves for is an event of its trace and adds to the work
//! that its budget sums in order (proposals/done/lowering_in_rust.md,
//! "Exactness").

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use constraints::Constraints;
use exact::{Ordered, floor_div, floor_div_wide};
use geometry::Rect;
use graph_rows::OrderSpaces;
use graph_rust_proto::ledare::routing::{Graph, SpatialOrder};
use ledare_literals::quoted;
use metric::Solver;
use pdk_rust_proto::ledare::Cut;
use placing::{Expr, Footprint};
use raster::Grid;
use results::{Before, Clusters, CutChoice};
use shapes::Shape;
use tech::Tech;

/// Why the rule's selection or check gave nothing: a refusal of the
/// request or geometry left undetermined, as an order's differences meet
/// them (`graph_rows`); the metric's failure, a fault of the lowering's
/// own among them (`check_clusters`); or the rules' error.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    Layout(String),
    Geometry(String),
    Metric(metric::Error),
    Rules(tech::Error),
}

impl From<metric::Error> for Error {
    fn from(error: metric::Error) -> Error {
        Error::Metric(error)
    }
}

impl From<tech::Error> for Error {
    fn from(error: tech::Error) -> Error {
        Error::Rules(error)
    }
}

impl From<graph_rows::Error> for Error {
    fn from(error: graph_rows::Error) -> Error {
        match error {
            graph_rows::Error::Layout(text) => Error::Layout(text),
            graph_rows::Error::Geometry(text) => Error::Geometry(text),
            graph_rows::Error::Constraint(error) => Error::Metric(error),
            graph_rows::Error::Rules(error) => Error::Rules(error),
        }
    }
}

/// How far apart two cuts are along x and along y: negative along an axis
/// where they overlap, so that they face each other across the other;
/// exact.
fn cut_gaps(a: &Rect, b: &Rect) -> (i128, i128) {
    let w = i128::from;
    (
        (w(b.x0) - w(a.x1)).max(w(a.x0) - w(b.x1)),
        (w(b.y0) - w(a.y1)).max(w(a.y0) - w(b.y1)),
    )
}

/// Whether `a` and `b` stand nearer than `space` corner to corner, by the
/// squares of their distance and of `space`, exactly; a distance past 128
/// bits is no nearer than any space.
fn nearer(a: &Rect, b: &Rect, space: i64) -> bool {
    let square = u128::from(space.unsigned_abs()).pow(2);
    a.squared_distance(b).is_some_and(|d| d < square)
}

/// Whether `layer` is a cut layer whose array the descriptor describes
/// (`Cut.array_reach_nm`), but contacts.
pub fn arrayed(tech: &Tech, layer: &str) -> bool {
    tech.is_cut(layer)
        && layer != "contact"
        && tech.cut(layer).is_ok_and(|cut| cut.array_reach_nm != 0)
}

/// `layer`'s cut rules; `arrayed` holds every layer that it's asked of.
fn cut_of<'a>(tech: &'a Tech, layer: &str) -> &'a Cut {
    tech.cut(layer).expect("an arrayed layer's cut")
}

/// The pairs of `rects`, cuts of `cut`'s layer, by their places, that stand
/// at most its array's reach apart either way, each pair once, the lower
/// place first, in a stated order: by cell, as first met, then by
/// neighbour. Refused where a reach below 0 cancels the cuts' size, as the
/// cells would be 0 nm across, before it divides by them.
fn within(rects: &[Rect], cut: &Cut) -> Result<Vec<(usize, usize)>, Error> {
    let reach = cut.array_reach_nm;
    // Cuts at most the reach apart stand in neighbouring cells, in i128:
    // the reach and the size may pass 64 bits together.
    let cell = i128::from(reach) + i128::from(cut.size_nm);
    if !rects.is_empty() && cell == 0 {
        return Err(Error::Layout(format!(
            "{}: cuts {} nm wide with the arrays' reach {reach} nm, which leave the cells in \
             which the arrays' rule finds cuts within the reach 0 nm across",
            cut.name, cut.size_nm
        )));
    }
    let mut cells: Ordered<(i128, i128), Vec<usize>> = Ordered::new();
    for (i, r) in rects.iter().enumerate() {
        let key = (
            floor_div_wide(r.x0.into(), cell),
            floor_div_wide(r.y0.into(), cell),
        );
        cells.setdefault(key, Vec::new).push(i);
    }
    let mut pairs = Vec::new();
    for ((cx, cy), members) in cells.iter() {
        for dx in [-1, 0, 1] {
            for dy in [-1, 0, 1] {
                let Some(others) = cells.get(&(cx + dx, cy + dy)) else {
                    continue;
                };
                for &j in others {
                    for &i in members {
                        let (gx, gy) = cut_gaps(&rects[i], &rects[j]);
                        if i < j && gx.max(gy) <= i128::from(reach) {
                            pairs.push((i, j));
                        }
                    }
                }
            }
        }
    }
    Ok(pairs)
}

/// The union of `pairs` over `count` members, by a union-find with path
/// halving, each member's root.
fn roots(count: usize, pairs: &[(usize, usize)]) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..count).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for &(i, j) in pairs {
        let (a, b) = (root(&mut parent, i), root(&mut parent, j));
        parent[a] = b;
    }
    (0..count).map(|i| root(&mut parent, i)).collect()
}

/// The members of each root, in the order that their first member is met,
/// each in its order.
fn components(roots: &[usize]) -> Ordered<usize, Vec<usize>> {
    let mut found: Ordered<usize, Vec<usize>> = Ordered::new();
    for (i, &r) in roots.iter().enumerate() {
        found.setdefault(r, Vec::new).push(i);
    }
    found
}

/// The width and the height of the box of `rects[members]`, exact.
fn spans(rects: &[Rect], members: &[usize]) -> (i128, i128) {
    let b = Rect::bounding(members.iter().map(|&i| rects[i])).expect("members");
    let w = i128::from;
    (w(b.x1) - w(b.x0), w(b.y1) - w(b.y0))
}

/// A rectangle's edges, x0, y0, x1 and y1.
type Edges = (i64, i64, i64, i64);

/// A rectangle's edges as a key, x0, y0, x1, y1, in the order in which
/// `Rect`s compare.
fn key(r: &Rect) -> Edges {
    (r.x0, r.y0, r.x1, r.y1)
}

/// `rects`, cuts of `cut`'s layer drawn before the lowering, by their
/// places, in the groups that stand at most its array's reach apart either
/// way, transitively: each group in the order of its places, the groups
/// in the order of their first's rectangle; refused as [`within`] refuses.
fn groups(rects: &[Rect], cut: &Cut) -> Result<Vec<Vec<usize>>, Error> {
    let found = roots(rects.len(), &within(rects, cut)?);
    let mut groups: Vec<Vec<usize>> = components(&found)
        .iter()
        .map(|(_, members)| members.clone())
        .collect();
    groups.sort_by_key(|g| g.iter().map(|&i| key(&rects[i])).min());
    Ok(groups)
}

/// Whether two of `rects`, cuts of `cut`'s layer, stand nearer than its
/// array's space corner to corner; refused as [`within`] refuses.
fn crowded(rects: &[Rect], cut: &Cut) -> Result<bool, Error> {
    Ok(within(rects, cut)?
        .iter()
        .any(|&(i, j)| nearer(&rects[i], &rects[j], cut.array_space_nm)))
}

/// Each of `before`, cuts drawn before the lowering on a layer whose array
/// the descriptor describes, named for its group there.
fn named_before(tech: &Tech, before: &[Shape]) -> Result<Vec<(String, Shape)>, Error> {
    let mut by: BTreeMap<String, Vec<&Shape>> = BTreeMap::new();
    for shape in before {
        if arrayed(tech, &shape.layer) {
            by.entry(shape.layer.clone()).or_default().push(shape);
        }
    }
    let mut named = Vec::new();
    for (layer, shapes) in &by {
        let rects: Vec<Rect> = shapes.iter().map(|s| s.rect).collect();
        for group in groups(&rects, cut_of(tech, layer))? {
            let first = group
                .iter()
                .map(|&i| rects[i])
                .min_by_key(key)
                .expect("a group's cut");
            let name = format!(
                "the cuts drawn before at ({}, {}) um",
                placing::um(first.x0.into()),
                placing::um(first.y0.into())
            );
            named.extend(group.iter().map(|&i| (name.clone(), shapes[i].clone())));
        }
    }
    Ok(named)
}

/// One layer's cuts as the PDK's decks read them: the pairs at most the
/// reach apart either way, each cut's cluster, and the clusters that hold
/// an array.
struct Read {
    pairs: Vec<(usize, usize)>,
    cluster: Vec<usize>,
    arrays: BTreeSet<usize>,
}

/// The refusal of `cuts` cuts of `layer` closed by `half` on a raster past
/// the squares that it takes (`raster::MOST_SQUARES`), or by a half below
/// 0.
fn unbounded(layer: &str, cuts: usize, half: i64, refused: raster::Refused) -> Error {
    let raster = match refused {
        raster::Refused::Unbounded(raster) => raster,
        raster::Refused::BelowZero => {
            return Error::Layout(format!(
                "{layer}: {cuts} cuts closed by half the arrays' reach, {half} nm, below 0, by \
                 which the arrays' rule's raster can't grow them"
            ));
        }
    };
    Error::Layout(format!(
        "{layer}: {cuts} cuts closed by half the arrays' reach, {half} nm, on a grid of {} nm: \
         {} by {} squares, past the {} that the arrays' rule's raster takes",
        raster.step,
        raster.width,
        raster.height,
        raster::MOST_SQUARES
    ))
}

/// `rects`, cuts of `cut`'s layer, as the PDK's decks read them; refused
/// where a cluster's closing would pass the raster's squares, or grow its
/// cuts by half a reach below 0.
fn read(rects: &[Rect], cut: &Cut) -> Result<Read, Error> {
    let n = i128::from(cut.array_cuts);
    let (reach, extent) = (cut.array_reach_nm, i128::from(cut.array_extent_nm));
    let pairs = within(rects, cut)?;
    let cluster = roots(rects.len(), &pairs);
    let mut arrays = BTreeSet::new();
    for (key, members) in components(&cluster).iter() {
        let (w, h) = spans(rects, members);
        if (members.len() as i128) < n * n || w < extent || h < extent {
            continue;
        }
        let inner: Vec<Rect> = members.iter().map(|&i| rects[i]).collect();
        // Half the reach, rounded down (floored), so that a reach below 0
        // halves below 0, -1 to -1, which the raster refuses, where
        // truncation would close by 0.
        let half = floor_div(reach, 2);
        let of = raster::closed(&inner, half)
            .map_err(|raster| unbounded(&cut.name, inner.len(), half, raster))?;
        let mut closed: Ordered<usize, Vec<usize>> = Ordered::new();
        for (&i, c) in members.iter().zip(of) {
            closed.setdefault(c, Vec::new).push(i);
        }
        for (_, group) in closed.iter() {
            let (w, h) = spans(rects, group);
            if (group.len() as i128) >= n * n && w.min(h) >= extent {
                arrays.insert(*key);
            }
        }
    }
    Ok(Read {
        pairs,
        cluster,
        arrays,
    })
}

/// The gaps that the arrays' rule asks between two vias on a layer, by the
/// layer and the vias, exact, in i128: a grid step past the reach may pass
/// 64 bits.
pub type Asked = Ordered<(String, BTreeSet<String>), i128>;

/// The gaps that `cuts`, each with its via's name, or for one drawn before
/// the lowering its group's (`before`), ask between vias where the
/// descriptor says how the PDK's decks read cuts as one array; refused as
/// the reading refuses (`read`).
fn cluster_gaps(
    tech: &Tech,
    cuts: &[(String, Shape)],
    before: &BTreeSet<String>,
) -> Result<Asked, Error> {
    let mut by: Ordered<String, Vec<(String, Rect)>> = Ordered::new();
    for (owner, shape) in cuts {
        if arrayed(tech, &shape.layer) {
            by.setdefault(shape.layer.clone(), Vec::new)
                .push((owner.clone(), shape.rect));
        }
    }
    let mut found: Asked = Ordered::new();
    for (layer, placed) in by.iter() {
        let cut = cut_of(tech, layer);
        let (space, reach) = (cut.array_space_nm, cut.array_reach_nm);
        let rects: Vec<Rect> = placed.iter().map(|(_, r)| *r).collect();
        let Read {
            pairs,
            cluster,
            arrays,
        } = read(&rects, cut)?;
        let under: BTreeSet<usize> = pairs
            .iter()
            .filter(|&&(i, j)| arrays.contains(&cluster[i]) && nearer(&rects[i], &rects[j], space))
            .map(|&(i, _)| cluster[i])
            .collect();
        if under.is_empty() {
            continue;
        }
        // The vias whose own cuts stand nearer than the array's space.
        let tight: BTreeSet<&String> = pairs
            .iter()
            .filter(|&&(i, j)| placed[i].0 == placed[j].0 && nearer(&rects[i], &rects[j], space))
            .map(|&(i, _)| &placed[i].0)
            .collect();
        for &(i, j) in &pairs {
            let (a, b) = (&placed[i].0, &placed[j].0);
            if !under.contains(&cluster[i]) || a == b || (before.contains(a) && before.contains(b))
            {
                continue;
            }
            let need = if tight.contains(a) || tight.contains(b) {
                i128::from(reach) + i128::from(tech.grid())
            } else {
                space.into()
            };
            let pair = (layer.clone(), BTreeSet::from([a.clone(), b.clone()]));
            let had = found.get(&pair).copied().unwrap_or(0);
            found.insert(pair, had.max(need));
        }
    }
    Ok(found)
}

/// The pairs of `rects`, cuts of `cut`'s layer, by their places, that the
/// PDK's decks read in an array under its space; refused where a cluster's
/// closing would pass the raster's squares, or grow its cuts by half a
/// reach below 0.
fn decks(tech: &Tech, rects: &[Rect], cut: &Cut) -> Result<BTreeSet<(usize, usize)>, Error> {
    let n = i128::from(cut.array_cuts);
    let (space, reach) = (cut.array_space_nm, cut.array_reach_nm);
    let extent = cut.array_extent_nm;
    let narrow = if cut.array_narrow_nm != 0 {
        cut.array_narrow_nm
    } else {
        cut.array_extent_nm
    };
    let core = floor_div(extent, 2) - tech.grid();
    let pairs = within(rects, cut)?;
    let found = roots(rects.len(), &pairs);
    let mut held: BTreeSet<usize> = BTreeSet::new();
    let mut arrayed_cuts: BTreeSet<usize> = BTreeSet::new();
    for (_, members) in components(&found).iter() {
        let (w, h) = spans(rects, members);
        if (members.len() as i128) < n * n || w.min(h) < i128::from(extent) {
            continue;
        }
        let inner: Vec<Rect> = members.iter().map(|&i| rects[i]).collect();
        // Half the reach, rounded down (floored), as in `read`.
        let half = floor_div(reach, 2);
        let closing = raster::closing(&inner, half, &[core, narrow])
            .map_err(|raster| unbounded(&cut.name, inner.len(), half, raster))?;
        let mut clusters: Ordered<usize, Vec<usize>> = Ordered::new();
        for (k, &c) in closing.of.iter().enumerate() {
            clusters.setdefault(c, Vec::new).push(members[k]);
        }
        let mut whole = false;
        for (c, cuts) in clusters.iter() {
            let (w, h) = spans(rects, cuts);
            if (cuts.len() as i128) < n * n || w.min(h) < i128::from(extent) {
                continue;
            }
            let label = u32::try_from(*c + 1).expect("a cluster's label");
            let mask: Grid<bool> = closing.labels.map(|v| v == label);
            let step = closing.step;
            let width = i64::try_from(exact::floor_div_wide(i128::from(narrow), step))
                .expect("a width in squares");
            if !raster::narrow(&mask, width) {
                whole = true;
                arrayed_cuts.extend(cuts.iter().copied());
                continue;
            }
            let k = usize::try_from(exact::floor_div_wide(i128::from(core), step))
                .expect("a core in squares");
            let kept = raster::opened(&mask.map(u8::from), k);
            for &i in members {
                if raster::any_of(&kept, &closing.squares(&rects[i])) {
                    arrayed_cuts.insert(i);
                }
            }
        }
        if whole {
            held.extend(members.iter().copied());
        } else {
            held.extend(members.iter().filter(|i| arrayed_cuts.contains(i)));
        }
    }
    Ok(pairs
        .into_iter()
        .filter(|&(i, j)| {
            held.contains(&i)
                && held.contains(&j)
                && (arrayed_cuts.contains(&i) || arrayed_cuts.contains(&j))
                && nearer(&rects[i], &rects[j], space)
        })
        .collect())
}

/// Where the PDK's decks would read `cuts`, with those drawn `before` them,
/// as an array under its space, as they read it (`unspaced_arrays`): each
/// layer's two cuts that they hold nearer than its space that `before`
/// alone don't make so, with how far apart they stand: the soundness
/// test's reading. Refused as the decks' reading refuses (`decks`), which
/// reads the cuts drawn before first.
pub fn unspaced_arrays(
    tech: &Tech,
    cuts: &[Shape],
    before: &[Shape],
) -> Result<Vec<String>, Error> {
    let layers: BTreeSet<&str> = cuts
        .iter()
        .filter(|s| arrayed(tech, &s.layer))
        .map(|s| s.layer.as_str())
        .collect();
    let mut problems = Vec::new();
    for layer in layers {
        let cut = cut_of(tech, layer);
        let old: Vec<Rect> = before
            .iter()
            .filter(|s| s.layer == layer)
            .map(|s| s.rect)
            .collect();
        let mut rects = old.clone();
        rects.extend(cuts.iter().filter(|s| s.layer == layer).map(|s| s.rect));
        let under = |rects: &[Rect]| -> Result<BTreeSet<(Edges, Edges)>, Error> {
            Ok(decks(tech, rects, cut)?
                .into_iter()
                .map(|(i, j)| (key(&rects[i]), key(&rects[j])))
                .collect())
        };
        let all = under(&rects)?;
        let had = under(&old)?;
        for (a, b) in all.difference(&had) {
            let (a, b) = (Rect::new(a.0, a.1, a.2, a.3), Rect::new(b.0, b.1, b.2, b.3));
            let distance =
                placing::rounded_root(a.squared_distance(&b).expect("cuts within reach"));
            problems.push(format!(
                "{layer}: {a} and {b} stand {} um apart in an array that {}'s decks read, under \
                 its space of {} um",
                placing::um(i128::try_from(distance).expect("a distance within reach")),
                tech.name(),
                placing::um(cut.array_space_nm.into())
            ));
        }
    }
    Ok(problems)
}

/// A footprint's rectangle about its variables, as its four offsets, exact.
fn offsets(f: &Footprint) -> [i128; 4] {
    [f.x0.offset, f.y0.offset, f.x1.offset, f.y1.offset]
}

/// Whether two rectangles of exact edges stand nearer than `space` corner
/// to corner, by their squares; a distance past 128 bits is no nearer.
fn nearer_wide(a: [i128; 4], b: [i128; 4], space: i64) -> bool {
    let gap = |low: i128, high: i128, other_low: i128, other_high: i128| {
        (other_low - high)
            .max(low - other_high)
            .max(0)
            .unsigned_abs()
    };
    let (dx, dy) = (gap(a[0], a[2], b[0], b[2]), gap(a[1], a[3], b[1], b[3]));
    let square = u128::from(space.unsigned_abs()).pow(2);
    match (dx.checked_mul(dx), dy.checked_mul(dy)) {
        (Some(x), Some(y)) => x.checked_add(y).is_some_and(|d| d < square),
        _ => false,
    }
}

/// Whether a via's `cuts` on a layer, at its point, stand nearer than an
/// array's `space` among themselves.
pub fn tight(cuts: &[Footprint], space: i64) -> bool {
    cuts.iter().enumerate().any(|(k, a)| {
        cuts[k + 1..].iter().any(|b| {
            a.x0.variable == b.x0.variable
                && a.y0.variable == b.y0.variable
                && nearer_wide(offsets(a), offsets(b), space)
        })
    })
}

/// How many distinct cut positions `fs` span on the shorter axis.
pub fn extent(fs: &[Footprint]) -> usize {
    let across: BTreeSet<(&str, i128)> = fs
        .iter()
        .map(|f| (f.x0.variable.as_str(), f.x0.offset))
        .collect();
    let up: BTreeSet<(&str, i128)> = fs
        .iter()
        .map(|f| (f.y0.variable.as_str(), f.y0.offset))
        .collect();
    across.len().min(up.len())
}

/// Whether `fs`, a via's cuts or a drawn-before-routing cut group on an
/// arrayed layer, participates in multi-via array-cluster discovery (`is_block`):
/// any multi-cut array (including single-column or single-row arrays such as
/// `1 x 4` on a narrow terminal pin under a wide wire), while excluding
/// single-cut and open cut-choice vias (which carry one footprint before the
/// solve).
pub fn is_block(fs: &[Footprint]) -> bool {
    fs.len() >= 2
}

/// Whether `fs`, a routed via's fixed cuts on `cut`'s layer, can form or
/// complete an array by itself or with a single neighboring 1-cut or 2-cut via
/// (`is_array`): an `n x n` block, or a non-square multi-cut array (such as
/// `3 x 5`, `3 x 6`, `2 x 7`, or `2 x 8` on GF180MCU) that is within two cuts
/// and one 2-cut neighbor's reach of `n * n` cuts and `array_extent_nm` on
/// both axes.
fn is_array(fs: &[Footprint], cut: &Cut) -> bool {
    if !is_block(fs) {
        return false;
    }
    let n = i128::from(cut.array_cuts);
    if extent(fs) as i128 >= n {
        return true;
    }
    let count = fs.len() as i128;
    if count + 2 < n * n {
        return false;
    }
    let low = |e: fn(&Footprint) -> i128| fs.iter().map(e).min().expect("cuts");
    let high = |e: fn(&Footprint) -> i128| fs.iter().map(e).max().expect("cuts");
    let w = high(|g| g.x1.offset) - low(|g| g.x0.offset);
    let h = high(|g| g.y1.offset) - low(|g| g.y0.offset);
    let max_neighbor =
        i128::from(cut.array_reach_nm) + 2 * i128::from(cut.size_nm) + i128::from(cut.space_nm);
    let need = i128::from(cut.array_extent_nm);
    w.max(h) >= need && w.min(h) + max_neighbor >= need
}

/// [`is_array`] for callers holding `tech` and the arrayed cut `layer` name.
pub fn is_array_on(tech: &Tech, layer: &str, fs: &[Footprint]) -> bool {
    is_array(fs, cut_of(tech, layer))
}

/// Whether a drawn-before-routing cut group `rects` already forms an array as
/// the decks read it (`read`), or is a non-square cut group that a single
/// neighboring 1-cut or 2-cut routed via can complete into one.
fn drawn_is_array(rects: &[Rect], cut: &Cut) -> Result<bool, Error> {
    if !read(rects, cut)?.arrays.is_empty() {
        return Ok(true);
    }
    let n = i128::from(cut.array_cuts);
    if rects.len() < 2 || (rects.len() as i128) + 2 < n * n {
        return Ok(false);
    }
    let all: Vec<usize> = (0..rects.len()).collect();
    let (w, h) = spans(rects, &all);
    let max_neighbor =
        i128::from(cut.array_reach_nm) + 2 * i128::from(cut.size_nm) + i128::from(cut.space_nm);
    let need = i128::from(cut.array_extent_nm);
    Ok(w.max(h) >= need && w.min(h) + max_neighbor >= need)
}

/// One group of cuts drawn before the routing on an arrayed cut layer
/// (`DrawnGroup`), moving together with one row and frame: its cut footprints,
/// its placed holders, whether its own cuts already form an array, and whether
/// any of its cuts are crowded below the array space.
pub struct DrawnGroup {
    pub footprints: Vec<Footprint>,
    pub holders: BTreeSet<String>,
    pub is_array: bool,
    pub crowded: bool,
}

/// Group cuts drawn before the routing on `layer` as [`array_rule`] does, for
/// cross-orbit array-cluster detection in site lowering.
pub fn drawn_groups(
    tech: &Tech,
    layer: &str,
    before: &[(Footprint, Shape)],
) -> Result<Vec<DrawnGroup>, Error> {
    if !arrayed(tech, layer) {
        return Ok(Vec::new());
    }
    let cut = cut_of(tech, layer);
    let mut moving: Ordered<(String, String), Vec<(Footprint, Shape)>> = Ordered::new();
    for (f, shape) in before {
        if shape.layer == layer {
            moving
                .setdefault((f.x0.variable.clone(), f.y0.variable.clone()), Vec::new)
                .push((f.clone(), shape.clone()));
        }
    }
    let mut out = Vec::new();
    for (_, members) in moving.iter() {
        let rects: Vec<Rect> = members.iter().map(|(_, s)| s.rect).collect();
        for group in groups_of(&rects, cut)? {
            let found: Vec<(Footprint, Shape)> =
                group.iter().map(|&i| members[i].clone()).collect();
            let grects: Vec<Rect> = found.iter().map(|(_, s)| s.rect).collect();
            out.push(DrawnGroup {
                footprints: found.iter().map(|(f, _)| f.clone()).collect(),
                holders: found.iter().map(|(f, _)| f.owner.clone()).collect(),
                is_array: drawn_is_array(&grects, cut)?,
                crowded: crowded(&grects, cut)?,
            });
        }
    }
    Ok(out)
}

/// The pairs of `vias`, each a via's cuts on one cut layer, that the
/// arrays' rule holds there, those of `drawn` groups of cuts drawn before
/// the routing, which stand where they are, an array those of
/// `drawn_arrays` alone. Each proof of two apart in a stated order, as the
/// metric's trace and its work read it: each array, by name, against each
/// via as first met, then each two vias whose cuts make a block, by name.
fn arrays_near<S: Solver + Clone>(
    tech: &Tech,
    constraints: &mut Constraints<S>,
    vias: &Ordered<String, Vec<Footprint>>,
    cut: &Cut,
    drawn: &Ordered<String, Vec<(Footprint, Shape)>>,
    drawn_arrays: &BTreeSet<String>,
) -> Result<BTreeSet<BTreeSet<String>>, Error> {
    let n = i128::from(cut.array_cuts);
    let reach = cut.array_reach_nm;
    // Its cuts' box, a single cut's grown to two along either axis, as
    // every room's, but of cuts drawn before the routing.
    let boxed = |v: &str, fs: &[Footprint]| {
        let f = &fs[0];
        let mut grow = if fs.len() == 1 {
            floor_div_wide(i128::from(cut.size_nm) + i128::from(cut.space_nm) + 1, 2)
        } else {
            0
        };
        if drawn.get(v).is_some() {
            grow = 0;
        }
        let low = |e: fn(&Footprint) -> i128| fs.iter().map(e).min().expect("cuts");
        let high = |e: fn(&Footprint) -> i128| fs.iter().map(e).max().expect("cuts");
        Footprint {
            x0: Expr::new(&f.x0.variable, low(|g| g.x0.offset) - grow),
            y0: Expr::new(&f.y0.variable, low(|g| g.y0.offset) - grow),
            x1: Expr::new(&f.x1.variable, high(|g| g.x1.offset) + grow),
            y1: Expr::new(&f.y1.variable, high(|g| g.y1.offset) + grow),
            ..f.clone()
        }
    };
    let blocks: BTreeSet<&String> = vias
        .iter()
        .filter(|(_, fs)| is_block(fs))
        .map(|(v, _)| v)
        .collect();
    let mut arrays: BTreeSet<String> = blocks
        .iter()
        .filter(|v| {
            drawn.get(v.as_str()).is_none() && is_array(vias.get(v.as_str()).expect("a via"), cut)
        })
        .map(|v| (*v).clone())
        .collect();
    arrays.extend(drawn_arrays.iter().cloned());
    let boxes: HashMap<&String, Footprint> = vias.iter().map(|(v, fs)| (v, boxed(v, fs))).collect();
    // In i128: the reach and the grid may pass 64 bits together.
    let space = i128::from(reach) + i128::from(tech.grid());
    let near = |constraints: &mut Constraints<S>, a: &String, b: &String| {
        proofs::separated(constraints, &boxes[a], &boxes[b], space, None).map(|apart| !apart)
    };
    let mut found: BTreeSet<BTreeSet<String>> = BTreeSet::new();
    for a in &arrays {
        for (b, _) in vias.iter() {
            if b != a && near(constraints, a, b)? {
                found.insert(BTreeSet::from([a.clone(), b.clone()]));
            }
        }
    }
    let small: Vec<&String> = blocks.into_iter().collect();
    let mut joined: Vec<(usize, usize)> = Vec::new();
    for (i, a) in small.iter().enumerate() {
        for (j, b) in small.iter().enumerate().skip(i + 1) {
            if near(constraints, a, b)? {
                joined.push((i, j));
            }
        }
    }
    // The blocks that can stand within the reach of each other,
    // transitively, joined by a union-find with path halving.
    let mut parent: Vec<usize> = (0..small.len()).collect();
    fn root(parent: &mut [usize], mut v: usize) -> usize {
        while parent[v] != v {
            parent[v] = parent[parent[v]];
            v = parent[v];
        }
        v
    }
    for &(a, b) in &joined {
        let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
        parent[rb] = ra;
    }
    let mut count: HashMap<usize, i128> = HashMap::new();
    let mut comp_members: Ordered<usize, Vec<usize>> = Ordered::new();
    for (i, v) in small.iter().enumerate() {
        let r = root(&mut parent, i);
        *count.entry(r).or_default() += vias.get(v.as_str()).expect("a via").len() as i128;
        comp_members.setdefault(r, Vec::new).push(i);
    }
    let threshold = n * n;
    let mut held_comps: HashSet<usize> = HashSet::new();
    for (&r, &total) in &count {
        if total >= threshold {
            held_comps.insert(r);
        }
    }
    // Bridge and near-completion discovery on multi-cut block components:
    // - A non-block via `nb` adjacent to two blocks `bi, bj` whose boxes can
    //   stand within `2 * reach + span(nb) + grid` can physically bridge their
    //   block components into one mixed-array cluster (e.g., `3x4 + 1x1 + 1x3`
    //   = 16 cuts on GF180).
    // - Any bridged component whose block cuts + bridge capacity reach
    //   `n * n`, or stand within 2 cuts of `n * n` with reachable non-bridge
    //   neighbors supplying the rest (e.g., `3x4 + 1x3 + 1x1`), holds its
    //   internal block pairs, bridge pairs, and completing neighbor pairs.
    let non_blocks: Vec<&String> = vias
        .iter()
        .filter(|(_, fs)| !is_block(fs))
        .map(|(v, _)| v)
        .collect();
    let total_all_blocks: i128 = count.values().sum();
    let can_bridge = comp_members.len() >= 2
        && total_all_blocks + 2 * i128::try_from(comp_members.len() - 1).expect("a count") + 2
            >= threshold;
    let can_near = count
        .values()
        .any(|&total| total < threshold && total + 2 >= threshold);
    if !non_blocks.is_empty() && (can_bridge || can_near) {
        let nb_cap = |nb: &String| -> i128 {
            if drawn.get(nb.as_str()).is_some() {
                vias.get(nb.as_str()).expect("a via").len() as i128
            } else {
                2
            }
        };
        if !can_bridge {
            for (r, members) in comp_members.iter() {
                let total = count[r];
                if total >= threshold || total + 2 < threshold {
                    continue;
                }
                let mut extra_edges: Vec<(&String, &String)> = Vec::new();
                let mut extra_cap: i128 = 0;
                for &nb in &non_blocks {
                    let mut hit = false;
                    for &mi in members {
                        if near(constraints, small[mi], nb)? {
                            extra_edges.push((small[mi], nb));
                            hit = true;
                        }
                    }
                    if hit {
                        extra_cap += nb_cap(nb);
                    }
                }
                if total + extra_cap >= threshold {
                    held_comps.insert(*r);
                    for (b, nb) in extra_edges {
                        found.insert(BTreeSet::from([b.clone(), nb.clone()]));
                    }
                }
            }
        } else {
            let mut bparent = parent.clone();
            let mut nb_hits: Vec<Vec<usize>> = Vec::with_capacity(non_blocks.len());
            let mut bridge_edges: Vec<(usize, usize)> = Vec::new();
            for (nb_idx, &nb) in non_blocks.iter().enumerate() {
                let mut hits: Vec<usize> = Vec::new();
                for (bi, &b) in small.iter().enumerate() {
                    if near(constraints, b, nb)? {
                        hits.push(bi);
                    }
                }
                if hits.len() >= 2 {
                    let nb_box = &boxes[nb];
                    let nb_span = (nb_box.x1.offset - nb_box.x0.offset)
                        .max(nb_box.y1.offset - nb_box.y0.offset);
                    let bridge_space = 2 * i128::from(reach) + nb_span + i128::from(tech.grid());
                    let mut bridged_blocks: BTreeSet<usize> = BTreeSet::new();
                    for (hi, &bi) in hits.iter().enumerate() {
                        for &bj in &hits[hi + 1..] {
                            if root(&mut parent, bi) == root(&mut parent, bj) {
                                continue;
                            }
                            if !proofs::separated(
                                constraints,
                                &boxes[small[bi]],
                                &boxes[small[bj]],
                                bridge_space,
                                None,
                            )? {
                                let (ra, rb) = (root(&mut bparent, bi), root(&mut bparent, bj));
                                bparent[rb] = ra;
                                bridged_blocks.insert(bi);
                                bridged_blocks.insert(bj);
                            }
                        }
                    }
                    for bi in bridged_blocks {
                        bridge_edges.push((nb_idx, bi));
                    }
                }
                nb_hits.push(hits);
            }
            let mut bcomp_members: Ordered<usize, Vec<usize>> = Ordered::new();
            let mut bcomp_block_cuts: HashMap<usize, i128> = HashMap::new();
            for (i, v) in small.iter().enumerate() {
                let br = root(&mut bparent, i);
                *bcomp_block_cuts.entry(br).or_default() +=
                    vias.get(v.as_str()).expect("a via").len() as i128;
                bcomp_members.setdefault(br, Vec::new).push(i);
            }
            let mut bcomp_bridges: HashMap<usize, BTreeSet<usize>> = HashMap::new();
            let mut bcomp_bridge_edges: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
            for &(nb_idx, bi) in &bridge_edges {
                let br = root(&mut bparent, bi);
                bcomp_bridges.entry(br).or_default().insert(nb_idx);
                bcomp_bridge_edges.entry(br).or_default().push((nb_idx, bi));
            }
            for (br, members) in bcomp_members.iter() {
                let block_total = bcomp_block_cuts[br];
                let bridges = bcomp_bridges.get(br);
                let num_direct_comps = members
                    .iter()
                    .map(|&mi| root(&mut parent, mi))
                    .collect::<HashSet<_>>()
                    .len();
                // Joining `k` distinct direct block components requires at most
                // `k - 1` bridging non-blocks; never sum dozens of unrelated
                // floating signal vias that each independently touch the same
                // two block components.
                let bridge_cap: i128 = if num_direct_comps >= 2 {
                    let mut caps: Vec<i128> = bridges
                        .into_iter()
                        .flatten()
                        .map(|&nb_idx| nb_cap(non_blocks[nb_idx]))
                        .collect();
                    caps.sort_unstable_by(|a, b| b.cmp(a));
                    caps.into_iter().take(num_direct_comps - 1).sum()
                } else {
                    0
                };
                let base_total = block_total + bridge_cap;
                if base_total >= threshold {
                    for &mi in members {
                        held_comps.insert(root(&mut parent, mi));
                    }
                    if let Some(edges) = bcomp_bridge_edges.get(br) {
                        for &(nb_idx, bi) in edges {
                            found.insert(BTreeSet::from([
                                small[bi].clone(),
                                non_blocks[nb_idx].clone(),
                            ]));
                        }
                    }
                    continue;
                }
                if base_total + 2 < threshold {
                    continue;
                }
                let member_set: HashSet<usize> = members.iter().copied().collect();
                let mut extra_edges: Vec<(&String, &String)> = Vec::new();
                let mut extra_cap: i128 = 0;
                for (nb_idx, &nb) in non_blocks.iter().enumerate() {
                    if bridges.is_some_and(|bs| bs.contains(&nb_idx)) {
                        continue;
                    }
                    let mut hit = false;
                    for &mi in &nb_hits[nb_idx] {
                        if member_set.contains(&mi) {
                            extra_edges.push((small[mi], nb));
                            hit = true;
                        }
                    }
                    if hit {
                        extra_cap += nb_cap(nb);
                    }
                }
                if base_total + extra_cap >= threshold {
                    for &mi in members {
                        held_comps.insert(root(&mut parent, mi));
                    }
                    if let Some(edges) = bcomp_bridge_edges.get(br) {
                        for &(nb_idx, bi) in edges {
                            found.insert(BTreeSet::from([
                                small[bi].clone(),
                                non_blocks[nb_idx].clone(),
                            ]));
                        }
                    }
                    for (b, nb) in extra_edges {
                        found.insert(BTreeSet::from([b.clone(), nb.clone()]));
                    }
                }
            }
        }
    }
    let _ = &comp_members;
    for &(a, b) in &joined {
        let r = root(&mut parent, a);
        if held_comps.contains(&r) {
            found.insert(BTreeSet::from([small[a].clone(), small[b].clone()]));
        }
    }
    Ok(found)
}

/// The pairs of vias that the arrays' rule holds apart, selected before
/// the solve, on each cut layer whose array the descriptor describes, with
/// the cuts drawn before the routing (`before`, each where it moves with
/// its row and its frame, with its shape) as vias of their own, a group
/// each.
fn array_rule<S: Solver + Clone>(
    tech: &Tech,
    constraints: &mut Constraints<S>,
    footprints: &[Footprint],
    before: &[(Footprint, Shape)],
) -> Result<Clusters, Error> {
    let mut by: Ordered<String, Ordered<String, Vec<Footprint>>> = Ordered::new();
    for f in footprints {
        if arrayed(tech, &f.layer) {
            by.setdefault(f.layer.clone(), Ordered::new)
                .setdefault(f.owner.clone(), Vec::new)
                .push(f.clone());
        }
    }
    let mut earlier: Ordered<String, Vec<(Footprint, Shape)>> = Ordered::new();
    for (f, shape) in before {
        if arrayed(tech, &shape.layer) {
            earlier
                .setdefault(shape.layer.clone(), Vec::new)
                .push((f.clone(), shape.clone()));
        }
    }
    let mut clusters = Clusters::default();
    for (layer, routed) in by.iter() {
        let cut = cut_of(tech, layer);
        clusters.gaps.insert(
            layer.clone(),
            (
                cut.array_space_nm,
                i128::from(cut.array_reach_nm) + i128::from(tech.grid()),
            ),
        );
        for (v, fs) in routed.iter() {
            if tight(fs, cut.array_space_nm) {
                clusters.tight.insert((v.clone(), layer.clone()));
            }
        }
        let mut vias = routed.clone();
        let mut groups: Ordered<String, Vec<(Footprint, Shape)>> = Ordered::new();
        // Each group of one row's and one frame's, as they move.
        let mut moving: Ordered<(String, String), Vec<(Footprint, Shape)>> = Ordered::new();
        for (f, shape) in earlier.get(layer.as_str()).into_iter().flatten() {
            moving
                .setdefault((f.x0.variable.clone(), f.y0.variable.clone()), Vec::new)
                .push((f.clone(), shape.clone()));
        }
        for (_, members) in moving.iter() {
            let rects: Vec<Rect> = members.iter().map(|(_, s)| s.rect).collect();
            for group in groups_of(&rects, cut)? {
                let name = format!("$before:{}", groups.len());
                let found: Vec<(Footprint, Shape)> =
                    group.iter().map(|&i| members[i].clone()).collect();
                vias.insert(name.clone(), found.iter().map(|(f, _)| f.clone()).collect());
                groups.insert(name, found);
            }
        }
        // A group is an array where its own cuts make one as the decks count
        // them, or where a single 1-cut or 2-cut neighbor can complete one.
        let mut arrays: BTreeSet<String> = BTreeSet::new();
        for (name, members) in groups.iter() {
            let rects: Vec<Rect> = members.iter().map(|(_, s)| s.rect).collect();
            if drawn_is_array(&rects, cut)? {
                arrays.insert(name.clone());
            }
        }
        let near = arrays_near(tech, constraints, &vias, cut, &groups, &arrays)?;
        // The pairs in a stated order, by their vias sorted.
        let mut sorted: Vec<&BTreeSet<String>> = near.iter().collect();
        sorted.sort_by_key(|pair| pair.iter().cloned().collect::<Vec<String>>());
        for pair in sorted {
            let ours: Vec<&String> = pair
                .iter()
                .filter(|v| groups.get(v.as_str()).is_none())
                .collect();
            if ours.len() == 2 {
                clusters.pairs.insert((layer.clone(), pair.clone()));
            } else if ours.len() == 1 {
                let group = pair.iter().find(|v| *v != ours[0]).expect("a pair's group");
                let members = groups.get(group.as_str()).expect("a group");
                let held_key = (ours[0].clone(), layer.clone());
                let had = clusters.before.get(&held_key).cloned().unwrap_or_default();
                let rects: Vec<Rect> = members.iter().map(|(_, s)| s.rect).collect();
                let mut holders = had.holders.clone();
                holders.extend(members.iter().map(|(f, _)| f.owner.clone()));
                clusters.before.insert(
                    held_key,
                    Before {
                        holders,
                        crowded: had.crowded || crowded(&rects, cut)?,
                    },
                );
            }
        }
    }
    Ok(clusters)
}

/// `groups`, under another name in `array_rule`, whose groups are a map.
fn groups_of(rects: &[Rect], cut: &Cut) -> Result<Vec<Vec<usize>>, Error> {
    groups(rects, cut)
}

/// `spaces` with the vias that the arrays' rule holds apart, of each other
/// and of the cuts drawn `before` the routing, selected in the discovery
/// problem, which `constraints` hold now, held by the rooms of `choices`
/// (`selected`, `Clusters::held`): the graph's orders but `held`'s that
/// keep one of its vias' cuts apart from another's, or from a placed
/// object, are stated again with them; and the rule's selection, before
/// the rooms hold it, which the discovery reports.
#[allow(clippy::too_many_arguments)]
pub fn selected<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    graph: &Graph,
    spaces: &mut OrderSpaces<'_>,
    held: &[SpatialOrder],
    footprints: &[Footprint],
    choices: &[CutChoice],
    before: &[(Footprint, Shape)],
) -> Result<Clusters, Error> {
    let clustered = array_rule(spaces.tech, constraints, footprints, before)?;
    spaces.clustered = clustered.held(choices);
    let mut vias: BTreeSet<&String> = clustered
        .pairs
        .iter()
        .flat_map(|(_, pair)| pair.iter())
        .collect();
    vias.extend(clustered.before.iter().map(|((v, _), _)| v));
    for (i, order) in graph.orders.iter().enumerate() {
        if held.iter().any(|h| routing_ir::same_order(h, order)) {
            continue;
        }
        // `graph_rows::graph_orders` has refused unknown or empty order items
        // before the arrays' selection restates any of their differences.
        let touches = order.items.iter().any(|item| {
            spaces
                .extents
                .get(item.as_str())
                .unwrap_or_else(|| panic!("ordered object {item} has no extents"))
                .iter()
                .any(|f| vias.contains(&f.owner))
        });
        if touches {
            let label = routing_ir::labelled(order, i);
            for d in graph_rows::order_differences(spaces, order, &label)? {
                constraints.add(&d.before, &d.after, d.distance, &d.reason, &d.names, "")?;
            }
        }
    }
    Ok(clustered)
}

/// A gap a grid step past a layer's arrays' reach that `clustered`, a
/// pass's selection, holds past the 64 bits in which its message holds it,
/// refused (`gaps_held`), a restriction of the input
/// (decisions/routing.md, "The lowering's requests and its
/// results, ... are messages ..."): where the pass's discovery holds it,
/// which a decision and a drawing carry (assembly's `orders_opened`), after
/// the orders that the rule holds are stated and those that the graph
/// leaves open completed, whose differences the Constraints refuse past 64
/// bits first.
pub fn gaps_held(clustered: &Clusters) -> Result<(), Error> {
    for (layer, &(_, past)) in clustered.gaps.iter() {
        if i64::try_from(past).is_err() {
            return Err(Error::Layout(format!(
                "the gap a grid step past the arrays' reach on {layer}: {past} nm, past the 64 \
                 bits in which its message holds it"
            )));
        }
    }
    Ok(())
}

/// A Fault, the lowering's own, of the drawn `cuts`, each with its via's
/// name, where the PDK's decks would read some of them, with those drawn
/// `before` the lowering, as an array under its space and two of its vias,
/// or one of its vias and a group of those drawn before, stand nearer than
/// the gap that the arrays' rule asks (`check_clusters`): the rule's
/// selection before the solve didn't hold them. Refused, a request's
/// failure, where the decks' reading of them would pass the raster's
/// squares (`read`).
pub fn check_clusters(
    tech: &Tech,
    cuts: &[(String, Shape)],
    before: &[Shape],
) -> Result<(), Error> {
    let named = named_before(tech, before)?;
    let names: BTreeSet<String> = named.iter().map(|(n, _)| n.clone()).collect();
    let mut every: Vec<(String, Shape)> = cuts.to_vec();
    every.extend(named.iter().cloned());
    let asked = cluster_gaps(tech, &every, &names)?;
    let mut by: HashMap<(String, String), Vec<Rect>> = HashMap::new();
    for (owner, shape) in &every {
        by.entry((owner.clone(), shape.layer.clone()))
            .or_default()
            .push(shape.rect);
    }
    let mut unheld: Vec<(String, Vec<String>, i128)> = Vec::new();
    for ((layer, pair), gap) in asked.iter() {
        let reach = cut_of(tech, layer).array_reach_nm;
        let vias: Vec<&String> = pair.iter().collect();
        let empty = Vec::new();
        let rects = |v: &String| by.get(&(v.clone(), layer.clone())).unwrap_or(&empty);
        let held = rects(vias[0]).iter().all(|r| {
            rects(vias[1]).iter().all(|q| {
                if *gap <= i128::from(reach) {
                    // Squares compared exactly: a gap at most the reach is
                    // a grid step past it or the space, -2^64 at the least,
                    // whose square, 2^128, only a distance's square past
                    // 128 bits reaches.
                    let d = r.squared_distance(q);
                    match gap.unsigned_abs().checked_pow(2) {
                        Some(square) => d.is_none_or(|d| d >= square),
                        None => d.is_none(),
                    }
                } else {
                    let (gx, gy) = cut_gaps(r, q);
                    gx.max(gy) >= *gap
                }
            })
        });
        if !held {
            unheld.push((
                layer.clone(),
                vias.iter().map(|v| (*v).clone()).collect(),
                *gap,
            ));
        }
    }
    if unheld.is_empty() {
        return Ok(());
    }
    unheld.sort();
    let items: Vec<String> = unheld
        .iter()
        .map(|(layer, pair, gap)| {
            let vias: Vec<String> = pair.iter().map(|v| quoted(v)).collect();
            format!("({}, [{}], {gap})", quoted(layer), vias.join(", "))
        })
        .collect();
    Err(Error::Metric(metric::Error::Fault(format!(
        "{}'s decks would read the lowering's cuts as an array under its space, where the \
         arrays' rule held no gap between the vias, a fault of the lowering: [{}]",
        tech.name(),
        items.join(", ")
    ))))
}

#[cfg(test)]
#[path = "array_rule_tests.rs"]
mod tests;
