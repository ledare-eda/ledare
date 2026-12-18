// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the sign-off report records of a layout's cells, read of the cells'
//! message as a tree (`cell_tree::Tree`), with no Python
//! (proposals/done/layout_in_rust.md, step 15g1): the statements of the rows'
//! least figures and of gaps alike, each by its drawing's path; the G13
//! findings; the least-width lines, stated and not; and the end pads, each
//! cut that a `no_end_pads` statement excepts, each outcome of the end-pad
//! pass, and the ends of each such cut among the metal of the cell that it
//! is recorded under (`records`). They were signoff/main.py's, which step
//! 15g6b deleted, whose names each function's doc gives. The sign-off
//! program calls them (signoff/program).
//!
//! Each is recorded as main.py recorded it, in its order and each once
//! where it was once, and refused as it refused: a placement whose
//! transform passes 64 bits, where `_cells` composed it, before anything
//! else; then a least-width line's metal that the descriptor gives no
//! width, at the cell's first placement; then, in the end pads' order, a
//! named cut, a recorded cut or a landing moved past 64 bits, and the
//! end-pad reading's own errors, each where the Python first read it, the
//! metal of a cell read only where one of its records asks for its ends,
//! as `_Metal` was made.
//!
//! A cell's least-width lines and excepted cuts are read once, at its first
//! placement, and each cell's metal is packed once by layer, the ends at a
//! cut read once of it (`signoff_boxes::Boxes`), so that a cell placed many
//! times costs its records and their placements, not its shapes at each,
//! and an end costs the metal near it, not the layer's every rectangle.
//! What the Python did at every placement, which every placement records,
//! is done at every placement.

use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{EndPadStatus, NamedCut, RelaxationStatement, Shape as ShapeMessage};
use cell_tree::{Overflow, Tree, rect};
use geometry::{Empty, Rect, Transform};
use report_rust_proto::ledare::{
    EndPadFinding, EndPadLanding, G13LineFinding, SignoffReport, StatedGap, StatedGapsAlike,
    StatedLeastRows, StatedLeastWidth, StatedNoEndPad,
};
use signoff_boxes::Boxes;
use tech::Tech;

#[cfg(test)]
#[path = "records_tests.rs"]
mod tests;

#[cfg(test)]
thread_local! {
    /// The shapes that a cell's least widths and excepted cuts read, and
    /// the boxes and rectangles that the ends at cuts read, for the count
    /// tests.
    static COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The placements held at once, and the most held, for
    /// `a_deep_chain_placed_many_times_holds_one_path_at_a_time`.
    static HELD: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static PEAK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The cells' metal packed, and the ends read of it, not found read
    /// already, for `a_block_placed_many_times_reads_its_metal_once`.
    static METALS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static MISSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn bump(counter: &'static std::thread::LocalKey<std::cell::Cell<usize>>) {
    counter.with(|c| c.set(c.get() + 1));
}

#[cfg_attr(not(test), allow(unused_variables))]
fn counted(steps: usize) {
    #[cfg(test)]
    COUNT.with(|c| c.set(c.get() + steps));
}

/// Why the records weren't read, as the Python raised it: a coordinate past
/// 64 bits (OverflowError), one of the rules' errors (`tech::Error`, a
/// missing rule the Python's TechError), or an empty rectangle
/// (ValueError), which no record reaches.
#[derive(Debug, PartialEq)]
pub enum Failure {
    Overflow,
    Tech(tech::Error),
    Empty(Empty),
}

impl From<Overflow> for Failure {
    fn from(_: Overflow) -> Failure {
        Failure::Overflow
    }
}

impl From<tech::Error> for Failure {
    fn from(error: tech::Error) -> Failure {
        Failure::Tech(error)
    }
}

/// How far from a cut the end-pad reading looks: a line's far station 500
/// nm past it, and its corridor 1 um beside it (end_pads.rs' `REMOTE`,
/// `BESIDE`), with room for the metal that reaches them.
const END_REACH: i64 = 2000;

/// The transform that leaves a point where it is, Python's `Transform()`.
const IDENTITY: Transform = Transform {
    x: 0,
    y: 0,
    rotation: 0,
    mirror: false,
};

/// The path, in a cell, of the drawing `scope` of the cell at `path` in it,
/// `path` "" for the cell itself (layout/subcells.py's `within`).
fn within(path: &str, scope: &str) -> String {
    if path.is_empty() {
        scope.to_string()
    } else if scope.is_empty() {
        path.to_string()
    } else {
        format!("{path}/{scope}")
    }
}

/// The direction of `line`, as G13's end-pad pass gives its line's
/// (`EndPadOutcome.along`): "y" where it is taller than wide, else "x".
fn along(line: &Rect) -> &'static str {
    let width = i128::from(line.x1) - i128::from(line.x0);
    let height = i128::from(line.y1) - i128::from(line.y0);
    if height > width { "y" } else { "x" }
}

