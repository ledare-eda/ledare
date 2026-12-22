// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The source's distance to its taps (the source taps' Python's `sources`,
//! `findings` and `held`) read of the cells' tree (proposals/done/layout_in_rust.md,
//! step 15g5b): each of the top's own fingers whose source is off its body,
//! by its region and the nearest tap of its region, against the least
//! distance at which the rows stack a tap row beside its row, of the rows
//! and the taps drawn again from what the cells record, through the rows'
//! crate, as the Python drew them through its wrappers of it.
//!
//! The drawing's cells are its parts (`Part`, the Python's `_Part`):
//! each cell placed that has a module, at any depth, and each subcell that
//! its drawing flattened, in its own frame; each holds what it draws again,
//! a row by its diffusion and a tap by its rectangle, once, and holds it to
//! its own drawing. Every walk is a loop over a stack.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use cell_rust_proto::ledare::{
    GuardRing, RelaxationStatement, Shape as ShapeMessage, SubcellScope, TapRow, TransistorRow,
};
use circuit_rust_proto::ledare::{Module, Mosfet, device, module};
use devices::mos;
use fingers::Found;
use geometry::{Rect, Transform};
use parameters_rust_proto::ledare::SingleCuts;
use report_rust_proto::ledare::SignoffFinding;
use rows::planning::MosRow;
use signoff_rust_proto::ledare::SourceTapDistance;
use tech::{LeastRows, Tech};

use super::{Cells, Failure, direction_word, side_word};

#[cfg(test)]
#[path = "sources_tests.rs"]
mod tests;

/// The hazard's field in the catalogue.
const HAZARD: &str = "source_tap_distance";

/// The identity, where the top stands.
const IDENTITY: Transform = Transform {
    x: 0,
    y: 0,
    rotation: 0,
    mirror: false,
};

/// How a side's shapes are turned so that what stands there is above
/// (the source taps' Python's `_TURNS`).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Turn {
    Top,
    Bottom,
    Left,
    Right,
}

impl Turn {
    fn of(side: &str) -> Turn {
        match side {
            "bottom" => Turn::Bottom,
            "left" => Turn::Left,
            "right" => Turn::Right,
            _ => Turn::Top,
        }
    }

    /// `r` turned, as the Python's `Rect` made it, refused past 64 bits in
    /// its words: an edge of -2^63 turned to 2^63, the one value that a
    /// negation takes past them (the source taps' Python's `_flip`, `_left`,
    /// `_right`).
    fn rect(self, r: &Rect) -> Result<Rect, Failure> {
        let neg = |v: i64| {
            v.checked_neg().ok_or_else(|| {
                Failure::Edge(format!(
                    "{}: an edge past the 64 bits that a Rect holds",
                    -i128::from(v)
                ))
            })
        };
        let made = match self {
            Turn::Top => *r,
            Turn::Bottom => Rect::new(r.x0, neg(r.y1)?, r.x1, neg(r.y0)?),
            Turn::Left => Rect::new(r.y0, neg(r.x1)?, r.y1, neg(r.x0)?),
            Turn::Right => Rect::new(neg(r.y1)?, r.x0, neg(r.y0)?, r.x1),
        };
        Rect::checked(made.x0, made.y0, made.x1, made.y1).map_err(Failure::Empty)
    }
}

/// Refuses `row` where moving it by `dy`, as `rows::building::shifted`
/// moves it, would pass 64 bits, which the rows' crate's arithmetic
/// doesn't check: each of its rectangles and its extent's edges, refused
/// as every other move past 64 bits is (OverflowError).
fn shiftable(row: &mos::Row, dy: i64) -> Result<(), Failure> {
    let moved = |r: &Rect| r.checked_moved(0, dy).is_some();
    let held = row.shapes.iter().all(|s| moved(&s.rect))
        && row.terminals.iter().all(|t| moved(&t.strap))
        && moved(&row.active)
        && row.rail.as_ref().is_none_or(moved)
        && row.butts.iter().all(moved)
        && row.bottom.checked_add(dy).is_some()
        && row.top.checked_add(dy).is_some();
    if held { Ok(()) } else { Err(Failure::Overflow) }
}

fn placed_rect(t: &Transform, r: &Rect) -> Result<Rect, Failure> {
    t.checked_rect(r).ok_or(Failure::Overflow)
}

/// A row or a tap drawn again as the rows draw it, where it stands in its
/// cell (the source taps' Python's `_Again`): its shapes, its diffusion or tap, its
/// kind, its rows of contacts, a tap's, and its butted taps, a row's.
struct Again {
    shapes: Vec<devices::Shape>,
    active: Rect,
    kind: String,
    contact_rows: i64,
    butts: Vec<Rect>,
}

impl Again {
    /// Where `transform` places its cell.
    fn placed(&self, transform: &Transform) -> Result<Again, Failure> {
        Ok(Again {
            shapes: self
                .shapes
                .iter()
                .map(|s| {
                    Ok(devices::Shape {
                        layer: s.layer.clone(),
                        rect: placed_rect(transform, &s.rect)?,
                        net: s.net.clone(),
                    })
                })
                .collect::<Result<_, Failure>>()?,
            active: placed_rect(transform, &self.active)?,
            kind: self.kind.clone(),
            contact_rows: self.contact_rows,
            butts: self
                .butts
                .iter()
                .map(|r| placed_rect(transform, r))
                .collect::<Result<_, Failure>>()?,
        })
    }

    /// Turned by `turn`, its edge its diffusion's, as the stacking reads a
    /// row: its shapes and its kind, its rows of contacts, nothing else.
    fn turned(&self, turn: Turn) -> Result<mos::Row, Failure> {
        let active = turn.rect(&self.active)?;
        Ok(mos::Row {
            shapes: self
                .shapes
                .iter()
                .map(|s| {
                    Ok(devices::Shape {
                        layer: s.layer.clone(),
                        rect: turn.rect(&s.rect)?,
                        net: s.net.clone(),
                    })
                })
                .collect::<Result<_, Failure>>()?,
            terminals: Vec::new(),
            bottom: active.y0,
            top: active.y1,
            active,
            kind: self.kind.clone(),
            device_class: String::new(),
            net: String::new(),
            rail: None,
            contact_rows: self.contact_rows,
            fingers: Vec::new(),
            dummies: Vec::new(),
            end: 0,
            butts: Vec::new(),
            sized: Vec::new(),
            heads: Vec::new(),
            channels: Vec::new(),
        })
    }
}

