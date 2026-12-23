// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows' places one above the other ([`native_offsets`]), and the
//! implants and wells over them once placed ([`edged`]).
//!
//! [`native_offsets`] gives each row, bottom up, the y it is moved by from
//! its own coordinates (turned as placed), on the grid, the bottom row's 0.
//! The gap between two rows is from the lower row's `top` to the upper's
//! `bottom` (a row's extent, which routing starts beyond), and a row is as
//! close above the one below as all of these allow:
//!
//! * the gap asked for below it: native placement's stated gap
//!   (`Layout.place_rows`);
//! * the rules between their shapes: the space of a layer, and the rules
//!   between two layers, from the highest edge of each layer's shapes in
//!   the row below to the lowest edge of each in the row above, wherever
//!   they are across (the space between rows doesn't depend on their
//!   shapes' x);
//! * the implants and wells, which aren't among the rows' shapes: from a
//!   row's diffusion (`mos::Row::active`), its implant reaches as far as it
//!   encloses the diffusion and, for transistors, as far along the gates'
//!   poly as the other implant must keep off it, and its well as far as it
//!   encloses the diffusion; two rows of different implants, or one in a
//!   well and one not, keep their diffusion far enough apart for both;
//!   where p+ implant keeps off poly contacts, every row's heads also keep
//!   that clearance from its neighbours' enclosed p-diffusion or p-taps;
//! * a new well keeps the space of wells from the last one below, as if
//!   they were on different nets;
//! * a tap of more than one row of contacts (`tap(..., contact_rows=n)`),
//!   on a PDK whose contacts keep a larger space in an array, keeps its
//!   neighbours' contacts the array's pitch from its own where it is long
//!   enough for an array ([`tap_array_gap`]).
//!
//! A passive row (a `passives::Drawing`, a resistor row or a capacitor row
//! of native placement) draws its own implants and markers, if any, and
//! stacks among the rows by the rules between its shapes and theirs,
//! implants and wells included, on every layer that has a rule, as above,
//! and by its drawing's own clearance (`passives::Drawing::clearance`): the
//! largest space that a resistor row's markers ask, which every other
//! row's shapes, its implant and its well among them, keep from the
//! drawing's bounding box; or a capacitor's bottom plate's space from other
//! metal of its layer, which the other row's shapes on that layer keep from
//! it, as the lowering keeps it from the row's bound, its top plates kept
//! from the layers that they must not straddle. Two passive rows keep each
//! one's clearance so. It keeps all of that from every row below it and
//! every row above it, not its neighbours' alone, where no row of cells
//! stands between them ([`beyond_passives`]), as a thin row between two
//! rows leaves them as near each other as its height. It ends the runs of
//! rows of one implant and of rows in a well, as a row of another implant
//! does, so that the rows' implants and wells reach past their diffusion
//! only by their own enclosures there.
//!
//! A row of cells ([`Cells`], rows/instances.rs) ends those runs alike, and
//! stacks by the rules between its cells' shapes and the other rows' where
//! they stand across (`spacing::clearance_above`), as its cells stand side
//! by side by them, not by each layer's highest and lowest edges whatever
//! their place across, which would keep cells of irregular outline apart
//! by what doesn't face; its envelope is its cells' boxes, which a gap
//! keeps apart from the other row's. It keeps them from every row below
//! from which a row of cells may leave it nearer than its neighbour
//! ([`faced`]), but those further beneath it than any of these rules
//! reaches, which ask it no higher ([`Window`]); a row of transistors' or taps' implant and well face it as
//! [`edged`] draws them, across the frame's rows ([`Across`]); each pair of
//! shapes that face keeps the largest space that any rule asks between
//! their layers, as cells keep it at a seam (`seams::clearance_above`);
//! and cuts that face across the seam, on a layer whose PDK holds an
//! array's further apart, keep the array's reach, every layer checked
//! again at each move ([`clear_of_arrays`]). The metal of the pins that a
//! meet joins, in the two rows, each pin's conductor on its layer, keeps
//! no space from each other, so that two rows of cells stand edge to edge
//! where only those face (`Cells::joins`). Two rows of cells stand edge to
//! edge, across a gap
//! that a statement pins at 0, where every two of their cells that face
//! abut there ([`native_offsets_abutting`]).
//!
//! A row's kind (`mos::Row::kind`) says what it needs: NMOS rows and well
//! taps are on n+ implant ("nplus") and the others on p+ ("pplus"), taps'
//! diffusion is "tap" and transistors' "diff", and PMOS rows and well taps
//! are in an n-well (`checking::in_well`). [`edged`] draws
//! each run of rows of one implant under one implant shape, meeting the
//! runs below and above halfway, and each run of rows in a well in one
//! n-well, both across all the rows' diffusion and past it by their
//! enclosure. Where the PDK keeps p+ implant off poly contacts, that
//! implant is split into bands that keep clear of every row's gate
//! contacts, dropping bands without diffusion. The bands span the rows, so
//! no notch is cut into the implant.
//!
//! Every answer is that of the Python that this replaced
//! (proposals/done/rows_in_rust.md): lengths are whole nm, divided as
//! Python's `//` divides them; the layers' highest and lowest edges are
//! kept in the order that Python's dicts kept them, so that a rule that
//! fails fails first where Python's did; and the shapes come in the order
//! that Python made them. An edge of an implant or a well is set by a row
//! given ([`Setter`]), which native placement reads by where it was given.

use std::collections::{BTreeMap, BTreeSet};

use devices::mos;
use devices::passives::Drawing;
use devices::{Rect, Shape, ceil, floor};
use pdk_rust_proto::ledare::Cut;
use placed::Gap;
use tech::{LeastRows, Tech};

use crate::checking::in_well;
use crate::{Error, Result, difference, least, most, seams, sum};

/// A row as stacking sees it: a row of transistors or taps, a passive
/// row's drawing, or a row of cells.
///
// One per row, in a Vec, made once per call: a box would cost an
// allocation each for no saving.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stacked {
    Row(mos::Row),
    Drawing(Drawing),
    Cells(Cells),
}

/// A row of cells as stacking reads it (rows/instances.rs): its cells'
/// shapes, every one at every depth, on the layout's nets; its box, its
/// cells' boxes', which is its envelope; of its shapes by index, the meets
/// that join each, the metal of the meets' pins (`instances::pin_metal`),
/// to that of the same meets in a neighbouring row of cells, which keep no
/// space between them; of its shapes by index, the `exclude_fill` group of
/// each fill marker of a cell in one (`instances::Fills`), which keeps no
/// space from another cell's of its group and layer, as the layout merges
/// them over the gap between them; and its cells' boxes, each with whether
/// its cell abuts its neighbours at its top and at its bottom where it
/// stands ([`CellBox`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cells {
    pub shapes: Vec<Shape>,
    pub bbox: Rect,
    pub joins: BTreeMap<usize, BTreeSet<usize>>,
    pub fills: BTreeMap<usize, usize>,
    pub boxes: Vec<CellBox>,
}

/// A cell of a row of cells as stacking reads it: its box, whether its
/// cell states that it abuts its neighbours at the box's top and at its
/// bottom, its own edges where its placement puts them
/// (`instances::Placed::abutting`), and its shapes, which a seam between
/// it and a cell that abuts it reads ([`seam_holds`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellBox {
    pub bbox: Rect,
    pub top: bool,
    pub bottom: bool,
    pub shapes: Vec<Shape>,
}

/// Of `rects`, each one's piece, by the index of one rectangle of it
/// (`placed::cell_rules::pieces`).
pub(crate) use placed::cell_rules::pieces;

/// Of `shapes`, each one's wide space, 0 where it is of no wide metal, the
/// space that its object keeps on its layer, of `m1` to `m5` or a cut between
/// them ([`crate::instances::Open`]): on a layer with a
/// wide-metal rule (`Layer.wide_width_nm`), a piece of the shapes, those
/// that touch or overlap one another, corner to corner too, is wide metal
/// where its box spans [`wide_from`] or more both ways, and each of its
/// shapes keeps other metal on its layer the rule's `wide_space_nm`. The
/// box of a piece spans at least as much as any part of the merged metal
/// that the decks measure, so that a piece that holds a wide part is wide,
/// a stub of it too, as gf180mcuD's MT.2b holds a wide plate wide where a
/// short stub leaves it (third_party/drc/gf180mcuD/sections/metal.drc), though
/// `spacing::obstacles_of` sizes each rectangle by its own width; and a
/// piece that holds none, an L of narrow wires, is taken for wide metal
/// too where its box spans so much: more than the decks ask, never less.
pub(crate) fn wide_metal(tech: &Tech, shapes: &[Shape]) -> Result<Vec<i64>> {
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
/// metal for wide ([`wide_metal`]): the descriptor's `wide_width_nm`, the
/// least width that the sign-off decks hold wide, as the lowering's orders
/// and its proof read it (`Tech::wide_space`): on sky130A 3.000 um,
/// inclusive, as the DRC package's own deck reads the manual's HugeM
/// (third_party/drc/sky130A/sections/magic_metal.drc), and on gf180mcuD 10.005 um, the
/// least on the grid past its "wider than 10 um". None for a layer that
/// isn't metal or has no wide-metal rule.
pub(crate) fn wide_from(tech: &Tech, layer: &str) -> Result<Option<i64>> {
    if !tech.is_metal(layer) {
        return Ok(None);
    }
    let width = tech.layer(layer)?.wide_width_nm;
    Ok((width > 0).then_some(width))
}

/// Of `shapes`, a cell's, the space that other shapes keep from each one,
/// which no turn changes: its layer's drawn space and more for wide metal
/// as `spacing::obstacles_of` sizes each rectangle; a piece of wide metal's
/// wide space, whichever way the cell turns ([`wide_metal`]); and a MIM
/// capacitor's bottom plate's space from other metal, every shape of the
/// plate's piece ([`bottom_plates`]).
pub(crate) fn own_spaces(tech: &Tech, least_rows: LeastRows, shapes: &[Shape]) -> Result<Vec<i64>> {
    let wide = wide_metal(tech, shapes)?;
    let bottom = bottom_plates(tech, shapes);
    Ok(
        spacing::obstacles_of(tech, &spacing_shapes(shapes), least_rows)?
            .into_iter()
            .take(shapes.len())
            .zip(wide)
            .zip(bottom)
            .map(|((o, wide), bottom)| o.space.max(wide).max(bottom))
            .collect(),
    )
}

/// Of `shapes`, a cell's, the space that the routing's shapes of each one's
/// own net keep from it, which no turn changes
/// ([`crate::instances::Open::net_space`]): what the decks ask between two
/// shapes of its layer whatever their nets, its layer's least space
/// (`spacing::layer_space`), and more from wide metal, by the rectangle's
/// own width as `spacing::obstacles_of` sizes it and by its piece
/// ([`wide_metal`]), as gf180mcuD's M*.2a and M*.2b check them; and a MIM
/// capacitor's bottom plate's space, of every shape of the plate's piece,
/// as [`bottom_plates`] gives it, as both PDKs' decks hold the plate from
/// every shape of its metal that doesn't touch it, its own net's included:
/// sky130A's capm.2b_a, `(m3.not_interacting(m3_bot_plate)).separation(
/// m3_bot_plate, 1.2)`, of the drawn plate, and gf180mcuD's MIMTM.1, of the
/// plate as the decks grow it (`CapacitorLayout.plate_reach_nm`), more than
/// which the drawn plate's space asks, never less. A shape of the plate's
/// own net that touches the plate's piece is of the plate to the decks, and
/// the proof takes it as one conductor with it. Not Ledare's relaxed space
/// (`Tech::drawn_space`), which the layout keeps between two nets' metal
/// alone, as the lowering keeps two of its own shapes of one net
/// (`proofs::check_separation`).
pub(crate) fn own_net_spaces(tech: &Tech, shapes: &[Shape]) -> Result<Vec<i64>> {
    let wide = wide_metal(tech, shapes)?;
    let plates = bottom_plates(tech, shapes);
    let mut found = Vec::with_capacity(shapes.len());
    for ((s, wide), plate) in shapes.iter().zip(wide).zip(plates) {
        let mut space = spacing::layer_space(tech, &s.layer, &s.layer)?;
        if !tech.is_cut(&s.layer) {
            // One past 64 bits is past every wide metal's width, as
            // `spacing::obstacles_of` reads it.
            let side = |found: Option<i64>| found.unwrap_or(i64::MAX);
            let narrow = side(s.rect.checked_width()).min(side(s.rect.checked_height()));
            space = space.max(tech.wide_space(&s.layer, narrow)?);
        }
        found.push(space.max(wide).max(plate));
    }
    Ok(found)
}

/// Of `shapes`, a cell's or several cells' where they stand, the space
/// that a MIM capacitor's bottom plate keeps from other metal of its layer
/// for each shape of the plate, 0 for any other: a piece of the shapes on a
/// capacitor's bottom layer ([`pieces`]) that holds a shape under one of
/// its top plates is its bottom plate, every shape of it, as the decks
/// measure the plate merged (`spacing::capacitor_spaces` gives the space
/// only where a shape overlaps the top plate); other metal of the layer,
/// which joins no top plate's, isn't, though its cell draws a capacitor.
pub(crate) fn bottom_plates(tech: &Tech, shapes: &[Shape]) -> Vec<i64> {
    let layers: Vec<&str> = shapes.iter().map(|s| s.layer.as_str()).collect();
    let rects: Vec<Rect> = shapes.iter().map(|s| s.rect).collect();
    placed::cell_rules::bottom_plates(tech, &layers, &rects)
}

/// The ordinary space of `layer`, of which a margin from an abutting edge
/// keeps half: its least (`spacing::layer_space`), on a metal the drawn
/// space (`Tech::drawn_space`).
fn ordinary(tech: &Tech, least_rows: LeastRows, layer: &str) -> Result<i64> {
    if tech.is_metal(layer) {
        return Ok(tech.drawn_space(layer, None, least_rows)?);
    }
    Ok(spacing::layer_space(tech, layer, layer)?)
}

/// Of `shapes`, a cell's, whether each asks more of another cell's shapes
/// than its layer's ordinary space, the least (`spacing::layer_space`), on
/// a metal the drawn space (`Tech::drawn_space`), of which its margin from
/// an abutting edge keeps half: where the space that its object keeps
/// ([`own_spaces`]) is more, as a piece of wide metal's, a stub of it too,
/// or a MIM capacitor's bottom plate's; or where the seam's table holds its
/// layer more from itself, `present` the layers that either cell draws,
/// beyond what its pieces decide ([`seams::beyond_pieces`]), as a slotted
/// contact's, or a marked resistor's poly's. Not a cut that an array would
/// hold further, whose arrays across the seam the cuts' pass checks, every
/// cut of both counted (`array_pass`).
pub(crate) fn asking_more(
    tech: &Tech,
    least_rows: LeastRows,
    shapes: &[Shape],
    present: &BTreeSet<&str>,
) -> Result<Vec<bool>> {
    let spaces = own_spaces(tech, least_rows, shapes)?;
    let present_markers: Vec<&str> = present
        .iter()
        .copied()
        .filter(|l| tech.is_mos_marker(l))
        .collect();
    let mut by_layer: BTreeMap<&str, (i64, i64, bool)> = BTreeMap::new();
    let mut found = Vec::with_capacity(shapes.len());
    for (s, space) in shapes.iter().zip(spaces) {
        let layer = s.layer.as_str();
        let (least, held, marked) = match by_layer.get(layer) {
            Some(&known) => known,
            None => {
                let mut marker_concerns = tech.is_mos_marker(layer);
                if !marker_concerns {
                    for &m in &present_markers {
                        if tech.marker_affects_layer(m, layer)? {
                            marker_concerns = true;
                            break;
                        }
                    }
                }
                let known = (
                    ordinary(tech, least_rows, layer)?,
                    seams::beyond_pieces(tech, least_rows, layer, present)?,
                    marker_concerns,
                );
                by_layer.insert(layer, known);
                known
            }
        };
        found.push(marked || space > least || held > least);
    }
    Ok(found)
}

/// Whether two cells that stand edge to edge, `first`'s shapes and box and
/// `second`'s beyond it, right of it or, where `up`, above it, hold the
/// seam between them as two cells that abut there, on each layer:
///
/// - (a) every shape of either that reaches the edge, within the stretch
///   of it that the two share, the metal that it exports there, as every
///   other keeps its margin from it, touches a shape of the other's;
/// - (b) any two shapes of the two that touch are of one net, the layout's
///   through the instances' connections, the netless wells and implants
///   alike, and stand edge for edge along the seam within the stretch that
///   the two share, aligned, as layout_library.md's promise asks of the
///   metal exported there: a join that overlaps in part would leave a
///   step at the seam, a notch or a corner under the layer's width or
///   space, which `finish` refuses;
/// - (c) any two shapes of the two keep the space between their layers
///   that the seam's table asks, as they stand ([`seams::space`]), along
///   the edge and to the shapes behind it, but two of one piece of metal
///   across the seam, and two that each cell's margins hold. Each cell's
///   shapes of a layer that touch or overlap make its pieces ([`pieces`]),
///   as the decks merge them, and pieces that touch at the seam make one,
///   through any number of others, of either cell. So a rail that meets
///   the other's in part, which keeps no margin, keeps the whole space from
///   the other's metal of another piece within its margin, not half, and a
///   cell's shape that overlaps its own rail is of the rail's metal, which
///   joins the other's. Two shapes both within their edges keep each
///   cell's margin from the edge, which `finish` checks of each cell drawn
///   (finishing_techniques.rs's `abutment`; layout_library.md, "A cell states that it abuts
///   its neighbours, ..."): half its layer's ordinary space, so that their
///   sum meets it, which the seam's table, the most of any rule whatever
///   the shapes' widths, would ask more of, defeating `abut` for cells
///   drawn to their margins. But a margin is sized by its rectangle alone,
///   so a pair of which either asks more than its layer's ordinary space
///   as its piece or its layer stands ([`asking_more`]), as a narrow stub of
///   a wide plate, keeps the table's space.
///
/// A shape exported at an edge is exempt from its margin only because it
/// meets the neighbour's: one that meets nothing would face the
/// neighbour's ordinary shapes, which keep only half a space from the
/// edge. Whether a join across this seam and others makes more of a
/// cell's metal than its cell held it to, the seam's callers check, with
/// every cell that stands so far ([`joins_more`]).
pub(crate) fn seam_holds(
    tech: &Tech,
    least_rows: LeastRows,
    first: (&[Shape], &Rect),
    second: (&[Shape], &Rect),
    up: bool,
) -> Result<bool> {
    let ((a, a_box), (b, b_box)) = (first, second);
    let along = |r: &Rect| if up { (r.x0, r.x1) } else { (r.y0, r.y1) };
    let (shared_from, shared_to) = (
        along(a_box).0.max(along(b_box).0),
        along(a_box).1.min(along(b_box).1),
    );
    let at_a = |r: &Rect| {
        if up {
            r.y1 == a_box.y1
        } else {
            r.x1 == a_box.x1
        }
    };
    let at_b = |r: &Rect| {
        if up {
            r.y0 == b_box.y0
        } else {
            r.x0 == b_box.x0
        }
    };
    // A shape's extent along the edge within the stretch that the two
    // share.
    let clipped = |r: &Rect| {
        let (from, to) = along(r);
        (from.max(shared_from), to.min(shared_to))
    };
    // Only shapes at the edge reach the other cell, within its box beyond.
    let edge_a: Vec<usize> = (0..a.len()).filter(|&i| at_a(&a[i].rect)).collect();
    let edge_b: Vec<usize> = (0..b.len()).filter(|&j| at_b(&b[j].rect)).collect();
    // Each shape's piece of its cell's metal on its layer, by the index of
    // one shape of it: the shapes that touch or overlap join, as the decks
    // merge them.
    let piece_of = |shapes: &[Shape]| -> Vec<usize> {
        let mut by_layer: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (i, s) in shapes.iter().enumerate() {
            by_layer.entry(s.layer.as_str()).or_default().push(i);
        }
        let mut found = vec![0; shapes.len()];
        for at in by_layer.values() {
            let rects: Vec<Rect> = at.iter().map(|&i| shapes[i].rect).collect();
            for (k, root) in pieces(&rects).into_iter().enumerate() {
                found[at[k]] = at[root];
            }
        }
        found
    };
    let (piece_a, piece_b) = (piece_of(a), piece_of(b));
    // The pieces of the two cells that join across the seam, transitively:
    // a's piece by its index, b's past a's, by one shape's of it.
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut parent: Vec<usize> = (0..a.len() + b.len()).collect();
    let mut touching: BTreeSet<(usize, usize)> = BTreeSet::new();
    for &i in &edge_a {
        for &j in &edge_b {
            let (s, t) = (&a[i], &b[j]);
            if s.layer == t.layer && s.rect.touches(&t.rect) {
                if tech.is_mos_marker(&s.layer)
                    || s.net != t.net
                    || clipped(&s.rect) != clipped(&t.rect)
                {
                    return Ok(false);
                }
                touching.insert((i, j));
                let (x, y) = (
                    root(&mut parent, piece_a[i]),
                    root(&mut parent, a.len() + piece_b[j]),
                );
                parent[x] = y;
            }
        }
    }
    let union_a: Vec<usize> = piece_a.iter().map(|&p| root(&mut parent, p)).collect();
    let union_b: Vec<usize> = piece_b
        .iter()
        .map(|&p| root(&mut parent, a.len() + p))
        .collect();
    let shared = |r: &Rect| {
        let (from, to) = along(r);
        from.max(shared_from) < to.min(shared_to)
    };
    let met_a = |i: usize| touching.iter().any(|&(k, _)| k == i);
    let met_b = |j: usize| touching.iter().any(|&(_, k)| k == j);
    if edge_a.iter().any(|&i| shared(&a[i].rect) && !met_a(i))
        || edge_b.iter().any(|&j| shared(&b[j].rect) && !met_b(j))
    {
        return Ok(false);
    }
    // Two pieces that join across the seam, directly or through others, are
    // one piece of metal, which keeps no space within it. Two shapes both
    // within their edges keep their cells' margins, which make the layer's
    // ordinary space between them, unless either asks more, which a margin
    // sized by its rectangle may not keep. Every other two keep the seam's.
    let present: BTreeSet<&str> = a.iter().chain(b).map(|s| s.layer.as_str()).collect();
    let (more_a, more_b) = (
        asking_more(tech, least_rows, a, &present)?,
        asking_more(tech, least_rows, b, &present)?,
    );
    let exempt = |i: usize, j: usize| {
        (!tech.is_mos_marker(&a[i].layer) && a[i].layer == b[j].layer && union_a[i] == union_b[j])
            || (!at_a(&a[i].rect) && !at_b(&b[j].rect) && !more_a[i] && !more_b[j])
    };
    Ok(seams::apart(tech, least_rows, a, b, up, &exempt)? == 0)
}

/// What metal joined across seams asks beyond what its cells' own pieces
/// of it ask ([`joined_pieces`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Joined {
    /// Its layer.
    pub layer: String,
    /// The cells that it joins, by their indices.
    pub cells: Vec<usize>,
    /// Those of them whose own pieces of it don't ask it.
    pub short: Vec<usize>,
    /// What it is, in a diagram's words.
    pub what: &'static str,
    /// Its rectangles, where they stand.
    pub rects: Vec<Rect>,
}

