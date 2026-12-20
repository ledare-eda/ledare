// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows placed by the drawing program (proposals/done/layout_in_rust.md,
//! step 6b), on step 5's state (`draw_state`), as stick_layout.py's `draw`
//! step placed them in its `Layout`: of a diagram, the Python drawing's `place`, of a
//! script, `script_layout.placed`, each through `Layout.place_declarations`
//! and `_draw_native`, then checked against the rows that the build placed
//! (`_same_rows`, `drawn_on`).
//!
//! The rows are placed by the rows' crate, called directly
//! (`rows_placing`), as the rows step places them, each refusal in the
//! drawing step's words. The state holds what the Python's `Layout` held:
//! the statements stated, in their order, each once, with its key; the
//! fingers drawn of each device; the rows as placed, the placement's result
//! message as its bytes, with what placing them again needs; and the cell
//! as drawn, the cells file's `Geometry` (decisions/layout_library.md, "The
//! drawing program draws into the cells file's message, ..."), its shapes
//! the rows' shapes, each `GENERATED`, as `_draw_native` added them.
//!
//!
//! A row of cells places the children's cells and the subcells as
//! instances of the cell (row_cells.rs), each as the cell that its block's
//! own layout drew, or its subcell's drawing, found as `_row_children`
//! found it, and held as placed (`_RowCell`), as `_draw_native` held it.

use buffa::Message;
use cell_rust_proto::ledare::{Geometry, Placement as PlacementMessage, Shape, shape};
use draw_inputs::{Failure, Inputs, Raised, Source, read_bytes, unread};
use draw_state::{Held, Key, Named, Native, Own, Record, Rows, StatementKey, Statements};
use graph_rust_proto::ledare::routing::{Graph, node};
use placed_rust_proto::ledare::rows::contact;
use placement_rust_proto::ledare::rows::Untaken;
use placement_rust_proto::ledare::rows::{Count, Declarations, PlaceRequest, Placed};
use rows_placing::{Failed, Form, Placement, place_untaken, read, unplaced};
use statements::{Stated, Value};
use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;

#[path = "provenance.rs"]
pub mod provenance;

#[path = "row_cells.rs"]
pub mod row_cells;

#[path = "strip_edges.rs"]
pub mod strip_edges;

use row_cells::{RowCell, Unplaced};

/// An object of the program's, which step 5's state holds where Python's
/// `Layout` held a Python object (`draw_state`'s `O`): a statement stated,
/// as the statements' crate holds it; the rows as placed, by the
/// declarations that they were placed of, which placing them again places
/// at the gaps that a lowering found (`_Again.place`); or a message that
/// the state holds as its bytes (`Held`), which the program reads decoded;
/// an instance that a row of cells placed, by its place among the cell's
/// placements, which placing the rows again moves, or, once `finish` has
/// flattened the subcell that it places, which the cell no longer places,
/// its placement as it stood, as the Python's instance kept it; a cell as
/// placed; or a record of what a lowering drew, a wire, a meeting or a
/// named cut, as its message's bytes.
#[derive(Clone, Debug)]
pub enum Object {
    Stated(Stated),
    Rows(Box<Declarations>),
    Message,
    Instance(usize),
    Flattened(Box<PlacementMessage>),
    RowCell(Box<RowCell>),
    Lowered(Vec<u8>),
}

/// An area stated fill-sensitive (`Layout.exclude_fill`, placed.proto's
/// `FillExclusion`): its placed block (or legacy passive device) members,
/// its passive rows by name, and its reason.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FillExclusion {
    pub members: Vec<String>,
    pub rows: Vec<String>,
    pub why: String,
}