/// `row` as a caller of the rows' crate's Python read it of a row that it
/// held: its terminals, fingers and dummies none.
fn as_read(mut row: mos::Row) -> mos::Row {
    row.terminals.clear();
    row.fingers.clear();
    row.dummies.clear();
    row
}

/// A cell of the drawing, the top's or a block's that it places, or a
/// subcell that a drawing flattened, where `transform` places it in the
/// top's, and what the check draws again of it (the source taps' Python's `_Part`).
struct Part<'c> {
    transistor_rows: &'c [TransistorRow],
    guard_rings: &'c [GuardRing],
    /// Its tap rows by their taps, the last of a tap, and the taps in the
    /// order of their first, as the Python's dict held them.
    tap_records: HashMap<Rect, &'c TapRow>,
    tap_order: Vec<Rect>,
    least: LeastRows,
    mosfets: HashMap<&'c str, &'c Mosfet>,
    single: Vec<String>,
    transform: Transform,
    drawn: source_taps::Drawing,
    /// What it drew again, by a row's diffusion or a tap's rectangle,
    /// shared with each reader of it.
    again: HashMap<Rect, Rc<Again>>,
    /// The cell's place among the tree's cells, whose geometry holds its
    /// shapes, the placement of it that the part is of, by the walk's count
    /// of its entries as the cell's flat shapes count them
    /// (`cell_tree::Flat::serial`, 0 for the top), and the subcell's scope
    /// that holds them, "" for the cell's own.
    cell: usize,
    serial: u64,
    scope: &'c str,
    /// The MOSFET markers' bands of its drawing, by their layers: the rows
    /// drew a row of a class with markers, and its frame's taps, under
    /// them, at the view of the class's figures (`Tech::of_class`).
    bands: Vec<(&'c str, Rect)>,
}

/// A region of diffusion that a row records as drawn without a contact,
/// where it stands in the top, as the contact coverage reads it
/// ([`Cells::uncontacted_regions`]): the place among the tree's cells of the
/// cell whose geometry holds its shapes, the placement of that cell whose
/// row records it, by the walk's count of its entries as its flat shapes
/// count them, the scope of the subcell that its row is of, "" for the
/// cell's own, its net as the cell names it, and the area that it covers.
pub(super) struct Recorded {
    pub cell: usize,
    pub serial: u64,
    pub scope: String,
    pub net: String,
    pub area: Rect,
}

/// What a part reads of its cell: its own shapes, the shapes of its scope
/// in its frame, and its records.
struct Records<'c> {
    transistor_rows: &'c [TransistorRow],
    tap_rows: &'c [TapRow],
    guard_rings: &'c [GuardRing],
    least_rows: &'c [RelaxationStatement],
    single_cuts: &'c [SingleCuts],
}

impl<'c> Part<'c> {
    /// Of a cell whose module is `module`, with the dummies `dummies`, its
    /// records `records` and its drawing's shapes `shapes`, where
    /// `transform` places it; the cell at `cell` among the tree's, of the
    /// placement that the walk entered `serial`th and the subcell's scope
    /// `scope`, "" for the cell's own.
    #[allow(clippy::too_many_arguments)]
    fn of(
        tech: &Tech,
        module: &'c Module,
        dummies: &'c [circuit_rust_proto::ledare::Device],
        records: Records<'c>,
        shapes: Vec<(&'c str, Rect)>,
        transform: Transform,
        (cell, serial): (usize, u64),
        scope: &'c str,
    ) -> Part<'c> {
        let devices = match &module.body {
            Some(module::Body::Netlist(netlist)) => &netlist.devices[..],
            _ => &[],
        };
        let mosfets = devices
            .iter()
            .chain(dummies)
            .filter_map(|d| match &d.kind {
                Some(device::Kind::Mosfet(m)) => Some((d.name.as_str(), &**m)),
                _ => None,
            })
            .collect();
        let mut drawn: Vec<(String, Vec<Rect>)> = Vec::new();
        let mut layers: HashMap<&str, usize> = HashMap::new();
        let bands = shapes
            .iter()
            .filter(|(layer, _)| tech.is_mos_marker(layer))
            .copied()
            .collect();
        for (layer, rect) in shapes {
            let at = *layers.entry(layer).or_insert_with(|| {
                drawn.push((layer.to_owned(), Vec::new()));
                drawn.len() - 1
            });
            drawn[at].1.push(rect);
        }
        let mut tap_records = HashMap::new();
        let mut tap_order = Vec::new();
        for row in records.tap_rows {
            let tap = cell_tree::rect(row.tap.as_option());
            if tap_records.insert(tap, row).is_none() {
                tap_order.push(tap);
            }
        }
        let least = LeastRows::of(
            records
                .least_rows
                .iter()
                .flat_map(|s| s.layers.iter().map(String::as_str)),
        );
        let single = records
            .single_cuts
            .iter()
            .filter(|s| s.at.is_empty())
            .flat_map(|s| s.nets.iter().cloned())
            .collect();
        Part {
            transistor_rows: records.transistor_rows,
            guard_rings: records.guard_rings,
            tap_records,
            tap_order,
            least,
            mosfets,
            single,
            transform,
            drawn: source_taps::Drawing::new(drawn),
            again: HashMap::new(),
            cell,
            serial,
            scope,
            bands,
        }
    }

    /// The layout rules that the rows drew a row of `device_class` with:
    /// its class's view (`Tech::of_class`), the rules themselves for a
    /// class that no entry gives markers or that the rows don't draw.
    fn class_view(tech: &Tech, device_class: &str) -> Result<Option<Tech>, Failure> {
        if device_class.is_empty() || !tech.draws_mos_class(device_class) {
            return Ok(None);
        }
        let view = tech.of_class(device_class).map_err(Failure::Tech)?;
        Ok((!view.markers().is_empty()).then_some(view))
    }

    /// The layout rules that the rows drew the row that the cell records at
    /// `record` with: its class's view, by its first device's class.
    fn row_view(&self, tech: &Tech, record: usize) -> Result<Option<Tech>, Failure> {
        let class = self.transistor_rows[record]
            .groups
            .first()
            .and_then(|g| self.mosfets.get(g.device.as_str()))
            .map_or("", |m| m.device_class.as_str());
        Self::class_view(tech, class)
    }