/// A rectangle as a record keeps it.
fn proto_rect(r: &Rect) -> cell_rust_proto::ledare::Rect {
    cell_rust_proto::ledare::Rect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    }
}

/// A cut as a record keeps it, its layer, its net and where it stands.
fn proto_cut(layer: &str, net: &str, r: &Rect) -> ShapeMessage {
    ShapeMessage {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: MessageField::some(proto_rect(r)),
        ..Default::default()
    }
}

/// A record's shape's layer, net and rectangle, an unset shape's all empty,
/// as cell.py read it; the tree refused every empty rectangle of a record.
fn shape_of(shape: Option<&ShapeMessage>) -> (&str, &str, Rect) {
    match shape {
        Some(s) => (&s.layer, &s.net, rect(s.rect.as_option())),
        None => ("", "", rect(None)),
    }
}

/// A cell's placement in the top: its path, its place among the cells made,
/// and where it stands (main.py's `_cells`). Each is held while a record
/// reads it, as a test counts.
struct Placement {
    path: Rc<str>,
    part: usize,
    to_top: Transform,
}

impl Placement {
    fn new((path, part, to_top): (Rc<str>, usize, Transform)) -> Placement {
        #[cfg(test)]
        HELD.with(|held| {
            let now = held.get() + 1;
            held.set(now);
            PEAK.with(|peak| peak.set(peak.get().max(now)));
        });
        Placement { path, part, to_top }
    }
}

#[cfg(test)]
impl Drop for Placement {
    fn drop(&mut self) {
        HELD.with(|held| held.set(held.get() - 1));
    }
}

/// Every placement of the tree's top, as `_cells` composed them, walked
/// again by each record, none kept past its turn, so that a deep chain
/// placed many times holds one path at a time, not every one; one past 64
/// bits the overflow, after which there are no more.
fn placements(tree: &Tree) -> impl Iterator<Item = Result<Placement, Overflow>> + '_ {
    tree.placed(0, "").map(|placed| placed.map(Placement::new))
}

/// The cells' records of `tree` on `tech`'s rules, as main.py recorded
/// them in a `SignoffReport`'s `stated_least_rows`, `stated_gaps_alike`,
/// `g13_lines`, `stated_least_widths`, `unstated_least_widths`,
/// `stated_no_end_pads`, `end_pad_landings` and `end_pads`, the report's
/// other fields unset.
pub fn records(tree: &Tree, tech: &Tech) -> Result<SignoffReport, Failure> {
    let mut found = SignoffReport::default();
    // Every placement, as `_cells` composed them, which every record walks:
    // one past 64 bits refused before anything is recorded, as `measure`'s
    // first walk of them raised.
    for placed in placements(tree) {
        placed?;
    }
    record_statements(&mut found, tree)?;
    record_g13_lines(&mut found, tree)?;
    record_least_widths(&mut found, tree, tech)?;
    record_end_pads(&mut found, tree, tech)?;
    Ok(found)
}