/// The drawing as the program holds it: step 5's state, the statements
/// stated, the orders that its lowerings found stated, what the layout
/// states of itself and the rows as placed, each of the program's objects;
/// the cell's geometry, as the cells file's message holds it, which the
/// crates that read the cell are given at their call, as sign-off's checks
/// are given the cell tree's; each lowering's open choices' values, its
/// `Choices` message's bytes (`Layout.lowered_choices`); and the areas
/// stated fill-sensitive, each its members, passive rows and reason
/// (`Layout.exclude_fill`); and, where it keeps them, each request that
/// placed the rows again, in the order sent (`again`).
#[derive(Debug, Default)]
pub struct Drawing {
    pub statements: Statements<Object>,
    pub orders: Statements<Object>,
    pub own: Own<Object>,
    pub rows: Rows<Object>,
    pub cell: Geometry,
    pub choices: Vec<Vec<u8>>,
    pub fill_exclusions: Vec<FillExclusion>,
    /// Each request that placed the rows again, in the order sent, where
    /// the drawing keeps them: None, as made, keeps none and builds no copy
    /// of one; a caller of the library that reads them sets it to
    /// `Some(RefCell::default())` before the lowering places them again
    /// (`lowered`, `place_again_of`). draw sets it for `--placed-again`,
    /// which writes the last.
    pub again: Option<std::cell::RefCell<Vec<PlaceRequest>>>,
    /// Whether its rows stand unrouted, as the sign-off fixtures that the
    /// test-only `finish_placed` finishes stand them: `finish`'s least area
    /// then passes a piece of the rows' own shapes alone that holds a row's
    /// source's or drain's contact, as the rows' check matrix passes it,
    /// which only routing meets (decisions/rows.md, "A matrix of rows is
    /// checked with each PDK's signoff DRC, unrouted, ..."); a piece that a
    /// fixture's own metal joins it is measured. The drawing program never
    /// sets it.
    pub unrouted: bool,
    /// Private drawing-to-shape provenance collected during lowering,
    /// `pass_through`, finishing, and subcell flattening.
    pub provenance: provenance::DrawingProvenance,
}

/// The rows that `inputs` declare placed on a drawing of nothing drawn
/// yet, as the drawing step placed them, refused in its words of the block
/// `block`, as its command line gives it: read, their rows of cells' cells
/// found as `_row_children` found them, placed, and those cells placed in
/// the cell, then checked against the rows that the build placed, the file
/// `rows` (`--rows`): the drawing as the Python's `Layout` held it then,
/// its cell a subcell's own drawing's where it is one (`Cell.subcell`).
pub fn placed(block: &str, rows: &OsStr, inputs: &mut Inputs) -> Result<Drawing, Failure> {
    placed_as(block, Some(rows), inputs, &[], None)
}

