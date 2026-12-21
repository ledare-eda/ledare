// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a lowering drew applied to the drawing program's state, and what
//! the Python drawing's `draw` did after it before `finish` (proposals/done/
//! layout_in_rust.md, step 6c-2): `Layout.apply`'s twelve steps, in the
//! order of step 5's `apply`, the cell's writes into the cells file's
//! `Geometry` message (`CellWriter`, the program's `CellWrites`); then
//! `mark`, what the expansion says of the drawn cell, and `cells`, what it
//! says of its rows of cells, each `meet` checked on the drawn cell (`met`).

use std::collections::{HashMap, HashSet};
use std::os::unix::ffi::OsStrExt;

use buffa::Message;
use cell_rust_proto::ledare::{Geometry, Pin, Shape, cell, shape::Source};
use circuit_rust_proto::ledare::{Module, module, port};
use draw_inputs::{Failure, Inputs, os_unread, raised};
use draw_rows::provenance::{
    ForwardedPin, ForwardedSite, midpoint_site_point, originating_cell_transform,
    originating_cell_transform_in_library, originating_site_point, transform_site_point,
};
use draw_rows::{Drawing, Object};
use draw_state::Record;
use draw_state::apply::{Apply, CellWrites};
use expansion_rust_proto::ledare::stick::Expanded;
use geometry::{Rect, Transform};
use lowering_rust_proto::ledare::lowering::{Drawn, Result as Outcome, result};
use placed_rust_proto::ledare::rows::{Contact, Rows};
use placement_rust_proto::ledare::rows::Placed;
use statements::Stated;

use crate::{Refusal, Said};

/// The drawing program's cell, its cells file's `Geometry` message, as
/// `apply` writes it, by `CellWrites`' contract: every write refused on a
/// finished cell; each shape written as Ledare's, drawn by Ledare with no
/// relaxed strip and no scope, whatever the value given holds; a shape
/// added refused first where its layer is none of the PDK's or its net none
/// of the schematic's, in `generated_problem`'s words, the check that
/// Python's `_add_generated` makes; a pin of no scope. A refused write
/// writes nothing.
pub struct CellWriter<'a> {
    pub geometry: &'a mut Geometry,
    pub frozen: bool,
    pub tech: &'a tech::Tech,
    pub module: &'a Module,
    pub name: &'a str,
}

/// Why the cell refused a write: finished, an instance that it doesn't
/// place, shapes that it doesn't hold, or a shape's problem, in
/// `generated_problem`'s words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    Finished,
    NoInstance(String),
    NoShapes,
    Problem(String),
}

impl CellWriter<'_> {
    fn open(&self) -> Result<(), Refused> {
        if self.frozen {
            Err(Refused::Finished)
        } else {
            Ok(())
        }
    }

    /// The instance `name` moved to `transform`, as `move_instance` moves
    /// it, found at `at` among the placements, where the rows' state holds
    /// it, as `_place_again` moved the instance that it held: a lookup, not
    /// a search of the placements for each of a row's instances.
    fn move_at(&mut self, at: usize, name: &str, transform: Transform) -> Result<(), Refused> {
        self.open()?;
        let placed = self
            .geometry
            .placements
            .get_mut(at)
            .filter(|p| p.name == name)
            .ok_or_else(|| Refused::NoInstance(name.into()))?;
        placed.x = transform.x;
        placed.y = transform.y;
        placed.rotation = transform.rotation;
        placed.mirror = transform.mirror;
        Ok(())
    }
}

/// `shape` as Ledare writes it, as `Shape(layer, rect, net, GENERATED)`
/// makes it: its source Ledare's, no relaxed strip, no scope.
fn generated(mut shape: Shape) -> Shape {
    shape.source = Source::GENERATED.into();
    shape.relaxed_strip = false;
    shape.scope = String::new();
    shape
}

impl CellWrites for CellWriter<'_> {
    type Shape = Shape;
    type Transform = Transform;
    type Error = Refused;

    fn replace_shapes(
        &mut self,
        start: usize,
        end: usize,
        shapes: Vec<Shape>,
    ) -> Result<(), Refused> {
        self.open()?;
        if start > end || end > self.geometry.shapes.len() {
            return Err(Refused::NoShapes);
        }
        self.geometry
            .shapes
            .splice(start..end, shapes.into_iter().map(generated));
        Ok(())
    }

    fn move_instance(&mut self, name: &str, transform: Transform) -> Result<(), Refused> {
        self.open()?;
        let placed = self
            .geometry
            .placements
            .iter_mut()
            .find(|p| p.name == name)
            .ok_or_else(|| Refused::NoInstance(name.into()))?;
        placed.x = transform.x;
        placed.y = transform.y;
        placed.rotation = transform.rotation;
        placed.mirror = transform.mirror;
        Ok(())
    }

    fn add_shape(&mut self, shape: Shape) -> Result<(), Refused> {
        self.open()?;
        let r = shape.rect.as_option().cloned().unwrap_or_default();
        let checked = spacing::Shape {
            layer: &shape.layer,
            rect: Rect::new(r.x0, r.y0, r.x1, r.y1),
            net: &shape.net,
        };
        if let Some(problem) =
            statements::generated_problem(self.tech, self.module, self.name, &checked)
        {
            return Err(Refused::Problem(problem));
        }
        self.geometry.shapes.push(generated(shape));
        Ok(())
    }

    fn add_pin(&mut self, net: &str, shape: Shape) -> Result<(), Refused> {
        self.open()?;
        self.geometry.pins.push(Pin {
            net: net.into(),
            layer: shape.layer,
            rect: shape.rect,
            scope: String::new(),
            ..Default::default()
        });
        Ok(())
    }
}

impl From<Refused> for Failure {
    /// A refused write as the Python's `Layout` raised it: its problem's
    /// words; and what no write of `apply`'s meets, a fault of Ledare's.
    fn from(refused: Refused) -> Failure {
        match refused {
            Refused::Problem(words) => Failure::Refused(words),
            other => Failure::Unread(format!("the cell refused a write: {other:?}")),
        }
    }
}

impl From<Refused> for Refusal {
    /// A refused write, its problem the Python's LayoutError
    /// (`_add_generated`).
    fn from(refused: Refused) -> Refusal {
        Failure::from(refused).into()
    }
}

/// What a lowering drew, its result's `Drawn`, applied to the drawing in
/// `apply`'s steps (`Layout.apply`, `_Applying`), the rows that it drew on
/// `moved` where the first request's decision placed them again.
struct Applying<'a> {
    drawing: &'a mut Drawing,
    tech: &'a tech::Tech,
    module: &'a Module,
    name: &'a str,
    drawn: &'a Drawn,
    moved: Option<Placed>,
    choices: &'a lowering_rust_proto::ledare::lowering::Choices,
}

impl Applying<'_> {
    fn cell(&mut self) -> CellWriter<'_> {
        CellWriter {
            geometry: &mut self.drawing.cell,
            frozen: false,
            tech: self.tech,
            module: self.module,
            name: self.name,
        }
    }
}

/// Each of `statements` stated where none stated is it or equals it, in
/// its order, as the state's `add` states them.
fn added(records: &mut draw_state::Statements<Object>, statements: Vec<Stated>) {
    for statement in statements {
        let stated = records
            .records()
            .iter()
            .any(|r| matches!(&r.object, Object::Stated(s) if *s == statement));
        if !stated {
            let key = draw_rows::key_of(&statement);
            records.push(Record {
                object: Object::Stated(statement),
                key,
            });
        }
    }
}

/// The statements of `messages`, as the lowering's messages read them.
fn read(messages: &[statements_rust_proto::ledare::Statement]) -> Result<Vec<Stated>, Failure> {
    messages
        .iter()
        .map(|m| {
            statements::from_message(m)
                .map_err(|words| Failure::Unread(format!("a lowering's statement: {words}")))
        })
        .collect()
}

/// A record of what a lowering drew, as its message's bytes.
fn record<M: Message>(message: &M) -> Object {
    Object::Lowered(message.encode_to_vec())
}

/// The placements that `placed`'s rows of cells make, by instance.
fn placements(placed: &Placed) -> HashMap<&str, Transform> {
    placed
        .placed_rows
        .iter()
        .flat_map(|r| &r.placements)
        .map(|p| {
            (
                p.name.as_str(),
                Transform {
                    x: p.x,
                    y: p.y,
                    rotation: p.rotation,
                    mirror: p.mirror,
                },
            )
        })
        .collect()
}