/// The statements of the rows' least figures and of gaps alike of each
/// cell placed and of each subcell that its drawing flattened, by the
/// drawing's path, each subcell's after its cell's (`measure`'s first
/// loop).
fn record_statements(found: &mut SignoffReport, tree: &Tree) -> Result<(), Failure> {
    for placed in placements(tree) {
        let Placement { path, part, .. } = &placed?;
        let geometry = tree.geometry(*part);
        let mut drawings = vec![(path.to_string(), &geometry.least_rows, &geometry.gaps_alike)];
        for scope in &geometry.subcells {
            let at = if path.is_empty() {
                scope.path.clone()
            } else {
                format!("{path}/{}", scope.path)
            };
            drawings.push((at, &scope.least_rows, &scope.gaps_alike));
        }
        for (at, least_rows, gaps_alike) in drawings {
            for stated in least_rows {
                found.stated_least_rows.push(StatedLeastRows {
                    path: at.clone(),
                    layers: stated.layers.clone(),
                    why: stated.why.clone(),
                    ..Default::default()
                });
            }
            for held in gaps_alike {
                found.stated_gaps_alike.push(StatedGapsAlike {
                    path: at.clone(),
                    why: held.why.clone(),
                    gaps: held
                        .gaps
                        .iter()
                        .map(|g| StatedGap {
                            upper: g.upper.clone(),
                            lower: g.lower.clone(),
                            width: g.width,
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                });
            }
        }
    }
    Ok(())
}

/// Each G13 finding of each cell, once, under the cell that found it, in
/// its frame, with the drawing that drew its line (main.py's
/// `record_g13_lines`): a cell's findings at its first placement, as each
/// later one found them recorded already.
fn record_g13_lines(found: &mut SignoffReport, tree: &Tree) -> Result<(), Failure> {
    let mut seen: HashSet<usize> = HashSet::new();
    let mut recorded: HashSet<(usize, &str, &str, Rect, i32, &str)> = HashSet::new();
    for placed in placements(tree) {
        let part = &placed?.part;
        if !seen.insert(*part) {
            continue;
        }
        let name = tree.name(*part);
        for finding in &tree.geometry(*part).g13_lines {
            let (layer, net, r) = shape_of(finding.line.as_option());
            let scope = finding.line.as_option().map_or("", |s| s.scope.as_str());
            if !recorded.insert((*part, net, layer, r, finding.kind.to_i32(), scope)) {
                continue;
            }
            found.g13_lines.push(G13LineFinding {
                cell: name.to_string(),
                net: net.to_string(),
                layer: layer.to_string(),
                line: MessageField::some(proto_rect(&r)),
                target_width_nm: finding.target_width_nm,
                drawn_width_nm: finding.drawn_width_nm,
                explanation: finding.explanation,
                why: finding.why.clone(),
                kind: finding.kind,
                scope: scope.to_string(),
                ..Default::default()
            });
        }
    }
    Ok(())
}

/// A least-width line of a cell's own, by its net, layer and rectangle,
/// with a drawing that drew it and that drawing's reason.
type LeastLine = (String, String, Rect, String, String);

/// A line of a cell's own by its net, layer and rectangle.
type Line<'g> = (&'g str, &'g str, Rect);

/// The first reason of `statements` that covers `net` on `layer`, by its
/// nets and its layers, "" where none does.
fn stated_why<'s>(statements: &'s [RelaxationStatement], net: &str, layer: &str) -> &'s str {
    statements
        .iter()
        .find(|stated| {
            !(!stated.nets.is_empty() && !stated.nets.iter().any(|n| n == net))
                && !(!stated.layers.is_empty() && !stated.layers.iter().any(|l| l == layer))
        })
        .map_or("", |stated| stated.why.as_str())
}

/// Each least-width metal line of `cell`'s own, with each drawing that drew
/// it, the cell's own or a flattened subcell's, and that drawing's reason,
/// once for each: the line is explained only where each drawing that drew
/// it states it, each by its own statements; else each drawing that
/// doesn't is given with no reason, and the others not at all (main.py's
/// `least_width_lines`). Refused at the first metal shape whose layer the
/// descriptor gives no width, as the Python read every shape before it
/// gave a line.
fn least_width_lines(tree: &Tree, tech: &Tech, cell: usize) -> Result<Vec<LeastLine>, Failure> {
    let geometry = tree.geometry(cell);
    let mut drawn_by: HashMap<&str, &[RelaxationStatement]> = HashMap::new();
    drawn_by.insert("", &geometry.least_widths);
    for scope in &geometry.subcells {
        drawn_by.insert(&scope.path, &scope.least_widths);
    }
    let rects = &tree.cells()[cell].rects;
    let mut at: HashMap<Line<'_>, usize> = HashMap::new();
    let mut lines: Vec<(Line<'_>, Vec<&str>)> = Vec::new();
    for (shape, r) in geometry.shapes.iter().zip(rects) {
        counted(1);
        if !tech.is_metal(&shape.layer) {
            continue;
        }
        let width = i128::from(r.x1) - i128::from(r.x0);
        let height = i128::from(r.y1) - i128::from(r.y0);
        if width.min(height) != i128::from(tech.width(&shape.layer)?) {
            continue;
        }
        let key = (shape.net.as_str(), shape.layer.as_str(), *r);
        let k = *at.entry(key).or_insert_with(|| {
            lines.push((key, Vec::new()));
            lines.len() - 1
        });
        lines[k].1.push(&shape.scope);
    }
    // A drawing's reason for a net on a layer, read once.
    let mut whys: HashMap<(&str, &str, &str), &str> = HashMap::new();
    let mut found = Vec::new();
    for ((net, layer, r), scopes) in lines {
        let mut unique: Vec<(&str, &str)> = Vec::new();
        let mut held: HashSet<&str> = HashSet::new();
        for scope in scopes {
            if held.insert(scope) {
                let why = *whys.entry((scope, net, layer)).or_insert_with(|| {
                    drawn_by
                        .get(scope)
                        .map_or("", |statements| stated_why(statements, net, layer))
                });
                unique.push((scope, why));
            }
        }
        let stated = unique.iter().all(|(_, why)| !why.is_empty());
        for (scope, why) in unique {
            if stated || why.is_empty() {
                found.push((
                    net.to_string(),
                    layer.to_string(),
                    r,
                    scope.to_string(),
                    why.to_string(),
                ));
            }
        }
    }
    Ok(found)
}

/// The least-width lines of each cell, once, under the cell whose drawing
/// it is and under the top, where the top places it, each in that cell's
/// frame and with its drawing by its path there, the stated among the
/// stated and the others among the unstated (main.py's
/// `record_least_widths`).
fn record_least_widths(found: &mut SignoffReport, tree: &Tree, tech: &Tech) -> Result<(), Failure> {
    let top = tree.name(0);
    let mut lines: HashMap<usize, Rc<Vec<LeastLine>>> = HashMap::new();
    let mut recorded: HashSet<(String, String, String, String, Rect, String)> = HashSet::new();
    for placed in placements(tree) {
        let Placement { path, part, to_top } = &placed?;
        let first = !lines.contains_key(part);
        let held = match lines.get(part) {
            Some(held) => held.clone(),
            None => {
                let read = Rc::new(least_width_lines(tree, tech, *part)?);
                lines.insert(*part, read.clone());
                read
            }
        };
        let mut owners: Vec<(&str, Transform, &str)> = Vec::new();
        // The cell's own records are its first placement's, which each
        // later one would record again.
        if first {
            owners.push((tree.name(*part), IDENTITY, ""));
        }
        if !path.is_empty() {
            owners.push((top, *to_top, path));
        }
        for (net, layer, line, scope, why) in held.iter() {
            for (owner, frame, at) in &owners {
                let r = frame.checked_rect(line).ok_or(Failure::Overflow)?;
                let drawer = within(at, scope);
                let key = (
                    owner.to_string(),
                    drawer.clone(),
                    net.clone(),
                    layer.clone(),
                    r,
                    why.clone(),
                );
                if !recorded.insert(key) {
                    continue;
                }
                let record = StatedLeastWidth {
                    cell: owner.to_string(),
                    net: net.clone(),
                    layer: layer.clone(),
                    line: MessageField::some(proto_rect(&r)),
                    why: why.clone(),
                    scope: drawer,
                    ..Default::default()
                };
                if why.is_empty() {
                    found.unstated_least_widths.push(record);
                } else {
                    found.stated_least_widths.push(record);
                }
            }
        }
    }
    Ok(())
}

/// A cut of a cell's own that a `no_end_pads` statement excepts on a
/// metal: the cut's place among the cell's shapes, the metal, and the
/// statement's reason.
type Excepted = (usize, String, String);

/// A drawing of a cell, its own or a flattened subcell's, as its `no_end_pads`
/// read it: its path, its statements, the cuts that its named vias drew, in
/// its own frame, and where it stands in the cell.
type Drawing<'g> = (
    &'g str,
    &'g [RelaxationStatement],
    &'g [NamedCut],
    Transform,
);