impl Joined {
    /// Whether any of `pins`, each a layer and its rectangle where it
    /// stands, is of this piece's metal: on its layer, touching a rectangle
    /// of it.
    pub(crate) fn holds_any(&self, pins: &[(&str, Rect)]) -> bool {
        pins.iter()
            .any(|(layer, pin)| *layer == self.layer && self.rects.iter().any(|r| r.touches(pin)))
    }
}

/// Each piece of metal that joins across the seams between `cells`, each a
/// cell's shapes where it stands, that asks more of other shapes than a
/// piece of one cell's within it asks alone, by layer, then as the pieces
/// fall: the shapes of a layer that touch or overlap, of any of the cells,
/// make the pieces of their metal as the decks merge them, across every
/// seam ([`pieces`]); and a piece of several cells' asks more where it is
/// wide metal by its box ([`wide_from`]) and a shape of it isn't of wide
/// metal by its own cell's ([`wide_metal`]); where it is a MIM capacitor's
/// bottom plate and a shape of it isn't by its own cell's
/// ([`bottom_plates`]); or where the seam's table holds its layer further,
/// the layers that its cells draw present, than with a cell's own alone,
/// each the most of that and the layer's ordinary space
/// ([`seams::beyond_pieces`]), as gf180mcuD's poly of a cell that draws
/// `hres`, 400 nm, joined to one that draws `res_mk`, 600 together. Each
/// cell kept from its other metal only what its own pieces ask, and its
/// margins are sized by its own shapes. So three plates of gf180mcuD's m5,
/// each 3.5 um across, join into a wide plate 10.5 um across, which no two
/// of them make.
pub(crate) fn joined_pieces(
    tech: &Tech,
    least_rows: LeastRows,
    cells: &[&[Shape]],
) -> Result<Vec<Joined>> {
    // Each shape of every cell, its cell's index, and what its own cell
    // holds it to: wide metal, a bottom plate.
    let mut all: Vec<Shape> = Vec::new();
    let mut of: Vec<(usize, bool, bool)> = Vec::new();
    let mut present: Vec<BTreeSet<&str>> = Vec::with_capacity(cells.len());
    for (k, shapes) in cells.iter().enumerate() {
        let wide = wide_metal(tech, shapes)?;
        let bottom = bottom_plates(tech, shapes);
        for (s, (wide, bottom)) in shapes.iter().zip(wide.into_iter().zip(bottom)) {
            all.push(s.clone());
            of.push((k, wide > 0, bottom > 0));
        }
        present.push(shapes.iter().map(|s| s.layer.as_str()).collect());
    }
    let merged_bottom = bottom_plates(tech, &all);
    let mut by_layer: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, s) in all.iter().enumerate() {
        by_layer.entry(s.layer.as_str()).or_default().push(i);
    }
    let w = i128::from;
    let mut found: Vec<Joined> = Vec::new();
    for (layer, at) in by_layer {
        let rects: Vec<Rect> = at.iter().map(|&i| all[i].rect).collect();
        let mut joined: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (k, root) in pieces(&rects).into_iter().enumerate() {
            joined.entry(root).or_default().push(at[k]);
        }
        for members in joined.values() {
            let cells_of: BTreeSet<usize> = members.iter().map(|&i| of[i].0).collect();
            if cells_of.len() < 2 {
                continue;
            }
            // The cells of a shape of the piece that its own cell doesn't
            // hold as `held` does.
            let short_of = |held: &dyn Fn(usize) -> bool| -> Vec<usize> {
                let short: BTreeSet<usize> = members
                    .iter()
                    .filter(|&&i| !held(i))
                    .map(|&i| of[i].0)
                    .collect();
                short.into_iter().collect()
            };
            let piece = |short: Vec<usize>, what: &'static str| Joined {
                layer: layer.to_string(),
                cells: cells_of.iter().copied().collect(),
                short,
                what,
                rects: members.iter().map(|&i| all[i].rect).collect(),
            };
            if let Some(least) = wide_from(tech, layer)? {
                let bbox = Rect::bounding(members.iter().map(|&i| all[i].rect)).expect("a box");
                if w(bbox.x1) - w(bbox.x0) >= w(least) && w(bbox.y1) - w(bbox.y0) >= w(least) {
                    let short = short_of(&|i| of[i].1);
                    if !short.is_empty() {
                        found.push(piece(short, "wide metal"));
                        continue;
                    }
                }
            }
            if members.iter().any(|&i| merged_bottom[i] > 0) {
                let short = short_of(&|i| of[i].2);
                if !short.is_empty() {
                    found.push(piece(short, "a MIM capacitor's bottom plate"));
                    continue;
                }
            }
            // The table's space for the layer, the most of it and the
            // layer's ordinary space, with the cells' layers together and
            // with each cell's alone.
            let space = ordinary(tech, least_rows, layer)?;
            let held = |drawn: &BTreeSet<&str>| -> Result<i64> {
                Ok(seams::beyond_pieces(tech, least_rows, layer, drawn)?.max(space))
            };
            let together: BTreeSet<&str> = cells_of
                .iter()
                .flat_map(|&k| present[k].iter().copied())
                .collect();
            let merged = held(&together)?;
            let mut short = Vec::new();
            for &k in &cells_of {
                if held(&present[k])? < merged {
                    short.push(k);
                }
            }
            if !short.is_empty() {
                found.push(piece(
                    short,
                    "metal that the seam's table holds further from other shapes",
                ));
            }
        }
    }
    Ok(found)
}

/// The first of [`joined_pieces`], None where none asks more.
pub(crate) fn joined_more(
    tech: &Tech,
    least_rows: LeastRows,
    cells: &[&[Shape]],
) -> Result<Option<Joined>> {
    Ok(joined_pieces(tech, least_rows, cells)?.into_iter().next())
}

/// Whether metal joined across the seams between `cells` asks more than
/// its cells' own pieces of it ([`joined_pieces`]).
pub(crate) fn joins_more(tech: &Tech, least_rows: LeastRows, cells: &[&[Shape]]) -> Result<bool> {
    Ok(joined_more(tech, least_rows, cells)?.is_some())
}

impl Cells {
    /// Moved up by `dy`, its shapes and its box.
    pub fn raised(&self, dy: i64) -> Cells {
        Cells {
            shapes: self
                .shapes
                .iter()
                .map(|s| Shape::new(&s.layer, s.rect.moved(0, dy), &s.net))
                .collect(),
            bbox: self.bbox.moved(0, dy),
            joins: self.joins.clone(),
            fills: self.fills.clone(),
            boxes: self
                .boxes
                .iter()
                .map(|b| CellBox {
                    bbox: b.bbox.moved(0, dy),
                    shapes: raised_shapes(&b.shapes, dy),
                    ..b.clone()
                })
                .collect(),
        }
    }

    /// Whether its shape `i` and the shape `j` of `other` join: parts of a
    /// meet's pins of both, on one layer, as touching joins one layer's
    /// metal alone; or fill markers of cells of one `exclude_fill` group,
    /// on one layer, which the layout merges. Two parts of one meet on two
    /// layers keep the rules between those layers, as a pin on m2 and
    /// another's on m3 keep any space that a rule asks between m2 and m3.
    fn joined(&self, i: usize, other: &Cells, j: usize) -> bool {
        let one_layer = self.shapes[i].layer == other.shapes[j].layer;
        let met = match (self.joins.get(&i), other.joins.get(&j)) {
            (Some(here), Some(there)) => !here.is_disjoint(there),
            _ => false,
        };
        let filled = matches!(
            (self.fills.get(&i), other.fills.get(&j)),
            (Some(here), Some(there)) if here == there
        );
        one_layer && (met || filled)
    }
}