impl Apply for Applying<'_> {
    type Error = Refusal;

    /// The program draws nothing between its snapshot and `apply`, so the
    /// drawing is the state that the snapshot read.
    fn unchanged(&mut self) -> Result<(), Refusal> {
        Ok(())
    }

    /// The program states nothing of its snapshot (`Snapshot.state`).
    fn staged(&mut self) -> Result<(), Refusal> {
        Ok(())
    }

    /// Its snapshot's rules are the drawing's own.
    fn least_rows(&mut self) -> Result<(), Refusal> {
        Ok(())
    }

    /// The rows placed again in place of those that the placement drew,
    /// as `Layout._place_again` places them: their shapes, each Ledare's,
    /// the cells that their rows of cells placed moved where they put
    /// them, and the rows' state, described anew.
    fn rows_again(&mut self) -> Result<(), Refusal> {
        let Some(moved) = self.moved.take() else {
            return Ok(());
        };
        Ok(placed_again(self.drawing, self.tech, self.module, moved)?)
    }

    fn shapes(&mut self) -> Result<(), Refusal> {
        let mut segment_to_run: HashMap<&str, (&str, &[String])> = HashMap::new();
        for run in &self.drawn.runs {
            for seg in &run.segments {
                segment_to_run.insert(seg.as_str(), (run.name.as_str(), run.segments.as_slice()));
            }
            segment_to_run
                .entry(run.name.as_str())
                .or_insert((run.name.as_str(), run.segments.as_slice()));
        }
        let mut via_owners: HashSet<&str> = HashSet::new();
        for owned in &self.drawn.shapes {
            if let Some(shape) = owned.shape.as_option()
                && self.tech.is_cut(&shape.layer)
            {
                via_owners.insert(owned.owner.as_str());
            }
        }
        for owned in &self.drawn.shapes {
            let shape = owned.shape.as_option().cloned().unwrap_or_default();
            let shape_index = u32::try_from(self.drawing.cell.shapes.len())
                .map_err(|_| raised(self.name, "OverflowError", "shapes past u32"))?;
            self.cell().add_shape(shape)?;
            let pushed = &self.drawing.cell.shapes[shape_index as usize];
            let owner = owned.owner.as_str();
            let is_cut = self.tech.is_cut(&pushed.layer);
            let (run_id, segment_handles) = match segment_to_run.get(owner) {
                Some(&(run_name, segs)) => (Some(run_name), segs),
                None => (None, &[][..]),
            };
            let is_via_owner = via_owners.contains(owner);
            self.drawing.provenance.record_lowered_shape(
                shape_index,
                pushed,
                owner,
                run_id,
                segment_handles,
                is_cut,
                is_via_owner,
            );
        }
        Ok(())
    }

    fn pins(&mut self) -> Result<(), Refusal> {
        for pin in &self.drawn.pins {
            let shape = pin.shape.as_option().cloned().unwrap_or_default();
            let net = pin.net.clone();
            self.cell().add_pin(&net, shape)?;
        }
        Ok(())
    }

    fn wires(&mut self) -> Result<(), Refusal> {
        let to_edges = self.drawn.to_edges.iter().map(record).collect();
        let meeting = self.drawn.meeting.iter().map(record).collect();
        self.drawing.own.took_wires(to_edges, meeting);
        Ok(())
    }

    fn kept(&mut self) -> Result<(), Refusal> {
        let kept = read(&self.drawn.kept)?;
        added(&mut self.drawing.statements, kept);
        Ok(())
    }

    fn cuts_kept(&mut self) -> Result<(), Refusal> {
        let kept = self
            .drawn
            .cuts_kept
            .iter()
            .map(|k| (k.choice.clone(), k.why.clone()))
            .collect();
        self.drawing.own.took_cuts(kept);
        Ok(())
    }

    /// Its choices' values, written as the Python's values of them are
    /// (`Lowered.choices`), each via's cuts sorted.
    fn choices(&mut self) -> Result<(), Refusal> {
        self.drawing.choices.push(self.choices.encode_to_vec());
        Ok(())
    }

    /// Its count among the lowerings, the vias that it found, the orders
    /// stated that its graph held, each where none found is it or equals
    /// it, and the cuts that its named vias drew, in turn, as `took_found`.
    fn found(&mut self) -> Result<(), Refusal> {
        self.drawing
            .own
            .count_lowering()
            .map_err(|_| raised(self.name, "OverflowError", "lowerings past 64 bits"))?;
        self.drawing
            .own
            .vias_found
            .extend(self.drawn.vias_found.iter().cloned());
        let orders = read(&self.drawn.orders_found)?;
        added(&mut self.drawing.orders, orders);
        let named = self.drawn.named_cuts.iter().map(record).collect::<Vec<_>>();
        self.drawing.own.named_cuts.extend(named);
        let singles = self
            .drawn
            .single_vias
            .iter()
            .map(record)
            .collect::<Vec<_>>();
        self.drawing.own.single_vias.extend(singles);
        Ok(())
    }

    /// Each room that it kept for G13's end pads, less what it keeps for a
    /// line that G13 widens toward the pad (`Tech::end_room_growth`).
    fn reserved_pads(&mut self) -> Result<(), Refusal> {
        for room in &self.drawn.end_rooms {
            let shape = room.shape.as_option().cloned().unwrap_or_default();
            let by = self
                .tech
                .end_room_growth(&shape.layer)
                .map_err(|error| tech_failure(self.name, error))?;
            let r = cell_tree::rect(shape.rect.as_option());
            // Python's ints, which a `Rect` refuses past 64 bits, the first
            // edge past them in its words.
            let by = i128::from(by);
            let edges = [
                i128::from(r.x0) + by,
                i128::from(r.y0) + by,
                i128::from(r.x1) - by,
                i128::from(r.y1) - by,
            ];
            if let Some(past) = edges.iter().find(|e| i64::try_from(**e).is_err()) {
                return Err(raised(
                    self.name,
                    "OverflowError",
                    format!("{past}: an edge past the 64 bits that a Rect holds"),
                )
                .into());
            }
            let [x0, y0, x1, y1] = edges.map(|e| e as i64);
            // The Rect's ValueError, as the extension raises it.
            let pad = Rect::checked(x0, y0, x1, y1)
                .map_err(|empty| Refusal::raised_as("ValueError", empty.to_string()))?;
            self.drawing.own.reserve_pad(pad);
        }
        Ok(())
    }
}

/// The rules' failure `error` as the Python's `Tech` raised it: a rule or a
/// layer that the descriptor lacks its TechError, a ValueError, which the
/// step says, of its class; else what the step didn't catch, a traceback
/// naming `name`.
fn tech_failure(name: &str, error: tech::Error) -> Refusal {
    match error {
        tech::Error::Rules(words) => Refusal::raised_as("TechError", words),
        tech::Error::NoGrid => raised(name, "ZeroDivisionError", "integer modulo by zero").into(),
        other => raised(name, "OverflowError", format!("{other:?}")).into(),
    }
}

/// A cell placed past the 64 bits of a coordinate, as the Python's
/// `Shape.transformed` and `Cell.bbox` raised it (`cell_tree::Overflow`), a
/// traceback naming `name`.
fn overflow(name: &str) -> Failure {
    raised(name, "OverflowError", cell_tree::Overflow.to_string())
}

/// The rows placed again as `moved` in the drawing in place of those that
/// the placement drew (`Layout._place_again`): their shapes, each Ledare's,
/// the cells that their rows of cells placed moved where they put them,
/// the counts after the rows, and the rows' state, described anew.
pub fn placed_again(
    drawing: &mut Drawing,
    tech: &tech::Tech,
    module: &Module,
    moved: Placed,
) -> Result<(), Failure> {
    let [start, end, description] = drawing.rows.native_at;
    let shapes: Vec<Shape> = moved
        .rows
        .as_option()
        .map(|rows| rows.shapes.clone())
        .unwrap_or_default();
    let count = shapes.len();
    let mut cell = CellWriter {
        geometry: &mut drawing.cell,
        frozen: false,
        tech,
        module,
        name: &module.name,
    };
    cell.replace_shapes(start, end, shapes)?;
    let at = placements(&moved);
    for (name, held) in drawing.rows.instances.entries() {
        let transform = at.get(name.as_str()).copied().ok_or_else(|| {
            Failure::Unread(format!("{name}: the rows placed again place it nowhere"))
        })?;
        match held {
            Object::Instance(index) => cell.move_at(*index, name, transform)?,
            _ => cell.move_instance(name, transform)?,
        }
    }
    let rows = &mut drawing.rows;
    rows.native_at = [start, start + count, description];
    let geometry = &drawing.cell;
    rows.after_rows = vec![
        geometry.shapes.len(),
        geometry.pins.len(),
        geometry.placements.len(),
    ];
    if let Some(said) = rows.descriptions.get_mut(description) {
        *said = moved.description.clone();
    }
    if let Some(native) = rows.native.as_mut() {
        native.placed = Some(moved.encode_to_vec().into());
    }
    Ok(())
}

/// What the lowering drew, `result` (its program's last result) on the
/// rows `moved` where a decision placed them again, applied to `drawing`
/// as `Layout.apply` applies it, its choices' values `choices`, as the
/// Python's state holds them (`Lowered.choices`). A step that fails
/// leaves those before it written, as the Python's `apply` leaves its
/// copy of the layout (`Layout.transaction`).
pub fn applied(
    drawing: &mut Drawing,
    inputs: &Inputs,
    result: &[u8],
    moved: Option<Placed>,
    choices: &lowering_rust_proto::ledare::lowering::Choices,
) -> Result<(), Refusal> {
    let module = crate::top(inputs)?;
    let outcome = build_decode::decode::<Outcome>(result)
        .map_err(|error| Failure::Unread(format!("the lowering's result: {error}")))?;
    let Some(result::Result::Drawn(drawn)) = &outcome.result else {
        return Err(Failure::Unread("the lowering drew nothing".to_string()).into());
    };
    let mut steps = Applying {
        drawing,
        tech: &inputs.tech,
        module,
        name: &module.name,
        drawn,
        moved,
        choices,
    };
    draw_state::apply::apply(&mut steps)
}

