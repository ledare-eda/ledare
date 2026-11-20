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
//! largest space that a resistor row's markers ask, or a capacitor's bottom
//! plate's from other metal of its layer. Every other row's shapes, its
//! implant and its well among them, keep that from the drawing's bounding
//! box. Two passive rows keep the larger of their clearances between their
//! bounding boxes. It ends the runs of rows of one implant and of rows in a
//! well, as a row of another implant does, so that the rows' implants and
//! wells reach past their diffusion only by their own enclosures there.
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

use devices::mos;
use devices::passives::Drawing;
use devices::{Rect, Shape, floor};
use tech::{LeastRows, Tech};

use crate::checking::in_well;
use crate::{Error, Result, least, most};

/// A row as stacking sees it: a row of transistors or taps, or a passive
/// row's drawing.
///
// One per row, in a Vec, made once per call: a box would cost an
// allocation each for no saving.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stacked {
    Row(mos::Row),
    Drawing(Drawing),
}

/// A row as stacking reads it, borrowed: of a [`Stacked`], or a row of
/// transistors or taps alone.
#[derive(Clone, Copy)]
enum Of<'a> {
    Row(&'a mos::Row),
    Drawing(&'a Drawing),
}

fn of(row: &Stacked) -> Of<'_> {
    match row {
        Stacked::Row(r) => Of::Row(r),
        Stacked::Drawing(d) => Of::Drawing(d),
    }
}

/// Where a row's envelope ends at the top: a passive row's drawing's.
fn top(row: Of<'_>) -> Result<i64> {
    Ok(match row {
        Of::Row(r) => r.top,
        Of::Drawing(d) => d.bbox()?.y1,
    })
}

fn bottom(row: Of<'_>) -> Result<i64> {
    Ok(match row {
        Of::Row(r) => r.bottom,
        Of::Drawing(d) => d.bbox()?.y0,
    })
}

/// A row in an n-well; a passive row never is.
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
    if gaps.len() as i128 != built.len() as i128 - 1 {
        return Err(Error::value(
            "one gap is required between each pair of native rows",
        ));
    }
    let mut offsets = vec![0];
    if let Some(first) = built.first() {
        reached(i128::from(top(of(first))?), "a row's top")?;
    }
    for i in 1..built.len() {
        let (a, b) = (&built[i - 1], &built[i]);
        let mut gap = gaps[i - 1];
        match (a, b) {
            (Stacked::Row(a), Stacked::Row(b)) => {
                gap = gap.max(least_gap(tech, least_rows, a, b)?);
            }
            _ => {
                let passive = passive_gap(tech, of(a), of(b))?;
                gap = gap.max(passive).max(tap_array_gap(tech, of(a), of(b))?);
            }
        }
        let wide = i128::from;
        let mut offset = reached(
            wide(offsets[offsets.len() - 1]) + wide(top(of(a))?) + wide(gap) - wide(bottom(of(b))?),
            "a row",
        )?;
        // A new well, apart from the last one below. (Wells on the same net
        // may be nearer on some PDKs; the layer's space is for any two.)
        let last = (0..i).rev().find(|&j| welled(&built[j]).is_some());
        if let (Some(b), None, Some(j)) = (welled(b), welled(a), last) {
            let c = welled(&built[j]).expect("a row in a well");
            let top = offsets[j] + c.active.y1 + well_reach(tech, c)?;
            let bottom = top + tech.space("nwell", None)? + well_reach(tech, b)?;
            offset = offset.max(bottom - b.active.y0);
        }
        let offset = tech.snap_up(offset)?;
        reached(wide(offset) + wide(top(of(b))?), "a row's top")?;
        offsets.push(offset);
    }
    Ok(offsets)
}