/// A row as stacking reads it, borrowed: of a [`Stacked`], or a row of
/// transistors or taps alone.
#[derive(Clone, Copy)]
enum Of<'a> {
    Row(&'a mos::Row),
    Drawing(&'a Drawing),
    Cells(&'a Cells),
}

fn of(row: &Stacked) -> Of<'_> {
    match row {
        Stacked::Row(r) => Of::Row(r),
        Stacked::Drawing(d) => Of::Drawing(d),
        Stacked::Cells(c) => Of::Cells(c),
    }
}

/// Where a row's envelope ends at the top: a passive row's drawing's, a
/// row of cells' box's.
fn top(row: Of<'_>) -> Result<i64> {
    Ok(match row {
        Of::Row(r) => r.top,
        Of::Drawing(d) => d.bbox()?.y1,
        Of::Cells(c) => c.bbox.y1,
    })
}

fn bottom(row: Of<'_>) -> Result<i64> {
    Ok(match row {
        Of::Row(r) => r.bottom,
        Of::Drawing(d) => d.bbox()?.y0,
        Of::Cells(c) => c.bbox.y0,
    })
}

/// A row in an n-well; a passive row or a row of cells never is.
fn welled(row: &Stacked) -> Option<&mos::Row> {
    match row {
        Stacked::Row(r) if in_well(&r.kind) => Some(r),
        _ => None,
    }
}

fn shapes(row: Of<'_>) -> &[Shape] {
    match row {
        Of::Row(r) => &r.shapes,
        Of::Drawing(d) => &d.shapes,
        Of::Cells(c) => &c.shapes,
    }
}

/// How far from its frame's origin, either way, the placement moves a row
/// or a frame, in nm: 2^53, far beyond any layout, so that the few
/// coordinates that a later stage adds or subtracts of the placed rows
/// stay within 64 bits. A gap stated, a rail's height or rows enough that
/// would move one further are refused ([`reached`]), where the sum of
/// them would otherwise pass 64 bits, which the crate's overflow checks
/// would end in a panic.
pub const REACH: i64 = 1 << 53;

/// `value`, an offset that `what` moves a row or a frame by, as computed
/// exactly: refused, a `RowsError`, where it passes [`REACH`] either way.
pub(crate) fn reached(value: i128, what: &str) -> Result<i64> {
    if value.unsigned_abs() > REACH as u128 {
        return Err(Error::Rows(format!(
            "{what} would stand {value} nm from the origin, beyond the {REACH} nm that the \
             placement moves a row or a frame: a gap, a rail or the rows ask for more than any \
             layout reaches"
        )));
    }
    Ok(value as i64)
}

/// Place native rows bottom up, with minimum gaps between their envelopes:
/// one gap in nm per adjacent pair, before the PDK's clearances are
/// imposed. Each offset is computed exactly and refused beyond [`REACH`],
/// as is a row's top where it stands.
pub fn native_offsets(
    tech: &Tech,
    least_rows: LeastRows,
    built: &[Stacked],
    gaps: &[i64],
) -> Result<Vec<i64>> {
    Ok(native_offsets_abutting(tech, least_rows, built, gaps, &[], &[])?.0)
}

/// The `exclude_fill` group of row `k` in `built`, where it is a passive row
/// that one names (`groups`, bottom up).
fn group_of(groups: &[Option<usize>], k: usize) -> Option<usize> {
    groups.get(k).copied().flatten()
}

/// The rows' offsets as [`native_offsets`] places them, but two rows of
/// cells edge to edge, across a gap that a statement pins at 0 (`pinned`,
/// by gap, bottom up; none where it holds no more), where they abut
/// ([`abut`]), every row below the lower one keeps the rules from the
/// upper there ([`faced`] with the lower one aside), no array that every
/// cut of the upper and of every row below would make across the seam
/// stands there ([`array_pass`] gated), and no metal joined across the
/// seams of every row of cells so far asks more than its cells held it to
/// ([`joins_more`]); and which gaps so abut. Edge to edge, the two
/// keep no other rule between them, as their cells' `abut` is their
/// authors' promise that each keeps its margins from the edge but for its
/// metal exported there; across a gap that a lowering may widen, they
/// would stand apart by less than the rules ask, which that promise
/// doesn't hold, so they keep the rules between their shapes there, as
/// they do anywhere else. Two passive rows of one `exclude_fill` (`groups`,
/// each row's group by index, bottom up; none where it holds no more),
/// neighbours or not, keep no space between their fill exclusions where no
/// row of cells stands between them, which the layout merges over what
/// stands between them, as cells of one keep none (`Cells::fills`); across
/// a row of cells they keep it, and [`faced`] passes `groups` to
/// [`cells_gap`] so a stated passive row's full drawn bounding box keeps the
/// fill exclusion's space across the cells.
pub fn native_offsets_abutting(
    tech: &Tech,
    least_rows: LeastRows,
    built: &[Stacked],
    gaps: &[i64],
    pinned: &[bool],
    groups: &[Option<usize>],
) -> Result<(Vec<i64>, Vec<bool>)> {
    let found = stacked(
        tech, least_rows, built, gaps, pinned, groups, true, true, None,
    )?;
    Ok((found.offsets, found.abutted))
}

/// The rows as [`native_offsets_abutting`] stacks them: their offsets,
/// which gaps abut, and whether a bound beyond a row's neighbour that a
/// passive row keeps ([`beyond_passives`]) raised a row above where its
/// neighbour's gap and the rest would put it on the grid: a bound that the
/// grid's step holds already raises none. With `passives` false
/// ([`stacked`]), no such bound raises a row, and each row stands by its
/// neighbours' rules alone, as [`least_apart`] reads each gap's least where
/// the lowering keeps the bounds themselves.
struct Stacking {
    offsets: Vec<i64>,
    abutted: Vec<bool>,
    beyond: bool,
}

#[allow(clippy::too_many_arguments)]
fn stacked(
    tech: &Tech,
    least_rows: LeastRows,
    built: &[Stacked],
    gaps: &[i64],
    pinned: &[bool],
    groups: &[Option<usize>],
    passives: bool,
    windowed: bool,
    mixed: Option<&Mixed<'_>>,
) -> Result<Stacking> {
    if gaps.len() as i128 != built.len() as i128 - 1 {
        return Err(Error::value(
            "one gap is required between each pair of native rows",
        ));
    }
    let mut offsets = vec![0];
    if let Some(first) = built.first() {
        reached(i128::from(top(of(first))?), "a row's top")?;
    }
    // Only a row of cells faces the frame's implants and wells as drawn,
    // which their enclosures size: rows of transistors and taps alone don't
    // read them.
    let any_cells = built.iter().any(|r| matches!(r, Stacked::Cells(_)));
    let across = if any_cells {
        Across::of(tech, built)?
    } else {
        None
    };
    // What `faced` reads to pass over the rows too far below a row; none
    // where `windowed` is false, as the tests compare every row read.
    // Where a rule that the window reads fails, every row is read, which
    // fails, or not, as it would without one.
    let window = if any_cells && windowed {
        Window::of(tech, least_rows, built, across.as_ref()).ok()
    } else {
        None
    };
    let mut abutted = Vec::with_capacity(gaps.len());
    let mut beyond = false;
    for i in 1..built.len() {
        let (a, b) = (&built[i - 1], &built[i]);
        let wide = i128::from;
        if let (Stacked::Cells(lower), Stacked::Cells(upper), Some(true), 0) =
            (a, b, pinned.get(i - 1).copied(), gaps[i - 1])
        {
            let offset = reached(
                wide(offsets[i - 1]) + wide(lower.bbox.y1) - wide(upper.bbox.y0),
                "a row",
            )?;
            // Every cut of every row below and of the upper where they would
            // stand: an array that they make across the seam, with any
            // cell's cuts, a row's that abuts the lower one below it among
            // them, is no promise of two abutting cells'.
            let arrays = |offset: i64| -> Result<i64> {
                let mut below = Vec::new();
                for j in 0..i {
                    let shapes = stacked_shapes(tech, of(&built[j]), across.as_ref())?;
                    below.extend(raised_shapes(&shapes, offsets[j]));
                }
                array_pass(tech, &below, &upper.raised(offset).shapes, true, true)
            };
            // Every cell of the rows of cells below and of the upper where
            // they would stand: metal that joins across their seams, side
            // by side and up, asks no more than their cells held it to.
            let joined_more = |offset: i64| -> Result<bool> {
                let mut cells: Vec<Vec<Shape>> = Vec::new();
                for (j, row) in built[..i].iter().enumerate() {
                    if let Stacked::Cells(c) = row {
                        cells.extend(c.raised(offsets[j]).boxes.into_iter().map(|b| b.shapes));
                    }
                }
                cells.extend(upper.raised(offset).boxes.into_iter().map(|b| b.shapes));
                let cells: Vec<&[Shape]> = cells.iter().map(Vec::as_slice).collect();
                joins_more(tech, least_rows, &cells)
            };
            if abut(tech, least_rows, lower, upper)?
                && tech.snap_up(offset)? == offset
                && arrays(offset)? == 0
                && !joined_more(offset)?
                && faced(
                    tech,
                    least_rows,
                    built,
                    &offsets,
                    offset,
                    across.as_ref(),
                    groups,
                    true,
                    window.as_ref(),
                )? == offset
            {
                reached(wide(offset) + wide(upper.bbox.y1), "a row's top")?;
                offsets.push(offset);
                abutted.push(true);
                continue;
            }
        }
        abutted.push(false);
        let mut gap = gaps[i - 1];
        match (a, b) {
            (Stacked::Row(a), Stacked::Row(b)) => {
                gap = gap.max(match mixed {
                    Some(m) => m.least_gap(least_rows, i - 1, a, b)?,
                    None => least_gap(tech, least_rows, a, b)?,
                });
            }
            (Stacked::Cells(_), _) | (_, Stacked::Cells(_)) => {
                let cells = cells_gap(
                    tech,
                    least_rows,
                    of(a),
                    of(b),
                    across.as_ref(),
                    group_of(groups, i - 1),
                    group_of(groups, i),
                )?;
                gap = gap.max(cells).max(tap_array_gap(tech, of(a), of(b))?);
            }
            _ => {
                let passive = passive_gap(
                    tech,
                    of(a),
                    of(b),
                    group_of(groups, i - 1),
                    group_of(groups, i),
                )?;
                gap = gap.max(passive).max(tap_array_gap(tech, of(a), of(b))?);
            }
        }
        let mut offset = reached(
            wide(offsets[offsets.len() - 1]) + wide(top(of(a))?) + wide(gap) - wide(bottom(of(b))?),
            "a row",
        )?;
        // A bound between neighbours of a mixed frame, a band's or a well
        // span's, is part of their gap.
        if let Some(n) = mixed.and_then(|m| m.neighbours.get(i - 1).copied().flatten()) {
            offset = offset.max(reached(wide(offsets[i - 1]) + wide(n), "a row")?);
        }
        // A new well, apart from the last one below. (Wells on the same net
        // may be nearer on some PDKs; the layer's space is for any two.) A
        // mixed frame gives that space whole, as a bound beyond a neighbour.
        let last = (0..i).rev().find(|&j| welled(&built[j]).is_some());
        if let (None, Some(b), None, Some(j)) = (mixed, welled(b), welled(a), last) {
            let c = welled(&built[j]).expect("a row in a well");
            let top = offsets[j] + c.active.y1 + well_reach(tech, c)?;
            let bottom = top + tech.space("nwell", None)? + well_reach(tech, b)?;
            offset = offset.max(bottom - b.active.y0);
        }
        // Where the row stands, on the grid, by the rest; then, where a
        // passive row's bound beyond its neighbour holds it higher than
        // that, where the bound puts it: so the bound raises the row
        // (`beyond`, which `least_apart` reads) only where the row then
        // stands elsewhere, not where the grid's step already holds it.
        let cells = built[..=i].iter().any(|r| matches!(r, Stacked::Cells(_)));
        let place = |offset: i64| -> Result<i64> {
            let offset = tech.snap_up(offset)?;
            if !cells {
                return Ok(offset);
            }
            faced(
                tech,
                least_rows,
                built,
                &offsets,
                offset,
                across.as_ref(),
                groups,
                false,
                window.as_ref(),
            )
        };
        let mut offset = place(offset)?;
        // Without `passives`, the rows' neighbours alone (`least_apart`).
        if passives
            && let Some(least) = beyond_passives(tech, built, &offsets, groups)?
            && least > offset
        {
            offset = place(least)?;
            beyond = true;
        }
        // A mixed frame's bounds beyond a neighbour, with `passives` alike.
        if passives && let Some(m) = mixed {
            for (bound, _) in m.beyond.iter().filter(|(b, _)| b.upper == i) {
                let least = reached(wide(offsets[bound.lower]) + wide(bound.least), "a row")?;
                if least > offset {
                    offset = place(least)?;
                    beyond = true;
                }
            }
        }
        reached(wide(offset) + wide(top(of(b))?), "a row's top")?;
        offsets.push(offset);
    }
    Ok(Stacking {
        offsets,
        abutted,
        beyond,
    })
}

/// The least offset of row `i` of `built` (bottom up, `offsets` those of
/// the rows below it) that each row below its neighbour holds it to where
/// one of the two is a passive row and no row of cells stands from one to
/// the other ([`faced`] keeps those): as near as a passive row stands to
/// its neighbour ([`passive_gap`]: the rules between their shapes, but the
/// fill exclusions' space where one `exclude_fill` names both, `groups`; a
/// MIM capacitor's top plates off the layers that they must not straddle;
/// and each drawing's clearance), as a thin row between them, a tap row
/// that shares no layer and no rule with either, leaves them as near each
/// other as its height: two gf180mcuD MIM capacitors across a substrate
/// tie, 0.38 um apart, under MIMTM.1's 1.2 um and DE.4's 20 um between
/// their NDMY; none where no such row stands below. It is off the grid,
/// and the stacking compares it with the row's place on the grid. The
/// lowering keeps it as [`least_apart`] says.
fn beyond_passives(
    tech: &Tech,
    built: &[Stacked],
    offsets: &[i64],
    groups: &[Option<usize>],
) -> Result<Option<i64>> {
    let i = offsets.len();
    let passive = |r: &Stacked| matches!(r, Stacked::Drawing(_));
    let cells = |r: &Stacked| matches!(r, Stacked::Cells(_));
    if cells(&built[i]) {
        return Ok(None);
    }
    // The rows above the nearest row of cells below it, which `faced`
    // keeps it from, with every row below that.
    let first = (0..i)
        .rev()
        .find(|&k| cells(&built[k]))
        .map_or(0, |k| k + 1);
    let b = of(&built[i]);
    let wide = i128::from;
    let mut found: Option<i64> = None;
    for j in first..i.saturating_sub(1) {
        if !(passive(&built[j]) || passive(&built[i])) {
            continue;
        }
        let a = of(&built[j]);
        let gap = passive_gap(tech, a, b, group_of(groups, j), group_of(groups, i))?;
        let least = reached(
            wide(offsets[j]) + wide(top(a)?) + wide(gap) - wide(bottom(b)?),
            "a row",
        )?;
        found = Some(found.map_or(least, |f| f.max(least)));
    }
    Ok(found)
}

/// Whether rows of cells `lower` and `upper` above it, edge to edge,
/// abut where they face: every two cells of theirs, one of each, whose
/// boxes come nearer across than the largest space that any rule asks
/// between a layer of one row and a layer of the other ([`seams::reach`])
/// or than the reach that cuts of one layer keep across a seam between
/// rows ([`cuts_reach`]), stand with the lower's box's top at its row's
/// top and the upper's box's bottom at its row's bottom, each at an edge
/// at which its cell abuts its neighbours ([`CellBox`]), and the seam
/// between the two holds as an abutting one where they would stand
/// ([`seam_holds`]), each such pair on its own; and two such cells face at
/// least. Two cells farther apart across than that keep every rule however
/// near their rows stand, the cuts' reach among them.
fn abut(tech: &Tech, least_rows: LeastRows, lower: &Cells, upper: &Cells) -> Result<bool> {
    let rules = seams::reach(tech, least_rows, &lower.shapes, &upper.shapes)?;
    let reach = i128::from(rules.max(cuts_reach(tech, &lower.shapes, &upper.shapes)));
    let w = i128::from;
    // The upper row standing on the lower, edge to edge.
    let dy = lower.bbox.y1 - upper.bbox.y0;
    let mut facing = false;
    for l in &lower.boxes {
        for u in &upper.boxes {
            let apart = (w(u.bbox.x0) - w(l.bbox.x1)).max(w(l.bbox.x0) - w(u.bbox.x1));
            if apart >= reach {
                continue;
            }
            facing = true;
            let flush = l.bbox.y1 == lower.bbox.y1 && u.bbox.y0 == upper.bbox.y0;
            if !(flush && l.top && u.bottom) {
                return Ok(false);
            }
            let raised = raised_shapes(&u.shapes, dy);
            let above = u.bbox.moved(0, dy);
            if !seam_holds(
                tech,
                least_rows,
                (&l.shapes, &l.bbox),
                (&raised, &above),
                true,
            )? {
                return Ok(false);
            }
        }
    }
    Ok(facing)
}

/// The distance past which cuts of `first` and `second` on one layer
/// whose PDK holds an array's cuts further apart stand clear of each other
/// across a seam between rows, as [`array_pass`] ungated keeps every two
/// that face: the array's reach and a grid step, or its space where the
/// descriptor gives no reach; the most of the layers that both draw, 0
/// where they draw no such layer.
fn cuts_reach(tech: &Tech, first: &[Shape], second: &[Shape]) -> i64 {
    let drawn = |shapes: &[Shape], layer: &str| shapes.iter().any(|s| s.layer == layer);
    tech.pdk()
        .layout
        .cuts
        .iter()
        .filter(|c| c.array_space_nm > 0 && drawn(first, &c.name) && drawn(second, &c.name))
        .map(|c| {
            if c.array_reach_nm > 0 {
                c.array_reach_nm + tech.grid()
            } else {
                c.array_space_nm
            }
        })
        .max()
        .unwrap_or(0)
}

/// Where the rows of transistors and taps of a frame draw their implants
/// and wells across (`edged`): from the leftmost of their extents to the
/// rightmost, each implant past them by the most that it encloses
/// diffusion or a tap, and each well by the most that any row's well
/// reaches past its diffusion. None where the frame has no such rows.
pub struct Across {
    left: i64,
    right: i64,
    implant: i64,
    well: i64,
}

impl Across {
    /// The span of the rows of transistors and taps of `built`.
    fn of(tech: &Tech, built: &[Stacked]) -> Result<Option<Across>> {
        let rows = rows_of(built);
        if rows.is_empty() {
            return Ok(None);
        }
        let mut implant = 0;
        for layer in ["nplus", "pplus"] {
            for active in ["diff", "tap"] {
                implant = implant.max(tech.enclosure(layer, active)?.sides);
            }
        }
        let mut well = 0;
        for (_, r) in rows.iter().filter(|(_, r)| in_well(&r.kind)) {
            well = well.max(well_reach(tech, r)?);
        }
        Ok(Some(Across {
            left: least(rows.iter().map(|(_, r)| r.extent().x0))?,
            right: most(rows.iter().map(|(_, r)| r.extent().x1))?,
            implant,
            well,
        }))
    }
}

/// The offset of row `i` of `built` (bottom up, `offsets` those of the rows
/// below it), at `offset` or above, where a row of cells stands among the
/// rows from one below it to it: as near as the rules between their shapes
/// allow where they face ([`cells_gap`]) to each row below of which it or a
/// row between is a row of cells, not its neighbour's alone, as a thin row
/// of cells between two rows leaves them as near each other as its height;
/// and then the cuts of each such row and its, on a layer whose PDK holds
/// an array's cuts further apart, past an array's reach wherever they face
/// across the seam, whether or not they would join into an array, every cut
/// layer checked again at each move, on the grid, until none asks for more
/// ([`clear_of_arrays`] ungated, from the rules' place); but none of the
/// row's neighbour where the two abut (`abutting`), edge to edge. The
/// lowering never narrows a gap below its least ([`least_apart`]), so that
/// what held here holds there: wider, the rules hold, and cuts already past
/// the reach of each other stay parted, where a cluster that the array
/// gate passed could widen into an array. A row below that stands too far
/// beneath the row at `offset` for any of these to hold it higher
/// ([`Window`]) is read for none, so that a stack of rows of cells costs
/// the rows near each row rather than every pair; with `window` none, every
/// row is read, as the tests compare.
#[allow(clippy::too_many_arguments)]
fn faced(
    tech: &Tech,
    least_rows: LeastRows,
    built: &[Stacked],
    offsets: &[i64],
    offset: i64,
    across: Option<&Across>,
    groups: &[Option<usize>],
    abutting: bool,
    window: Option<&Window>,
) -> Result<i64> {
    let i = offsets.len();
    let b = of(&built[i]);
    let wide = i128::from;
    let below = read_below(built, offsets, offset, abutting, window);
    let mut offset = offset;
    for &j in &below {
        let a = of(&built[j]);
        let gap = cells_gap(
            tech,
            least_rows,
            a,
            b,
            across,
            group_of(groups, j),
            group_of(groups, i),
        )?;
        let least = reached(
            wide(offsets[j]) + wide(top(a)?) + wide(gap) - wide(bottom(b)?),
            "a row",
        )?;
        offset = offset.max(least);
    }
    let offset = tech.snap_up(offset)?;
    let mut lower = Vec::new();
    for &j in &below {
        lower.extend(raised_shapes(
            &stacked_shapes(tech, of(&built[j]), across)?,
            offsets[j],
        ));
    }
    let upper = stacked_shapes(tech, b, across)?;
    clear_of_arrays(tech, &lower, &upper, offset, true, false)
}

/// The rows below row `i` of `built` (bottom up, `offsets` those of the
/// rows below it) that [`faced`] keeps the rules from, at `offset`, by
/// index: those at or below the last row of cells up to it, as a row of
/// cells is then it or one between; but its neighbour where it abuts it
/// (`abutting`), and those that `window` passes over ([`Window::passes`]).
fn read_below(
    built: &[Stacked],
    offsets: &[i64],
    offset: i64,
    abutting: bool,
    window: Option<&Window>,
) -> Vec<usize> {
    let i = offsets.len();
    let cells = (0..=i)
        .rev()
        .find(|&k| matches!(built[k], Stacked::Cells(_)));
    (0..i)
        .filter(|&j| cells.is_some_and(|k| j <= k))
        .filter(|&j| !(abutting && j + 1 == i))
        .filter(|&j| window.is_none_or(|w| !w.passes(j, offsets[j], i, offset)))
        .collect()
}

/// Whether each coordinate of `row` that the stacking reads, its shapes',
/// its envelope's, a row of transistors' or taps' diffusion, butted taps
/// and rail (and so its extent, `mos::Row::extent`), and
/// a drawing's clearance, is within [`REACH`], as every layout's are: so
/// that, with the PDK's figures within it, as every PDK's are, no sum of
/// a few of them passes 64 bits, which [`Window`] holds of what it reads.
fn within_reach(row: &Stacked) -> bool {
    let near = |v: i64| v.unsigned_abs() <= REACH.unsigned_abs();
    let rect = |r: &Rect| [r.x0, r.y0, r.x1, r.y1].into_iter().all(near);
    let shapes = |shapes: &[Shape]| shapes.iter().all(|s| rect(&s.rect));
    match row {
        Stacked::Row(r) => {
            shapes(&r.shapes)
                && rect(&r.active)
                && r.butts.iter().all(rect)
                && near(r.top)
                && near(r.bottom)
                && r.rail.as_ref().is_none_or(rect)
        }
        Stacked::Drawing(d) => shapes(&d.shapes) && near(d.clearance),
        Stacked::Cells(c) => shapes(&c.shapes) && rect(&c.bbox),
    }
}

/// What [`faced`] reads of a frame's rows to pass over a row below that
/// stands too far beneath a row to hold it higher: each row's span in its
/// own coordinates, from the lower to the higher of its envelope's ends
/// and every shape that the stacking reads of it ([`stacked_shapes`]),
/// which a passive row's fill exclusion grown to its box
/// ([`extend_stated_passive_fill`]) stays within; and `reach`, the most
/// that anything that [`faced`] keeps asks between a shape of one row and
/// one of another, of all the frame's layers:
///
/// - the seam's space between every two of the layers ([`seams::space`],
///   the layers present all of them), which holds each layer's own spaces,
///   its wide metal's whatever the metal's width, the drawn space of a
///   metal, a cut's and its arrays', and the rules between two layers
///   either way, and so every space that `spacing::clearance_above` reads
///   of an obstacle; and fewer layers present ask no more of it, as
///   `LayoutRules.seam_spaces` adds where a layer is present;
/// - a MIM capacitor's bottom plate's space where its bottom layer is
///   among them, which a shape of the plate's piece keeps
///   (`spacing::capacitor_spaces`, [`bottom_plates`]);
/// - each passive row's drawing's clearance ([`drawings_clear`]);
/// - the reach that cuts keep across a seam on a layer among them whose
///   PDK holds an array's cuts further apart ([`array_pass`] ungated).
///
/// A top plate's projection adds no space: it asks nothing of a shape that
/// doesn't overlap it, so nothing of one past its edge (a shape may also
/// enclose it). A row of transistors' or taps' implant and well kept out
/// of a row of cells' box asks only that the two not overlap; and a gap
/// below 0 is none, so that the rows' envelopes don't overlap. So row `j`,
/// its offset `below`, asks of row `i` an offset no higher than `below`,
/// its span's top and `reach` above its lowest point, each of these the
/// distance from a shape or an envelope's end of `j` to one of `i`; at
/// `at` or above that, as the row only moves up from where [`faced`] is
/// given it, and a cut that stands that far apart asks no more of
/// [`clear_of_arrays`], no rule that it reads asks more of `j`.
///
/// It passes over such a row only where reading it would have failed in
/// nothing, so that a stack stands, or is refused, as reading every row
/// would have it, wherever the rows' coordinates and the PDK's figures that
/// the stacking reads are within [`REACH`], as every layout's and every
/// PDK's are, so that no sum that either reading makes passes 64 bits:
/// [`Window::of`] is none, and every row is read, where a row's coordinate
/// or a drawing's clearance is past the reach ([`within_reach`]) or a rule
/// of the frame's layers that reading a row could fail on fails; and
/// [`Window::passes`] reads a row that the bound passes over where its
/// sums could pass the reach, as the stacking would refuse them
/// ([`reached`]). A PDK's figure past the reach, which no PDK has, it
/// doesn't read for: there either reading may panic where the other
/// doesn't, as the window reads the rows' shapes before the stacking
/// reaches them.
struct Window {
    spans: Vec<(i64, i64)>,
    envelopes: Vec<(i64, i64)>,
    reach: i64,
}

impl Window {
    fn of(
        tech: &Tech,
        least_rows: LeastRows,
        built: &[Stacked],
        across: Option<&Across>,
    ) -> Result<Window> {
        if !built.iter().all(within_reach) {
            return Err(Error::value(
                "a row's coordinates past the placement's reach",
            ));
        }
        let read = built
            .iter()
            .map(|row| stacked_shapes(tech, of(row), across))
            .collect::<Result<Vec<_>>>()?;
        let fill = tech.pdk().layout.fill_exclusion.as_str();
        let mut layers: BTreeSet<&str> = BTreeSet::new();
        let mut spans = Vec::with_capacity(built.len());
        let mut envelopes = Vec::with_capacity(built.len());
        let mut reach = 0;
        for (row, shapes) in built.iter().zip(&read) {
            let (bottom, top) = (bottom(of(row))?, top(of(row))?);
            let (mut low, mut high) = (bottom, top);
            for s in shapes {
                low = low.min(s.rect.y0);
                high = high.max(s.rect.y1);
                layers.insert(&s.layer);
            }
            spans.push((low, high));
            envelopes.push((bottom, top));
            if let Stacked::Drawing(d) = row {
                reach = reach.max(d.clearance);
                if !fill.is_empty() {
                    layers.insert(fill);
                }
            }
        }
        for a in &layers {
            for b in &layers {
                reach = reach.max(seams::space(tech, least_rows, a, b, &layers)?);
            }
        }
        // What `spacing::clearance_above` reads of the layers, which fails
        // as it would of two rows' shapes on them: each layer's own space,
        // a metal's drawn space and its wide metal's, a top plate's
        // projections' layers and the spaces between every two, read of a
        // shape of each layer facing one of each.
        let probes: Vec<spacing::Shape<'_>> = layers
            .iter()
            .map(|&layer| spacing::Shape {
                layer,
                rect: Rect::new(0, 0, 1, 1),
                net: "",
            })
            .collect();
        spacing::clearance_above(
            tech,
            &probes,
            &probes,
            least_rows,
            &|_, _| false,
            (&[], &[]),
        )?;
        for c in &tech.pdk().layout.capacitors {
            if layers.contains(c.bottom.as_str()) {
                reach = reach.max(c.space_nm);
            }
        }
        for cut in &tech.pdk().layout.cuts {
            if cut.array_space_nm > 0 && layers.contains(cut.name.as_str()) {
                let keep = if cut.array_reach_nm > 0 {
                    cut.array_reach_nm.checked_add(tech.grid())
                } else {
                    Some(cut.array_space_nm)
                };
                let keep =
                    keep.ok_or_else(|| Error::value("a cut's arrays' reach past 64 bits"))?;
                reach = reach.max(keep);
            }
        }
        Ok(Window {
            spans,
            envelopes,
            reach,
        })
    }

    /// Whether [`faced`] may pass over row `j`, at offset `below`, as it
    /// places row `i` at offset `at` or above: `j` stands far enough
    /// beneath that nothing between them holds `i` higher, and reading it
    /// would have failed in nothing. Each of the two rows' spans, which
    /// hold their envelopes, and the two offsets, are within [`REACH`],
    /// and so `reach`, which with them is no more than four times it
    /// where `j` stands beneath, so that no sum of a few of them that
    /// reading `j` makes, a shape moved or a space added, passes 64 bits. And none that the stacking bounds by the reach
    /// ([`reached`]) passes it: `cells_gap` stands `i`'s bottom on `j`'s
    /// top, a move of `j`'s top less `i`'s bottom, and asks a gap of 0 or
    /// more, which [`faced`] adds to `j`'s offset and that move, `low`,
    /// for an offset no higher than `at`; so each such sum is within `low`
    /// and `at`, the gap within their difference, and where those four are
    /// within the reach, none is refused.
    fn passes(&self, j: usize, below: i64, i: usize, at: i64) -> bool {
        let w = i128::from;
        let within = |value: i128| value.unsigned_abs() <= REACH as u128;
        let (lower, upper) = (self.spans[j], self.spans[i]);
        let bounded = [lower.0, lower.1, upper.0, upper.1, below, at]
            .into_iter()
            .all(|v| within(w(v)));
        let beneath = w(below) + w(lower.1) + w(self.reach) <= w(at) + w(upper.0);
        let moved = w(self.envelopes[j].1) - w(self.envelopes[i].0);
        let low = w(below) + moved;
        bounded && beneath && within(moved) && within(low) && within(w(at) - low)
    }
}

/// `shapes` moved up by `dy`.
fn raised_shapes(shapes: &[Shape], dy: i64) -> Vec<Shape> {
    shapes
        .iter()
        .map(|s| Shape::new(&s.layer, s.rect.moved(0, dy), &s.net))
        .collect()
}

/// How far above each row of `built`, bottom up, the next one's offset
/// stands at least, which the lowering keeps of each gap as it widens them
/// (placed.proto's `Rows.least`), and the bounds between rows that aren't
/// neighbours that it keeps beside them (`Rows.beyond`, [`Bound`]): as
/// [`native_offsets`] places them with no gap asked for, and no bound; but
/// where a row of cells keeps the rules from a row beyond its neighbour, a
/// row of cells among three rows or more ([`beyond_neighbours`]), or where
/// two rows of cells abut, edge to edge (`abutted`, by gap, bottom up, as
/// [`native_offsets_abutting`] gives it), each gap as placed (`placed`, the
/// rows' offsets where they stand, bottom up), and no bound: an abutting gap
/// is pinned at 0, which the rules between the two rows' shapes, kept with
/// no gap asked for, would charge. A bound between two rows that aren't
/// neighbours bounds a sum of gaps, which no least of one gap holds: the
/// stacking, placing each row as low as it can, folds it into the gap
/// below the upper row, which a meet may pin at 0 where a gap further down
/// holds it, as a gap stated wider below the middle of three rows does; and
/// a least of each gap with no gap asked for lets the gaps trade, one
/// narrowed as another widens, where only their sum held the bound. As
/// placed, every bound held, and a lowering that never narrows a gap below
/// these keeps every sum at least as placed: more than the rules ask where
/// the rows could trade gaps, never less. Where a passive row's bound beyond
/// its neighbour raises a row as the rows stand with no gap asked for
/// ([`beyond_passives`]), each gap's least is as its neighbours alone hold
/// it, with no such bound, and each such bound that those leasts don't hold
/// is given whole ([`passive_bounds`]), which the lowering keeps as a
/// difference of the two rows' offsets, so that the gaps between them may
/// trade and none is wider than a rule asks (decisions/routing.md, "A
/// bound beyond a row's neighbour is the lowering's, ..."). Each
/// bound that those leasts don't hold is given, as the lowering's discovery
/// holds the leasts alone; but where the gaps' floors after it, each gap's
/// least with its stated least, or as placed where the layout pins it
/// (`stated`, by gap, bottom up; each free from 0 where it lists none), hold
/// every bound, none is given and each gap's least is as placed, as before:
/// the lowering then keeps every bound whatever it does with the gaps, in
/// every pass. And none is given, each
/// gap's least as placed, where the rows as placed would stand any gap
/// nearer than its least (a rule that the stacking folds into a gap beyond
/// a row's neighbour other than a passive row's, as a new well's space from
/// the last well below, which a gap stated wider below holds where the rows
/// stand): the rows as placed are a point of every floor and bound that
/// the lowering takes of them. A passive row's bound that raises no row
/// with no gap asked for holds wherever each gap is at least its least, as
/// the sum of the leasts between its two rows reaches it: then each least
/// is as it was before passive rows kept any bound beyond their neighbours,
/// and no bound is given, so that a lowering of rows whose neighbours held
/// every such bound reads the same rows. `groups` are the rows'
/// `exclude_fill` groups, as [`native_offsets_abutting`] takes them.
pub fn least_apart(
    tech: &Tech,
    least_rows: LeastRows,
    built: &[Stacked],
    placed: &[i64],
    abutted: &[bool],
    groups: &[Option<usize>],
    stated: &[Gap],
) -> Result<(Vec<i64>, Vec<Bound>)> {
    let as_placed = || placed.windows(2).map(|w| w[1] - w[0]).collect();
    if beyond_neighbours(built) || abutted.contains(&true) {
        return Ok((as_placed(), Vec::new()));
    }
    // As Python's `(0,) * (len(built) - 1)`: no gap for no rows, which
    // native_offsets refuses.
    let gaps = vec![0; built.len().saturating_sub(1)];
    let found = stacked(
        tech,
        least_rows,
        built,
        &gaps,
        &[],
        groups,
        true,
        true,
        None,
    )?;
    let apart = |offsets: &[i64]| offsets.windows(2).map(|w| w[1] - w[0]).collect();
    if !found.beyond {
        return Ok((apart(&found.offsets), Vec::new()));
    }
    let alone = stacked(
        tech,
        least_rows,
        built,
        &gaps,
        &[],
        groups,
        false,
        true,
        None,
    )?;
    let leasts: Vec<i64> = apart(&alone.offsets);
    let as_placed: Vec<i64> = as_placed();
    // The rows as placed hold every least, which a rule folded into a gap
    // beyond a row's neighbour may not: then each gap as placed, as before.
    if as_placed.iter().zip(&leasts).any(|(p, l)| p < l) {
        return Ok((as_placed, Vec::new()));
    }
    // Each gap's floor in the lowering, bottom up: its least and its stated
    // least, the stated gap between the envelopes as a distance between the
    // offsets; or as placed where the layout pins it.
    let floors: Vec<i64> = (0..leasts.len())
        .map(|k| -> Result<i64> {
            Ok(match stated.get(k) {
                Some(Gap::Pinned(_)) => as_placed[k],
                Some(Gap::AtLeast(nm)) => {
                    leasts[k].max(top(of(&built[k]))? + nm - bottom(of(&built[k + 1]))?)
                }
                None => leasts[k],
            })
        })
        .collect::<Result<_>>()?;
    // Each bound that the leasts don't hold, which the lowering's discovery,
    // holding the leasts alone, must be given; and whether the floors after
    // it hold every one, where none needs to be given at all.
    let mut bounds = Vec::new();
    let mut floors_hold = true;
    for bound in passive_bounds(tech, built, groups)? {
        if placed[bound.upper] - placed[bound.lower] < bound.least {
            return Ok((as_placed, Vec::new()));
        }
        if bound.least <= alone.offsets[bound.upper] - alone.offsets[bound.lower] {
            continue;
        }
        if bound.least > floors[bound.lower..bound.upper].iter().sum::<i64>() {
            floors_hold = false;
        }
        bounds.push(bound);
    }
    if floors_hold {
        return Ok((as_placed, Vec::new()));
    }
    Ok((leasts, bounds))
}

/// A bound between two rows that aren't neighbours, by their indices in the
/// rows given, bottom up: row `upper`'s offset at least `least` nm above row
/// `lower`'s, on the grid (placed.proto's `Rows.beyond`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bound {
    pub lower: usize,
    pub upper: usize,
    pub least: i64,
}