    /// The layout rules that the rows drew a tap at `rect` with: the view
    /// under the MOSFET markers whose bands cover it, as a frame of their
    /// class draws its taps; none where no band covers it.
    fn tap_view(&self, tech: &Tech, rect: &Rect) -> Result<Option<Tech>, Failure> {
        let markers = self.tap_markers(rect);
        if markers.is_empty() {
            return Ok(None);
        }
        Ok(Some(
            tech.under(markers.iter().map(String::as_str))
                .map_err(Failure::Tech)?,
        ))
    }

    /// The MOSFET markers whose bands cover a tap at `rect`, sorted: those of
    /// its run, as a band of another run keeps its space from it.
    fn tap_markers(&self, rect: &Rect) -> Vec<String> {
        let mut markers: Vec<String> = self
            .bands
            .iter()
            .filter(|(_, band)| band.contains(rect))
            .map(|(layer, _)| (*layer).to_string())
            .collect();
        markers.sort_unstable();
        markers.dedup();
        markers
    }

    /// The MOSFET markers of the class of the row that the cell records at
    /// `record`, by its first device, sorted; none of a class whose entry
    /// names none or that the rows don't draw.
    fn row_markers(&self, tech: &Tech, record: usize) -> Vec<String> {
        let class = self.transistor_rows[record]
            .groups
            .first()
            .and_then(|g| self.mosfets.get(g.device.as_str()))
            .map_or("", |m| m.device_class.as_str());
        let mut markers = tech
            .mos_class_layout(class)
            .map(|entry| entry.markers.clone())
            .unwrap_or_default();
        markers.sort_unstable();
        markers
    }

    /// The row that the cell records at `record`, drawn again from its
    /// plan, turned over where its sources and drains face down, and moved
    /// to where its diffusion stands, held to the cell's drawing: its
    /// diffusion and every diffusion drawn joined to it, and its contacts,
    /// exactly, and its other shapes within the cell's (`_Part.row`).
    fn row(&mut self, tech: &Tech, record: usize) -> Result<Rc<Again>, Failure> {
        let row = &self.transistor_rows[record];
        let active = cell_tree::rect(row.active.as_option());
        if let Some(again) = self.again.get(&active) {
            return Ok(Rc::clone(again));
        }
        let groups = |recorded: &[cell_rust_proto::ledare::RowGroup]| {
            recorded
                .iter()
                .map(|g| {
                    let m = self
                        .mosfets
                        .get(g.device.as_str())
                        .ok_or_else(|| Failure::Key(g.device.clone()))?;
                    Ok(mos::Group {
                        device: g.device.clone(),
                        d: m.d.clone(),
                        g: m.g.clone(),
                        s: m.s.clone(),
                        b: m.b.clone(),
                        cell: m.cell.clone(),
                        device_class: m.device_class.clone(),
                        polarity: m.polarity.to_i32(),
                        width: m.finger_width_nm,
                        length: m.length_nm,
                        fingers: i64::from(g.fingers),
                        flipped: g.flipped,
                        dummy: false,
                        matched: g.matched,
                    })
                })
                .collect::<Result<Vec<_>, Failure>>()
        };
        let plan = MosRow {
            source: None,
            groups: groups(&row.groups)?,
            symmetric: row.symmetric,
            images: groups(&row.images)?,
            up: row.up,
            dummies: i64::from(row.dummies),
            butted: row.butted,
            marks: row.marks.clone(),
            // Its regions drawn without a contact, which the rows draw
            // again with their heads placed as they placed them; none in a
            // record of none, every region contacted, as it was drawn.
            uncontacted: row.uncontacted.iter().map(|&join| join as usize).collect(),
        };
        // The rows drew the row with its class's view, as its frame's.
        let class = plan.groups.first().map_or("", |g| g.device_class.as_str());
        let view = Self::class_view(tech, class)?;
        let built = rows::building::redrawn(
            view.as_ref().unwrap_or(tech),
            self.least,
            &plan,
            &self.single,
            (active.x0, active.y0),
        )
        .map_err(Failure::Rows)?;
        // In the order of their first, as `dict.fromkeys` kept them.
        let mut devices: Vec<&str> = Vec::new();
        let mut named: HashSet<&str> = HashSet::new();
        for g in &row.groups {
            if named.insert(&g.device) {
                devices.push(&g.device);
            }
        }
        let what = format!("the row of {} at {active}", devices.join(", "));
        if built.active != active {
            return Err(Failure::Rebuild(format!(
                "{what}, drawn again from its plan, spans {}",
                built.active
            )));
        }
        self.held(&what, &built.shapes, &["diff", "contact"])?;
        let again = Again {
            shapes: built.shapes,
            active: built.active,
            kind: built.kind,
            contact_rows: 1,
            butts: built.butts,
        };
        let again = Rc::new(again);
        self.again.insert(active, Rc::clone(&again));
        Ok(again)
    }

    /// `tap`, one of the cell's own, as the rows draw it, where it stands in
    /// the cell, held to the cell's drawing, with the row whose butted tap
    /// it is (`_Part.tap`): a tap row that the cell records, a guard ring's
    /// column between its ring's tap rows, or a butted tap of a transistor
    /// row that the cell records; any other a RebuildError.
    fn tap(
        &mut self,
        tech: &Tech,
        tap: Rect,
        in_well: bool,
    ) -> Result<(Rc<Again>, Option<usize>), Failure> {
        let kind = if in_well { "ntap" } else { "ptap" };
        let record = self.tap_records.get(&tap).copied();
        let ring = self.guard_rings.iter().find(|r| {
            [&r.left, &r.right].iter().any(|c| {
                let c = cell_tree::rect(c.as_option());
                tap.contains(&c) && c.overlaps(&tap)
            })
        });
        let view = self.tap_view(tech, &tap)?;
        let tech = view.as_ref().unwrap_or(tech);
        if let Some(record) = record {
            if !self.again.contains_key(&tap) {
                let built = self.tap_row(tech, kind, &tap, record)?;
                let again = Again {
                    shapes: built.shapes,
                    active: built.active,
                    kind: kind.to_string(),
                    contact_rows: i64::from(record.contact_rows),
                    butts: Vec::new(),
                };
                self.exact(&format!("the tap row at {tap}"), again, tap)?;
            }
            return Ok((Rc::clone(&self.again[&tap]), None));
        }
        if let Some(ring) = ring {
            if !self.again.contains_key(&tap) {
                let column = self.column(tech, kind, &tap, ring)?;
                self.exact(
                    &format!("the column of ring {} at {tap}", ring.name),
                    column,
                    tap,
                )?;
            }
            return Ok((Rc::clone(&self.again[&tap]), None));
        }
        for record in 0..self.transistor_rows.len() {
            let active = cell_tree::rect(self.transistor_rows[record].active.as_option());
            if !tap.touches(&active) {
                continue;
            }
            let built = self.row(tech, record)?;
            if built.butts.contains(&tap) {
                return Ok((built, Some(record)));
            }
        }
        Err(Failure::Rebuild(format!(
            "the tap at {tap}, a held source's nearest, is no tap row, guard ring's column or \
             butted tap that the rows drew and the cell records, so it can't be drawn again"
        )))
    }