/// What the expansion says of the drawn cell and of its rows of cells once
/// what the lowering drew is applied (as the Python drawing's `mark` and `cells` did).
pub fn said(
    drawing: &mut Drawing,
    inputs: &Inputs,
    expanded: &Expanded,
    said: &Said<'_>,
) -> Result<(), Refusal> {
    let module = crate::top(inputs)?;
    drawing
        .provenance
        .record_source_handles_from_expanded(expanded, inputs.source.path());
    if let Some(Object::Rows(declarations)) =
        drawing.rows.native.as_ref().map(|native| &native.rows)
    {
        let declarations = declarations.clone();
        drawing
            .provenance
            .record_row_declaration_handles(&declarations, inputs.source.path());
    }
    mark(drawing, expanded);
    cells(drawing, inputs, module, expanded, said)
}

/// What the expansion says of the drawn cell beside its graph (as the Python
/// drawing's `mark` did): copies the fill-mirroring flag (`top_to_bottom`) to
/// the cell when requested.
fn mark(drawing: &mut Drawing, expanded: &Expanded) {
    if expanded.top_to_bottom {
        drawing.cell.top_to_bottom = true;
    }
}

/// The rows as placed now, the placement's result as the state holds it.
pub(crate) fn placed(drawing: &Drawing) -> Result<Placed, Failure> {
    let native = drawing
        .rows
        .native
        .as_ref()
        .ok_or_else(|| Failure::Unread("no rows placed".to_string()))?;
    native
        .placed()
        .unwrap_or(Ok(Placed::default()))
        .map_err(|error| Failure::Unread(format!("the rows placed: {error}")))
}

/// What a pass-through reads of the rows, indexed once (Sol's re-check of
/// Commit 5491a7f9a): each contact by its name, the first of a name's in the rows'
/// order, a row's contacts then its rail, as `NativeRows.contact` finds it;
/// and each instance of a row of cells by the prefix of its contacts'
/// names, `<row>.<instance>.`, with its place in the rows' order, as
/// `_placed` meets them.
struct Placing<'a> {
    contacts: HashMap<&'a str, &'a Contact>,
    prefixes: HashMap<String, (usize, &'a str)>,
}

impl<'a> Placing<'a> {
    fn of(rows: &'a Rows, placed: &'a Placed) -> Placing<'a> {
        let mut contacts = HashMap::new();
        for row in &rows.rows {
            for c in row.contacts.iter().chain(row.rail.as_option()) {
                contacts.entry(c.name.as_str()).or_insert(c);
            }
        }
        let mut prefixes = HashMap::new();
        let mut order = 0;
        for (row, extra) in rows.rows.iter().zip(&placed.placed_rows) {
            for p in &extra.placements {
                prefixes
                    .entry(format!("{}.{}.", row.name, p.name))
                    .or_insert((order, p.name.as_str()));
                order += 1;
            }
        }
        Placing { contacts, prefixes }
    }

    /// The instance whose cell has the rows' contact `name`
    /// (as the Python drawing's `_placed` did) and the contact suffix after its
    /// `<row>.<instance>.` prefix: of the placements whose prefix begins the
    /// name, the first in the rows' order.
    fn instance_and_rest<'b>(&self, name: &'b str) -> Option<(&'a str, &'b str)> {
        name.char_indices()
            .filter(|(_, c)| *c == '.')
            .filter_map(|(at, _)| {
                self.prefixes
                    .get(&name[..=at])
                    .map(|&(order, instance)| (order, instance, &name[at + 1..]))
            })
            .min_by_key(|(order, _, _)| *order)
            .map(|(_, instance, rest)| (instance, rest))
    }

    fn instance(&self, name: &str) -> Option<&'a str> {
        self.instance_and_rest(name).map(|(instance, _)| instance)
    }
}

/// The rows' pins by name, each its shape, the last of a name's.
fn pins(rows: &Rows) -> HashMap<&str, &Shape> {
    rows.pins
        .iter()
        .filter_map(|p| Some((p.name.as_str(), p.shape.as_option()?)))
        .collect()
}

/// The box of the drawn cell (`Cell.bbox`): its shapes, its pins and the
/// cells that it places, where they are.
pub(crate) fn bbox(drawing: &Drawing, name: &str) -> Result<Option<Rect>, Failure> {
    let cell = &drawing.cell;
    let placed = cell_placements(cell);
    let mut boxes: Vec<Rect> = cell
        .shapes
        .iter()
        .map(|s| cell_tree::rect(s.rect.as_option()))
        .chain(
            cell.pins
                .iter()
                .map(|p| cell_tree::rect(p.rect.as_option())),
        )
        .collect();
    for row_cell in row_cells(drawing) {
        if let Some(at) = placed.get(row_cell.name.as_str()) {
            boxes.push(
                at.checked_rect(&row_cell.bbox)
                    .ok_or_else(|| overflow(name))?,
            );
        }
    }
    Ok(Rect::bounding(boxes))
}

/// The cell's placements by their instances' names.
fn cell_placements(cell: &Geometry) -> HashMap<&str, Transform> {
    cell.placements
        .iter()
        .map(|p| (p.name.as_str(), transform_of(p)))
        .collect()
}

fn transform_of(p: &cell_rust_proto::ledare::Placement) -> Transform {
    Transform {
        x: p.x,
        y: p.y,
        rotation: p.rotation,
        mirror: p.mirror,
    }
}

fn row_cells(drawing: &Drawing) -> Vec<&draw_rows::row_cells::RowCell> {
    drawing
        .rows
        .row_cells
        .iter()
        .filter_map(|o| match o {
            Object::RowCell(cell) => Some(&**cell),
            _ => None,
        })
        .collect()
}

/// Every shape of the cell and of the cells placed in it, where it is in
/// the cell, on the cell's nets (`Layout.flat_shapes`).
fn flat_shapes(drawing: &Drawing, name: &str) -> Result<Vec<(String, Rect, String)>, Failure> {
    let cell = &drawing.cell;
    let placed = cell_placements(cell);
    let mut found: Vec<(String, Rect, String)> = cell
        .shapes
        .iter()
        .map(|s| {
            (
                s.layer.clone(),
                cell_tree::rect(s.rect.as_option()),
                s.net.clone(),
            )
        })
        .collect();
    for row_cell in row_cells(drawing) {
        if let Some(transform) = placed.get(row_cell.name.as_str()) {
            for s in &row_cell.shapes {
                let rect = transform
                    .checked_rect(&cell_tree::rect(s.rect.as_option()))
                    .ok_or_else(|| overflow(name))?;
                found.push((s.layer.clone(), rect, s.net.clone()));
            }
        }
    }
    Ok(found)
}

/// Whether `rect` reaches the edge `edge` of `bbox` (`_at_edge`).
fn at_edge(rect: &Rect, bbox: &Rect, edge: port::Edge) -> bool {
    match edge {
        port::Edge::TOP => rect.y1 >= bbox.y1,
        port::Edge::BOTTOM => rect.y0 <= bbox.y0,
        port::Edge::RIGHT => rect.x1 >= bbox.x1,
        _ => rect.x0 <= bbox.x0,
    }
}

