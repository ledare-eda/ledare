//! The lowering's first request from its message, in Rust (proposals/
//! lowering_in_rust.md, step 5): messages.py's `request_of_message`, with
//! the parts that its conversions share (message_parts.py), the native
//! rows', a shape's and an object's decoding (rows_messages.py, the module
//! `rows_messages`) and the graph's refusals (graph_messages.py, the module
//! `graph_messages`). Each refusal is the words of the ValueError that the
//! Python raises, naming the field, and the first that the Python meets,
//! as it reads the message in its order: a message that a record requires
//! left unset; an enum UNSPECIFIED or of a value that its file doesn't
//! know; a key of a mapping, or a member of a set, that comes twice; a
//! rectangle unset or empty; a shape's source that cell.proto doesn't
//! know; after the field that holds it, what the statements', the graph's
//! and the rows' own conversions refuse; and native rows whose names of
//! rows and frames, or whose gaps' lists, don't hold together (`rows_of`).
//! The PDK's descriptor, the module and the graph are copies of their
//! messages.

pub mod graph_messages;
pub mod rows_messages;

use std::collections::HashSet;
use std::hash::Hash;

use buffa::{EnumValue, Enumeration};
use cell_rust_proto::ledare::{Rect as RectMessage, Shape as ShapeMessage};
use circuit_rust_proto::ledare::port;
use exact::Ordered;
use geometry::Rect;
use lowered_rows::{Object, Rows};
use lowering_rust_proto::ledare::lowering;
use placed::Align;
use placed_rust_proto::ledare::rows as view;
use python_format::repr;
use request::{Circuit, Edge, Placed, Request, Rule};
use shapes::Shape;

/// The first request that `message` holds, or the words of the ValueError
/// that messages.py's `request_of_message` refuses it with.
pub fn request_of_message(message: &lowering::Request) -> Result<Request, String> {
    request_of(message, "request")
}

fn request_of(message: &lowering::Request, field: &str) -> Result<Request, String> {
    let rules = required(message.rules.as_option(), "rules", field)?;
    let circuit = required(message.circuit.as_option(), "circuit", field)?;
    let placed = required(message.placed.as_option(), "placed", field)?;
    let graph = required(message.graph.as_option(), "graph", field)?;
    let objects = match message.objects.as_option() {
        Some(objects) => Some(unique(
            &format!("{field}.objects"),
            objects.objects.iter().enumerate().map(|(i, o)| {
                Ok((
                    o.name.clone(),
                    object_of(o, &format!("{field}.objects.objects[{i}]"))?,
                ))
            }),
            |k| repr(k),
        )?),
        None => None,
    };
    let circuit = circuit_of(circuit, &format!("{field}.circuit"))?;
    let stated = message
        .stated
        .iter()
        .enumerate()
        .map(|(i, s)| statements::from_message(s).map_err(|e| format!("{field}.stated[{i}]: {e}")))
        .collect::<Result<Vec<_>, String>>()?;
    let placed = placed_of(placed, &format!("{field}.placed"))?;
    graph_messages::check_graph(graph).map_err(|e| format!("{field}.graph: {e}"))?;
    let pins = unique(
        &format!("{field}.pins"),
        message
            .pins
            .iter()
            .enumerate()
            .map(|(i, p)| Ok((p.name.clone(), pin_shape(p, &format!("{field}.pins[{i}]"))?))),
        |k| repr(k),
    )?;
    let completion = match word(&message.completion, &format!("{field}.completion"))? {
        lowering::request::Completion::RULE => Rule::Rule,
        _ => Rule::Reversed,
    };
    Ok(Request {
        rules: rules.clone(),
        circuit,
        stated,
        placed,
        graph: graph.clone(),
        pins,
        objects,
        widen: message.widen,
        completion,
    })
}

fn circuit_of(message: &lowering::Circuit, field: &str) -> Result<Circuit, String> {
    let module = required(message.module.as_option(), "module", field)?;
    let edges = unique(
        &format!("{field}.edges"),
        message.edges.iter().enumerate().map(|(i, e)| {
            Ok((
                e.port.clone(),
                edge_of(&e.edge, &format!("{field}.edges[{i}].edge"))?,
            ))
        }),
        |k| repr(k),
    )?;
    Ok(Circuit {
        name: message.name.clone(),
        module: module.clone(),
        edges,
    })
}