    /// Holds `again`, drawn again of the tap `tap`, to the cell's drawing,
    /// its tap exactly, and keeps it (`_Part._exact`).
    fn exact(&mut self, what: &str, again: Again, tap: Rect) -> Result<(), Failure> {
        if again.active != tap {
            return Err(Failure::Rebuild(format!(
                "{what}, drawn again, spans {}",
                again.active
            )));
        }
        self.held(what, &again.shapes, &["tap"])?;
        self.again.insert(tap, Rc::new(again));
        Ok(())
    }

    /// The tap row that the cell records at `tap`, `record`, as the rows
    /// draw it: the least rail that holds its contacts, or as tall as the
    /// cell records it, where taller, from its tap's bottom
    /// (`_Part._tap_row`).
    fn tap_row(
        &self,
        tech: &Tech,
        kind: &str,
        tap: &Rect,
        record: &TapRow,
    ) -> Result<mos::Row, Failure> {
        let height = tap.checked_height().ok_or(Failure::Overflow)?;
        let drawn = |rail_width: i64| {
            let options = mos::TapOptions {
                rail_width,
                contact_rows: i64::from(record.contact_rows),
                array_across: false,
                height,
            };
            mos::tap_row(tech, self.least, kind, "", tap.x0, tap.x1, options)
                .map_err(|e| Failure::Rows(rows::Error::Devices(e)))
        };
        let mut built = drawn(0)?;
        let Some(rail) = built.rail else {
            return Err(Failure::Assertion(String::new()));
        };
        if i128::from(record.rail_height_nm) > rail.spans().1 {
            built = drawn(record.rail_height_nm)?;
        }
        shiftable(&built, tap.y0)?;
        Ok(rows::building::shifted(&built, 0, tap.y0))
    }

    /// The column of `ring` whose tap is `tap`, as the rows draw a ring's
    /// columns between its net's tap rows, which the cell records, of its
    /// top tap row's rows of contacts and rail (`_Part._column`).
    fn column(
        &self,
        tech: &Tech,
        kind: &str,
        tap: &Rect,
        ring: &GuardRing,
    ) -> Result<Again, Failure> {
        let (top_tap, bottom, left, right) = (
            cell_tree::rect(ring.top.as_option()),
            cell_tree::rect(ring.bottom.as_option()),
            cell_tree::rect(ring.left.as_option()),
            cell_tree::rect(ring.right.as_option()),
        );
        let Some(top) = self.tap_records.get(&top_tap) else {
            return Err(Failure::Rebuild(format!(
                "ring {}'s top tap row at {top_tap} isn't one that the cell records, so its \
                 column at {tap} can't be drawn again",
                ring.name
            )));
        };
        let across = (left.x0, right.x1);
        let mut rows: Vec<(Rect, &TapRow)> = self
            .tap_order
            .iter()
            .map(|t| (*t, self.tap_records[t]))
            .filter(|(t, _)| (t.x0, t.x1) == across && bottom.y0 <= t.y0 && t.y1 <= top_tap.y1)
            .collect();
        rows.sort_by_key(|(t, _)| t.y0);
        let taps = rows
            .iter()
            .map(|(t, r)| Ok(as_read(self.tap_row(tech, kind, t, r)?)))
            .collect::<Result<Vec<_>, Failure>>()?;
        let column = rows::rings::Column {
            kind,
            net: &ring.net,
            contact_rows: i64::from(top.contact_rows),
            rail_width: top.rail_height_nm,
            tap_width: left.checked_width().ok_or(Failure::Overflow)?,
        };
        let drawn = rows::rings::recorded(tech, self.least, (left.x0, right.x0), &column, &taps)
            .map_err(Failure::Rows)?;
        let shapes: Vec<devices::Shape> = drawn
            .into_iter()
            .filter(|s| s.rect.overlaps(tap) || s.rect.touches(tap))
            .collect();
        let taps: Vec<Rect> = shapes
            .iter()
            .filter(|s| s.layer == "tap")
            .map(|s| s.rect)
            .collect();
        let column = match taps.as_slice() {
            [one] => *one,
            [] => {
                return Err(Failure::Value(
                    "not enough values to unpack (expected 1, got 0)".to_string(),
                ));
            }
            _ => {
                return Err(Failure::Value(
                    "too many values to unpack (expected 1)".to_string(),
                ));
            }
        };
        Ok(Again {
            shapes,
            active: column,
            kind: kind.to_string(),
            contact_rows: i64::from(top.contact_rows),
            butts: Vec::new(),
        })
    }

    /// Holds `shapes`, a row's or a tap's drawn again where it stands, to
    /// the cell's own drawing, its layers `exact` exactly: a RebuildError,
    /// naming `what`, where they aren't (`_Part._held`).
    fn held(&self, what: &str, shapes: &[devices::Shape], exact: &[&str]) -> Result<(), Failure> {
        let shapes: Vec<(String, Rect)> =
            shapes.iter().map(|s| (s.layer.clone(), s.rect)).collect();
        let exact: Vec<String> = exact.iter().map(|&l| l.to_owned()).collect();
        let mut wrong: Vec<String> = Vec::new();
        let mut said_once: HashSet<String> = HashSet::new();
        for found in self.drawn.held(&shapes, &exact) {
            let said = match found {
                source_taps::Wrong::Exact(layer) => format!("its {layer} isn't the cell's"),
                source_taps::Wrong::Undrawn(layer, at) => {
                    format!("its {layer} at {at} isn't all drawn")
                }
            };
            if said_once.insert(said.clone()) {
                wrong.push(said);
            }
        }
        if wrong.is_empty() {
            return Ok(());
        }
        Err(Failure::Rebuild(format!(
            "{what}, drawn again as the rows draw it, isn't the cell's: {}",
            wrong.join("; ")
        )))
    }
}