/// Every bound that a passive row keeps beyond its neighbour, whatever the
/// rows' places, as [`beyond_passives`] keeps it of each row from each row
/// below its neighbour where one of the two is a passive row and no row of
/// cells stands between them ([`passive_gap`], the fill exclusions' space
/// waived where one `exclude_fill` names both, `groups`): row `upper`'s
/// offset at least the lower row's top, the gap and less the upper row's
/// bottom above row `lower`'s, on the grid, as the stacking puts a row
/// that the bound raises on it. Bottom up, by the upper row and then the
/// lower; refused past [`REACH`], as the stacking refuses it.
pub fn passive_bounds(
    tech: &Tech,
    built: &[Stacked],
    groups: &[Option<usize>],
) -> Result<Vec<Bound>> {
    let passive = |r: &Stacked| matches!(r, Stacked::Drawing(_));
    let cells = |r: &Stacked| matches!(r, Stacked::Cells(_));
    let wide = i128::from;
    let mut found = Vec::new();
    for i in 0..built.len() {
        if cells(&built[i]) {
            continue;
        }
        // The rows above the nearest row of cells below it, as
        // `beyond_passives` reads them.
        let first = (0..i)
            .rev()
            .find(|&k| cells(&built[k]))
            .map_or(0, |k| k + 1);
        let b = of(&built[i]);
        for j in first..i.saturating_sub(1) {
            if !(passive(&built[j]) || passive(&built[i])) {
                continue;
            }
            let a = of(&built[j]);
            let gap = passive_gap(tech, a, b, group_of(groups, j), group_of(groups, i))?;
            let least = reached(wide(top(a)?) + wide(gap) - wide(bottom(b)?), "a row")?;
            found.push(Bound {
                lower: j,
                upper: i,
                least: tech.snap_up(least)?,
            });
        }
    }
    Ok(found)
}