fn placed_of(message: &lowering::Placed, field: &str) -> Result<Placed, String> {
    let native_rows = match message.native_rows.as_option() {
        Some(rows) => Some(rows_of(rows, &format!("{field}.native_rows"))?),
        None => None,
    };
    let shapes = shapes_of(&message.shapes, &format!("{field}.shapes"))?;
    let extent = extent_of(message.extent.as_option(), field)?;
    let abutting = members(
        &format!("{field}.abutting"),
        message
            .abutting
            .iter()
            .enumerate()
            .map(|(i, e)| edge_of(e, &format!("{field}.abutting[{i}]"))),
        |e| repr(e.name()),
    )?;
    let pin_positions = unique(
        &format!("{field}.pin_positions"),
        message
            .pin_positions
            .iter()
            .map(|p| Ok((p.port.clone(), p.at))),
        |k| repr(k),
    )?;
    // Every shape read, as the Python's tuple is, before a member that
    // comes twice.
    let terminals = shapes_of(
        &message.matched_terminals,
        &format!("{field}.matched_terminals"),
    )?;
    let matched_terminals = members(
        &format!("{field}.matched_terminals"),
        terminals.into_iter().map(Ok),
        shape_repr,
    )?;
    Ok(Placed {
        shapes,
        extent,
        abutting: abutting.into_iter().collect(),
        pin_positions,
        matched_terminals: matched_terminals.into_iter().collect(),
        frozen: message.frozen,
        native_rows,
    })
}

/// An object of the request's own (`_object_of`): refused where its
/// rectangle is unset or empty, and after `field` where rows_messages.py
/// refuses it.
fn object_of(message: &view::Object, field: &str) -> Result<Object, String> {
    let rect = required(message.rect.as_option(), "rect", field)?;
    rect_of(rect, &format!("{field}.rect"))?;
    rows_messages::object_of_message(message, "object").map_err(|e| format!("{field}: {e}"))
}

/// The native rows that `message` holds (`_rows_of`), refused as
/// rows_messages.py refuses them, after `field`, and where the lowering
/// would read them wrongly or fail on them, each check no stricter than the
/// read that messages.py's comment names: a row's frame, a frame's first and
/// last rows, an anchor's, an owner's, a reach's, a step's and, where frames
/// stand, the alignment's rows, each naming none; and `least`, `stated`
/// unless empty, and, where frames stand, `frame_gaps`, each of another
/// length than the gaps that it lists.
fn rows_of(message: &view::Rows, field: &str) -> Result<Rows, String> {
    let rows = rows_messages::rows_of_message(message).map_err(|e| format!("{field}: {e}"))?;
    let names: HashSet<&str> = rows.rows.iter().map(|r| r.name.as_str()).collect();
    let frames: HashSet<&str> = rows.frames.iter().map(|f| f.name.as_str()).collect();
    for (i, r) in rows.rows.iter().enumerate() {
        if !frames.is_empty() && !frames.contains(r.frame.as_str()) {
            return Err(format!(
                "{field}.rows[{i}].frame: {} names no frame",
                repr(&r.frame)
            ));
        }
    }
    let mut named: Vec<(String, &str)> = Vec::new();
    for (i, f) in message.frames.iter().enumerate() {
        if let (Some(first), Some(last)) = (f.rows.first(), f.rows.last()) {
            named.push((format!("frames[{i}].rows"), first));
            named.push((format!("frames[{i}].rows"), last));
        }
    }
    for (i, a) in message.anchors.iter().enumerate() {
        named.push((format!("anchors[{i}].row"), &a.row));
    }
    for (i, o) in message.owners.iter().enumerate() {
        named.push((format!("owners[{i}].row"), &o.row));
    }
    for (i, r) in message.reaches.iter().enumerate() {
        named.push((format!("reaches[{i}]"), &r.lower));
        named.push((format!("reaches[{i}]"), &r.upper));
    }
    for (i, s) in message.stepped.iter().enumerate() {
        for (j, step) in s.steps.iter().enumerate() {
            let at = format!("stepped[{i}].steps[{j}]");
            named.push((at.clone(), &step.reach.lower));
            named.push((at.clone(), &step.reach.upper));
            for a in &step.apart {
                named.push((at.clone(), &a.lower));
                named.push((at.clone(), &a.upper));
            }
        }
    }
    if let (false, Some(Align::Named(aligned))) = (frames.is_empty(), &rows.align) {
        for (k, n) in aligned.iter().take(rows.frames.len()).enumerate() {
            named.push((format!("align.rows[{k}]"), n));
        }
    }
    for (at, name) in named {
        if !names.contains(name) {
            return Err(format!("{field}.{at}: {} names no row", repr(name)));
        }
    }
    let gaps = rows.adjacent().len();
    for (what, listed, gaps, read) in [
        ("least", rows.least.len(), gaps, true),
        ("stated", rows.stated.len(), gaps, !rows.stated.is_empty()),
        (
            "frame_gaps",
            rows.frame_gaps.len(),
            rows.frames.len().saturating_sub(1),
            !frames.is_empty(),
        ),
    ] {
        if read && listed != gaps {
            return Err(format!(
                "{field}.{what}: holds {listed}, where the rows have {gaps} gaps"
            ));
        }
    }
    Ok(rows)
}