/// The cuts of `cell`'s own whose end pads on a metal a `no_end_pads`
/// statement excepts, each with the metal and the statement's reason, in
/// the cell's order of its shapes and statements, each excepted by the
/// statements of the drawing that drew it alone, where a statement names
/// the routing's vias, the cuts that they drew alone (main.py's
/// `excepted_end_pads`). The named cuts are moved into the cell's frame
/// before any cut is read, as the Python's generator read them first.
fn excepted_end_pads(tree: &Tree, tech: &Tech, cell: usize) -> Result<Vec<Excepted>, Failure> {
    let geometry = tree.geometry(cell);
    // The drawings by their paths, a later of a path in its place, as the
    // Python's dict kept them.
    let mut drawings: Vec<Drawing<'_>> =
        vec![("", &geometry.no_end_pads, &geometry.named_cuts, IDENTITY)];
    let mut place: HashMap<&str, usize> = HashMap::from([("", 0)]);
    for scope in &geometry.subcells {
        // The tree refused every turn of none of the four.
        let frame = Transform::checked(scope.x, scope.y, i64::from(scope.rotation), scope.mirror)
            .unwrap_or(IDENTITY);
        let drawing = (
            scope.path.as_str(),
            &scope.no_end_pads[..],
            &scope.named_cuts[..],
            frame,
        );
        match place.get(scope.path.as_str()) {
            Some(&k) => drawings[k] = drawing,
            None => {
                place.insert(&scope.path, drawings.len());
                drawings.push(drawing);
            }
        }
    }
    let mut named_vias: HashMap<(&str, &str, Rect), HashSet<&str>> = HashMap::new();
    for (scope, _, cuts, frame) in &drawings {
        for named in *cuts {
            let (layer, _, r) = shape_of(named.cut.as_option());
            let moved = frame.checked_rect(&r).ok_or(Failure::Overflow)?;
            named_vias
                .entry((scope, layer, moved))
                .or_default()
                .insert(&named.via);
        }
    }
    let none = HashSet::new();
    let rects = &tree.cells()[cell].rects;
    let mut found = Vec::new();
    for (k, (shape, r)) in geometry.shapes.iter().zip(rects).enumerate() {
        counted(1);
        if !tech.is_cut(&shape.layer) {
            continue;
        }
        let statements = place
            .get(shape.scope.as_str())
            .map_or(&[][..], |&d| drawings[d].1);
        let vias = named_vias
            .get(&(shape.scope.as_str(), shape.layer.as_str(), *r))
            .unwrap_or(&none);
        for metal in tech.end_pad_layers(&shape.layer)? {
            for stated in statements {
                if (!stated.nets.is_empty() && !stated.nets.contains(&shape.net))
                    || (!stated.layers.is_empty() && !stated.layers.contains(metal))
                {
                    continue;
                }
                if !stated.at.is_empty() && !stated.at.iter().any(|at| vias.contains(at.as_str())) {
                    continue;
                }
                found.push((k, metal.clone(), stated.why.clone()));
            }
        }
    }
    Ok(found)
}