/// Whether a row of `built` keeps the rules from a row beyond its
/// neighbour ([`faced`]) whatever their places: a row of cells among three
/// rows or more, as a row keeps them from every row below from which a row
/// of cells may leave it nearer than its neighbour. A passive row's bounds
/// beyond its neighbour ([`beyond_passives`]) are the lowering's own, as
/// differences of two rows' offsets, where one raises a row
/// ([`least_apart`]).
pub fn beyond_neighbours(built: &[Stacked]) -> bool {
    built.len() >= 3 && built.iter().any(|r| matches!(r, Stacked::Cells(_)))
}

/// The least gap from row `a`'s `top` to the `bottom` of row `b` above it,
/// rows of transistors or taps, with no gap asked for: the rules between
/// their shapes, between diffusion of different implants or wells, and a
/// tap's array of contacts ([`tap_array_gap`]).
pub fn least_gap(tech: &Tech, least_rows: LeastRows, a: &mos::Row, b: &mos::Row) -> Result<i64> {
    let between = |tech: &Tech, la: &str, lb: &str| space_between(tech, least_rows, la, lb);
    let rules = rules_gap(tech, &a.shapes, a.top, &b.shapes, b.bottom, &between)?;
    let active = active_gap(tech, a, b)? - (b.active.y0 - b.bottom) - (a.top - a.active.y1);
    let array = tap_array_gap(tech, Of::Row(a), Of::Row(b))?;
    Ok(rules.max(active).max(array))
}

/// What the stacking reads of a frame whose rows stand under two sets of
/// MOSFET markers or more (proposals/done/mosfet_classes.md, "Step 6 design"),
/// its rows those of transistors and taps alone, bottom up as the rows
/// that it stacks: each row's view, under its markers; each row's connected
/// n-well's views, none for a row outside wells, whose figures are each the
/// largest that they give ([`well_enclosure`]); of each gap, bottom up, the
/// bound between its two rows, a band's or a well span's, the least by
/// which the upper row's offset stands above the lower's, where one is
/// given; and the bounds beyond a neighbour, a band's, a well span's and
/// two wells' apart, each with its reason, which [`least_mixed`] gives
/// whole where the gaps' leasts don't hold them.
#[derive(Clone, Default)]
pub struct Mixed<'t> {
    pub views: Vec<&'t Tech>,
    pub wells: Vec<Vec<&'t Tech>>,
    pub neighbours: Vec<Option<i64>>,
    pub beyond: Vec<(Bound, String)>,
    // Of each row, bottom up, how far its well's edge reaches past its
    // diffusion down and up where an annulus draws it further than its
    // well's enclosure (`outward`); none elsewhere.
    pub outward: Vec<Outward>,
}

/// How far a row's well's edge reaches past its diffusion, down and up,
/// where a ring around a ring's annulus grows it past its well's enclosure
/// to the n-well's least width (`annulus`): its outer tap rows'.
pub type Outward = (Option<i64>, Option<i64>);

/// A ring around a ring's annulus's reach past one of its outer tap rows,
/// `height` tall, outwards, at `enclosure`, the annulus's enclosure of its
/// taps, and the n-well's least width `least`, as [`annulus`] draws it.
pub fn annulus_reach(enclosure: i64, least: i64, height: i64) -> i64 {
    enclosure.max(least - enclosure - height)
}

impl Mixed<'_> {
    /// The least gap between the envelopes of rows `lower` and `lower + 1`,
    /// `a` and `b` above it ([`least_gap`] of a mixed frame): each figure
    /// of a rule between their shapes the larger of the two rows' views';
    /// a row's implant's reach past its diffusion its own; and a well's
    /// edge, past the diffusion of the row in it, by its connected well's
    /// enclosure, the n-well's space to the other row's diffusion the
    /// larger of that well's figures and the other row's view.
    pub fn least_gap(
        &self,
        least_rows: LeastRows,
        lower: usize,
        a: &mos::Row,
        b: &mos::Row,
    ) -> Result<i64> {
        let (va, vb) = (self.views[lower], self.views[lower + 1]);
        let between = |tech: &Tech, la: &str, lb: &str| space_between(tech, least_rows, la, lb);
        let rules = rules_gap(va, &a.shapes, a.top, &b.shapes, b.bottom, &between)?.max(rules_gap(
            vb, &a.shapes, a.top, &b.shapes, b.bottom, &between,
        )?);
        let active =
            self.active_gap(lower, a, b)? - (b.active.y0 - b.bottom) - (a.top - a.active.y1);
        let array = tap_array_gap(va, Of::Row(a), Of::Row(b))?;
        Ok(rules.max(active).max(array))
    }

    /// [`active_gap`] of rows `lower` and `lower + 1`, `a` and `b` above it,
    /// as [`Mixed::least_gap`] reads their views and their wells.
    fn active_gap(&self, lower: usize, a: &mos::Row, b: &mos::Row) -> Result<i64> {
        let (va, vb) = (self.views[lower], self.views[lower + 1]);
        let (la, lb) = (active_layer(&a.kind), active_layer(&b.kind));
        let mut need = 0;
        if implant_of(&a.kind) != implant_of(&b.kind) {
            need = need.max(implant_reach(va, a)?.1 + implant_reach(vb, b)?.0);
        }
        if in_well(&a.kind) != in_well(&b.kind) {
            // The well's edge facing the other row: an annulus's as drawn,
            // where it grows past the well's enclosure.
            let (inside, well, outside, other, grown) = if in_well(&a.kind) {
                let up = self.outward.get(lower).and_then(|o| o.1);
                (la, &self.wells[lower], lb, vb, up)
            } else {
                let down = self.outward.get(lower + 1).and_then(|o| o.0);
                (lb, &self.wells[lower + 1], la, va, down)
            };
            let space = well_space_to(well, outside)?.max(other.space("nwell", Some(outside))?);
            let edge = well_enclosure(well, inside)?.max(grown.unwrap_or(i64::MIN));
            need = need.max(edge + space);
        }
        let clearance = va.pdk().layout.mos.poly_contact_to_pplus_nm;
        if clearance != 0 {
            for (row, other, view, above) in [(a, b, vb, true), (b, a, va, false)] {
                if implant_of(&other.kind) != "pplus" {
                    continue;
                }
                let enclosure = view.enclosure("pplus", active_layer(&other.kind))?.sides;
                for contact in poly_contacts(row) {
                    let reach = if above {
                        contact.y1 - row.active.y1
                    } else {
                        row.active.y0 - contact.y0
                    };
                    need = need.max(reach + clearance + enclosure);
                }
            }
        }
        Ok(need)
    }

    /// How far the well of the row at `index` reaches past its diffusion:
    /// its connected well's enclosure of it ([`Reach`]).
    pub fn reach(&self, index: usize, row: &mos::Row) -> Result<i64> {
        well_enclosure(&self.wells[index], active_layer(&row.kind))
    }
}

/// A connected n-well's enclosure of `layer`, the largest that the views
/// of its rows, `views`, give: none of an empty list.
pub fn well_enclosure(views: &[&Tech], layer: &str) -> Result<i64> {
    let mut found = 0;
    for view in views {
        found = found.max(view.enclosure("nwell", layer)?.sides);
    }
    Ok(found)
}

/// A connected n-well's space to `layer` outside it, the largest that the
/// views of its rows, `views`, give.
pub fn well_space_to(views: &[&Tech], layer: &str) -> Result<i64> {
    let mut found = 0;
    for view in views {
        found = found.max(view.space("nwell", Some(layer))?);
    }
    Ok(found)
}

/// A connected n-well's space from another n-well, the largest that the
/// views of its rows, `views`, give.
pub fn well_space(views: &[&Tech]) -> Result<i64> {
    let mut found = 0;
    for view in views {
        found = found.max(view.space("nwell", None)?);
    }
    Ok(found)
}

/// A mixed frame's rows' offsets, stacked as [`native_offsets`] stacks
/// them, `gaps` between their envelopes, each bound of `mixed` between
/// neighbours part of their gap and each beyond a neighbour raising its
/// upper row where it places it.
pub fn native_offsets_mixed(
    tech: &Tech,
    least_rows: LeastRows,
    built: &[Stacked],
    gaps: &[i64],
    mixed: &Mixed<'_>,
) -> Result<Vec<i64>> {
    Ok(stacked(
        tech,
        least_rows,
        built,
        gaps,
        &[],
        &[],
        true,
        true,
        Some(mixed),
    )?
    .offsets)
}

/// A mixed frame's gaps' leasts, bottom up, and of `mixed`'s bounds beyond
/// a neighbour, by their indices, those given whole (proposals/done/
/// mosfet_classes.md, "Step 6 design"): the rows stacked with no gap
/// stated, each bound between neighbours part of their gap and none beyond
/// a neighbour raising a row, whatever the gaps stated, a function of the
/// rows alone, as `least_measured`'s key has it; and every bound beyond a
/// neighbour whose two rows those leasts stand nearer than it asks. None
/// of `least_apart`'s shortcuts for a passive row's bounds is taken.
pub fn least_mixed(
    tech: &Tech,
    least_rows: LeastRows,
    built: &[Stacked],
    mixed: &Mixed<'_>,
) -> Result<(Vec<i64>, Vec<usize>)> {
    let gaps = vec![0; built.len().saturating_sub(1)];
    let alone = stacked(
        tech,
        least_rows,
        built,
        &gaps,
        &[],
        &[],
        false,
        true,
        Some(mixed),
    )?;
    let leasts: Vec<i64> = alone.offsets.windows(2).map(|w| w[1] - w[0]).collect();
    let given = (mixed.beyond.iter().enumerate())
        .filter(|(_, (b, _))| alone.offsets[b.upper] - alone.offsets[b.lower] < b.least)
        .map(|(k, _)| k)
        .collect();
    Ok((leasts, given))
}

/// The highest (or lowest) edge of each layer's shapes, in the order of
/// Python's dict of them.
fn extremes(shapes: &[Shape], highest: bool) -> Vec<(&str, i64)> {
    let mut out: Vec<(&str, i64)> = Vec::new();
    for shape in shapes {
        let value = if highest {
            shape.rect.y1
        } else {
            shape.rect.y0
        };
        match out.iter_mut().find(|(layer, _)| *layer == shape.layer) {
            Some((_, kept)) => {
                *kept = if highest {
                    (*kept).max(value)
                } else {
                    (*kept).min(value)
                };
            }
            None => out.push((&shape.layer, value)),
        }
    }
    out
}

type SpaceOf<'a> = dyn Fn(&Tech, &str, &str) -> Result<i64> + 'a;

/// The least gap between rows whose envelopes end at `lower_top` and
/// `upper_bottom` for the rules between their shapes, `lower` and `upper`,
/// by `space_of` between two layers: the space between shapes of one
/// layer, more from wide metal, and the rules between layers.
fn rules_gap(
    tech: &Tech,
    lower: &[Shape],
    lower_top: i64,
    upper: &[Shape],
    upper_bottom: i64,
    space_of: &SpaceOf<'_>,
) -> Result<i64> {
    let mut gap = 0;
    let tops = extremes(lower, true);
    let bottoms = extremes(upper, false);
    for (la, top) in &tops {
        for (lb, bottom) in &bottoms {
            let mut space = space_of(tech, la, lb)?;
            if la == lb && space != 0 {
                // Wide metal, such as a rail of a stated width (place_rows's
                // rail_widths), keeps more from the layer's other shapes.
                let below = wide_space(tech, lower, la)?;
                let above = wide_space(tech, upper, la)?;
                space = space.max(below).max(above);
            }
            if space != 0 {
                gap = gap.max(space - (bottom - upper_bottom) - (lower_top - top));
            }
        }
    }
    Ok(gap)
}