/// The rows placed as [`placed`] places them, with `untaken`'s nets' pads
/// at their least area (`rows_placing::place_untaken`), checked against the
/// build's rows, the file `rows`, where given; the drawing keeps the
/// requests that placed its rows again, `again`, with this one's last
/// where it keeps them, as the drawing's lowering keeps its own, so that a
/// drawer's `--placed-again` places what it drew on.
fn placed_as(
    block: &str,
    rows: Option<&OsStr>,
    inputs: &mut Inputs,
    untaken: &[Untaken],
    again: Option<std::cell::RefCell<Vec<PlaceRequest>>>,
) -> Result<Drawing, Failure> {
    let form = match inputs.source {
        Source::Diagram(_) => Form::Diagram,
        Source::Script(_) => Form::Script,
    };
    let subcell = inputs
        .part
        .as_ref()
        .map(|part| part.name.clone())
        .filter(|name| !name.is_empty());
    let refused = |words: &str| Failure::Refused(unplaced(form, block, subcell.as_deref(), words));
    let failure = |failed: Failed| match failed {
        Failed::Refused(words) | Failed::RefusedAs(_, words) => Failure::Refused(words),
        Failed::Unplaced(found) => Failure::Refused(found.said()),
        Failed::Unreadable(words) => Failure::Unread(words),
        Failed::Raised(class, words) => {
            Failure::Raised(Box::new(Raised::new(block.as_bytes(), class, words)))
        }
    };
    let top = inputs.package.top.clone();
    let Some(module) = inputs
        .package
        .modules
        .iter()
        .find(|m| m.name == top)
        .cloned()
    else {
        return Err(Failure::Unread(format!(
            "the circuit has no module {}, its top",
            ledare_literals::quoted(&top)
        )));
    };
    let pdk = inputs.tech.pdk().name.clone();
    let given = rows_placing::Inputs {
        block,
        parameters: &inputs.parameters,
        package: &inputs.package,
        tech: &inputs.tech,
        declarations: &inputs.declarations,
        statements: &inputs.statements,
        part: inputs.part.as_ref(),
        form,
    };
    let read = read(&given).map_err(failure)?;
    let carried = row_cells::carried(
        &read.declarations,
        &module,
        inputs.bindings.as_ref(),
        &mut inputs.children,
        &inputs.subcells,
        &pdk,
    )
    .map_err(|failed| match failed {
        Failed::Refused(words) => refused(&words),
        other => failure(other),
    })?;
    let found = place_untaken(&given, read, carried, untaken).map_err(failure)?;
    let cells = row_cells::placed_cells(
        &found.placed,
        &inputs.package,
        &module,
        inputs.bindings.as_ref(),
        &mut inputs.children,
        &found.request.subcells,
        &pdk,
    )
    .map_err(|unplaced| match unplaced {
        Unplaced::Refused(words) => refused(&words),
        Unplaced::Raised(class, words) => {
            Failure::Raised(Box::new(Raised::new(block.as_bytes(), class, words)))
        }
    })?;
    if let Some(rows) = rows {
        same_rows(form, block, rows, &found.placed)?;
    }
    if let Some(kept) = &again {
        kept.borrow_mut().push(found.request.clone());
    }
    let mut drawing = drawing(found, cells)?;
    drawing.cell.subcell = inputs.part.is_some();
    drawing.rows.untaken = untaken.to_vec();
    drawing.again = again;
    Ok(drawing)
}

/// `drawing`, its rows placed by [`placed`], placed again where the
/// routing's graph, `graph`, takes none of a row's source's or drain's
/// contacts of a net, and the top strap of one of them, `m1`, merged with
/// the rows' metal, is a piece under the layer's least area: with those
/// nets, by row, whose pads the rows then draw at their least area
/// (`PlaceRequest.untaken`, decisions/rows.md, "A row draws the pad of a
/// contact that nothing takes at its least area, ..."); else as it stands,
/// so that a layout whose contacts are taken, or whose pads hold their
/// area, is placed once, as before. A contact is taken where the graph
/// draws metal at a pin that names it (`small_untaken`).
pub fn untaken(
    block: &str,
    inputs: &mut Inputs,
    graph: &Graph,
    drawing: Drawing,
) -> Result<Drawing, Failure> {
    let Some(native) = drawing.rows.native.as_ref() else {
        return Ok(drawing);
    };
    let Some(bytes) = native.placed.as_ref() else {
        return Ok(drawing);
    };
    let placed = read_placed(bytes)?;
    let found = small_untaken(&inputs.tech, &placed, graph)
        .map_err(|e| Failure::Unread(format!("the rows' rules: {e}")))?;
    if found.is_empty() {
        return Ok(drawing);
    }
    placed_as(block, None, inputs, &found, drawing.again)
}

/// The rows placed that `bytes` hold, read as every input of the build is
/// (`build_decode`, with no bound of buffa's on the elements that they make,
/// which grow with the layout's shapes).
fn read_placed(bytes: &[u8]) -> Result<Placed, Failure> {
    build_decode::decode::<Placed>(bytes)
        .map_err(|e| Failure::Unread(format!("the rows placed: {e}")))
}