/// What the check draws again of the drawing's rows and taps, by the parts
/// that draw them, the top's and its subcells' first among them; and where
/// each tap of the drawing stands in the part whose records drew it
/// (the source taps' Python's `_Rows`).
struct Redrawing<'c> {
    tech: &'c Tech,
    parts: Vec<Part<'c>>,
    own: Vec<usize>,
    taps: HashMap<Rect, (usize, Rect)>,
}

impl<'c> Redrawing<'c> {
    /// The least distance at which the rows stack `tap`'s row beside the
    /// row that part `part` records at `record`, on `side`, of the row and
    /// of the tap as the rows draw them, each where its cell stands, turned
    /// so that the tap stands above the row, on the grid; none of a butted
    /// tap of the row itself (`_Rows.least`).
    fn least(
        &mut self,
        part: usize,
        record: usize,
        tap: Rect,
        side: &str,
        in_well: bool,
    ) -> Result<i128, Failure> {
        let tech = self.tech;
        let &(holder, own) = self.taps.get(&tap).ok_or(Failure::KeyRect(tap))?;
        let (again, butted) = self.parts[holder].tap(tech, own, in_well)?;
        if holder == part
            && butted.is_some_and(|b| {
                let rows = self.parts[part].transistor_rows;
                rows[b] == rows[record]
            })
        {
            return Ok(0);
        }
        let turn = Turn::of(side);
        let row = self.parts[part].row(tech, record)?;
        let lower = row.placed(&self.parts[part].transform)?.turned(turn)?;
        let placed = again.placed(&self.parts[holder].transform)?;
        let upper = placed.turned(turn)?;
        // A butted tap's row stands where the rows stack it, and the tap on
        // from its diffusion's edge as far as the row draws it.
        let on = if butted.is_some() {
            i128::from(turn.rect(&tap)?.y0) - i128::from(turn.rect(&placed.active)?.y0)
        } else {
            0
        };
        // The rows stack a row and the taps beside it in its frame's view;
        // a row and a tap under different markers, in a frame of rows of
        // several classes, as the pair alone asks (proposals/done/
        // mosfet_classes.md, "Step 6 design"): each by its own view, and
        // the bands of the markers over one and not the other.
        let view = self.parts[part].row_view(tech, record)?;
        let row_markers = self.parts[part].row_markers(tech, record);
        let tap_markers = self.parts[holder].tap_markers(&own);
        let gap = if row_markers == tap_markers {
            rows::stacking::least_gap(
                view.as_ref().unwrap_or(tech),
                self.parts[part].least,
                &lower,
                &upper,
            )
            .map_err(Failure::Rows)?
        } else {
            let tap_view = self.parts[holder].tap_view(tech, &own)?;
            rows::runs::pair_gap(
                tech,
                self.parts[part].least,
                (view.as_ref().unwrap_or(tech), &row_markers, &lower),
                (tap_view.as_ref().unwrap_or(tech), &tap_markers, &upper),
            )
            .map_err(Failure::Rows)?
        };
        let at = i64::try_from((i128::from(gap) + on).max(0)).map_err(|_| Failure::Overflow)?;
        Ok(i128::from(tech.snap_up(at)?))
    }

    /// How far `region`, a source's, stands within the row that part `part`
    /// records at `record`, drawn again where it stands, from its
    /// diffusion's edge on `side` (`_Rows.within`).
    fn within(
        &mut self,
        part: usize,
        record: usize,
        region: &Rect,
        side: &str,
    ) -> Result<i128, Failure> {
        let turn = Turn::of(side);
        let row = self.parts[part].row(self.tech, record)?;
        let active = placed_rect(&self.parts[part].transform, &row.active)?;
        let within = i128::from(turn.rect(&active)?.y1) - i128::from(turn.rect(region)?.y1);
        Ok(within.max(0))
    }
}

/// A finger's source off its body (the source taps' Python's `Source`): its
/// device, its net and its body's, its region of diffusion, the nearest tap
/// of its region, how far it is, and how far a tap row that the rows stack
/// beside its row would stand from it, on the side that the tap stands, in
/// nm. The check's findings are of these, and its tests read them whole
/// (`Cells::sources`).
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub device: String,
    pub net: String,
    pub body: String,
    pub region: Rect,
    pub tap: Option<Rect>,
    pub distance: f64,
    pub least: i128,
    pub side: &'static str,
}

impl Source {
    /// The distance's ratio to the least; infinite where its region has no
    /// tap, or the least is 0.
    pub fn ratio(&self) -> f64 {
        if self.tap.is_none() || self.least == 0 {
            return f64::INFINITY;
        }
        self.distance / self.least as f64
    }
}

/// The distance between `a` and `b`, as Python's `Rect.distance` gives it:
/// the square root of the square of their gaps, rounded once past 128 bits.
fn distance(a: &Rect, b: &Rect) -> f64 {
    if let Some(found) = a.distance(b) {
        return found;
    }
    let (dx, dy) = a.gaps(b);
    let (sx, sy) = (
        u128::from(dx) * u128::from(dx),
        u128::from(dy) * u128::from(dy),
    );
    let (low, carry) = sx.overflowing_add(sy);
    let square = if carry {
        // 2^128 + low, halved with its last bit kept, so that it rounds as
        // the exact sum does, then doubled.
        (((low >> 1) | (1 << 127)) | (low & 1)) as f64 * 2.0
    } else {
        low as f64
    };
    square.sqrt()
}

/// Whether a finger's source, on `side`, is on its low side, of a gate
/// along y or along x (the source taps' Python's `_low_side`): left of one along y,
/// below one along x; any other side the high side's.
fn low_side(along_y: bool, side: Option<&str>) -> bool {
    if along_y {
        side == Some("left")
    } else {
        side == Some("bottom")
    }
}

/// Where `tap` stands of `finger`'s row (the source taps' Python's `_side`).
fn side_of(along_y: bool, region: &Rect, tap: &Rect) -> &'static str {
    if along_y {
        if (tap.x1 <= region.x0 || tap.x0 >= region.x1) && tap.y0 < region.y1 && region.y0 < tap.y1
        {
            return if tap.x1 <= region.x0 { "left" } else { "right" };
        }
        return if tap.cy() >= region.cy() {
            "top"
        } else {
            "bottom"
        };
    }
    if (tap.y1 <= region.y0 || tap.y0 >= region.y1) && tap.x0 < region.x1 && region.x0 < tap.x1 {
        return if tap.y1 <= region.y0 { "bottom" } else { "top" };
    }
    if tap.cx() >= region.cx() {
        "right"
    } else {
        "left"
    }
}