/// The least gap between row `a` and row `b` above it where either is a tap
/// of more than one row of contacts on which an array of contacts can form,
/// on a PDK whose contacts keep a larger space in an array: the other
/// row's contacts at least the array's pitch from the tap's; else 0.
fn tap_array_gap(tech: &Tech, a: Of<'_>, b: Of<'_>) -> Result<i64> {
    let cut = tech.cut("contact")?;
    if cut.array_space_nm == 0 {
        return Ok(0);
    }
    let shortest = (i64::from(cut.array_cuts) - 1) * (cut.size_nm + cut.array_space_nm);
    let passive = [a, b].iter().any(|r| !matches!(r, Of::Row(_)));
    let arrayed = [a, b].iter().any(|r| match r {
        Of::Row(r) => r.contact_rows > 1 && (passive || r.active.width() >= shortest),
        Of::Drawing(_) | Of::Cells(_) => false,
    });
    if !arrayed {
        return Ok(0);
    }
    let below: Vec<i64> = shapes(a)
        .iter()
        .filter(|s| s.layer == "contact")
        .map(|s| s.rect.y1)
        .collect();
    let above: Vec<i64> = shapes(b)
        .iter()
        .filter(|s| s.layer == "contact")
        .map(|s| s.rect.y0)
        .collect();
    if below.is_empty() || above.is_empty() {
        return Ok(0);
    }
    let pitch = cut.size_nm + cut.array_space_nm;
    Ok(pitch - (least(above)? - bottom(b)?) - (top(a)? - most(below)?))
}

/// The least gap between row `a` and row `b` above it, one of them or both
/// passive rows: the rules between their shapes, with a row of transistors'
/// or taps' implant and well as far as they reach past its diffusion
/// ([`reaching`]), on every layer that has a rule, but none between the
/// PDK's fill exclusions where `group_a` and `group_b` are the same
/// `exclude_fill`, whose exclusions the layout merges; where they are of
/// two statements, or one is in a statement and already carries the
/// exclusion layer (as a row of capacitor units whose legs reach past its
/// plates' exclusions), each stated row's exclusion spans its drawn bound
/// as `excluded_areas` draws it; a MIM capacitor's top plates kept from the
/// layers that they must not straddle ([`plates_clear`]); and the passive
/// rows' clearances, which the other's shapes that each holds keep from its
/// bounding box ([`drawings_clear`]).
/// Whether `shapes` carry any shape on one of `tech`'s stated-fill-exclusion
/// layers (e.g., GF180MCU's PMNDMY or SKY130's waffle drops).
fn has_stated_fill(tech: &Tech, shapes: &[Shape]) -> bool {
    let stated = &tech.pdk().layout.stated_fill_exclusions;
    !stated.is_empty() && shapes.iter().any(|s| stated.contains(&s.layer))
}

/// Extends a stated passive row's `fill_exclusion` shape to its full drawn
/// bounding box (`d.bbox()`) when spacing it against another row whose
/// exclusions are not merged with it, so `finish`'s stated box (which bounds
/// all shapes owned by the passive row, including `capacitor_units` legs)
/// keeps the PDK's full exclusion space (DE.4).
fn extend_stated_passive_fill(
    tech: &Tech,
    a: Of<'_>,
    b: Of<'_>,
    group_a: Option<usize>,
    group_b: Option<usize>,
    lower: &mut Vec<Shape>,
    upper: &mut Vec<Shape>,
) -> Result<()> {
    let fill = &tech.pdk().layout.fill_exclusion;
    if fill.is_empty() {
        return Ok(());
    }
    let cells_all_merged = |c: &Cells, g: usize| {
        c.fills.values().any(|&f| f == g)
            && !c
                .shapes
                .iter()
                .enumerate()
                .any(|(k, s)| s.layer == *fill && c.fills.get(&k) != Some(&g))
    };
    let merged = match (a, b) {
        (Of::Cells(c), Of::Drawing(_)) => group_b.is_some_and(|g| cells_all_merged(c, g)),
        (Of::Drawing(_), Of::Cells(c)) => group_a.is_some_and(|g| cells_all_merged(c, g)),
        _ => matches!((group_a, group_b), (Some(x), Some(y)) if x == y),
    };
    if merged {
        return Ok(());
    }
    let stated_a = group_a.is_some()
        || matches!(a, Of::Cells(c) if !c.fills.is_empty() || has_stated_fill(tech, lower));
    let stated_b = group_b.is_some()
        || matches!(b, Of::Cells(c) if !c.fills.is_empty() || has_stated_fill(tech, upper));
    let both_stated = stated_a && stated_b;
    if let Of::Drawing(d) = a
        && group_a.is_some()
        && (both_stated || lower.iter().any(|s| s.layer == *fill))
    {
        lower.push(Shape::new(fill, d.bbox()?, ""));
    }
    if let Of::Drawing(d) = b
        && group_b.is_some()
        && (both_stated || upper.iter().any(|s| s.layer == *fill))
    {
        upper.push(Shape::new(fill, d.bbox()?, ""));
    }
    Ok(())
}

fn passive_gap(
    tech: &Tech,
    a: Of<'_>,
    b: Of<'_>,
    group_a: Option<usize>,
    group_b: Option<usize>,
) -> Result<i64> {
    let (mut lower, mut upper) = (
        stacked_shapes(tech, a, None)?,
        stacked_shapes(tech, b, None)?,
    );
    let (a_top, b_bottom) = (top(a)?, bottom(b)?);
    let fill = &tech.pdk().layout.fill_exclusion;
    let merged = matches!((group_a, group_b), (Some(x), Some(y)) if x == y);
    extend_stated_passive_fill(tech, a, b, group_a, group_b, &mut lower, &mut upper)?;
    let space = |tech: &Tech, la: &str, lb: &str| {
        if merged && la == fill && lb == fill {
            return Ok(0);
        }
        Ok(spacing::layer_space(tech, la, lb)?)
    };
    let gap = rules_gap(tech, &lower, a_top, &upper, b_bottom, &space)?;
    let gap = plates_clear(tech, gap, (a_top, b_bottom), &lower, &upper);
    drawings_clear(tech, gap, a, b, &lower, &upper)
}

/// `gap`, between rows whose envelopes end at `lower_top` and
/// `upper_bottom`, of shapes `lower` and `upper` as [`stacked_shapes`]
/// reads them, wide enough that no shape of either on a layer that a MIM
/// capacitor's top plate of the other must not straddle
/// (`CapacitorLayout.no_straddle`, sky130A's capm.10) reaches under the
/// plate: they meet at most, as the plate's projection onto those layers
/// keeps them in a row of cells' seam and between frames
/// (`spacing::plate_obstacles`), each layer's highest or lowest edge
/// wherever it is across.
fn plates_clear(
    tech: &Tech,
    gap: i64,
    (lower_top, upper_bottom): (i64, i64),
    lower: &[Shape],
    upper: &[Shape],
) -> i64 {
    let edge = |shapes: &[Shape], layer: &str, highest: bool| {
        let on = shapes.iter().filter(|s| s.layer == layer);
        if highest {
            on.map(|s| s.rect.y1).max()
        } else {
            on.map(|s| s.rect.y0).min()
        }
    };
    let mut gap = gap;
    // The upper row's plates over the lower row's shapes, and the lower
    // row's under the upper's.
    for plate in spacing::plate_obstacles(tech, &spacing_shapes(upper)) {
        if let Some(highest) = edge(lower, plate.layer, true) {
            gap = gap.max((highest - lower_top) - (plate.rect.y0 - upper_bottom));
        }
    }
    for plate in spacing::plate_obstacles(tech, &spacing_shapes(lower)) {
        if let Some(lowest) = edge(upper, plate.layer, false) {
            gap = gap.max((plate.rect.y1 - lower_top) - (lowest - upper_bottom));
        }
    }
    gap
}

/// The least gap between row `a` and row `b` above it, where one of them
/// is a row of cells or one stands between them: as near as the rules
/// between their shapes allow where they stand across
/// (`spacing::clearance_above`, as rows of cells' cells stand side by side
/// by `spacing::clearance`), a row of transistors' or taps' implant and
/// well among them as `across` says they are drawn ([`drawn_reach`]), but
/// no space between two shapes of a meet's pins' metal (`Cells::joins`);
/// each pair of their shapes where they face the largest
/// space that any rule asks between their layers, as cells side by side
/// keep it at a seam ([`seams::clearance_above`]), the implant and well
/// among them, but those parts; a row of transistors' or taps' implant and
/// well kept out of a row of cells' box; and a passive row's drawing's
/// clearance, which the other's shapes that it holds keep from its box
/// ([`drawings_clear`]). A gap below 0 is none: the
/// rows' envelopes, a row of cells' its cells' boxes, don't overlap. The
/// arrays' reach between cuts is [`faced`]'s, where the rows stand.
fn cells_gap(
    tech: &Tech,
    least_rows: LeastRows,
    a: Of<'_>,
    b: Of<'_>,
    across: Option<&Across>,
    group_a: Option<usize>,
    group_b: Option<usize>,
) -> Result<i64> {
    #[cfg(test)]
    tests::CELLS_GAPS.with(|read| read.set(read.get() + 1));
    let (mut lower, mut upper) = (
        stacked_shapes(tech, a, across)?,
        stacked_shapes(tech, b, across)?,
    );
    extend_stated_passive_fill(tech, a, b, group_a, group_b, &mut lower, &mut upper)?;
    let (a_top, b_bottom) = (top(a)?, bottom(b)?);
    // `b` standing on `a`, its bottom at `a`'s top: the gap 0.
    let dy = reached(i128::from(a_top) - i128::from(b_bottom), "a row")?;
    let raised = raised_shapes(&upper, dy);
    let joined = |i: usize, j: usize| match (a, b) {
        (Of::Cells(below), Of::Cells(above)) => below.joined(i, above, j),
        _ => false,
    };
    let mut gap = spacing::clearance_above(
        tech,
        &spacing_shapes(&lower),
        &spacing_shapes(&raised),
        least_rows,
        &joined,
        (&[], &[]),
    )?
    .max(seams::clearance_above(
        tech, least_rows, &lower, &raised, &joined,
    )?);
    // A row of transistors' or taps' implant and well stay out of a row of
    // cells' box, as no rule spaces n+ from p+, and the row of cells is
    // outside wells.
    if let (Of::Row(_), Of::Cells(_)) = (a, b) {
        gap = gap.max(most(lower.iter().map(|s| s.rect.y1))? - a_top);
    }
    if let (Of::Cells(_), Of::Row(_)) = (a, b) {
        gap = gap.max(b_bottom - least(upper.iter().map(|s| s.rect.y0))?);
    }
    drawings_clear(tech, gap, a, b, &lower, &upper)
}

/// Where `second` stands, moved right, or where `up`, up, from where it
/// stands by `from`, the move that the rules between the shapes ask, or
/// more, for its cuts to stand clear of `first`'s arrays on every cut layer
/// ([`array_pass`], `gated` as it says) at the place that it moves to: each
/// move widens the clusters that it doesn't part, which can make one an
/// array on another layer, as a 15 nm move that a via3 cluster asks for
/// widens a via2 cluster of 16 cuts from 1.81 um across to 1.825, whose cuts
/// across the seam still face 375 nm apart; so every cut layer is checked
/// again at each place, on the grid, until none asks for more. It ends: a
/// move that a layer asks for stands every cut of `second` on it that faces
/// one of `first`'s past the reach, which further moves only widen, so that
/// the layer asks for nothing again, and each move but the last settles one
/// layer at least. Cells side by side take it gated (`instances::beside`),
/// rows one above the other not ([`faced`]). Refused past [`REACH`].
pub(crate) fn clear_of_arrays(
    tech: &Tech,
    first: &[Shape],
    second: &[Shape],
    from: i64,
    up: bool,
    gated: bool,
) -> Result<i64> {
    let ruled = tech
        .pdk()
        .layout
        .cuts
        .iter()
        .filter(|c| c.array_space_nm > 0)
        .count();
    let mut d = from;
    for _ in 0..=ruled {
        let there: Vec<Shape> = second
            .iter()
            .map(|s| {
                let rect = if up {
                    s.rect.moved(0, d)
                } else {
                    s.rect.moved(d, 0)
                };
                Shape::new(&s.layer, rect, &s.net)
            })
            .collect();
        let further = array_pass(tech, first, &there, up, gated)?;
        if further == 0 {
            return Ok(d);
        }
        let what = if up {
            "a row clear of the cuts below it"
        } else {
            "a cell clear of the cuts before it"
        };
        d = tech.snap_up(reached(i128::from(d) + i128::from(further), what)?)?;
    }
    unreachable!("each move settles a cut layer for good, and {ruled} have an array rule")
}

/// How much further `second` must move right, or where `up`, up, from
/// where it stands, for its cuts to stand clear of `first`'s on each cut
/// layer whose PDK holds the cuts of an array further apart than others
/// (`Cut::array_space_nm`, GF180MCU's V*.2b), where the two sides' cuts
/// would join across the seam, as they stand, into a cluster that the PDK
/// reads as an array ([`joins_into_an_array`]): further apart than the
/// reach at which its decks join two cuts into one cluster
/// (`array_reach_nm`), corner to corner too, by a grid step, or the array's
/// space where the descriptor gives no reach; else the ordinary space
/// holds, which the clearance keeps. Where not `gated`, the reach is kept
/// between every two cuts that face across the seam on such a layer,
/// whether or not they would make an array: across two rows, whose seam a
/// lowering may widen, which widens a cluster that it doesn't part, a
/// cluster that the gate passes could become an array; parted past the
/// reach, no widening joins them. One pass over the cut layers, each read
/// where the shapes stand; the most of their asks (again at each move:
/// [`clear_of_arrays`]).
pub fn array_pass(
    tech: &Tech,
    first: &[Shape],
    second: &[Shape],
    up: bool,
    gated: bool,
) -> Result<i64> {
    let w = i128::from;
    // A rectangle's ends along the way that `second` moves, and across it.
    let along = |r: &Rect| if up { (r.y0, r.y1) } else { (r.x0, r.x1) };
    let across = |r: &Rect| if up { (r.x0, r.x1) } else { (r.y0, r.y1) };
    let mut need: i128 = 0;
    for cut in &tech.pdk().layout.cuts {
        if cut.array_space_nm <= 0 {
            continue;
        }
        let keep = w(placed::cell_rules::array_keep(
            tech,
            cut.array_reach_nm,
            cut.array_space_nm,
        ));
        let on = |shapes: &[Shape]| -> Vec<Rect> {
            shapes
                .iter()
                .filter(|s| s.layer == cut.name)
                .map(|s| s.rect)
                .collect()
        };
        let (before, after) = (on(first), on(second));
        if gated && !joins_into_an_array(cut, &before, &after) {
            continue;
        }
        for a in &before {
            for b in &after {
                let ((a0, a1), (b0, b1)) = (across(a), across(b));
                if w(b0) < w(a1) + keep && w(a0) < w(b1) + keep {
                    need = need.max(w(along(a).1) + keep - w(along(b).0));
                }
            }
        }
    }
    reached(need, "a cell clear of the cuts before it")
}