/// The nets, by row, whose sources' and drains' contacts in `placed`'s rows
/// no routing of `graph` takes, of which one's top strap's metal, `m1`,
/// merged with the rows' own, is a piece under the layer's least area: each
/// row once, in the rows' order, its nets sorted. A contact is taken where a
/// pin of the graph names it (`Pin.source`) and the graph draws metal at
/// that pin: a segment that ends at it, a via that stands at it or an access
/// that leaves it; an export that names it alone draws none, its pin the
/// contact's own window (docs/lowering.md). A subcell's own drawing grows
/// the pads of the nets that cross its cut alike, as the lowering keeps the
/// metal that a via of the placing cell lands on a pin within the pin's
/// window, which a pad of one contact's doesn't hold at the rows' usual
/// enclosure (decisions/rows.md, "A row draws the pad of a source's or
/// drain's contact that nothing takes ..."). The metal is measured only of the
/// contacts that nothing takes, each window through a spatial index of the
/// rows' metal, so that a layout whose every contact is taken reads none of
/// it and the rest read the metal near their windows alone.
pub fn small_untaken(
    tech: &tech::Tech,
    placed: &Placed,
    graph: &Graph,
) -> Result<Vec<Untaken>, tech::Error> {
    let layer = "m1";
    let least = tech.area(layer)?;
    let none = placed_rust_proto::ledare::rows::Rows::default();
    let rows = placed.rows.as_option().unwrap_or(&none);
    if least <= 0 {
        return Ok(Vec::new());
    }
    // The pins at which the graph draws metal, by their nodes' names.
    let mut drawing: HashSet<&str> = HashSet::new();
    for segment in &graph.segments {
        drawing.insert(segment.start.as_str());
        drawing.insert(segment.end.as_str());
    }
    for access in &graph.accesses {
        drawing.insert(access.pin.as_str());
    }
    for n in &graph.nodes {
        if let Some(node::Kind::Via(via)) = &n.kind
            && let Some(at) = &via.at
        {
            drawing.insert(at.as_str());
        }
    }
    let taken: HashSet<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(node::Kind::Pin(pin)) if drawing.contains(pin.name.as_str()) => {
                Some(pin.source.as_str())
            }
            _ => None,
        })
        .collect();
    // Each row's nets whose source and drain contacts none is taken, with
    // those contacts' windows.
    let mut candidates: Vec<(&str, BTreeMap<&str, Vec<&cell_rust_proto::ledare::Shape>>)> =
        Vec::new();
    for row in &rows.rows {
        let mut nets: BTreeMap<&str, (bool, Vec<&cell_rust_proto::ledare::Shape>)> =
            BTreeMap::new();
        for c in &row.contacts {
            if c.kind.as_known() != Some(contact::Kind::SD) {
                continue;
            }
            let Some(shape) = c.shape.as_option() else {
                continue;
            };
            let entry = nets.entry(shape.net.as_str()).or_default();
            entry.0 |= taken.contains(c.name.as_str());
            entry.1.push(shape);
        }
        let open: BTreeMap<&str, Vec<&cell_rust_proto::ledare::Shape>> = nets
            .into_iter()
            .filter(|(_, (taken, _))| !taken)
            .map(|(net, (_, shapes))| (net, shapes))
            .collect();
        if !open.is_empty() {
            candidates.push((row.name.as_str(), open));
        }
    }
    if candidates.is_empty() {
        return Ok(Vec::new());
    }
    let rect = |r: Option<&cell_rust_proto::ledare::Rect>| {
        let r = r.cloned().unwrap_or_default();
        geometry::Rect::new(r.x0, r.y0, r.x1, r.y1)
    };
    // The rows' metal of the layer, merged: each shape's piece, each
    // piece's area, and the shapes by net.
    let metal: Vec<(geometry::Rect, &str)> = rows
        .shapes
        .iter()
        .filter(|s| s.layer == layer)
        .map(|s| (rect(s.rect.as_option()), s.net.as_str()))
        .collect();
    let rects: Vec<geometry::Rect> = metal.iter().map(|(r, _)| *r).collect();
    let mut piece_of = vec![0; rects.len()];
    let mut areas: Vec<i128> = Vec::new();
    for (g, group) in geometry::regions(&rects).into_iter().enumerate() {
        for &k in &group {
            piece_of[k] = g;
        }
        let members: Vec<geometry::Rect> = group.iter().map(|&k| rects[k]).collect();
        areas.push(geometry::union_area(&members).unwrap_or(i128::MAX));
    }
    let index = cut_connections::Index::new(&rects);
    let mut found = Vec::new();
    for (row, open) in candidates {
        let nets: Vec<String> = open
            .into_iter()
            .filter(|(net, windows)| {
                windows.iter().any(|shape| {
                    let at = rect(shape.rect.as_option());
                    index.near(&at).into_iter().any(|k| {
                        metal[k].1 == *net
                            && rects[k].overlaps(&at)
                            && areas[piece_of[k]] < i128::from(least)
                    })
                })
            })
            .map(|(net, _)| net.to_string())
            .collect();
        if !nets.is_empty() {
            found.push(Untaken {
                row: row.to_string(),
                nets,
                ..Default::default()
            });
        }
    }
    Ok(found)
}

