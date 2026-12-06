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
use placement_rust_proto::ledare::rows::{Count, Declarations, PlaceRequest, Placed};
use rows_placing::{Failed, Form, Placement, place, read, unplaced};
use statements::{Stated, Value};
use std::ffi::OsStr;

#[path = "row_cells.rs"]
pub mod row_cells;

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
    /// then passes a piece that holds a row's source's or drain's contact,
    /// as the rows' check matrix passes it, which only routing meets
    /// (decisions/rows.md, "A matrix of rows is checked with each PDK's
    /// signoff DRC, unrouted, ..."). The drawing program never sets it.
    pub unrouted: bool,
}

/// The rows that `inputs` declare placed on a drawing of nothing drawn
/// yet, as the drawing step placed them, refused in its words of the block
/// `block`, as its command line gives it: read, their rows of cells' cells
/// found as `_row_children` found them, placed, and those cells placed in
/// the cell, then checked against the rows that the build placed, the file
/// `rows` (`--rows`): the drawing as the Python's `Layout` held it then,
/// its cell a subcell's own drawing's where it is one (`Cell.subcell`).
pub fn placed(block: &str, rows: &OsStr, inputs: &mut Inputs) -> Result<Drawing, Failure> {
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
        &inputs.children,
        &inputs.subcells,
        &pdk,
    )
    .map_err(|failed| match failed {
        Failed::Refused(words) => refused(&words),
        other => failure(other),
    })?;
    let found = place(&given, read, carried).map_err(failure)?;
    let cells = row_cells::placed_cells(
        &found.placed,
        &inputs.package,
        &module,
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
    same_rows(form, block, rows, &found.placed)?;
    let mut drawing = drawing(found, cells)?;
    drawing.cell.subcell = inputs.part.is_some();
    Ok(drawing)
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
