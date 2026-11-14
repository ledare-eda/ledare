//! The native rows' and frames' places in the solve, in Rust
//! (proposals/lowering_in_rust.md, steps 6 and 7): of row_places.py, what
//! moves with each row and frame (`anchored`, `shape_frames`) and the rows
//! whose offsets the solve decides (`free_rows`), which the reading reads;
//! the relations of the rows' gaps, frames side by side, the steps of the
//! latch-up limits and what moves with the rows placed again come with
//! step 7. Its mappings keep their order of insertion, as the Python's
//! dicts do (`exact::Ordered`).

use exact::Ordered;
use geometry::Rect;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::Graph;
use lowered_rows::{Object, Rows};
use shapes::Shape;

/// What moves with each of the native rows (`anchored`): the variable of
/// each row's offset (`$row.<name>`) with the offset, and where frames
/// stand side by side, of each frame's across (`$frame.<name>`) with its;
/// the variable of the row of each of the graph's pins, by its node, and
/// of each object, by name; and the variable of the frame of each, where
/// frames stand side by side.
#[derive(Clone, Debug, Default)]
pub struct Anchored {
    pub rows_at: Ordered<String, i64>,
    pub pin_rows: Ordered<String, String>,
    pub object_rows: Ordered<String, String>,
    pub pin_frames: Ordered<String, String>,
    pub object_frames: Ordered<String, String>,
}

/// What moves with each of the `placed` native rows (`anchored`); nothing
/// where the rows aren't native. Others stay where they are.
pub fn anchored(
    placed: Option<&Rows>,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: &Ordered<String, Object>,
) -> Anchored {
    let mut found = Anchored::default();
    let Some(placed) = placed else {
        return found;
    };
    for r in &placed.rows {
        found.rows_at.insert(format!("$row.{}", r.name), r.offset);
    }
    for f in &placed.frames {
        found.rows_at.insert(format!("$frame.{}", f.name), f.offset);
    }
    let frame_of = frame_of(placed);
    let mut windows = Ordered::new();
    for (name, shape) in placed.pins.iter() {
        windows.insert(name.clone(), shape.rect);
    }
    for n in &graph.nodes {
        let Some(Kind::Pin(pin)) = &n.kind else {
            continue;
        };
        let Some(terminal) = pins.get(&pin.source) else {
            continue;
        };
        if let Some(row) = row_of(placed, &pin.source, &terminal.rect, &windows) {
            found
                .pin_rows
                .insert(pin.name.clone(), format!("$row.{row}"));
            if let Some(frame) = frame_of.get(row) {
                found.pin_frames.insert(pin.name.clone(), frame.clone());
            }
        }
    }
    let mut bounds = Ordered::new();
    for (name, o) in placed.objects.iter() {
        bounds.insert(name.clone(), o.rect);
    }
    for (name, o) in objects.iter() {
        if let Some(row) = row_of(placed, name, &o.rect, &bounds) {
            found
                .object_rows
                .insert(name.clone(), format!("$row.{row}"));
            if let Some(frame) = frame_of.get(row) {
                found.object_frames.insert(name.clone(), frame.clone());
            }
        }
    }
    found
}

/// The variable of each row's frame's offset across (`$frame.<name>`), by
/// the row's name, where frames stand side by side; else none
/// (`_frame_of`).
fn frame_of(placed: &Rows) -> Ordered<String, String> {
    let mut found = Ordered::new();
    if !placed.frames.is_empty() {
        for r in &placed.rows {
            found.insert(r.name.clone(), format!("$frame.{}", r.frame));
        }
    }
    found
}

/// The variable of the frame of each of the rows' shapes, where frames
/// stand side by side (`shape_frames`). Panics where a shape's owner is no
/// row, where the Python raises KeyError, which the request's decoding
/// refuses.
pub fn shape_frames(placed: Option<&Rows>) -> Ordered<Shape, String> {
    let mut found = Ordered::new();
    let Some(placed) = placed.filter(|p| !p.frames.is_empty()) else {
        return found;
    };
    let frame_of = frame_of(placed);
    for (s, r) in placed.owners.iter() {
        let frame = frame_of.get(r).expect("an owner's row");
        found.insert(s.clone(), frame.clone());
    }
    found
}

/// The row that a pin's window or an object's bound moves with
/// (`_row_of`): `placed`'s own, as placed there (`own`, by name); or a
/// window or a bound of the routing's own that lies within one row's
/// envelope across the rows, and where frames stand side by side, across
/// them too.
fn row_of<'a>(
    placed: &'a Rows,
    name: &str,
    rect: &Rect,
    own: &Ordered<String, Rect>,
) -> Option<&'a str> {
    if own.get(name) == Some(rect)
        && let Some(row) = placed.anchors.get(name)
    {
        return Some(row);
    }
    let within: Vec<&str> = placed
        .rows
        .iter()
        .filter(|r| {
            r.envelope.y0 <= rect.y0
                && rect.y1 <= r.envelope.y1
                && (placed.frames.is_empty()
                    || (r.envelope.x0 <= rect.x0 && rect.x1 <= r.envelope.x1))
        })
        .map(|r| r.name.as_str())
        .collect();
    match within[..] {
        [row] => Some(row),
        _ => None,
    }
}

/// The native rows' offsets' variables, top to bottom, and where frames
/// stand side by side the frames' across, and of them those that the solve
/// decides with `free_gaps` (`free_rows`): every row's but the bottom
/// one's, which stays where it is, or with frames, as placing them again
/// keeps them; none where the rows aren't native or are one. With frames
/// and `free_gaps`, refused where the first frame holds no row, whose
/// bottom row would stay where it is.
pub fn free_rows(
    placed: Option<&Rows>,
    free_gaps: bool,
) -> Result<(Vec<String>, Vec<String>), String> {
    let Some(placed) = placed.filter(|p| p.rows.len() >= 2) else {
        return Ok((Vec::new(), Vec::new()));
    };
    let names: Vec<String> = placed
        .rows
        .iter()
        .map(|r| format!("$row.{}", r.name))
        .collect();
    if !placed.frames.is_empty() {
        return frames_free(placed, names, free_gaps);
    }
    let free = if free_gaps {
        names[..names.len() - 1].to_vec()
    } else {
        Vec::new()
    };
    Ok((names, free))
}

/// `free_rows` of frames side by side (`_frames_free`): the rows' offsets'
/// variables, top to bottom, then the frames' across, left to right, and
/// of them, where `free`, each but the first frame's bottom row's and the
/// first frame's, which stay where they are, as placing the frames again
/// keeps them.
fn frames_free(
    placed: &Rows,
    names: Vec<String>,
    free: bool,
) -> Result<(Vec<String>, Vec<String>), String> {
    let across: Vec<String> = placed
        .frames
        .iter()
        .map(|f| format!("$frame.{}", f.name))
        .collect();
    let every: Vec<String> = names.iter().chain(&across).cloned().collect();
    if !free {
        return Ok((every, Vec::new()));
    }
    let first = &placed.frames[0].name;
    let Some(bottom) = placed.rows.iter().rposition(|r| &r.frame == first) else {
        return Err(format!(
            "frame {first} holds no row, where the first frame's bottom row stays where it \
             stands as the rows are placed again"
        ));
    };
    let free = names
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != bottom)
        .map(|(_, n)| n.clone())
        .chain(across[1..].iter().cloned())
        .collect();
    Ok((every, free))
}

#[cfg(test)]
#[path = "row_places_tests.rs"]
mod tests;