impl Cells {
    /// The parts of the drawing (the source taps' Python's `_Rows.of`): each cell
    /// placed, at any depth, that has a module and isn't drawn elsewhere,
    /// none below one that hasn't, then the subcells that its drawing
    /// flattened, each in its own frame, depth first, in the order placed;
    /// and each tap of the drawing by where it stands in the top, with the
    /// part whose drawing drew it and where it stands there, the last of a
    /// place.
    fn redrawing<'c>(
        &'c self,
        package: &'c circuit_rust_proto::ledare::Package,
    ) -> Result<Redrawing<'c>, Failure> {
        let modules: HashMap<&str, &Module> = package
            .modules
            .iter()
            .map(|m| (m.name.as_str(), m))
            .collect();
        let mut found = Redrawing {
            tech: &self.tech,
            parts: Vec::new(),
            own: Vec::new(),
            taps: HashMap::new(),
        };
        // The cells open, each its place, where it stands, its next
        // instance, and whether its parts are drawn again: a cell placed
        // that has a module and isn't drawn elsewhere, none below one that
        // hasn't. Every instance is entered, those below a cell whose parts
        // aren't too, so that each placement's count of the walk's entries,
        // depth first, the top 0, is its flat shapes' (`Flat::serial`).
        let mut open: Vec<(usize, Transform, usize, bool)> = Vec::new();
        let mut entering = Some((0usize, IDENTITY, true));
        let mut entered: u64 = 0;
        loop {
            if let Some((at, transform, above)) = entering.take() {
                let serial = entered;
                entered += 1;
                let module = modules.get(self.tree.name(at)).copied();
                let live = match (above, self.tree.external(at), module) {
                    (true, None, Some(module)) => {
                        let own = self.parts_of(&mut found, (at, serial), module, transform)?;
                        if at == 0 && open.is_empty() && found.own.is_empty() {
                            found.own = own;
                        }
                        true
                    }
                    _ => false,
                };
                open.push((at, transform, 0, live));
            }
            let Some((at, transform, next, live)) = open.last_mut() else {
                break;
            };
            let Some(instance) = self.tree.cells()[*at].instances.get(*next) else {
                open.pop();
                continue;
            };
            *next += 1;
            let placed = instance
                .transform
                .checked_then(transform)
                .ok_or(Failure::Overflow)?;
            entering = Some((instance.cell, placed, *live));
        }
        Ok(found)
    }

    /// The parts of the cell made at `at`, whose module is `module`, where
    /// `transform` places it: its own, then each flattened subcell's; and
    /// its taps, each the part's whose drawing drew it. The parts that hold
    /// the cell's own fingers, its own and its subcells' by their paths, the
    /// last of a path, in the order of their first.
    fn parts_of<'c>(
        &'c self,
        found: &mut Redrawing<'c>,
        (at, serial): (usize, u64),
        module: &'c Module,
        transform: Transform,
    ) -> Result<Vec<usize>, Failure> {
        let geometry = self.tree.geometry(at);
        let rects = &self.tree.cells()[at].rects;
        let shapes: Vec<(&ShapeMessage, Rect)> =
            geometry.shapes.iter().zip(rects.iter().copied()).collect();
        let own = found.parts.len();
        found.parts.push(Part::of(
            &self.tech,
            module,
            &geometry.dummies,
            Records {
                transistor_rows: &geometry.transistor_rows,
                tap_rows: &geometry.tap_rows,
                guard_rings: &geometry.guard_rings,
                least_rows: &geometry.least_rows,
                single_cuts: &geometry.single_cuts,
            },
            shapes
                .iter()
                .filter(|(s, _)| s.scope.is_empty())
                .map(|(s, r)| (s.layer.as_str(), *r))
                .collect(),
            transform,
            (at, serial),
            "",
        ));
        let mut held: HashMap<&str, (usize, Transform)> = HashMap::new();
        let mut order: Vec<&str> = Vec::new();
        for scope in &geometry.subcells {
            let (part, back) = self.scope_part(
                found,
                (at, serial, geometry),
                module,
                &shapes,
                scope,
                &transform,
            )?;
            if held.insert(&scope.path, (part, back)).is_none() {
                order.push(&scope.path);
            }
        }
        for (shape, rect) in &shapes {
            if shape.layer != "tap" {
                continue;
            }
            let entry = match held.get(shape.scope.as_str()) {
                Some((part, back)) => (*part, placed_rect(back, rect)?),
                None => (own, *rect),
            };
            found.taps.insert(placed_rect(&transform, rect)?, entry);
        }
        let mut parts = vec![own];
        parts.extend(order.iter().map(|path| held[path].0));
        Ok(parts)
    }

    /// The part of `scope`, a subcell that the cell's drawing flattened, in
    /// its frame (the source taps' Python's `_scope_cell`): the cell's shapes of its
    /// scope taken back, the cell's dummies and the subcell's records, where
    /// its placement then the cell's places it; and the placement's inverse.
    #[allow(clippy::too_many_arguments)]
    fn scope_part<'c>(
        &'c self,
        found: &mut Redrawing<'c>,
        (at, serial, geometry): (usize, u64, &'c cell_rust_proto::ledare::Geometry),
        module: &'c Module,
        shapes: &[(&'c ShapeMessage, Rect)],
        scope: &'c SubcellScope,
        transform: &Transform,
    ) -> Result<(usize, Transform), Failure> {
        let placement = Transform {
            x: scope.x,
            y: scope.y,
            rotation: scope.rotation,
            mirror: scope.mirror,
        };
        let back = placement.checked_inverse().ok_or(Failure::Overflow)?;
        let drawn = shapes
            .iter()
            .filter(|(s, _)| s.scope == scope.path)
            .map(|(s, r)| Ok((s.layer.as_str(), placed_rect(&back, r)?)))
            .collect::<Result<Vec<_>, Failure>>()?;
        let placed = placement.checked_then(transform).ok_or(Failure::Overflow)?;
        found.parts.push(Part::of(
            &self.tech,
            module,
            &geometry.dummies,
            Records {
                transistor_rows: &scope.transistor_rows,
                tap_rows: &scope.tap_rows,
                guard_rings: &scope.guard_rings,
                least_rows: &scope.least_rows,
                single_cuts: &scope.single_cuts,
            },
            drawn,
            placed,
            (at, serial),
            &scope.path,
        ));
        Ok((found.parts.len() - 1, back))
    }

    /// The regions of diffusion that the drawing's rows record as drawn
    /// without a contact (cell.proto's `TransistorRow.uncontacted`), each
    /// with the cell, the placement of it and the subcell's scope whose row
    /// it is, its net as the cell names it, and the area that it covers
    /// where it stands in the top ([`Recorded`]): of each row that the cell, a block that it places or
    /// a subcell that its drawing flattened records with such regions, drawn
    /// again from its record as the source's distance to its taps draws it
    /// and held to the cell's drawing so (`Part::row`), its diffusion with a
    /// net that no contact reaches. The hold compares the diffusion's area,
    /// whatever rectangles tile it, so a reader takes each region as the
    /// area that it covers among its own placement's shapes of its scope,
    /// not as a rectangle of the cell's, and never as another cell's, another
    /// placement's of the same cell or another scope's, whose net of the
    /// same name is another net. A placement is told by the walk's count of
    /// its entries, not by its path, whose joined names may hold a "/" or
    /// be "", so that two placements can have one. None, and nothing
    /// read of the circuit, where no record lists one. A row whose drawing
    /// again isn't the cell's is the check's error, naming the row
    /// (`Failure::Rebuild`).
    pub(super) fn uncontacted_regions(&self) -> Result<Vec<Recorded>, Failure> {
        let listed = |rows: &[TransistorRow]| rows.iter().any(|r| !r.uncontacted.is_empty());
        let any = (0..self.tree.cells().len()).any(|at| {
            let geometry = self.tree.geometry(at);
            listed(&geometry.transistor_rows)
                || geometry
                    .subcells
                    .iter()
                    .any(|scope| listed(&scope.transistor_rows))
        });
        let mut found = Vec::new();
        if !any {
            return Ok(found);
        }
        let package = self.package()?;
        let mut rows = self.redrawing(package)?;
        for part in 0..rows.parts.len() {
            for record in 0..rows.parts[part].transistor_rows.len() {
                if rows.parts[part].transistor_rows[record]
                    .uncontacted
                    .is_empty()
                {
                    continue;
                }
                let again = rows.parts[part].row(&self.tech, record)?;
                let placed = again.placed(&rows.parts[part].transform)?;
                let contacts: Vec<Rect> = placed
                    .shapes
                    .iter()
                    .filter(|s| s.layer == "contact")
                    .map(|s| s.rect)
                    .collect();
                for shape in &placed.shapes {
                    if shape.layer == "diff"
                        && !shape.net.is_empty()
                        && !contacts.iter().any(|c| c.overlaps(&shape.rect))
                    {
                        found.push(Recorded {
                            cell: rows.parts[part].cell,
                            serial: rows.parts[part].serial,
                            scope: rows.parts[part].scope.to_owned(),
                            net: shape.net.clone(),
                            area: shape.rect,
                        });
                    }
                }
            }
        }
        Ok(found)
    }

    /// The source's distance to its taps' findings and how many devices it
    /// holds (the source taps' Python's `findings` and `held` of `sources`) by
    /// `hazard`: none where the PDK doesn't answer it by its rule. Each is of
    /// its device (`devices`), so that the sign-off view can show it, and,
    /// where its source has a tap, at its source's diffusion's middle.
    pub fn source_taps(
        &self,
        hazard: &SourceTapDistance,
    ) -> Result<(Vec<SignoffFinding>, usize), Failure> {
        use signoff_rust_proto::ledare::source_tap_distance::Answer;
        let Some(Answer::Limits(limits)) = &hazard.answer else {
            return Ok((Vec::new(), 0));
        };
        let measured = self.sources()?;
        let mut devices: Vec<&str> = measured.iter().map(|s| s.device.as_str()).collect();
        devices.sort_unstable();
        devices.dedup();
        let held = devices.len();
        // Each device's worst source past its least, the first of the worst.
        let mut worst: HashMap<&str, &Source> = HashMap::new();
        for source in &measured {
            if source.ratio() <= 1.0 {
                continue;
            }
            match worst.get(source.device.as_str()) {
                Some(before) if source.ratio() <= before.ratio() => {}
                _ => {
                    worst.insert(&source.device, source);
                }
            }
        }
        let mut items: Vec<(&str, &Source)> = worst.into_iter().collect();
        items.sort_unstable_by(|a, b| a.0.cmp(b.0));
        let found = items
            .into_iter()
            .map(|(device, source)| {
                let mut finding = SignoffFinding {
                    hazard: HAZARD.to_string(),
                    item: device.to_string(),
                    source: hazard.source.clone(),
                    guideline: hazard.guideline,
                    devices: vec![device.to_string()],
                    ..Default::default()
                };
                if source.tap.is_none() {
                    finding.context = format!(
                        "its source on {}, off its body's {}, has no tap of its region; {} asks \
                         for the least distance to its taps where a source can't be butted",
                        source.net, source.body, limits.rule
                    );
                } else {
                    let least = python_format::true_divide_wide(source.least, 1000);
                    finding.value = source.distance / 1000.0;
                    finding.limit = least;
                    finding.ratio = source.ratio();
                    finding.unit = "um".to_string();
                    finding.x_um = Some(python_format::true_divide(source.region.cx(), 1000));
                    finding.y_um = Some(python_format::true_divide(source.region.cy(), 1000));
                    finding.context = format!(
                        "its source on {}, off its body's {}, stands {} um from its nearest tap, \
                         at its row's {}, where a tap row that the rows stack beside its row \
                         would stand {} um from it; {} asks for the least distance to its taps \
                         where a source can't be butted",
                        source.net,
                        source.body,
                        python_format::format_g(source.distance / 1000.0),
                        source.side,
                        python_format::format_g(least),
                        limits.rule
                    );
                }
                finding
            })
            .collect();
        Ok((found, held))
    }

    /// Each finger of the top's own MOSFETs whose source and drain are off
    /// its body, with the nearest tap of its region, flat, and the least
    /// distance at which the rows stack one beside its row (the source taps'
    /// Python's `sources`): what `source_taps` holds to the PDK's rule, which
    /// the check's tests read whole.
    pub fn sources(&self) -> Result<Vec<Source>, Failure> {
        let package = self.package()?;
        let modules: HashMap<&str, &Module> = package
            .modules
            .iter()
            .map(|m| (m.name.as_str(), m))
            .collect();
        let module = modules
            .get(package.top.as_str())
            .ok_or_else(|| Failure::NoModule(package.top.clone()))?;
        let devices: &[circuit_rust_proto::ledare::Device] = match &module.body {
            Some(module::Body::Netlist(netlist)) => &netlist.devices,
            _ => &[],
        };
        let mut held: HashMap<&str, &Mosfet> = HashMap::new();
        for d in devices {
            if let Some(device::Kind::Mosfet(m)) = &d.kind {
                held.insert(&d.name, m);
            }
        }
        held.retain(|_, m| m.s != m.d && m.b != m.s && m.b != m.d);
        if held.is_empty() {
            return Ok(Vec::new());
        }
        let layers = ["tap", "pplus", "nplus", "nwell"];
        let flat = self.shapes_of(Some(&layers.into_iter().collect()))?;
        let rects = |layer: &str| -> Vec<Rect> {
            flat.by_layer.get(layer).map_or(Vec::new(), |at| {
                at.iter().map(|&k| flat.flat[k].rect).collect()
            })
        };
        let taps = rects("tap");
        let mut by_region: HashMap<Option<usize>, Vec<Rect>> = HashMap::new();
        for k in source_taps::taps_of(&taps, &rects("pplus"), &rects("nplus"), &rects("nwell")) {
            by_region
                .entry(self.distances.region(&taps[k]))
                .or_default()
                .push(taps[k]);
        }
        drop(flat);
        let mut rows = self.redrawing(package)?;
        let found = self.found()?;
        let own: Vec<&Found> = found.iter().filter(|f| f.path.is_empty()).collect();
        let records: Vec<(usize, usize)> = rows
            .own
            .iter()
            .flat_map(|&part| (0..rows.parts[part].transistor_rows.len()).map(move |r| (part, r)))
            .collect();
        let actives = records
            .iter()
            .map(|&(part, r)| {
                let active =
                    cell_tree::rect(rows.parts[part].transistor_rows[r].active.as_option());
                placed_rect(&rows.parts[part].transform, &active)
            })
            .collect::<Result<Vec<_>, Failure>>()?;
        let channels: Vec<Rect> = own.iter().map(|f| f.channel).collect();
        let (partitioned, left) = source_taps::partitioned(&actives, &channels);
        let mut stray: Vec<&str> = left
            .iter()
            .map(|&f| own[f])
            .filter(|f| !f.dummy && held.contains_key(f.device.as_str()) && f.source.is_some())
            .map(|f| f.device.as_str())
            .collect();
        stray.sort_unstable();
        stray.dedup();
        if !stray.is_empty() {
            return Err(Failure::Rebuild(format!(
                "the fingers of {} stand in no transistor row that the cell records, so their \
                 rows can't be drawn again",
                stray.join(", ")
            )));
        }
        // Each held finger's source's region, as its edges, of its row, and
        // the taps of its channel's region.
        struct Asked<'f> {
            part: usize,
            record: usize,
            finger: &'f Found,
            region: Option<Rect>,
            group: Option<Option<usize>>,
            edges: [i64; 4],
        }
        let mut asked: Vec<Asked<'_>> = Vec::new();
        for (&(part, record), held_here) in records.iter().zip(&partitioned) {
            if held_here.is_empty() {
                continue;
            }
            let mut row: Vec<&Found> = held_here.iter().map(|&f| own[f]).collect();
            row.sort_by_key(|f| f.channel.x0);
            let fingers: Vec<source_taps::Finger> = row
                .iter()
                .map(|f| {
                    let along_y = direction_word(f.direction) == "y";
                    let low = low_side(along_y, f.source.map(side_word));
                    (f.channel, f.diffusion, along_y, low)
                })
                .collect();
            for (finger, edges) in row.iter().zip(source_taps::source_edges(&fingers)) {
                if finger.dummy
                    || !held.contains_key(finger.device.as_str())
                    || finger.source.is_none()
                {
                    continue;
                }
                let [x0, y0, x1, y1] = edges;
                let region = (x0 < x1 && y0 < y1).then(|| Rect::new(x0, y0, x1, y1));
                let key = self.distances.region(&finger.channel);
                let group = (region.is_some()
                    && by_region.get(&key).is_some_and(|g| !g.is_empty()))
                .then_some(key);
                asked.push(Asked {
                    part,
                    record,
                    finger,
                    region,
                    group,
                    edges,
                });
            }
        }
        let mut groups: Vec<Vec<Rect>> = Vec::new();
        let mut group_of: HashMap<Option<usize>, usize> = HashMap::new();
        let mut queries: Vec<(Rect, usize)> = Vec::new();
        let mut places: Vec<usize> = Vec::new();
        for (k, a) in asked.iter().enumerate() {
            let (Some(region), Some(key)) = (a.region, a.group) else {
                continue;
            };
            let at = *group_of.entry(key).or_insert_with(|| {
                groups.push(by_region[&key].clone());
                groups.len() - 1
            });
            queries.push((region, at));
            places.push(k);
        }
        let nearest: HashMap<usize, usize> = places
            .into_iter()
            .zip(source_taps::nearest(&queries, &groups))
            .collect();
        let mut out = Vec::new();
        let mut leasts: HashMap<(usize, usize, Rect, &'static str), i128> = HashMap::new();
        for (k, a) in asked.iter().enumerate() {
            let mosfet = held[a.finger.device.as_str()];
            let Some(region) = a.region else {
                let [x0, y0, x1, y1] = a.edges;
                Rect::checked(x0, y0, x1, y1).map_err(Failure::Empty)?;
                return Err(Failure::Assertion(
                    "a region that its edges don't make is refused".to_string(),
                ));
            };
            let Some(key) = a.group else {
                out.push(Source {
                    device: a.finger.device.clone(),
                    net: mosfet.s.clone(),
                    body: mosfet.b.clone(),
                    region,
                    tap: None,
                    distance: f64::INFINITY,
                    least: 0,
                    side: "",
                });
                continue;
            };
            let tap = by_region[&key][nearest[&k]];
            let along_y = direction_word(a.finger.direction) == "y";
            let side = side_of(along_y, &region, &tap);
            let least = match leasts.get(&(a.part, a.record, tap, side)) {
                Some(&least) => least,
                None => {
                    let least =
                        rows.least(a.part, a.record, tap, side, a.finger.region.is_some())?;
                    leasts.insert((a.part, a.record, tap, side), least);
                    least
                }
            };
            let least = least + rows.within(a.part, a.record, &region, side)?;
            out.push(Source {
                device: a.finger.device.clone(),
                net: mosfet.s.clone(),
                body: mosfet.b.clone(),
                region,
                tap: Some(tap),
                distance: distance(&region, &tap),
                least,
                side,
            });
        }
        Ok(out)
    }
}