/// How far above each row of `built`, bottom up, the next one's offset
/// stands at least, as [`native_offsets`] places them with no gap asked
/// for.
pub fn least_apart(tech: &Tech, least_rows: LeastRows, built: &[Stacked]) -> Result<Vec<i64>> {
    // As Python's `(0,) * (len(built) - 1)`: no gap for no rows, which
    // native_offsets refuses.
    let gaps = vec![0; built.len().saturating_sub(1)];
    let offsets = native_offsets(tech, least_rows, built, &gaps)?;
    Ok(offsets.windows(2).map(|w| w[1] - w[0]).collect())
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
    let passive = [a, b].iter().any(|r| matches!(r, Of::Drawing(_)));
    let arrayed = [a, b].iter().any(|r| match r {
        Of::Row(r) => r.contact_rows > 1 && (passive || r.active.width() >= shortest),
        Of::Drawing(_) => false,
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
/// ([`reaching`]), on every layer that has a rule; and the passive rows'
/// clearances, which the other's shapes keep from their bounding boxes.
fn passive_gap(tech: &Tech, a: Of<'_>, b: Of<'_>) -> Result<i64> {
    let lower = match a {
        Of::Row(r) => reaching(tech, r)?,
        Of::Drawing(d) => d.shapes.clone(),
    };
    let upper = match b {
        Of::Row(r) => reaching(tech, r)?,
        Of::Drawing(d) => d.shapes.clone(),
    };
    let (a_top, b_bottom) = (top(a)?, bottom(b)?);
    let space = |tech: &Tech, la: &str, lb: &str| Ok(spacing::layer_space(tech, la, lb)?);
    let mut gap = rules_gap(tech, &lower, a_top, &upper, b_bottom, &space)?;
    if let Of::Drawing(d) = b {
        let highest = most(lower.iter().map(|s| s.rect.y1))?;
        gap = gap.max(d.clearance - (a_top - highest));
    }
    if let Of::Drawing(d) = a {
        let lowest = least(upper.iter().map(|s| s.rect.y0))?;
        gap = gap.max(d.clearance - (lowest - b_bottom));
    }
    Ok(gap)
}

/// A row's shapes, with its implant and, in a well, its well as far as they
/// reach past its diffusion, as [`edged`] draws them where a
/// passive row ends their runs, across its butted taps too.
fn reaching(tech: &Tech, row: &mos::Row) -> Result<Vec<Shape>> {
    let active = row.extent();
    let (below, above) = implant_reach(tech, row)?;
    let mut shapes = row.shapes.clone();
    shapes.push(Shape::new(
        implant_of(&row.kind),
        Rect::checked(active.x0, active.y0 - below, active.x1, active.y1 + above)?,
        "",
    ));
    if in_well(&row.kind) {
        let reach = well_reach(tech, row)?;
        shapes.push(Shape::new("nwell", active.grown(reach, reach)?, ""));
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
/// (decisions/authored_routing.md, "Frames side by side are placed in the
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
            Stacked::Drawing(_) => None,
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
    let wells = wells(tech, placed)?;
    implants.extend(self::seconds(tech, wells, seconds)?);
    Ok(implants)
}

/// [`edged`]'s wells where no ring stands around a ring, each with its
/// bottom and top edges: one over each run of `placed`'s rows in a well,
/// from edge to edge of the rows of transistors and taps, a passive row
/// ending its run.
pub fn wells(tech: &Tech, placed: &[Stacked]) -> Result<Vec<Edged>> {
    let rows = rows_of(placed);
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let left = least(rows.iter().map(|(_, r)| r.extent().x0))?;
    let right = most(rows.iter().map(|(_, r)| r.extent().x1))?;
    // Python's `max(..., default=0)`: 0 for none, else the most.
    let mut enclosure: Option<i64> = None;
    for (_, r) in rows.iter().filter(|(_, r)| in_well(&r.kind)) {
        let reach = well_reach(tech, r)?;
        enclosure = Some(enclosure.map_or(reach, |e| e.max(reach)));
    }
    let enclosure = enclosure.unwrap_or(0);
    let mut found = Vec::new();
    for segment in segments(placed) {
        for (bottom, top, low, high) in well_spans(tech, &segment)? {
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
            Stacked::Drawing(_) => {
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
fn seconds(tech: &Tech, wells: Vec<Edged>, seconds: &[Second]) -> Result<Vec<Edged>> {
    let mut out = wells;
    let enclosure = tech.enclosure("nwell", "tap")?.sides;
    for (k, second) in seconds.iter().enumerate() {
        if second.kind == "ntap" {
            out.extend(annulus(tech, second, k)?);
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
fn annulus(tech: &Tech, second: &Second, k: usize) -> Result<Vec<Edged>> {
    let enclosure = tech.enclosure("nwell", "tap")?.sides;
    let least = tech.width("nwell")?;
    let (left, right) = second.columns;
    let (low, high) = (Setter::Second(k, 0), Setter::Second(k, 1));
    let (bottom, top) = (second.taps.0.active, second.taps.1.active);
    let x0 = (left.x0 - enclosure).min(left.x1 + enclosure - least);
    let x1 = (right.x1 + enclosure).max(right.x0 - enclosure + least);
    let y0 = (bottom.y0 - enclosure).min(bottom.y1 + enclosure - least);
    let y1 = (top.y1 + enclosure).max(top.y0 - enclosure + least);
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
fn well_spans(tech: &Tech, rows: &Segment<'_>) -> Result<Vec<(i64, i64, usize, usize)>> {
    let mut spans: Vec<(i64, i64, usize, usize)> = Vec::new();
    let mut previous = false;
    for (at, row) in rows {
        let inside = in_well(&row.kind);
        if inside {
            let top = row.active.y1 + well_reach(tech, row)?;
            if previous {
                let last = spans.last_mut().expect("a span");
                last.1 = top;
                last.3 = *at;
            } else {
                spans.push((row.active.y0 - well_reach(tech, row)?, top, *at, *at));
            }
        }
        previous = inside;
    }
    Ok(spans)
}

/// Where the implants of rows `a` (below) and `b` (above) meet: halfway
/// between the edges they must reach.
fn boundary(tech: &Tech, a: &mos::Row, b: &mos::Row) -> Result<i64> {
    let top = a.active.y1 + implant_reach(tech, a)?.1;
    let bottom = b.active.y0 - implant_reach(tech, b)?.0;
    Ok(tech.snap_down(floor(top + bottom, 2)?)?)
}

#[cfg(test)]
#[path = "stacking_tests.rs"]
mod tests;