/// An end of a narrow line at a cut: its direction, "x" or "y", and the
/// drawings whose metal draws it, sorted.
type End = (&'static str, BTreeSet<String>);

/// The conductors of a cell and of the cells in it, a cut's landings'
/// layers, where they stand in it, each with the path of the drawing that
/// drew it, packed by layer, so that the ends at a cut are read among them
/// all, as the deck reads the assembled cell; and of each block that a
/// flattened subcell placed, by its path, the subcell's path in the cell
/// that places the block, the deepest's where subcells nest (main.py's
/// `_Metal`).
struct Metal {
    /// Each layer's rectangles, sorted from the left, a tie in the flat
    /// order, packed, with their drawings in that order.
    layers: HashMap<String, (Boxes, Vec<String>)>,
    /// Global connected-component ID for each rectangle of a layer, built
    /// lazily on the first `ends` call for that layer so remote bridges
    /// outside `END_REACH` still connect a cut's landing to its far station,
    /// matching the merged polygon that the DMF.5 deck reads.
    components: HashMap<String, Vec<usize>>,
    placers: HashMap<String, String>,
    read: HashMap<(String, Rect, String), Rc<Vec<End>>>,
}

/// Assigns a connected-component ID to each rectangle in `rects` under edge-
/// or corner-touching adjacency (`a.x0 <= b.x1 && ...`), deduplicating
/// coincident rectangles so even dense overlapping layers run in `O(N log N)`.
fn layer_components(rects: &[Rect]) -> Vec<usize> {
    let touches = |a: &Rect, b: &Rect| a.x0 <= b.x1 && b.x0 <= a.x1 && a.y0 <= b.y1 && b.y0 <= a.y1;
    let inverted = |r: &Rect| r.x0 > r.x1 || r.y0 > r.y1;
    let mut unique: Vec<Rect> = Vec::new();
    let mut by_rect: HashMap<Rect, usize> = HashMap::new();
    let mut of_rect: Vec<usize> = Vec::with_capacity(rects.len());
    for &r in rects {
        let id = *by_rect.entry(r).or_insert_with(|| {
            let id = unique.len();
            unique.push(r);
            id
        });
        of_rect.push(id);
    }
    let m = unique.len();
    let ordinary: Vec<usize> = (0..m).filter(|&i| !inverted(&unique[i])).collect();
    let mut ord_id: Vec<Option<usize>> = vec![None; m];
    for (idx, &u) in ordinary.iter().enumerate() {
        ord_id[u] = Some(idx);
    }
    let boxes: Vec<Rect> = ordinary.iter().map(|&u| unique[u]).collect();
    let mut taking = meeting::Taking::new(&boxes);
    let mut apart: Vec<usize> = (0..m).filter(|&i| inverted(&unique[i])).collect();
    let mut comp_of_unique = vec![usize::MAX; m];
    let mut next_comp = 0usize;
    for seed in 0..m {
        if comp_of_unique[seed] != usize::MAX {
            continue;
        }
        let cid = next_comp;
        next_comp += 1;
        comp_of_unique[seed] = cid;
        if let Some(id) = ord_id[seed] {
            taking.remove(id);
        }
        let mut stack = vec![seed];
        while let Some(u) = stack.pop() {
            let r = unique[u];
            if inverted(&r) {
                for id in taking.meeting(&meeting::spanned(&r)) {
                    let v = ordinary[id];
                    if comp_of_unique[v] == usize::MAX && touches(&unique[v], &r) {
                        taking.remove(id);
                        comp_of_unique[v] = cid;
                        stack.push(v);
                    }
                }
            } else {
                for id in taking.take(&r) {
                    let v = ordinary[id];
                    if comp_of_unique[v] == usize::MAX {
                        comp_of_unique[v] = cid;
                        stack.push(v);
                    }
                }
            }
            apart.retain(|&v| {
                if comp_of_unique[v] == usize::MAX && touches(&unique[v], &r) {
                    comp_of_unique[v] = cid;
                    stack.push(v);
                    false
                } else {
                    comp_of_unique[v] == usize::MAX
                }
            });
        }
    }
    of_rect.into_iter().map(|u| comp_of_unique[u]).collect()
}

impl Metal {
    /// The metal of the cell made at `root`, refused where a shape of it
    /// moves past 64 bits, as `Cell.flat` refused it.
    fn new(tree: &Tree, tech: &Tech, root: usize) -> Result<Metal, Failure> {
        #[cfg(test)]
        bump(&METALS);
        let mut by_layer: HashMap<String, Vec<(Rect, String)>> = HashMap::new();
        for flat in tree.flat(root) {
            let flat = flat?;
            let shape = flat.message(tree);
            if !tech.is_cut(&shape.layer) {
                by_layer
                    .entry(shape.layer.clone())
                    .or_default()
                    .push((flat.rect, within(&flat.path, &shape.scope)));
            }
        }
        let mut placers = HashMap::new();
        for (at, placed) in tree.walk(root, "") {
            let mut scopes: Vec<_> = tree.geometry(placed).subcells.iter().collect();
            scopes.sort_by_key(|scope| scope.path.matches('/').count());
            for scope in scopes {
                for name in &scope.instances {
                    placers.insert(within(&at, name), scope.path.clone());
                }
            }
        }
        let layers = by_layer
            .into_iter()
            .map(|(layer, mut found)| {
                found.sort_by_key(|(r, _)| r.x0);
                let (rects, drawers): (Vec<Rect>, Vec<String>) = found.into_iter().unzip();
                (layer, (Boxes::new(rects), drawers))
            })
            .collect();
        Ok(Metal {
            layers,
            components: HashMap::new(),
            placers,
            read: HashMap::new(),
        })
    }

    /// The drawing at `path` in the cell, with the drawings that it is
    /// within: each block that a flattened subcell placed after the
    /// subcell's path, so that "X1", which the subcell `held` placed, is
    /// "held/X1".
    fn drawing(&self, path: &str) -> String {
        let mut found: Vec<&str> = Vec::new();
        let mut at = String::new();
        if !path.is_empty() {
            for name in path.split('/') {
                at = within(&at, name);
                if let Some(placer) = self.placers.get(&at) {
                    found.push(placer);
                }
                found.push(name);
            }
        }
        found.join("/")
    }

    /// Whether the drawing at the path `drawer` in the cell is within the
    /// drawing at `drawing`: it, or what it places or flattened, a block
    /// that a subcell of it placed among them; every drawing is within the
    /// cell's own, "".
    fn inside(&self, drawer: &str, drawing: &str) -> bool {
        if drawing.is_empty() {
            return true;
        }
        let (drawer, drawing) = (self.drawing(drawer), self.drawing(drawing));
        drawer == drawing
            || drawer
                .strip_prefix(drawing.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
    }

    /// The ends of narrow lines of `metal` at the cut `cut` of `cut_layer`
    /// among the cell's conductors, as the end-pad reading reads them
    /// (`end_pads::candidates_at_cut`), each by its direction with the
    /// drawings whose metal draws it, standing at its far station
    /// (`relaxed_fill::draws_end`); read once of each cut, an error each
    /// time, as the Python kept no error.
    fn ends(
        &mut self,
        tech: &Tech,
        cut_layer: &str,
        cut: &Rect,
        metal: &str,
    ) -> Result<Rc<Vec<End>>, Failure> {
        let key = (cut_layer.to_string(), *cut, metal.to_string());
        if let Some(found) = self.read.get(&key) {
            return Ok(found.clone());
        }
        #[cfg(test)]
        bump(&MISSES);
        let around = match cut.checked_grown(END_REACH, END_REACH) {
            None => return Err(Failure::Overflow),
            Some(Err(empty)) => return Err(Failure::Empty(empty)),
            Some(Ok(around)) => around,
        };
        let mut found: Vec<End> = Vec::new();
        if let Some((boxes, drawers)) = self.layers.get(metal) {
            let (near, steps) = boxes.counted(&around);
            counted(steps);
            let rects = boxes.rects();
            let comp_ids = self
                .components
                .entry(metal.to_string())
                .or_insert_with(|| layer_components(rects));
            let overlaps_cut =
                |r: &Rect| r.x0 < cut.x1 && cut.x0 < r.x1 && r.y0 < cut.y1 && cut.y0 < r.y1;
            let mut seed_comps: Vec<usize> = Vec::new();
            let mut seen_comps: HashSet<usize> = HashSet::new();
            for &k in &near {
                if overlaps_cut(&rects[k]) {
                    let cid = comp_ids[k];
                    if seen_comps.insert(cid) {
                        seed_comps.push(cid);
                    }
                }
            }
            for cid in seed_comps {
                let comp_near: Vec<usize> = near
                    .iter()
                    .copied()
                    .filter(|&k| comp_ids[k] == cid)
                    .collect();
                let comp_rects: Vec<Rect> = comp_near.iter().map(|&k| rects[k]).collect();
                for candidate in
                    end_pads::candidates_among(tech, cut_layer, cut, metal, || vec![comp_rects])?
                {
                    let drawn: BTreeSet<String> = comp_near
                        .iter()
                        .filter(|&&k| relaxed_fill::draws_end(&rects[k], &candidate.line, cut))
                        .map(|&k| drawers[k].clone())
                        .collect();
                    found.push((along(&candidate.line), drawn));
                }
            }
        }
        let found = Rc::new(found);
        self.read.insert(key, found.clone());
        Ok(found)
    }
}

/// The metal of each cell that a record asks for, by its place, made when
/// first asked.
struct Metals<'t> {
    tree: &'t Tree,
    tech: &'t Tech,
    made: HashMap<usize, Metal>,
}

impl Metals<'_> {
    fn of(&mut self, root: usize) -> Result<&mut Metal, Failure> {
        Ok(match self.made.entry(root) {
            Entry::Occupied(made) => made.into_mut(),
            Entry::Vacant(asked) => asked.insert(Metal::new(self.tree, self.tech, root)?),
        })
    }
}