/// Fails where the rows that `placed` holds aren't the bytes of the file
/// `given`, the rows that the build placed: a RuntimeError naming `given` as
/// given (with lossy U+FFFD for non-UTF-8 bytes).
fn same_rows(form: Form, block: &str, given: &OsStr, placed: &Placed) -> Result<(), Failure> {
    let rows = placed
        .rows
        .as_option()
        .map(Message::encode_to_vec)
        .unwrap_or_default();
    if rows == read_bytes(given)? {
        return Ok(());
    }
    let named = given.to_string_lossy();
    let words = match form {
        Form::Diagram => format!(
            "{block}: its rows placed again differ from those that place_rows placed and \
             Stick's expansion read ({named}): the two place them through the same Rust, so this \
             is a fault of Ledare's"
        ),
        Form::Script => format!(
            "{block}: the rows that the host placed ({named}) differ from those placed again: the \
             two place them through the same Rust, so this is a fault of Ledare's"
        ),
    };
    Err(unread(given, "RuntimeError", words))
}

/// The drawing of the rows that `found` placed, of its declarations as
/// Python made them of their message: its statements stated; and the rows
/// drawn in a cell of nothing drawn before them, as `_draw_native` drew
/// them, their shapes, the cells that their rows of cells placed, each an
/// instance of the cell and a cell as placed, `cells`, the fingers, strips,
/// plates and diodes drawn of each device, their dummies and their
/// description, with what the request carried of the rows of cells, the
/// meets, the fill groups and where statements state the gaps, which
/// placing them again needs, as `_placed_rows` kept them.
fn drawing(found: Placement, cells: Vec<(PlacementMessage, RowCell)>) -> Result<Drawing, Failure> {
    let Placement {
        request,
        placed,
        stated,
    } = found;
    let declarations = request.declarations.into_option().unwrap_or_default();
    let mut drawing = Drawing::default();
    for statement in stated {
        let key = key_of(&statement);
        drawing.statements.push(Record {
            object: Object::Stated(statement),
            key,
        });
    }
    let bytes = placed.encode_to_vec();
    let Placed {
        rows,
        fingers,
        strips,
        plates,
        dummies,
        description,
        diodes,
        ..
    } = placed;
    let cell = &mut drawing.cell;
    let state = &mut drawing.rows;
    state.before_rows = counts(cell);
    let start = cell.shapes.len();
    for drawn in rows
        .into_option()
        .map(|rows| rows.shapes)
        .unwrap_or_default()
    {
        cell.shapes.push(Shape {
            layer: drawn.layer,
            net: drawn.net,
            rect: drawn.rect,
            source: shape::Source::GENERATED.into(),
            ..Default::default()
        });
    }
    for (placement, row_cell) in cells {
        let at = cell.placements.len();
        state
            .instances
            .insert(placement.name.clone(), Object::Instance(at));
        cell.placements.push(placement);
        state.row_cells.push(Object::RowCell(Box::new(row_cell)));
    }
    state.libraries = held(&request.cells);
    state.modules = held(&request.modules);
    state.subcells = held(&request.subcells);
    state.child_interfaces = held(&request.child_interfaces);
    for counted in [&fingers, &strips, &plates, &diodes] {
        for (device, count) in by_name(counted).entries() {
            drawing
                .own
                .add_drawn(device.clone(), *count)
                .map_err(|_| Failure::Unread(format!("{device}: drawn past 64 bits")))?;
        }
    }
    state.dummies = dummies
        .iter()
        .map(|dummy| Held::new(Object::Message, dummy.encode_to_vec()))
        .collect();
    state.native_at = [start, cell.shapes.len(), state.descriptions.len()];
    state.descriptions.push(description);
    state.after_rows = counts(cell);
    state.meets = declarations
        .meets
        .iter()
        .map(|meet| Held::new(Object::Message, meet.encode_to_vec()))
        .collect();
    state.fill_groups = declarations
        .fill_groups
        .iter()
        .map(|group| Held::new(Object::Message, group.encode_to_vec()))
        .collect();
    let source = |gap: &placement_rust_proto::ledare::rows::StatedGap| gap.source.clone();
    state.gap_sources = (
        declarations
            .frames
            .iter()
            .map(|frame| frame.gaps.iter().map(source).collect())
            .collect(),
        declarations.gaps.iter().map(source).collect(),
    );
    state.native = Some(native(declarations, bytes));
    Ok(drawing)
}