/// What the expansion says of the diagram's rows of cells, done once its
/// graph is lowered, where the rows stand then (as the Python drawing's `cells` did):
/// each pin that a `pass_through` passes drawn and pinned as the port's
/// own, of a port that the schematic places at an edge the pins that reach
/// that edge of the cell drawn so far alone, where one does; each `meet`
/// checked on the drawn cell (`met`); and each `exclude_fill` stated.
fn cells(
    drawing: &mut Drawing,
    inputs: &Inputs,
    module: &Module,
    expanded: &Expanded,
    said: &Said<'_>,
) -> Result<(), Refusal> {
    let placed = placed(drawing)?;
    let none = Rows::default();
    let rows = placed.rows.as_option().unwrap_or(&none);
    let box_ = if expanded.passed.is_empty() {
        None
    } else {
        bbox(drawing, &module.name)?
    };
    // The contacts that each port's statements pass, in their order, each
    // once (`_by_port`).
    let mut by_port: Vec<(String, Vec<String>)> = Vec::new();
    for passed in &expanded.passed {
        let at = match by_port.iter().position(|(p, _)| *p == passed.port) {
            Some(at) => at,
            None => {
                by_port.push((passed.port.clone(), Vec::new()));
                by_port.len() - 1
            }
        };
        for c in &passed.contacts {
            if !by_port[at].1.contains(c) {
                by_port[at].1.push(c.clone());
            }
        }
    }
    let pins_of = pins(rows);
    let subcells = subcell_info(drawing)?;
    let placing = Placing::of(rows, &placed);
    for (port, contacts) in by_port {
        let mut passed: Vec<(
            String,
            String,
            Shape,
            String,
            String,
            &placed_rust_proto::ledare::rows::Contact,
        )> = Vec::new();
        for name in &contacts {
            let instance = placing
                .instance(name)
                .ok_or_else(|| raised("", "StopIteration", name.as_str()))?
                .to_string();
            // `NativeRows.contact`'s RowsError, a ValueError, which the
            // step says after its banner, of its class.
            let found = placing
                .contacts
                .get(name.as_str())
                .copied()
                .ok_or_else(|| {
                    Refusal::raised_as(
                        "RowsError",
                        format!(
                            "no row of this placement has contact {}",
                            ledare_literals::quoted(name)
                        ),
                    )
                })?;
            let child_port = if !found.terminal.is_empty() {
                found.terminal.clone()
            } else {
                port.clone()
            };
            let shape = pins_of
                .get(name.as_str())
                .map(|s| (*s).clone())
                .or_else(|| found.shape.as_option().cloned())
                .unwrap_or_default();
            passed.push((
                instance,
                child_port,
                shape,
                found.scope.clone(),
                name.clone(),
                found,
            ));
        }
        let edge = module
            .ports
            .iter()
            .find(|p| p.name == port)
            .and_then(|p| p.edge.as_known())
            .filter(|e| {
                matches!(
                    e,
                    port::Edge::TOP | port::Edge::BOTTOM | port::Edge::LEFT | port::Edge::RIGHT
                )
            });
        if let (Some(edge), Some(bbox)) = (edge, box_) {
            let reaching: Vec<_> = passed
                .iter()
                .filter(|(_, _, s, _, _, found)| {
                    contact_site_rects(found, s)
                        .iter()
                        .any(|r| at_edge(r, &bbox, edge))
                })
                .cloned()
                .collect();
            if !reaching.is_empty() {
                passed = reaching;
            }
        }
        for (instance, child_port, shape, _scope, contact_name, found) in passed {
            let layer = shape.layer.clone();
            let is_subcell = subcells.scopes.contains_key(&instance)
                || inputs
                    .subcells
                    .iter()
                    .any(|s| s.part.as_option().is_some_and(|p| p.name == instance));
            let copied_pins = contact_copied_pins(
                drawing,
                inputs,
                module,
                &subcells.pins,
                &instance,
                &child_port,
                &layer,
                is_subcell,
                found,
                &shape,
            );
            for (slab_rect, pin_scope, pin_idx_opt) in copied_pins {
                let drawer_scope = drawer(&subcells.scopes, &instance, &pin_scope);
                let slab_shape = Shape {
                    layer: layer.clone(),
                    net: shape.net.clone(),
                    rect: buffa::MessageField::some(cell_rust_proto::ledare::Rect {
                        x0: slab_rect.x0,
                        y0: slab_rect.y0,
                        x1: slab_rect.x1,
                        y1: slab_rect.y1,
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                let child_pin_index = pin_idx_opt.or_else(|| {
                    if is_subcell {
                        resolve_subcell_pin_index(
                            drawing,
                            &subcells.pins,
                            &placing,
                            &contact_name,
                            &instance,
                            &child_port,
                            &layer,
                            &slab_rect,
                        )
                    } else {
                        None
                    }
                });
                let forwarded = forwarded_child_sites(
                    drawing,
                    inputs,
                    module,
                    &instance,
                    &child_port,
                    &pin_scope,
                    &layer,
                    &slab_rect,
                    is_subcell,
                    child_pin_index,
                );
                pass_pin(
                    drawing,
                    inputs,
                    module,
                    &slab_shape,
                    drawer_scope,
                    &port,
                    &instance,
                    &child_port,
                    &forwarded,
                )?;
            }
        }
    }
    if let Some(authored) = expanded.authored_interface.as_option() {
        let mut copied: HashSet<(String, String)> = HashSet::new();
        for authored_port in &authored.ports {
            for authored_site in &authored_port.sites {
                for leaf in &authored_site.leaves {
                    let Some(
                        expansion_rust_proto::ledare::stick::authored_access_leaf::Kind::ChildSite(
                            cs,
                        ),
                    ) = &leaf.kind
                    else {
                        continue;
                    };
                    if !copied.insert((authored_port.name.clone(), cs.contact.clone())) {
                        continue;
                    }
                    let found = placing
                        .contacts
                        .get(cs.contact.as_str())
                        .copied()
                        .ok_or_else(|| {
                            Refusal::raised_as(
                                "RowsError",
                                format!(
                                    "no row of this placement has contact {}",
                                    ledare_literals::quoted(&cs.contact)
                                ),
                            )
                        })?;
                    let instance = if !cs.instance.is_empty() {
                        cs.instance.clone()
                    } else if let Some(inst) = placing.instance(&cs.contact) {
                        inst.to_string()
                    } else {
                        found.device.clone()
                    };
                    let child_port = if !cs.child_port.is_empty() {
                        cs.child_port.clone()
                    } else if !found.terminal.is_empty() {
                        found.terminal.clone()
                    } else {
                        authored_port.name.clone()
                    };
                    let base_shape = pins_of
                        .get(cs.contact.as_str())
                        .map(|s| (*s).clone())
                        .or_else(|| found.shape.as_option().cloned())
                        .unwrap_or_default();
                    let layer = base_shape.layer.clone();
                    let is_subcell = subcells.scopes.contains_key(&instance)
                        || inputs
                            .subcells
                            .iter()
                            .any(|s| s.part.as_option().is_some_and(|p| p.name == instance));
                    let copied_pins = contact_copied_pins(
                        drawing,
                        inputs,
                        module,
                        &subcells.pins,
                        &instance,
                        &child_port,
                        &layer,
                        is_subcell,
                        found,
                        &base_shape,
                    );
                    for (slab_rect, pin_scope, pin_idx_opt) in copied_pins {
                        let drawer_scope = drawer(&subcells.scopes, &instance, &pin_scope);
                        let slab_shape = Shape {
                            layer: layer.clone(),
                            net: authored_port.name.clone(),
                            rect: buffa::MessageField::some(cell_rust_proto::ledare::Rect {
                                x0: slab_rect.x0,
                                y0: slab_rect.y0,
                                x1: slab_rect.x1,
                                y1: slab_rect.y1,
                                ..Default::default()
                            }),
                            ..Default::default()
                        };
                        let child_pin_index = pin_idx_opt.or_else(|| {
                            if is_subcell {
                                resolve_subcell_pin_index(
                                    drawing,
                                    &subcells.pins,
                                    &placing,
                                    &cs.contact,
                                    &instance,
                                    &child_port,
                                    &layer,
                                    &slab_rect,
                                )
                            } else {
                                None
                            }
                        });
                        let forwarded = forwarded_child_sites(
                            drawing,
                            inputs,
                            module,
                            &instance,
                            &child_port,
                            &pin_scope,
                            &layer,
                            &slab_rect,
                            is_subcell,
                            child_pin_index,
                        );
                        pass_pin(
                            drawing,
                            inputs,
                            module,
                            &slab_shape,
                            drawer_scope,
                            &authored_port.name,
                            &instance,
                            &child_port,
                            &forwarded,
                        )?;
                    }
                }
            }
        }
    }
    met(drawing, inputs, expanded, said, rows)?;
    for excluded in &expanded.fill_exclusions {
        exclude_fill(
            drawing,
            module,
            &excluded.members,
            &excluded.rows,
            &excluded.why,
        )?;
    }
    Ok(())
}

/// Expands a placed contact's exact canonical `site_region` slabs when present
/// and non-empty so nonrectangular checked sites never expose excluded notch
/// metal via their bounding box; falls back to `base_shape.rect` for legacy
/// rectangular pins.
fn contact_site_rects(
    found: &placed_rust_proto::ledare::rows::Contact,
    base_shape: &Shape,
) -> Vec<Rect> {
    if let Some(proto_reg) = found.site_region.as_option()
        && let Ok(reg) = physical_interface::Region::from_proto_normalized(proto_reg)
        && !reg.is_empty()
    {
        reg.rects().to_vec()
    } else {
        vec![cell_tree::rect(base_shape.rect.as_option())]
    }
}

/// Returns the individual `(parent_rect, child_pin_scope, subcell_pin_index)`
/// records to copy for `found`.
///
/// For both checked schematic child sites and checked private subcell sites,
/// preserves the callee's individual backing `Cell.pins` records (clipped to
/// the site's exact canonical `site_region` in the callee's local frame so
/// nonrectangular sites never leak excluded notch metal) and each pin's own
/// `scope`. Each clipped local rectangle is transformed individually by `tf`
/// rather than re-canonicalized in parent coordinates, so quarter-turns and
/// mirrors never re-subdivide backing pins or displace geometric representative
/// points, and overlapping backing pins retain their exact physical pin count,
/// GDS labels, provenance, and extraction observations across private cuts and
/// wrappers. Any portion of `site_region` not backed by a callee `Cell.pin`
/// falls back to local canonical slabs transformed individually with
/// `found.scope`.
#[allow(clippy::too_many_arguments)]
fn contact_copied_pins(
    drawing: &Drawing,
    inputs: &Inputs,
    module: &Module,
    subcell_pins: &HashMap<String, Vec<Pin>>,
    instance: &str,
    child_port: &str,
    layer: &str,
    is_subcell: bool,
    found: &placed_rust_proto::ledare::rows::Contact,
    base_shape: &Shape,
) -> Vec<(Rect, String, Option<u32>)> {
    let fallback = || {
        contact_site_rects(found, base_shape)
            .into_iter()
            .map(|r| (r, found.scope.clone(), None))
            .collect::<Vec<_>>()
    };
    if !found.checked_site {
        return fallback();
    }
    let Some(proto_reg) = found.site_region.as_option() else {
        return fallback();
    };
    let Ok(site_region) = physical_interface::Region::from_proto_normalized(proto_reg) else {
        return fallback();
    };
    if site_region.is_empty() {
        return fallback();
    }
    let Some(placement) = drawing.cell.placements.iter().find(|p| p.name == instance) else {
        return fallback();
    };
    let tf = Transform {
        x: placement.x,
        y: placement.y,
        rotation: placement.rotation,
        mirror: placement.mirror,
    };
    let Some(inv) = tf.checked_inverse() else {
        return fallback();
    };
    let Ok(local_site_region) = site_region.transform(&inv) else {
        return fallback();
    };
    let child_pins: Option<&[Pin]> = if is_subcell {
        subcell_pins.get(instance).map(Vec::as_slice)
    } else {
        match &module.body {
            Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) => netlist
                .instances
                .iter()
                .find(|i| i.name == instance)
                .map(|i| i.module.as_str()),
            _ => None,
        }
        .and_then(|module_name| {
            draw_rows::row_cells::resolve_child_instance_readonly(
                instance,
                module_name,
                inputs.tech.name(),
                inputs.bindings.as_ref(),
                &inputs.children,
            )
            .ok()
        })
        .and_then(|at| {
            if let Some(tree) = inputs.children.made(at) {
                Some(tree.geometry(0).pins.as_slice())
            } else if let Some(lib) = inputs.children.child(at).library() {
                lib.cells
                    .iter()
                    .rev()
                    .find(|c| c.name == lib.top)
                    .and_then(|c| match &c.body {
                        Some(cell::Body::Geometry(g)) => Some(g.pins.as_slice()),
                        _ => None,
                    })
            } else {
                None
            }
        })
    };
    let Some(child_pins) = child_pins else {
        return fallback();
    };

    let mut emitted: Vec<(Rect, String, Option<u32>)> = Vec::new();
    let mut covered = physical_interface::Region::empty();
    for (pin_idx, pin) in child_pins.iter().enumerate() {
        if pin.net != child_port || pin.layer != layer {
            continue;
        }
        let local_pin = cell_tree::rect(pin.rect.as_option());
        let clipped_local = local_site_region.intersect_rect(&local_pin);
        if clipped_local.is_empty() {
            continue;
        }
        covered = covered.union(&clipped_local);
        let subcell_pin_idx = if is_subcell {
            u32::try_from(pin_idx).ok()
        } else {
            None
        };
        for local_r in clipped_local.rects() {
            if let Some(parent_r) = tf.checked_rect(&local_r) {
                emitted.push((parent_r, pin.scope.clone(), subcell_pin_idx));
            }
        }
    }
    if !covered.contains_region(&local_site_region) {
        let rem_rects = subtract_region(&local_site_region, &covered);
        if let Ok(rem_local) = physical_interface::Region::from_rects(rem_rects) {
            for local_r in rem_local.rects() {
                if let Some(parent_r) = tf.checked_rect(&local_r) {
                    emitted.push((parent_r, found.scope.clone(), None));
                }
            }
        }
    }
    if emitted.is_empty() {
        fallback()
    } else {
        emitted
    }
}

/// Exact set difference `a \ b` of two canonical orthogonal regions, returned
/// as axis-aligned rectangles.
fn subtract_region(a: &physical_interface::Region, b: &physical_interface::Region) -> Vec<Rect> {
    if a.is_empty() {
        return Vec::new();
    }
    if b.is_empty() {
        return a.rects();
    }
    let mut xs: Vec<i64> = Vec::with_capacity(2 * (a.slabs().len() + b.slabs().len()));
    for slab in a.slabs().iter().chain(b.slabs()) {
        xs.push(slab.x0);
        xs.push(slab.x1);
    }
    xs.sort_unstable();
    xs.dedup();
    let mut out = Vec::new();
    for pair in xs.windows(2) {
        let (x0, x1) = (pair[0], pair[1]);
        if x0 >= x1 {
            continue;
        }
        let Some(sa) = a.slabs().iter().find(|s| s.x0 <= x0 && s.x1 >= x1) else {
            continue;
        };
        let sb = b.slabs().iter().find(|s| s.x0 <= x0 && s.x1 >= x1);
        for ya in &sa.y_intervals {
            let mut cur = ya.y0;
            if let Some(sb) = sb {
                for yb in &sb.y_intervals {
                    if yb.y1 <= cur {
                        continue;
                    }
                    if yb.y0 >= ya.y1 {
                        break;
                    }
                    if yb.y0 > cur {
                        out.push(Rect::new(x0, cur, x1, yb.y0));
                    }
                    cur = cur.max(yb.y1);
                    if cur >= ya.y1 {
                        break;
                    }
                }
            }
            if cur < ya.y1 {
                out.push(Rect::new(x0, cur, x1, ya.y1));
            }
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn resolve_subcell_pin_index(
    drawing: &Drawing,
    subcell_pins: &HashMap<String, Vec<Pin>>,
    placing: &Placing<'_>,
    contact_name: &str,
    instance: &str,
    child_port: &str,
    layer: &str,
    pin_rect: &Rect,
) -> Option<u32> {
    let pins = subcell_pins.get(instance)?;
    let (_, rest) = placing.instance_and_rest(contact_name)?;
    let place: usize = if rest == child_port {
        0
    } else {
        rest.strip_prefix(child_port)?
            .strip_prefix('.')?
            .parse::<usize>()
            .ok()?
    };
    let (pin_idx, pin) = pins
        .iter()
        .enumerate()
        .filter(|(_, p)| p.net == child_port)
        .nth(place)?;
    if pin.layer != layer {
        return None;
    }
    if let Some(placement) = drawing.cell.placements.iter().find(|p| p.name == instance) {
        let tf = Transform {
            x: placement.x,
            y: placement.y,
            rotation: placement.rotation,
            mirror: placement.mirror,
        };
        let local_rect = cell_tree::rect(pin.rect.as_option());
        if tf.checked_rect(&local_rect) != Some(*pin_rect) {
            return None;
        }
    }
    u32::try_from(pin_idx).ok()
}

/// Resolves all child site attributions and transformed extraction points for a
/// forwarded child or subcell pin.
///
/// When `is_subcell` is true, returns a placeholder `ForwardedSite` covering
/// `pin_rect` with its originating `child_pin_index` and no premature
/// extraction-point override; subcell provenance merging expands it against
/// only the originating pin's resolved `SiteBacking`s without coupling ancestor
/// `draw` actions to subcell `DrawingBindings`.
///
/// When `instance` is a checked schematic child with sites on
/// `(child_port, layer)` whose exact intersection with `pin_rect` in
/// child-local coordinates is non-empty, every matching site is emitted with
/// its exact clipped canonical `Region` (preserving L/U and other
/// nonrectangular shapes), bounding box, and transformed interior extraction
/// point, sorted deterministically by `(child_site_key, rect)` independent of
/// declaration order.
#[allow(clippy::too_many_arguments)]
fn forwarded_child_sites(
    drawing: &Drawing,
    inputs: &Inputs,
    module: &Module,
    instance: &str,
    child_port: &str,
    child_pin_scope: &str,
    layer: &str,
    pin_rect: &Rect,
    is_subcell: bool,
    child_pin_index: Option<u32>,
) -> ForwardedPin {
    let fallback_unnamed = |pts: Vec<physical_interface_rust_proto::ledare::SitePoint>,
                            subcell_pin: Option<u32>| {
        ForwardedPin {
            sites: vec![ForwardedSite {
                child_site_key: String::new(),
                rect: *pin_rect,
                region: physical_interface::Region::from_rects([*pin_rect]).ok(),
                representative_points: pts,
                child_pin_index: subcell_pin,
            }],
            unattributed_representative_points: Vec::new(),
        }
    };
    if is_subcell {
        return fallback_unnamed(Vec::new(), child_pin_index);
    }
    let Some(placement) = drawing.cell.placements.iter().find(|p| p.name == instance) else {
        return fallback_unnamed(Vec::new(), None);
    };
    let tf = Transform {
        x: placement.x,
        y: placement.y,
        rotation: placement.rotation,
        mirror: placement.mirror,
    };
    let Some(inv) = tf.checked_inverse() else {
        return fallback_unnamed(Vec::new(), None);
    };
    let Some(local_rect) = inv.checked_rect(pin_rect) else {
        return fallback_unnamed(Vec::new(), None);
    };

    let resolved_child = match &module.body {
        Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) => netlist
            .instances
            .iter()
            .find(|i| i.name == instance)
            .map(|i| i.module.as_str()),
        _ => None,
    }
    .and_then(|module_name| {
        draw_rows::row_cells::resolve_child_instance_readonly(
            instance,
            module_name,
            inputs.tech.name(),
            inputs.bindings.as_ref(),
            &inputs.children,
        )
        .ok()
    });

    // Resolve the placement transform from the originating descendant cell
    // inside `child`'s `cells.binpb` (`child_pin_scope`) into `child`'s top
    // cell so extraction-point selection stays invariant across arbitrary
    // chains of checked and unchecked wrappers without reading any child's
    // private `DrawingBindings`.
    let identity = Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };
    let origin_to_child = resolved_child
        .map(|at| {
            if let Some(tree) = inputs.children.made(at) {
                originating_cell_transform(tree, child_pin_scope)
            } else if let Some(lib) = inputs.children.child(at).library() {
                originating_cell_transform_in_library(lib, child_pin_scope)
            } else {
                identity
            }
        })
        .unwrap_or(identity);

    if let Some(at) = resolved_child
        && let Some(iface) = inputs.children.child(at).interface()
    {
        let mut matched: Vec<ForwardedSite> = Vec::new();
        if let Some(port_iface) = iface.ports.iter().find(|p| p.name == child_port) {
            for site in &port_iface.sites {
                if site.layer != layer {
                    continue;
                }
                let Some(site_proto) = site.region.as_option() else {
                    continue;
                };
                let Ok(site_region) = physical_interface::Region::from_proto_normalized(site_proto)
                else {
                    continue;
                };
                let local_clipped_region = site_region.intersect_rect(&local_rect);
                if local_clipped_region.is_empty() {
                    continue;
                }
                let Ok(parent_region) = local_clipped_region.transform(&tf) else {
                    continue;
                };
                let Some(parent_bounds) = parent_region.bounds() else {
                    continue;
                };
                let representative_points = originating_site_point(
                    &origin_to_child,
                    layer,
                    &local_clipped_region,
                    &local_rect,
                )
                .and_then(|local_pt| transform_site_point(&tf, &local_pt))
                .into_iter()
                .collect();
                matched.push(ForwardedSite {
                    child_site_key: site.key.clone(),
                    rect: parent_bounds,
                    region: Some(parent_region),
                    representative_points,
                    child_pin_index: None,
                });
            }
        }
        if !matched.is_empty() {
            matched.sort_by(|a, b| {
                a.child_site_key.cmp(&b.child_site_key).then_with(|| {
                    (a.rect.x0, a.rect.y0, a.rect.x1, a.rect.y1)
                        .cmp(&(b.rect.x0, b.rect.y0, b.rect.x1, b.rect.y1))
                })
            });
            return ForwardedPin {
                sites: matched,
                unattributed_representative_points: Vec::new(),
            };
        }
        if iface.identity.as_option().is_some_and(|id| !id.unchecked) {
            // A checked child's public access sites are exclusively those
            // declared on its `PhysicalInterface`. A copied physical pin
            // outside every declared site keeps its physical shape provenance
            // (`RunContribution` and `LayerOwnership`) and transformed
            // geometric representative point without fabricating an unnamed
            // `ForwardedCopy`.
            let local_pt = physical_interface::Region::from_rects([local_rect])
                .ok()
                .and_then(|reg| originating_site_point(&origin_to_child, layer, &reg, &local_rect))
                .unwrap_or_else(|| midpoint_site_point(layer, &local_rect));
            let transformed_pts = transform_site_point(&tf, &local_pt).into_iter().collect();
            return ForwardedPin {
                sites: Vec::new(),
                unattributed_representative_points: transformed_pts,
            };
        }
    }

    // Unchecked direct child: select the geometric representative point in the
    // originating descendant cell's frame and transform into parent coordinates
    // so 1 nm parity is preserved across arbitrary chains of rotations and
    // mirrors.
    let local_pt = physical_interface::Region::from_rects([local_rect])
        .ok()
        .and_then(|reg| originating_site_point(&origin_to_child, layer, &reg, &local_rect))
        .unwrap_or_else(|| midpoint_site_point(layer, &local_rect));
    let transformed_pts = transform_site_point(&tf, &local_pt).into_iter().collect();
    fallback_unnamed(transformed_pts, None)
}

/// The pin `pin` of the cell placed as `instance`, drawn by the drawing at
/// `scope` in it, passed as port `port`'s own (`Layout.pass_pin`): a copy
/// of its metal on the port's net, Ledare's, of the drawing that drew the
/// pin, and the port's pin on it, as `_add_generated` and `_pin` refuse
/// them.
#[allow(clippy::too_many_arguments)]
fn pass_pin(
    drawing: &mut Drawing,
    inputs: &Inputs,
    module: &Module,
    pin: &Shape,
    drawer: String,
    port: &str,
    instance: &str,
    child_port: &str,
    forwarded: &ForwardedPin,
) -> Result<(), Failure> {
    let r = pin.rect.as_option().cloned().unwrap_or_default();
    let pin_rect = Rect::new(r.x0, r.y0, r.x1, r.y1);
    let checked = spacing::Shape {
        layer: &pin.layer,
        rect: pin_rect,
        net: port,
    };
    if let Some(problem) =
        statements::generated_problem(&inputs.tech, module, &module.name, &checked)
    {
        return Err(Failure::Refused(problem));
    }
    let shape_index = u32::try_from(drawing.cell.shapes.len())
        .map_err(|_| Failure::Unread("shapes past u32".to_string()))?;
    drawing.cell.shapes.push(Shape {
        layer: pin.layer.clone(),
        net: port.to_string(),
        rect: pin.rect.clone(),
        source: Source::GENERATED.into(),
        scope: drawer.clone(),
        ..Default::default()
    });
    let ports: Vec<&str> = match &inputs.part {
        Some(part) => part.ports.iter().map(String::as_str).collect(),
        None => module.ports.iter().map(|p| p.name.as_str()).collect(),
    };
    if !ports.contains(&port) {
        return Err(Failure::Refused(format!(
            "{} has no port {}",
            module.name,
            ledare_literals::quoted(port)
        )));
    }
    let pin_layer = inputs
        .tech
        .pdk()
        .layout
        .as_option()
        .and_then(|l| l.layers.iter().find(|layer| layer.name == pin.layer))
        .is_some_and(|layer| layer.pin.is_set());
    if !pin_layer {
        return Err(Failure::Refused(format!(
            "{} has no pin layer for {}",
            inputs.tech.pdk().name,
            ledare_literals::quoted(&pin.layer)
        )));
    }
    let pin_index = u32::try_from(drawing.cell.pins.len())
        .map_err(|_| Failure::Unread("pins past u32".to_string()))?;
    drawing.cell.pins.push(Pin {
        net: port.to_string(),
        layer: pin.layer.clone(),
        rect: pin.rect.clone(),
        scope: drawer.clone(),
        ..Default::default()
    });
    drawing.provenance.record_forwarded_pin(
        shape_index,
        pin_index,
        &drawer,
        instance,
        child_port,
        port,
        &pin.layer,
        &pin_rect,
        &forwarded.sites,
        &forwarded.unattributed_representative_points,
    );
    Ok(())
}

struct SubcellInfo {
    scopes: HashMap<String, Vec<String>>,
    pins: HashMap<String, Vec<Pin>>,
}

/// The instances and cell-0 pins that each subcell's own cell holds, keyed by
/// the subcell's instance name (its part's name), read once from the rows'
/// subcells for `drawer` and subcell pin-index resolution.
fn subcell_info(drawing: &Drawing) -> Result<SubcellInfo, Failure> {
    let mut scopes = HashMap::new();
    let mut pins = HashMap::new();
    for held in &drawing.rows.subcells {
        let subcell = held
            .decoded()
            .map_err(|error| Failure::Unread(format!("the subcells: {error}")))?;
        let Some(part) = subcell.part.as_option() else {
            continue;
        };
        let geom = subcell
            .cells
            .as_option()
            .and_then(|lib| lib.cells.iter().rev().find(|c| c.name == lib.top))
            .and_then(|c| match &c.body {
                Some(cell::Body::Geometry(g)) => Some(g),
                _ => None,
            });
        let places: Vec<String> = geom
            .map(|g| g.placements.iter().map(|i| i.name.clone()).collect())
            .unwrap_or_default();
        let cell_pins: Vec<Pin> = geom.map(|g| g.pins.clone()).unwrap_or_default();
        // The first subcell of a name, as a search of them found it.
        scopes.entry(part.name.clone()).or_insert(places);
        pins.entry(part.name.clone()).or_insert(cell_pins);
    }
    Ok(SubcellInfo { scopes, pins })
}

/// The path in the cell of the drawing at path `scope` in the cell placed
/// as `instance` (`Layout._drawer`): within the instance's path, but for a
/// block that the instance places where the instance is a subcell, which
/// stands at its own path once the subcell is flattened; `scopes` the
/// instances that each subcell places (`subcell_scopes`).
fn drawer(scopes: &HashMap<String, Vec<String>>, instance: &str, scope: &str) -> String {
    let first = scope.split('/').next().unwrap_or_default();
    if scopes
        .get(instance)
        .is_some_and(|places| places.iter().any(|name| name == first))
    {
        return scope.to_string();
    }
    if scope.is_empty() {
        instance.to_string()
    } else {
        format!("{instance}/{scope}")
    }
}

/// Each `meet` of the expansion checked on the drawn cell, where its rows
/// stand (as the Python drawing's `met` did): its two sets' pins on the meet's net, each
/// touching a pin of the other on its layer, and the drawn metal of the
/// meet's net on that layer, merged, crossing the seam over stretches each
/// at least the layer's least width (`necks`); refused at the meet's place
/// in its words.
fn met(
    drawing: &Drawing,
    inputs: &Inputs,
    expanded: &Expanded,
    said: &Said<'_>,
    rows: &Rows,
) -> Result<(), Failure> {
    if expanded.meets.is_empty() {
        return Ok(());
    }
    let text = std::fs::read(std::path::Path::new(said.path))
        .map_err(|error| os_unread(said.path, said.path, &error))?;
    let flat = flat_shapes(drawing, said.block)?;
    let pins_of = pins(rows);
    let contacts_by_name: HashMap<&str, (usize, &Contact)> = rows
        .rows
        .iter()
        .enumerate()
        .flat_map(|(row_idx, row)| {
            row.contacts
                .iter()
                .map(move |c| (c.name.as_str(), (row_idx, c)))
        })
        .collect();
    for meet in &expanded.meets {
        let pin_of = |name: &String| -> Result<(String, Shape), Failure> {
            pins_of
                .get(name.as_str())
                .map(|s| (name.clone(), (*s).clone()))
                .ok_or_else(|| raised(said.block, "KeyError", ledare_literals::quoted(name)))
        };
        let a: Vec<(String, Shape)> = meet.a.iter().map(pin_of).collect::<Result<_, _>>()?;
        let b: Vec<(String, Shape)> = meet.b.iter().map(pin_of).collect::<Result<_, _>>()?;
        let rect = |s: &Shape| cell_tree::rect(s.rect.as_option());
        let mut wrong: Vec<String> = a
            .iter()
            .chain(&b)
            .filter(|(_, pin)| pin.net != meet.net)
            .map(|(name, pin)| format!("{name} is on {}", ledare_literals::quoted(&pin.net)))
            .collect();
        for (these, those) in [(&a, &b), (&b, &a)] {
            for (name, pin) in these.iter() {
                if !those
                    .iter()
                    .any(|(_, p)| p.layer == pin.layer && rect(p).touches(&rect(pin)))
                {
                    wrong.push(format!("{name} touches no pin of the other set"));
                }
            }
        }
        let place = || -> Result<String, Failure> {
            failure_words::located_at(said.name, &text, meet.start as usize)
                .map_err(|error| raised(said.path.as_bytes(), error.class, error.words))
        };
        if !wrong.is_empty() {
            return Err(Failure::Refused(format!(
                "{}: {}: {}: its pins don't meet on {} in the drawn cell: {}",
                said.block,
                place()?,
                meet.name,
                ledare_literals::quoted(&meet.net),
                wrong.join("; ")
            )));
        }
        // Independent offered-end seam check for checked sites: extra metal on
        // the net cannot rescue a short or missing offered-end overlap.
        let contact_info = |name: &str| contacts_by_name.get(name).copied();
        let has_checked = meet
            .a
            .iter()
            .chain(&meet.b)
            .any(|name| contact_info(name).is_some_and(|(_, c)| c.checked_site));
        if has_checked {
            let row_idx_a = meet.a.first().and_then(|n| contact_info(n).map(|(r, _)| r));
            let row_idx_b = meet.b.first().and_then(|n| contact_info(n).map(|(r, _)| r));
            let a_is_upper = match (row_idx_a, row_idx_b) {
                (Some(ra), Some(rb)) if ra != rb => ra < rb,
                _ => {
                    let ya = a.first().map_or(0, |(_, s)| rect(s).y0);
                    let yb = b.first().map_or(0, |(_, s)| rect(s).y0);
                    ya >= yb
                }
            };
            let (upper_set, lower_set) = if a_is_upper { (&a, &b) } else { (&b, &a) };
            let mut end_problems: Vec<String> = Vec::new();
            let occ_label = |name: &str, c: Option<&Contact>| -> String {
                match c {
                    Some(c) if !c.device.is_empty() && !c.terminal.is_empty() => {
                        if c.site_key.is_empty() {
                            format!("{}.{}", c.device, c.terminal)
                        } else {
                            format!("{}.{} (site {:?})", c.device, c.terminal, c.site_key)
                        }
                    }
                    _ => name.to_string(),
                }
            };
            let resolve_side = |set: &[(String, Shape)],
                                facing: port::Edge,
                                side_word: &str,
                                problems: &mut Vec<String>|
             -> Vec<(String, String, Rect)> {
                let mut resolved = Vec::with_capacity(set.len());
                for (name, shape) in set {
                    let c = contact_info(name).map(|(_, c)| c);
                    let label = occ_label(name, c);
                    if let Some(c) = c
                        && c.checked_site
                    {
                        let has_offer = c
                            .site_mating_ends
                            .iter()
                            .any(|e| e.side.as_known() == Some(facing));
                        if !has_offer {
                            problems.push(format!(
                                "{label} ({side_word}, layer {:?}) has no offered mating end on \
                                 side {side_word:?}",
                                shape.layer
                            ));
                            continue;
                        }
                        let end_rect = c
                            .site_designated_rect
                            .as_option()
                            .map(|r| cell_tree::rect(Some(r)))
                            .unwrap_or_else(|| rect(shape));
                        resolved.push((label, shape.layer.clone(), end_rect));
                    } else {
                        resolved.push((label, shape.layer.clone(), rect(shape)));
                    }
                }
                resolved.sort_by_key(|(label, layer, r)| {
                    (
                        i128::from(r.x0) + i128::from(r.x1),
                        layer.clone(),
                        label.clone(),
                    )
                });
                resolved
            };
            let upper_ends =
                resolve_side(upper_set, port::Edge::BOTTOM, "bottom", &mut end_problems);
            let lower_ends = resolve_side(lower_set, port::Edge::TOP, "top", &mut end_problems);
            if end_problems.is_empty() && upper_ends.len() != lower_ends.len() {
                end_problems.push(format!(
                    "mismatched offered-end counts: {} on upper (bottom) vs {} on lower (top)",
                    upper_ends.len(),
                    lower_ends.len()
                ));
            } else if end_problems.is_empty() {
                for ((up_occ, up_layer, up_rect), (lo_occ, lo_layer, lo_rect)) in
                    upper_ends.iter().zip(&lower_ends)
                {
                    let min_width = inputs
                        .tech
                        .layer(up_layer)
                        .map(|l| l.min_width_nm)
                        .unwrap_or_default();
                    if up_layer != lo_layer {
                        end_problems.push(format!(
                            "{up_occ} (bottom, layer {up_layer:?}, x=[{}, {}] at y={} nm) and \
                             {lo_occ} (top, layer {lo_layer:?}, x=[{}, {}] at y={} nm) are on \
                             different layers (measured width: 0 nm)",
                            up_rect.x0, up_rect.x1, up_rect.y0, lo_rect.x0, lo_rect.x1, lo_rect.y1,
                        ));
                        continue;
                    }
                    if up_rect.y0 != lo_rect.y1 {
                        let gap = i128::from(up_rect.y0) - i128::from(lo_rect.y1);
                        end_problems.push(format!(
                            "{up_occ} (bottom, layer {up_layer:?}, x=[{}, {}] at y={} nm) and \
                             {lo_occ} (top, layer {lo_layer:?}, x=[{}, {}] at y={} nm) have \
                             vertical seam offset {gap} nm (measured shared width: 0 nm, requires \
                             at least {min_width} nm)",
                            up_rect.x0, up_rect.x1, up_rect.y0, lo_rect.x0, lo_rect.x1, lo_rect.y1,
                        ));
                        continue;
                    }
                    let overlap = (i128::from(up_rect.x1.min(lo_rect.x1))
                        - i128::from(up_rect.x0.max(lo_rect.x0)))
                    .max(0);
                    if overlap < i128::from(min_width) {
                        end_problems.push(format!(
                            "{up_occ} (bottom, layer {up_layer:?}, x=[{}, {}] at y={} nm) and \
                             {lo_occ} (top, layer {lo_layer:?}, x=[{}, {}] at y={} nm) share only \
                             {overlap} nm on the finished seam, under {up_layer}'s minimum width \
                             of {min_width} nm (extra net metal cannot substitute for offered-end \
                             overlap)",
                            up_rect.x0, up_rect.x1, up_rect.y0, lo_rect.x0, lo_rect.x1, lo_rect.y1,
                        ));
                    }
                }
            }
            if !end_problems.is_empty() {
                return Err(Failure::Refused(format!(
                    "{}: {}: {}: offered mating ends fail on the finished seam: {}",
                    said.block,
                    place()?,
                    meet.name,
                    end_problems.join("; ")
                )));
            }
        }
        let mut narrow: Vec<String> = Vec::new();
        for (name, pin) in &a {
            for (other, there) in &b {
                let (p, t) = (rect(pin), rect(there));
                if there.layer != pin.layer || !p.touches(&t) {
                    continue;
                }
                let seam = if p.y0 == t.y1 {
                    p.y0
                } else if p.y1 == t.y0 {
                    p.y1
                } else {
                    continue;
                };
                let on: Vec<Rect> = flat
                    .iter()
                    .filter(|(layer, _, net)| *layer == pin.layer && *net == meet.net)
                    .map(|(_, r, _)| *r)
                    .collect();
                let width = inputs
                    .tech
                    .layer(&pin.layer)
                    .map(|l| l.min_width_nm)
                    .unwrap_or_default();
                let reach = (p.x0.min(t.x0), p.x1.max(t.x1));
                for (x0, x1) in necks(&on, seam, width) {
                    if x0 < reach.1 && reach.0 < x1 {
                        narrow.push(format!(
                            "{name} and {other} meet on {} only from x = {x0} to {x1} nm at y = \
                             {seam} nm, {} nm, under its least width of {width} nm",
                            pin.layer,
                            span(x0, x1)
                        ));
                    }
                }
            }
        }
        if !narrow.is_empty() {
            narrow.sort();
            narrow.dedup();
            return Err(Failure::Refused(format!(
                "{}: {}: {}: its pins' metal joins in a neck in the drawn cell: {}",
                said.block,
                place()?,
                meet.name,
                narrow.join("; ")
            )));
        }
    }
    Ok(())
}

/// Where the merged metal of `rects` crosses the line y = `seam` over a
/// stretch shorter than `width`, each stretch from x to x (as the Python
/// drawing's `necks` did): the stretches that the merged metal below the seam and the
/// merged metal above it share, each two sorted stretches of one side apart
/// from each other, so that a walk of both in turn meets each that they
/// share, in their order; each stretch's length in 128 bits, as Python's
/// ints hold the difference of two edges at the ends of 64 bits.
pub fn necks(rects: &[Rect], seam: i64, width: i64) -> Vec<(i64, i64)> {
    fn merged(mut spans: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
        spans.sort_unstable();
        let mut found: Vec<(i64, i64)> = Vec::new();
        for (x0, x1) in spans {
            match found.last_mut() {
                Some(last) if x0 <= last.1 => last.1 = last.1.max(x1),
                _ => found.push((x0, x1)),
            }
        }
        found
    }
    let below = merged(
        rects
            .iter()
            .filter(|r| r.y0 < seam && seam <= r.y1)
            .map(|r| (r.x0, r.x1))
            .collect(),
    );
    let above = merged(
        rects
            .iter()
            .filter(|r| r.y0 <= seam && seam < r.y1)
            .map(|r| (r.x0, r.x1))
            .collect(),
    );
    let mut shared: Vec<(i64, i64)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while let (Some(&(a0, a1)), Some(&(b0, b1))) = (below.get(i), above.get(j)) {
        let (x0, x1) = (a0.max(b0), a1.min(b1));
        if x0 < x1 {
            shared.push((x0, x1));
        }
        if a1 < b1 {
            i += 1;
        } else {
            j += 1;
        }
    }
    merged(shared)
        .into_iter()
        .filter(|&(x0, x1)| span(x0, x1) < i128::from(width))
        .collect()
}

/// The length from `x0` to `x1`, in 128 bits, as Python's ints hold it.
pub fn span(x0: i64, x1: i64) -> i128 {
    i128::from(x1) - i128::from(x0)
}

/// `exclude_fill(members_and_rows, why=why)` as fill_exclusion.py's `__str__`
/// wrote it.
fn exclusion_words(members: &[String], rows: &[String], why: &str) -> String {
    let names: Vec<String> = members
        .iter()
        .chain(rows)
        .map(|m| format!("\"{m}\""))
        .collect();
    format!(
        "exclude_fill({}, why={})",
        names.join(", "),
        ledare_literals::quoted(why)
    )
}

/// The passive rows (rows of resistors, of a capacitor or of capacitor units)
/// declared in `drawing`, by name.
fn passive_row_names(drawing: &Drawing) -> Vec<String> {
    use placement_rust_proto::ledare::rows::{declared_row::Row as R, value::Value as V};
    let Some(Object::Rows(declarations)) = drawing.rows.native.as_ref().map(|n| &n.rows) else {
        return Vec::new();
    };
    declarations
        .frames
        .iter()
        .flat_map(|f| &f.rows)
        .filter_map(|row| {
            let value = match &row.row {
                Some(R::Resistors(r)) => r.name.as_option(),
                Some(R::Capacitors(c)) => c.name.as_option(),
                Some(R::CapacitorUnits(u)) => u.name.as_option(),
                _ => None,
            }?;
            match &value.value {
                Some(V::Str(s)) => Some(s.clone()),
                _ => None,
            }
        })
        .collect()
}

/// The area of `members` and passive `rows` stated fill-sensitive for `why`,
/// as `Layout.exclude_fill` states it, refused in its words: no member or row,
/// a name that is blank or named twice, no reason, a member that is no
/// resistor, capacitor or block of the schematic's, a row that is no passive
/// row of the drawing's, or a member or row of another statement.
fn exclude_fill(
    drawing: &mut Drawing,
    module: &Module,
    members: &[String],
    rows: &[String],
    why: &str,
) -> Result<(), Failure> {
    let name = &module.name;
    let words = exclusion_words(members, rows, why);
    if (members.is_empty() && rows.is_empty())
        || members
            .iter()
            .chain(rows)
            .any(|m| m.is_empty() || m.chars().all(python_format::is_space))
    {
        return Err(Failure::Refused(format!(
            "{name}: {words}: name the devices or blocks whose area keeps the fill out"
        )));
    }
    let mut twice: Vec<&String> = members
        .iter()
        .filter(|m| members.iter().filter(|n| n == m).count() > 1)
        .chain(
            rows.iter()
                .filter(|r| rows.iter().filter(|n| n == r).count() > 1),
        )
        .collect();
    twice.sort();
    twice.dedup();
    if !twice.is_empty() {
        let names: Vec<&str> = twice.iter().map(|s| s.as_str()).collect();
        return Err(Failure::Refused(format!(
            "{name}: {words}: names {} twice",
            names.join(" and ")
        )));
    }
    if why.trim_matches(python_format::is_space).is_empty() {
        return Err(Failure::Refused(format!(
            "{name}: {words}: say why the area keeps the fill out (why=...), as fill is kept \
             out only where it is needed"
        )));
    }
    let (devices, instances) = match &module.body {
        Some(module::Body::Netlist(n)) => (n.devices.as_slice(), n.instances.as_slice()),
        _ => (&[][..], &[][..]),
    };
    let mut blocks: Vec<String> = instances.iter().map(|i| i.name.clone()).collect();
    for subcell in &drawing.rows.subcells {
        if let Ok(subcell) = subcell.decoded()
            && let Some(part) = subcell.part.as_option()
        {
            blocks.push(part.name.clone());
        }
    }
    for member in members {
        let sensitive = devices
            .iter()
            .rev()
            .find(|d| d.name == *member)
            .is_some_and(|d| {
                use circuit_rust_proto::ledare::device::Kind;
                match &d.kind {
                    Some(Kind::PdkResistor(_) | Kind::PdkCapacitor(_)) => true,
                    Some(
                        Kind::Mosfet(_)
                        | Kind::PdkDiode(_)
                        | Kind::IdealResistor(_)
                        | Kind::IdealCapacitor(_)
                        | Kind::IdealInductor(_)
                        | Kind::VoltageSource(_)
                        | Kind::CurrentSource(_)
                        | Kind::Vcvs(_)
                        | Kind::Vccs(_)
                        | Kind::Switch(_),
                    )
                    | None => false,
                }
            });
        if !blocks.contains(member) && !sensitive {
            return Err(Failure::Refused(format!(
                "{name}: {words}: {member} is not a resistor, capacitor or block of {name}"
            )));
        }
        if let Some(other) = drawing
            .fill_exclusions
            .iter()
            .find(|e| e.members.contains(member))
        {
            return Err(Failure::Refused(format!(
                "{name}: {words}: {member} is in {}'s area already",
                exclusion_words(&other.members, &other.rows, &other.why)
            )));
        }
    }
    if !rows.is_empty() {
        let known_rows = passive_row_names(drawing);
        for row in rows {
            if !known_rows.contains(row) {
                return Err(Failure::Refused(format!(
                    "{name}: {words}: {row} is not a passive row of {name}"
                )));
            }
            if let Some(other) = drawing
                .fill_exclusions
                .iter()
                .find(|e| e.rows.contains(row))
            {
                return Err(Failure::Refused(format!(
                    "{name}: {words}: {row} is in {}'s area already",
                    exclusion_words(&other.members, &other.rows, &other.why)
                )));
            }
        }
    }
    drawing.fill_exclusions.push(draw_rows::FillExclusion {
        members: members.to_vec(),
        rows: rows.to_vec(),
        why: why.to_string(),
    });
    Ok(())
}

#[cfg(test)]
#[path = "applied_tests.rs"]
mod tests;