/// A pin's shape (`_pin_shape`): refused where it is unset, and as
/// `shape_of` refuses it.
fn pin_shape(message: &view::Pin, field: &str) -> Result<Shape, String> {
    let shape = required(message.shape.as_option(), "shape", field)?;
    shape_of(shape, &format!("{field}.shape"))
}

/// The shape that `message`, `field`, holds (`shape_of`): refused where its
/// rectangle is unset or empty, or its source is a value that cell.proto
/// doesn't know.
fn shape_of(message: &ShapeMessage, field: &str) -> Result<Shape, String> {
    required(message.rect.as_option(), "rect", field)?;
    rows_messages::shape_of_message(message, field)
}

/// Each of `shapes` (`_shapes_of`), or the first refusal of them.
fn shapes_of(shapes: &[ShapeMessage], field: &str) -> Result<Vec<Shape>, String> {
    shapes
        .iter()
        .enumerate()
        .map(|(i, s)| shape_of(s, &format!("{field}[{i}]")))
        .collect()
}

/// An extent (`_extent_of`): None where it is unset, refused where empty.
fn extent_of(extent: Option<&RectMessage>, field: &str) -> Result<Option<Rect>, String> {
    extent
        .map(|e| rect_of(e, &format!("{field}.extent")))
        .transpose()
}

/// The rectangle that `message`, `field`, holds (`rect_of`): refused where
/// it is empty.
fn rect_of(message: &RectMessage, field: &str) -> Result<Rect, String> {
    rows_messages::rect_of(message, field)
}

/// An edge of a cell (`_EDGES`): refused where it is UNSPECIFIED or
/// unknown.
fn edge_of(value: &EnumValue<port::Edge>, field: &str) -> Result<Edge, String> {
    Ok(match word(value, field)? {
        port::Edge::TOP => Edge::Top,
        port::Edge::BOTTOM => Edge::Bottom,
        port::Edge::LEFT => Edge::Left,
        _ => Edge::Right,
    })
}

/// The value of an enum (`value_of`): refused where it is UNSPECIFIED (0)
/// or unknown. Every value that its file knows but 0 is a word of the
/// Python's mapping, so that the caller's match takes each of them.
fn word<E: Enumeration>(value: &EnumValue<E>, field: &str) -> Result<E, String> {
    match value {
        _ if value.to_i32() == 0 => Err(format!("{field}: unspecified")),
        EnumValue::Known(known) => Ok(*known),
        EnumValue::Unknown(number) => Err(format!("{field}: unknown value {number}")),
    }
}

/// `value`, a message's field of a message that a record requires
/// (`required`): refused, naming `field` and its `name`, where it is unset.
fn required<'a, T>(value: Option<&'a T>, name: &str, field: &str) -> Result<&'a T, String> {
    value.ok_or_else(|| format!("{field}.{name}: unset"))
}

/// `items` as a mapping, in their order, each item read before its key is
/// checked (`unique`): the first refusal of an item, or of a key that comes
/// twice, which `repr` writes as Python's repr does.
pub(crate) fn unique<K: Clone + Eq + Hash, V>(
    field: &str,
    items: impl Iterator<Item = Result<(K, V), String>>,
    repr: impl Fn(&K) -> String,
) -> Result<Ordered<K, V>, String> {
    let mut found = Ordered::new();
    for item in items {
        let (key, value) = item?;
        if found.get(&key).is_some() {
            return Err(format!("{field}: {} comes twice", repr(&key)));
        }
        found.insert(key, value);
    }
    Ok(found)
}

/// `items` as a set, each once, in their order, each item read before it
/// is checked (`members`): the first refusal of an item, or of one that
/// comes twice, which `repr` writes as Python's repr does.
fn members<T: Clone + Eq + Hash>(
    field: &str,
    items: impl Iterator<Item = Result<T, String>>,
    repr: impl Fn(&T) -> String,
) -> Result<Vec<T>, String> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        let item = item?;
        if !seen.insert(item.clone()) {
            return Err(format!("{field}: {} comes twice", repr(&item)));
        }
        found.push(item);
    }
    Ok(found)
}

/// A shape as Python's repr writes cell.py's `Shape`, its source by its
/// number.
pub(crate) fn shape_repr(s: &Shape) -> String {
    let r = &s.rect;
    format!(
        "Shape(layer={}, rect=Rect(x0={}, y0={}, x1={}, y1={}), net={}, source={}, \
         relaxed_strip={})",
        repr(&s.layer),
        r.x0,
        r.y0,
        r.x1,
        r.y1,
        repr(&s.net),
        s.source,
        if s.relaxed_strip { "True" } else { "False" }
    )
}

#[cfg(test)]
#[path = "messages_tests.rs"]
mod tests;