/// The rows as placed, of `declarations`, their placement's result message
/// `placed`.
fn native(declarations: Declarations, placed: Vec<u8>) -> Native<Object> {
    Native {
        rows: Object::Rows(Box::new(declarations)),
        placed: Some(placed.into()),
    }
}

/// Each of `messages`, held as its bytes.
fn held<M: Message>(messages: &[M]) -> Vec<Held<Object, M>> {
    messages
        .iter()
        .map(|message| Held::new(Object::Message, message.encode_to_vec()))
        .collect()
}

/// How many shapes, pins and instances `cell` holds (`_drawn_counts`).
fn counts(cell: &Geometry) -> Vec<usize> {
    vec![cell.shapes.len(), cell.pins.len(), cell.placements.len()]
}

/// `counts` by name, as a dict of them kept them: a name counted again
/// keeps its place, its count the later.
fn by_name(counts: &[Count]) -> Named<i64> {
    counts
        .iter()
        .map(|count| (count.name.clone(), count.count))
        .collect()
}

/// How deep in tuples a value has a key, as `DrawState`'s binding reads a
/// statement's values (`KEYED_DEPTH`): deeper, none.
const KEYED_DEPTH: usize = 4;

/// The key of `statement`, as `DrawState` keys a statement stated: its kind
/// and its values', as the crate writes them (`statements::written`), where
/// each of its values has one.
pub fn key_of(statement: &Stated) -> Option<StatementKey> {
    let written = statements::written(statement);
    let values = written
        .values()
        .into_iter()
        .map(|value| value.map_or(Some(None), |value| key(value, 0).map(Some)))
        .collect::<Option<Vec<_>>>()?;
    Some(StatementKey {
        kind: written.kind(),
        values,
    })
}

/// `value`'s key, as Python's `==` tells values apart: a str by its text,
/// an int and a bool by their number, a tuple, `depth` deep within the
/// field, by its items'; None for any other.
fn key(value: &Value, depth: usize) -> Option<Key> {
    match value {
        Value::Str(text) => Some(Key::Str(text.text.clone())),
        Value::Int(number) => Some(Key::Int(*number)),
        Value::Bool(truth) => Some(Key::Int(i64::from(*truth))),
        Value::Tuple(items) if depth < KEYED_DEPTH => items
            .iter()
            .map(|item| key(item, depth + 1))
            .collect::<Option<Vec<_>>>()
            .map(Key::Tuple),
        _ => None,
    }
}

#[cfg(test)]
#[path = "draw_rows_tests.rs"]
mod tests;