/// Whether cuts of `cut`'s layer, `left`'s and `right`'s as they stand, join
/// across the seam between two cells, side by side or one above the other,
/// into a cluster that the PDK reads as an array, as its decks read cuts
/// (pdk.proto's `Cut`; third_party/drc/gf180mcuD/sections/cuts.drc): two cuts join
/// where they stand at most the reach apart along x and along y, which
/// joins diagonal neighbours that the decks join only where other cuts fill
/// between them too, so that it errs towards an array; and a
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
pub(crate) fn joins_into_an_array(cut: &Cut, left: &[Rect], right: &[Rect]) -> bool {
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

/// What stacking reads of a row's shapes: a row of transistors' or taps'
/// with its implant and well as far as they reach past its diffusion
/// ([`reaching`]), or, where `across` gives the frame's rows' span, as far
/// across as they are drawn ([`drawn_reach`]); and a drawing's or a row of
/// cells' own.
fn stacked_shapes(tech: &Tech, row: Of<'_>, across: Option<&Across>) -> Result<Vec<Shape>> {
    Ok(match (row, across) {
        (Of::Row(r), Some(across)) => drawn_reach(tech, r, across)?,
        (Of::Row(r), None) => reaching(tech, r)?,
        (Of::Drawing(d), _) => d.shapes.clone(),
        (Of::Cells(c), _) => c.shapes.clone(),
    })
}

/// A row of transistors' or taps' shapes, with its implant and, in a well,
/// its well as `edged` draws them where the row ends a run: up and down as
/// far as they reach past its diffusion, but across the frame's every row
/// of transistors and taps (`across`), past their extents by the most that
/// an implant encloses and that a well reaches, which is wider than the row
/// itself where a wider row shares the run; and where it has butted taps,
/// the other implant across alike. A row of cells beside it keeps the rules
/// from them as drawn, not from the row's own width.
fn drawn_reach(tech: &Tech, row: &mos::Row, across: &Across) -> Result<Vec<Shape>> {
    let active = row.extent();
    let (below, above) = implant_reach(tech, row)?;
    let (x0, x1) = (across.left - across.implant, across.right + across.implant);
    let band = Rect::checked(x0, active.y0 - below, x1, active.y1 + above)?;
    let layer = implant_of(&row.kind);
    let mut shapes = row.shapes.clone();
    shapes.push(Shape::new(layer, band, ""));
    if !row.butts.is_empty() {
        let other = if layer == "nplus" { "pplus" } else { "nplus" };
        shapes.push(Shape::new(other, band, ""));
    }
    if in_well(&row.kind) {
        let reach = well_reach(tech, row)?;
        shapes.push(Shape::new(
            "nwell",
            Rect::checked(
                across.left - across.well,
                active.y0 - reach,
                across.right + across.well,
                active.y1 + reach,
            )?,
            "",
        ));
    }
    Ok(shapes)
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

/// `gap`, between row `a` and row `b` above it, of shapes `lower` and
/// `upper` as [`stacked_shapes`] reads them, wide enough that a passive
/// row's drawing's clearance stands between its box and those of the
/// other's shapes that it holds ([`held_layer`]): a MIM capacitor's those
/// on its bottom plate's layer, a resistor's every one.
fn drawings_clear(
    tech: &Tech,
    gap: i64,
    a: Of<'_>,
    b: Of<'_>,
    lower: &[Shape],
    upper: &[Shape],
) -> Result<i64> {
    let (a_top, b_bottom) = (top(a)?, bottom(b)?);
    let held = |d: &Drawing| {
        let layer = held_layer(tech, d);
        move |s: &&Shape| layer.is_none_or(|l| s.layer == l)
    };
    let mut gap = gap;
    if let Of::Drawing(d) = b {
        let highest = lower.iter().filter(held(d)).map(|s| s.rect.y1).max();
        if let Some(highest) = highest {
            gap = gap.max(d.clearance - (a_top - highest));
        }
    }
    if let Of::Drawing(d) = a {
        let lowest = upper.iter().filter(held(d)).map(|s| s.rect.y0).min();
        if let Some(lowest) = lowest {
            gap = gap.max(d.clearance - (lowest - b_bottom));
        }
    }
    Ok(gap)
}

/// The one layer whose shapes keep passive row drawing `d`'s clearance
/// from its box, where only one does, as frames side by side read it
/// (`placed::facing::held_layer`): a MIM capacitor's bottom plate's, its
/// top plate kept from the layers that it must not straddle
/// ([`plates_clear`]); None for a resistor's, which every shape keeps.
fn held_layer<'a>(tech: &'a Tech, d: &Drawing) -> Option<&'a str> {
    placed::facing::held_layer(tech, d.shapes.iter().map(|s| s.layer.as_str()))
}

/// A row's shapes, with its implant and, in a well, its well as far as they
/// reach past its diffusion, as [`edged`] draws them where a
/// passive row ends their runs, across its butted taps too; an edge past 64
/// bits refused ([`Error::past_64_bits`]) where it would panic. Only the
/// rows step's stacking calls it, whose rows stand within [`REACH`], so no
/// row reaches that edge today; sign-off's redraw doesn't call it.
fn reaching(tech: &Tech, row: &mos::Row) -> Result<Vec<Shape>> {
    let active = row.extent();
    let (below, above) = implant_reach(tech, row)?;
    let mut shapes = row.shapes.clone();
    shapes.push(Shape::new(
        implant_of(&row.kind),
        Rect::checked(
            active.x0,
            difference(active.y0, below)?,
            active.x1,
            sum(active.y1, above)?,
        )?,
        "",
    ));
    if in_well(&row.kind) {
        let reach = well_reach(tech, row)?;
        let well = active
            .checked_grown(reach, reach)
            .ok_or_else(Error::past_64_bits)??;
        shapes.push(Shape::new("nwell", well, ""));
    }
    Ok(shapes)
}

/// The space that wide metal on `layer` among `shapes` keeps from the
/// layer's other shapes, where there is any (`Tech::wide_space`); else 0.
fn wide_space(tech: &Tech, shapes: &[Shape], layer: &str) -> Result<i64> {
    if !tech.is_conductor(layer) || tech.is_cut(layer) {
        return Ok(0);
    }
    // Python's `max(..., default=0)`: 0 for none, else the most.
    let mut found: Option<i64> = None;
    for s in shapes.iter().filter(|s| s.layer == layer) {
        let space = tech.wide_space(layer, s.rect.width().min(s.rect.height()))?;
        found = Some(found.map_or(space, |f| f.max(space)));
    }
    Ok(found.unwrap_or(0))
}

/// Layers whose rules between rows [`active_gap`] gives.
const IMPLANTS: [&str; 3] = ["nplus", "pplus", "nwell"];

/// The space at which rows' shapes on layers `a` and `b` are placed, their
/// drawn space (`Tech::drawn_space`), or 0.
pub fn space_between(tech: &Tech, least_rows: LeastRows, a: &str, b: &str) -> Result<i64> {
    if IMPLANTS.contains(&a) || IMPLANTS.contains(&b) {
        return Ok(0);
    }
    if a == b {
        if tech.is_cut(a) {
            return Ok(tech.cut(a)?.space_nm);
        }
        return Ok(if tech.layer(a)?.min_space_nm != 0 {
            tech.drawn_space(a, None, least_rows)?
        } else {
            0
        });
    }
    // A rule between two layers is given once, either way round.
    for (layer, other) in [(a, b), (b, a)] {
        match tech.drawn_space(layer, Some(other), least_rows) {
            Ok(space) => return Ok(space),
            Err(tech::Error::Rules(_)) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(0)
}

/// The implant of a row of `kind`.
pub fn implant_of(kind: &str) -> &'static str {
    if kind == "nmos" || kind == "ntap" {
        "nplus"
    } else {
        "pplus"
    }
}

fn active_layer(kind: &str) -> &'static str {
    if kind == "ptap" || kind == "ntap" {
        "tap"
    } else {
        "diff"
    }
}

/// How far a row's implant reaches below and above its diffusion: as far
/// as it must enclose the diffusion, and for transistors, as far along the
/// gates' poly as the other implant must keep off it.
pub fn implant_reach(tech: &Tech, row: &mos::Row) -> Result<(i64, i64)> {
    let enclosure = tech
        .enclosure(implant_of(&row.kind), active_layer(&row.kind))?
        .sides;
    let rule = tech.pdk().layout.mos.implant_gate_poly_nm;
    let poly: Vec<&Rect> = row
        .shapes
        .iter()
        .filter(|s| s.layer == "poly")
        .map(|s| &s.rect)
        .collect();
    if rule == 0 || poly.is_empty() {
        return Ok((enclosure, enclosure));
    }
    let below = row.active.y0 - least(poly.iter().map(|r| r.y0))?;
    let above = most(poly.iter().map(|r| r.y1))? - row.active.y1;
    // Poly that ends nearer the gate than the rule must be clear of the
    // other implant altogether, edges included.
    let grid = tech.grid();
    Ok((
        enclosure.max((below + grid).min(rule)),
        enclosure.max((above + grid).min(rule)),
    ))
}

/// The least distance between the diffusion of rows `a` (below) and `b`,
/// for their implants and wells.
pub fn active_gap(tech: &Tech, a: &mos::Row, b: &mos::Row) -> Result<i64> {
    let (la, lb) = (active_layer(&a.kind), active_layer(&b.kind));
    let mut need = 0;
    if implant_of(&a.kind) != implant_of(&b.kind) {
        need = need.max(implant_reach(tech, a)?.1 + implant_reach(tech, b)?.0);
    }
    if in_well(&a.kind) != in_well(&b.kind) {
        let (inside, outside) = if in_well(&a.kind) { (la, lb) } else { (lb, la) };
        need =
            need.max(tech.enclosure("nwell", inside)?.sides + tech.space("nwell", Some(outside))?);
    }
    let clearance = tech.pdk().layout.mos.poly_contact_to_pplus_nm;
    if clearance != 0 {
        for (row, other, above) in [(a, b, true), (b, a, false)] {
            if implant_of(&other.kind) != "pplus" {
                continue;
            }
            let enclosure = tech.enclosure("pplus", active_layer(&other.kind))?.sides;
            for contact in poly_contacts(row) {
                let reach = if above {
                    contact.y1 - row.active.y1
                } else {
                    row.active.y0 - contact.y0
                };
                need = need.max(reach + clearance + enclosure);
            }
        }
    }
    Ok(need)
}

/// A row's contacts on poly: the gate heads, dummies too.
pub fn poly_contacts(row: &mos::Row) -> Vec<Rect> {
    let poly: Vec<&Rect> = row
        .shapes
        .iter()
        .filter(|s| s.layer == "poly")
        .map(|s| &s.rect)
        .collect();
    row.shapes
        .iter()
        .filter(|s| s.layer == "contact" && poly.iter().any(|p| p.overlaps(&s.rect)))
        .map(|s| s.rect)
        .collect()
}

/// A row that sets an edge ([`Edge`]), by where it was given: a row of the
/// rows placed, by its index; one of the bottom and top tap rows of a
/// guard ring's columns ([`RingColumns::rows`]); or of a ring around a ring
/// ([`Second::taps`]), each by the ring's index and 0 for the bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setter {
    Placed(usize),
    Column(usize, usize),
    Second(usize, usize),
}

/// An implant's or a well's bottom or top as the rows move apart: the row
/// that sets it, and where it stands with that row as placed. An implant's
/// edge that meets the other implant halfway between two rows stands at
/// the farther row's reach, which bounds where the halfway edge stands
/// whatever the gap between them; one that a row's gate contacts cut
/// stands with that row, and one that a guard ring's columns cut with the
/// ring's tap row that sets their bottom or top
/// (decisions/routing.md, "Frames side by side are placed in the
/// one solve, ...").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge {
    pub row: Setter,
    pub y: i64,
}

/// A shape with its bottom and top edges.
pub type Edged = (Shape, (Edge, Edge));

/// A guard ring around a ring of the other region's taps, as
/// [`edged`] draws its wells: its kind, its columns' taps,
/// left and right, its bottom and top tap rows, and the bounds of the taps
/// of the ring that it surrounds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Second {
    pub kind: String,
    pub columns: (Rect, Rect),
    pub taps: (mos::Row, mos::Row),
    pub inner: Rect,
}

/// A guard ring's columns, as [`edged`] draws their implant:
/// their taps, left and right, their implant, where it meets the other
/// implant on each side, and the ring's bottom and top tap rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RingColumns {
    pub taps: (Rect, Rect),
    pub layer: String,
    pub meeting: (i64, i64),
    pub rows: (mos::Row, mos::Row),
}

/// The rows of transistors and taps of `placed`, with their indices.
fn rows_of(placed: &[Stacked]) -> Vec<(usize, &mos::Row)> {
    placed
        .iter()
        .enumerate()
        .filter_map(|(i, r)| match r {
            Stacked::Row(r) => Some((i, r)),
            Stacked::Drawing(_) | Stacked::Cells(_) => None,
        })
        .collect()
}

/// Implants over each run of rows of one implant, and wells over each run
/// of rows in a well, from edge to edge of the rows of transistors and
/// taps, a passive row ending a run: the implants first, then the wells;
/// with a guard ring's `columns` and the rings around rings, `seconds`.
/// Each of a guard ring's `columns` ([`RingColumns`]) has its implant
/// across it, enclosing its tap, where the other implant stops, a ring's
/// before the ring's around it. Of a ring around a ring ([`Second`]), a
/// well's taps' ring is an annulus of n-well around the substrate's ring,
/// each side at least the well's least width, grown outwards; and a
/// substrate's taps' ring stands outside the well of the ring that it
/// surrounds, which stops the well's enclosure past that ring's columns.
/// Each shape with its bottom and top edges by the rows that set them
/// ([`Edge`]).
pub fn edged(
    tech: &Tech,
    placed: &[Stacked],
    columns: &[RingColumns],
    seconds: &[Second],
) -> Result<Vec<Edged>> {
    let enclosure = tech.enclosure("nwell", "tap")?.sides;
    edged_by(
        tech,
        placed,
        columns,
        seconds,
        &|_, r| well_reach(tech, r),
        &|_| Ok(enclosure),
    )
}

/// [`edged`] of a mixed frame (proposals/done/mosfet_classes.md, "Step 6
/// design"): each row's well reaching past its diffusion by `reach`, and
/// each ring around a ring's well, its annulus or the inner ring's well
/// that it stops, enclosing that ring's taps by `annulus`, its connected
/// well's figure, by the ring's index.
pub fn edged_by(
    tech: &Tech,
    placed: &[Stacked],
    columns: &[RingColumns],
    seconds: &[Second],
    reach: &Reach<'_>,
    annulus: &dyn Fn(usize) -> Result<i64>,
) -> Result<Vec<Edged>> {
    let rows = rows_of(placed);
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let left = least(rows.iter().map(|(_, r)| r.extent().x0))?;
    let right = most(rows.iter().map(|(_, r)| r.extent().x1))?;
    let mut implants = Vec::new();
    for segment in segments(placed) {
        implants.extend(self::implants(tech, &segment, left, right)?);
    }
    for (k, ring) in columns.iter().enumerate() {
        implants = columned(tech, implants, ring, k)?;
    }
    let wells = wells_by(placed, reach)?;
    implants.extend(self::seconds(tech, wells, seconds, annulus)?);
    Ok(implants)
}

/// [`edged`]'s wells where no ring stands around a ring, each with its
/// bottom and top edges: one over each run of `placed`'s rows in a well,
/// from edge to edge of the rows of transistors and taps, a passive row
/// ending its run.
pub fn wells(tech: &Tech, placed: &[Stacked]) -> Result<Vec<Edged>> {
    wells_by(placed, &|_, r| well_reach(tech, r))
}

/// How far a well reaches past the diffusion of the row at an index among
/// those placed: [`well_reach`] of one view, or in a mixed frame the
/// enclosure that its connected well's figures ask ([`well_enclosure`]).
pub type Reach<'a> = dyn Fn(usize, &mos::Row) -> Result<i64> + 'a;

/// [`wells`], each row's well reaching past its diffusion by `reach`.
pub fn wells_by(placed: &[Stacked], reach: &Reach<'_>) -> Result<Vec<Edged>> {
    let rows = rows_of(placed);
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let left = least(rows.iter().map(|(_, r)| r.extent().x0))?;
    let right = most(rows.iter().map(|(_, r)| r.extent().x1))?;
    // Python's `max(..., default=0)`: 0 for none, else the most.
    let mut enclosure: Option<i64> = None;
    for (i, r) in rows.iter().filter(|(_, r)| in_well(&r.kind)) {
        let reach = reach(*i, r)?;
        enclosure = Some(enclosure.map_or(reach, |e| e.max(reach)));
    }
    let enclosure = enclosure.unwrap_or(0);
    let mut found = Vec::new();
    for segment in segments(placed) {
        for (bottom, top, low, high) in well_spans_by(&segment, reach)? {
            let well = Shape::new(
                "nwell",
                Rect::checked(left - enclosure, bottom, right + enclosure, top)?,
                "",
            );
            found.push((
                well,
                (
                    Edge {
                        row: Setter::Placed(low),
                        y: bottom,
                    },
                    Edge {
                        row: Setter::Placed(high),
                        y: top,
                    },
                ),
            ));
        }
    }
    Ok(found)
}