/// Where the end pads' records go, and what each has recorded.
struct EndPads<'f> {
    found: &'f mut SignoffReport,
    recorded: HashSet<(String, String, String, String, Rect, String)>,
    landed: HashSet<(String, String, String, Rect, &'static str, String)>,
}

impl EndPads<'_> {
    /// The ends of a cut of `layer` and `net`, standing at `r` in the cell
    /// made at `root`, which is recorded under `owner`, on `metal`, each
    /// with each drawing that draws it, once.
    #[allow(clippy::too_many_arguments)]
    fn land(
        &mut self,
        metals: &mut Metals<'_>,
        owner: &str,
        root: usize,
        (layer, net): (&str, &str),
        r: &Rect,
        metal: &str,
    ) -> Result<(), Failure> {
        let tech = metals.tech;
        let ends = metals.of(root)?.ends(tech, layer, r, metal)?;
        for (along, drawers) in ends.iter() {
            for drawer in drawers {
                let end = (
                    owner.to_string(),
                    layer.to_string(),
                    metal.to_string(),
                    *r,
                    *along,
                    drawer.clone(),
                );
                if !self.landed.insert(end) {
                    continue;
                }
                self.found.end_pad_landings.push(EndPadLanding {
                    cell: owner.to_string(),
                    cut: MessageField::some(proto_cut(layer, net, r)),
                    metal: metal.to_string(),
                    along: along.to_string(),
                    scope: drawer.clone(),
                    ..Default::default()
                });
            }
        }
        Ok(())
    }
}