/// A run of rows of transistors and taps, with their indices among those
/// placed.
type Segment<'a> = Vec<(usize, &'a mos::Row)>;

/// The runs of `placed`'s rows of transistors and taps between passive
/// rows, bottom up.
fn segments(placed: &[Stacked]) -> Vec<Segment<'_>> {
    let mut segments: Vec<Segment<'_>> = vec![Vec::new()];
    for (i, r) in placed.iter().enumerate() {
        match r {
            Stacked::Row(r) => segments.last_mut().expect("a run").push((i, r)),
            Stacked::Drawing(_) | Stacked::Cells(_) => {
                if !segments.last().expect("a run").is_empty() {
                    segments.push(Vec::new());
                }
            }
        }
    }
    segments.retain(|s| !s.is_empty());
    segments
}

/// `wells` with the wells of the rings around rings, `seconds`, each with
/// its edges.
fn seconds(
    tech: &Tech,
    wells: Vec<Edged>,
    seconds: &[Second],
    enclosure_of: &dyn Fn(usize) -> Result<i64>,
) -> Result<Vec<Edged>> {
    let mut out = wells;
    for (k, second) in seconds.iter().enumerate() {
        let enclosure = enclosure_of(k)?;
        if second.kind == "ntap" {
            out.extend(annulus(tech, second, k, enclosure)?);
            continue;
        }
        // The well inside stops its enclosure past the ring's columns, which
        // it surrounds, between them and this ring's, its bottom and top
        // where they were.
        let (bottom, top) = (second.taps.0.active, second.taps.1.active);
        let lo = second.inner.x0 - enclosure;
        let hi = second.inner.x1 + enclosure;
        out = out
            .into_iter()
            .map(|(s, edges)| {
                if bottom.y1 <= s.rect.y0 && s.rect.y1 <= top.y0 {
                    let r = s.rect;
                    let rect = Rect::checked(r.x0.max(lo), r.y0, r.x1.min(hi), r.y1)?;
                    Ok((Shape { rect, ..s }, edges))
                } else {
                    Ok((s, edges))
                }
            })
            .collect::<Result<_>>()?;
    }
    Ok(out)
}

/// The n-well of a well's taps' ring around a ring (`Second`, the `k`th
/// given), an annulus: its sides over the columns and the tap rows, each
/// its tap grown by the well's enclosure, outwards to the least width, each
/// edge by the tap row that it stands from.
fn annulus(tech: &Tech, second: &Second, k: usize, enclosure: i64) -> Result<Vec<Edged>> {
    let least = tech.width("nwell")?;
    let (left, right) = second.columns;
    let (low, high) = (Setter::Second(k, 0), Setter::Second(k, 1));
    let (bottom, top) = (second.taps.0.active, second.taps.1.active);
    let x0 = (left.x0 - enclosure).min(left.x1 + enclosure - least);
    let x1 = (right.x1 + enclosure).max(right.x0 - enclosure + least);
    let y0 = bottom.y0 - annulus_reach(enclosure, least, bottom.y1 - bottom.y0);
    let y1 = top.y1 + annulus_reach(enclosure, least, top.y1 - top.y0);
    let edge = |row: Setter, y: i64| Edge { row, y };
    let sides = (edge(low, y0), edge(high, y1));
    let well = |x0: i64, y0: i64, x1: i64, y1: i64| -> Result<Shape> {
        Ok(Shape::new("nwell", Rect::checked(x0, y0, x1, y1)?, ""))
    };
    Ok(vec![
        (well(x0, y0, left.x1 + enclosure, y1)?, sides),
        (well(right.x0 - enclosure, y0, x1, y1)?, sides),
        (
            well(x0, y0, x1, bottom.y1 + enclosure)?,
            (sides.0, edge(low, bottom.y1 + enclosure)),
        ),
        (
            well(x0, top.y0 - enclosure, x1, y1)?,
            (edge(high, top.y0 - enclosure), sides.1),
        ),
    ])
}

/// A band of implant from its bottom to its top, each edge by the row that
/// sets it.
type Band = (i64, i64, Edge, Edge);

/// Implants over each run of `placed`'s rows of one implant, from `left` to
/// `right`, meeting halfway except at poly contact clearances, each with
/// its edges.
fn implants(tech: &Tech, placed: &Segment<'_>, left: i64, right: i64) -> Result<Vec<Edged>> {
    let mut shapes: Vec<Edged> = Vec::new();
    let mut runs: Vec<Vec<usize>> = Vec::new();
    for (i, (_, r)) in placed.iter().enumerate() {
        match runs.last_mut() {
            Some(run) if implant_of(&placed[run[run.len() - 1]].1.kind) == implant_of(&r.kind) => {
                run.push(i);
            }
            _ => runs.push(vec![i]),
        }
    }
    let rule = tech.pdk().layout.mos.poly_contact_to_pplus_nm;
    for run in &runs {
        let layer = implant_of(&placed[run[0]].1.kind);
        let mut enclosure = i64::MIN;
        for &i in run {
            enclosure = enclosure.max(
                tech.enclosure(layer, active_layer(&placed[i].1.kind))?
                    .sides,
            );
        }
        let band = run_band(tech, placed, run)?;
        let mut spans = vec![band];
        if layer == "pplus" && rule != 0 {
            spans = pplus_spans(tech, placed, run, band)?;
        }
        let (mut x0, mut x1) = (left - enclosure, right + enclosure);
        // A butted row is a run of its own (`checking`): its implant stops at
        // its butting edges, and its taps' implant, the other, runs from each
        // to the run's edge across the whole band, which meets its
        // neighbours', of the taps' implant.
        let butts: Vec<Rect> = run
            .iter()
            .flat_map(|&i| placed[i].1.butts.iter().copied())
            .collect();
        if !butts.is_empty() {
            let other = if layer == "nplus" { "pplus" } else { "nplus" };
            let reach = tech.enclosure(other, "tap")?.sides;
            let diffusion = placed[run[0]].1.active;
            let mut beside = vec![band];
            if other == "pplus" && rule != 0 {
                // Cut where the runs' p+ is, around every row's gate
                // contacts, so that it meets theirs or keeps their space.
                beside = pplus_cuts(tech, placed, band)?
                    .into_iter()
                    .filter(|span| butts.iter().any(|b| span.0 < b.y1 && b.y0 < span.1))
                    .collect();
            }
            for butt in &butts {
                let enclosed = beside
                    .iter()
                    .any(|(lo, hi, _, _)| *lo <= butt.y0 - reach && butt.y1 + reach <= *hi);
                if !enclosed {
                    return Err(Error::tech(format!(
                        "{other} implant can't enclose a butted tap {butt} by {reach} nm \
                         between the rows' gate contacts"
                    )));
                }
                if butt.x1 <= diffusion.x0 {
                    x0 = butt.x1;
                    for (lo, hi, e, f) in &beside {
                        let rect = Rect::checked(left - reach, *lo, x0, *hi)?;
                        shapes.push((Shape::new(other, rect, ""), (*e, *f)));
                    }
                } else {
                    x1 = butt.x0;
                    for (lo, hi, e, f) in &beside {
                        let rect = Rect::checked(x1, *lo, right + reach, *hi)?;
                        shapes.push((Shape::new(other, rect, ""), (*e, *f)));
                    }
                }
            }
        }
        for (lo, hi, e, f) in spans {
            shapes.push((
                Shape::new(layer, Rect::checked(x0, lo, x1, hi)?, ""),
                (e, f),
            ));
        }
    }
    Ok(shapes)
}

/// The implant of `placed`'s rows of `run`, from its first row's reach
/// below to its last's above, but halfway to a neighbouring run's, which it
/// meets there so that none is left between them, its edge read at the
/// farther row's reach.
fn run_band(tech: &Tech, placed: &Segment<'_>, run: &[usize]) -> Result<Band> {
    let (first_at, first) = placed[run[0]];
    let (last_at, last) = placed[run[run.len() - 1]];
    let mut low = Edge {
        row: Setter::Placed(first_at),
        y: first.active.y0 - implant_reach(tech, first)?.0,
    };
    let mut high = Edge {
        row: Setter::Placed(last_at),
        y: last.active.y1 + implant_reach(tech, last)?.1,
    };
    let (mut bottom, mut top) = (low.y, high.y);
    if run[0] > 0 {
        let (below_at, below) = placed[run[0] - 1];
        bottom = boundary(tech, below, first)?;
        low = Edge {
            row: Setter::Placed(below_at),
            y: below.active.y1 + implant_reach(tech, below)?.1,
        };
    }
    if run[run.len() - 1] < placed.len() - 1 {
        let (above_at, above) = placed[run[run.len() - 1] + 1];
        top = boundary(tech, last, above)?;
        high = Edge {
            row: Setter::Placed(above_at),
            y: above.active.y0 - implant_reach(tech, above)?.0,
        };
    }
    Ok((bottom, top, low, high))
}

/// `implants` with a guard ring's columns' implant (`ring`, the `k`th
/// given) over its columns' taps, enclosing them, from the bottom of its
/// taps to their top and across to where it meets the other implant, left
/// and right, which stands there only between ([`cut`]).
fn columned(tech: &Tech, implants: Vec<Edged>, ring: &RingColumns, k: usize) -> Result<Vec<Edged>> {
    let layer = ring.layer.as_str();
    let other = if layer == "pplus" { "nplus" } else { "pplus" };
    let reach = tech.enclosure(layer, "tap")?.sides;
    let (left, right) = ring.taps;
    let (y0, y1) = (left.y0 - reach, left.y1 + reach);
    let span = (
        Edge {
            row: Setter::Column(k, 0),
            y: y0,
        },
        Edge {
            row: Setter::Column(k, 1),
            y: y1,
        },
    );
    let (x0, x1) = ring.meeting;
    let mut shapes: Vec<Edged> = Vec::new();
    for (s, edges) in implants {
        if s.layer != other || s.rect.y1 <= y0 || s.rect.y0 >= y1 {
            shapes.push((s, edges));
        } else {
            shapes.extend(cut(&s, edges, span, ring.meeting)?);
        }
    }
    shapes.push((
        Shape::new(layer, Rect::checked(left.x0 - reach, y0, x0, y1)?, ""),
        span,
    ));
    shapes.push((
        Shape::new(layer, Rect::checked(x1, y0, right.x1 + reach, y1)?, ""),
        span,
    ));
    Ok(shapes)
}

/// `s`, an implant with its `edges`, cut by a guard ring's columns of the
/// other implant, which stand from the bottom of `span` to its top: below
/// and above them, and between where their implant meets it (`meeting`).
/// Each piece keeps `s`'s edge where it keeps its bottom or top, and takes
/// the columns' where they cut it.
fn cut(
    s: &Shape,
    edges: (Edge, Edge),
    span: (Edge, Edge),
    meeting: (i64, i64),
) -> Result<Vec<Edged>> {
    let r = s.rect;
    let ((low, high), (below, above)) = (edges, span);
    let (y0, y1) = (below.y, above.y);
    let (x0, x1) = meeting;
    let piece = |rect: Rect| Shape {
        layer: s.layer.clone(),
        rect,
        net: s.net.clone(),
    };
    let mut out: Vec<Edged> = Vec::new();
    if r.y0 < y0 {
        out.push((piece(Rect::checked(r.x0, r.y0, r.x1, y0)?), (low, below)));
    }
    if r.y1 > y1 {
        out.push((piece(Rect::checked(r.x0, y1, r.x1, r.y1)?), (above, high)));
    }
    let (lo, hi) = (r.x0.max(x0), r.x1.min(x1));
    if lo < hi {
        let rect = Rect::checked(lo, r.y0.max(y0), hi, r.y1.min(y1))?;
        let kept = (
            if r.y0 >= y0 { low } else { below },
            if r.y1 <= y1 { high } else { above },
        );
        out.push((piece(rect), kept));
    }
    Ok(out)
}

/// `band` of p+ cut across its full width around all rows' gate contacts,
/// each cut a contact and two clearances tall, each edge that a cut makes
/// set by its contact's row.
fn pplus_cuts(tech: &Tech, placed: &Segment<'_>, band: Band) -> Result<Vec<Band>> {
    let clearance = tech.pdk().layout.mos.poly_contact_to_pplus_nm;
    let cut = tech.cut("contact")?.size_nm + 2 * clearance;
    let space = tech.space("pplus", None)?;
    if cut < space {
        return Err(Error::tech(format!(
            "{}'s poly_contact_to_pplus_nm of {clearance} nm leaves a cut {cut} nm tall, \
             below p+ implant's {space} nm space",
            tech.name()
        )));
    }
    let (mut bottom, top, mut edge, high) = band;
    let mut blocked: Vec<(i64, i64, usize)> = placed
        .iter()
        .enumerate()
        .flat_map(|(k, (_, row))| {
            poly_contacts(row)
                .into_iter()
                .map(move |c| (c.y0 - clearance, c.y1 + clearance, k))
        })
        .collect();
    blocked.sort();
    let mut spans: Vec<Band> = Vec::new();
    for (lo, hi, k) in blocked {
        if lo >= top {
            break;
        }
        let row = Setter::Placed(placed[k].0);
        if lo > bottom {
            spans.push((bottom, lo, edge, Edge { row, y: lo }));
        }
        if hi > bottom {
            bottom = hi;
            edge = Edge { row, y: hi };
        }
    }
    if bottom < top {
        spans.push((bottom, top, edge, high));
    }
    Ok(spans)
}

/// Split a p+ run across its full width around all rows' gate contacts,
/// keeping only bands with diffusion.
fn pplus_spans(tech: &Tech, placed: &Segment<'_>, run: &[usize], band: Band) -> Result<Vec<Band>> {
    let spans = pplus_cuts(tech, placed, band)?;
    let kept: Vec<Band> = spans
        .into_iter()
        .filter(|(lo, hi, _, _)| {
            run.iter()
                .any(|&i| *lo <= placed[i].1.active.y0 && placed[i].1.active.y1 <= *hi)
        })
        .collect();
    for &i in run {
        let row = placed[i].1;
        let enclosure = tech.enclosure("pplus", active_layer(&row.kind))?.sides;
        let enclosed = kept.iter().any(|(lo, hi, _, _)| {
            *lo <= row.active.y0 - enclosure && row.active.y1 + enclosure <= *hi
        });
        if !enclosed {
            return Err(Error::Assertion(format!(
                "p+ implant does not enclose {} diffusion {} by {enclosure} nm",
                row.kind, row.active
            )));
        }
    }
    Ok(kept)
}

/// How far the well of a row in one reaches past its diffusion.
fn well_reach(tech: &Tech, row: &mos::Row) -> Result<i64> {
    Ok(tech.enclosure("nwell", active_layer(&row.kind))?.sides)
}

/// The well of each run of `rows` in one, as far as its first and last
/// rows' enclosures of their diffusion reach, and those rows, by their
/// indices among those placed.
fn well_spans_by(rows: &Segment<'_>, reach: &Reach<'_>) -> Result<Vec<(i64, i64, usize, usize)>> {
    let mut spans: Vec<(i64, i64, usize, usize)> = Vec::new();
    let mut previous = false;
    for (at, row) in rows {
        let inside = in_well(&row.kind);
        if inside {
            let top = row.active.y1 + reach(*at, row)?;
            if previous {
                let last = spans.last_mut().expect("a span");
                last.1 = top;
                last.3 = *at;
            } else {
                spans.push((row.active.y0 - reach(*at, row)?, top, *at, *at));
            }
        }
        previous = inside;
    }
    Ok(spans)
}

/// Where the implants of rows `a` (below) and `b` (above) meet: halfway
/// between the edges they must reach. Where halfway is half a grid step off
/// the grid, the n+ implant takes the half step, so that a seam and its
/// image under a reflection top to bottom, or a half turn, which swaps the
/// implants' order, stand at each other's reflection.
fn boundary(tech: &Tech, a: &mos::Row, b: &mos::Row) -> Result<i64> {
    let top = a.active.y1 + implant_reach(tech, a)?.1;
    let bottom = b.active.y0 - implant_reach(tech, b)?.0;
    Ok(if implant_of(&a.kind) == "nplus" {
        tech.snap_up(ceil(top + bottom, 2)?)?
    } else {
        tech.snap_down(floor(top + bottom, 2)?)?
    })
}

#[cfg(test)]
#[path = "stacking_tests.rs"]
mod tests;