/// The end pads of each cell, under the cell whose drawing it is and under
/// the top, where the top places it, each in that cell's frame and with the
/// drawing that drew or judged it by its path there (`StatedNoEndPad.scope`):
/// each cut whose end pads a `no_end_pads` statement excepts
/// (`excepted_end_pads`); each outcome of the end-pad pass; and the ends of
/// each such cut, on the statement's or the outcome's metal, as the end-pad
/// reading reads them among all the metal of the cell recorded under, the
/// top's every block's under the top, each with each drawing whose metal
/// draws it (`EndPadLanding`, `relaxed_fill::draws_end`), so that a reader
/// asks evidence of every end there, one that no outcome judged among them
/// (main.py's `record_end_pads`).
///
/// An outcome is recorded with its line's direction, which, where its cell
/// doesn't record one, is that of the one end there that the outcome's own
/// drawing draws, if it draws one, in the cell whose pass judged it, turned
/// with each frame that it is recorded in. An outcome that left its end
/// without a pad, but for one already covered, is recorded under a cell only
/// where that cell's metal reads its end, by its direction, or, where it has
/// none, an end, that no drawing outside the one that judged it draws, a
/// block that a flattened subcell placed within the subcell's
/// (`Metal::inside`): a block's outcome carried up to its parent, or a
/// subcell's into its placer, is of an end that the drawing above may cover
/// or change, reaching its far station, and then its reason explains no end
/// there, which that drawing didn't judge. A reader matches a statement to
/// an end by them, never by the cut alone, as several drawings may draw the
/// ends of one cut, a parent's metal at a block's cut among them
/// (guidelines.py, `_end_reasons`).
fn record_end_pads(found: &mut SignoffReport, tree: &Tree, tech: &Tech) -> Result<(), Failure> {
    let mut metals = Metals {
        tree,
        tech,
        made: HashMap::new(),
    };
    let mut pads = EndPads {
        found,
        recorded: HashSet::new(),
        landed: HashSet::new(),
    };
    let mut excepted: HashMap<usize, Rc<Vec<Excepted>>> = HashMap::new();
    let top = tree.name(0);
    for placed in placements(tree) {
        let Placement { path, part, to_top } = &placed?;
        let part = *part;
        let mut owners: Vec<(&str, Transform, &str, usize)> =
            vec![(tree.name(part), IDENTITY, "", part)];
        if !path.is_empty() {
            owners.push((top, *to_top, path, 0));
        }
        let cuts = match excepted.get(&part) {
            Some(cuts) => cuts.clone(),
            None => {
                let read = Rc::new(excepted_end_pads(tree, tech, part)?);
                excepted.insert(part, read.clone());
                read
            }
        };
        let geometry = tree.geometry(part);
        for (k, metal, why) in cuts.iter() {
            let shape = &geometry.shapes[*k];
            let own = tree.cells()[part].rects[*k];
            for &(owner, frame, at, root) in &owners {
                let r = frame.checked_rect(&own).ok_or(Failure::Overflow)?;
                let scope = within(at, &shape.scope);
                let key = (
                    owner.to_string(),
                    shape.layer.clone(),
                    scope.clone(),
                    metal.clone(),
                    r,
                    why.clone(),
                );
                if pads.recorded.insert(key) {
                    pads.found.stated_no_end_pads.push(StatedNoEndPad {
                        cell: owner.to_string(),
                        net: shape.net.clone(),
                        metal: metal.clone(),
                        cut: MessageField::some(proto_cut(&shape.layer, &shape.net, &r)),
                        why: why.clone(),
                        scope,
                        ..Default::default()
                    });
                }
                pads.land(
                    &mut metals,
                    owner,
                    root,
                    (&shape.layer, &shape.net),
                    &r,
                    metal,
                )?;
            }
        }
        for outcome in &geometry.end_pad_outcomes {
            let (layer, net, cut) = shape_of(outcome.cut.as_option());
            let padless = !is_padded(outcome.status);
            let mut direction = outcome.along.as_str();
            if padless && direction.is_empty() {
                // The direction of the one end at the cut that the
                // outcome's own drawing draws, in the cell whose pass
                // judged it, before any cell above reads it: none where it
                // draws none or more, never another drawing's end.
                let ends = metals.of(part)?.ends(tech, layer, &cut, &outcome.metal)?;
                let own: Vec<&str> = ends
                    .iter()
                    .filter(|(_, drawers)| drawers.contains(&outcome.scope))
                    .map(|(along, _)| *along)
                    .collect();
                if let [only] = own[..] {
                    direction = only;
                }
            }
            for &(owner, frame, at, root) in &owners {
                let r = frame.checked_rect(&cut).ok_or(Failure::Overflow)?;
                let scope = within(at, &outcome.scope);
                // The cut's ends on the metal, among the assembled metal, so
                // that an end that no outcome judged needs its own evidence
                // too.
                pads.land(&mut metals, owner, root, (layer, net), &r, &outcome.metal)?;
                let mut turned = direction;
                if !turned.is_empty() && frame.rotation % 180 != 0 {
                    turned = if turned == "y" { "x" } else { "y" };
                }
                if padless {
                    // An end left without a pad stands where the metal of
                    // the cell recorded under still reads it as the drawing
                    // that judged it read it, by its direction, or where it
                    // has none any end, which no drawing outside that one
                    // draws (`Metal::inside`).
                    let metal = metals.of(root)?;
                    let ends = metal.ends(tech, layer, &r, &outcome.metal)?;
                    let judged: HashSet<&str> = ends
                        .iter()
                        .filter(|(_, drawers)| drawers.iter().all(|d| metal.inside(d, &scope)))
                        .map(|(along, _)| *along)
                        .collect();
                    if judged.is_empty() || (!turned.is_empty() && !judged.contains(turned)) {
                        continue;
                    }
                }
                pads.found.end_pads.push(EndPadFinding {
                    cell: owner.to_string(),
                    cut: MessageField::some(proto_cut(layer, net, &r)),
                    metal: outcome.metal.clone(),
                    status: outcome.status,
                    why: outcome.why.clone(),
                    along: turned.to_string(),
                    scope,
                    ..Default::default()
                });
            }
        }
    }
    Ok(())
}

/// Whether `status` represents an end that has a pad (drawn or already covered
/// by existing metal). Unspecified and unrecognized wire values return `false`
/// so they fail closed as padless.
fn is_padded(status: EnumValue<EndPadStatus>) -> bool {
    matches!(
        status.as_known(),
        Some(EndPadStatus::END_PAD_DRAWN | EndPadStatus::END_PAD_ALREADY_COVERED)
    )
}
