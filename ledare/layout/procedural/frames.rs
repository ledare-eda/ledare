// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Frames of rows side by side (proposals/done/stick_hierarchy.md, Phase 3):
//! `frame`, as a `#[starlark_module]` function, a frame of rows from the
//! top down with the gaps between them, which states nothing until
//! `place_rows` takes it with the frames beside it; what `place_rows`
//! reads of its list, its rows as one frame of no name, or its frames, with
//! the gaps between them and their alignment, as Python's
//! `Layout.place_frames` takes them and Stick's front end writes a
//! diagram's frames (declarations.proto's `DeclaredFrame`,
//! `Declarations.gaps` and `align`); and the checks after the run of what a
//! frame states.

use buffa::{EnumValue, MessageField};
use graph_rust_proto::ledare::routing::correspondence::Transform;
use placement_rust_proto::ledare::rows::{AlignAnchor, AlignLink, align_anchor};
use procedural_host::{Call, Diagnostic, Keywords, Place, described, known_keywords, str_of};
use rows::declarations::{self as declared, CellRow, RowImage};
use rows::native::{Native, StatedGap};
use rows::text::Value as Given;
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use starlark::values::tuple::TupleRef;

use crate::cells::row_kind;
use crate::host::{Inputs, Layout};
use crate::interface::{LineValue, ScriptLandmarkTarget, ScriptLine, ScriptMidlineSource};
use crate::recorder::{FrameAxis, FrameStated, Recorder};
use crate::rows::{before_placement, refused, row_among};
use crate::values::{FrameValue, GapValue, RowValue};
use crate::words::layout_call;

/// What a list of rows holds, as `place_rows`' and `frame`'s refusals say
/// it.
pub(crate) const ROWS: &str = "a list of rows, each of `row(...)`, `rail(...)`, `resistors(...)`, \
                               `capacitors(...)`, `capacitor_units(...)`, `diodes(...)` or \
                               `cells(...)`";

/// What `place_rows`' list holds, as its refusals say it.
const PLACED: &str = "a list of rows, each of `row(...)`, `rail(...)`, `resistors(...)`, \
                      `capacitors(...)`, `capacitor_units(...)`, `diodes(...)` or `cells(...)`, or \
                      a list of frames, each of `frame(...)`";

/// What a list of gaps holds.
pub(crate) const GAPS: &str = "a list of gaps, each of `least_gap(...)` or `exact_gap(...)`";

/// What `align` is.
const ALIGN: &str = "\"top\", \"bottom\", or a tuple of rows, one of each frame, left to \
                     right, standing level at each row's rail, single-subcell horizontal axis, \
                     or self-image middle";

/// What `images` holds.
const IMAGES: &str = "a list of pairs of rows of a capacitor, of capacitor units or of resistors, \
                      each a tuple `(upper, lower)` for `mirror_y`, or \
                      `(upper, lower, kind)` with `kind` `\"mirror_y\"` or `\"half_turn\"`";

/// One frame as `place_rows` places it: its name, "" of the rows' one
/// frame; its rows and the gaps between them, by their indices among the
/// recorder's; the pairs of its rows stated as each other's images; the
/// words that a refusal of a gap or a meet of its names its list and its
/// gaps by; and the call of its `frame`, None of the rows' one frame.
#[derive(Clone, Debug)]
pub(crate) struct Laid {
    pub name: String,
    pub rows: Vec<usize>,
    pub gaps: Vec<usize>,
    pub images: Vec<RowImage>,
    pub list: String,
    pub gaps_words: String,
    pub place: Option<Place>,
}

/// How frames side by side are vertically aligned: either `"top"`, `"bottom"`
/// or a tuple of rows alone (`Declarations.align`), or quarter-nm
/// line-alignment links (`Declarations.align_links`) when any tuple entry is a
/// pre-placement line expression.
#[derive(Clone, Debug)]
pub(crate) enum FrameAlign {
    Legacy(Given),
    Links(Vec<AlignLink>),
}

/// What `place_rows` places: its frames, left to right, its list's rows as
/// one frame of no name where it is given rows; the gaps between the
/// frames, by their indices among the recorder's; and the frames'
/// alignment, None for one frame.
#[derive(Clone, Debug)]
pub(crate) struct Placing {
    pub frames: Vec<Laid>,
    pub between: Vec<usize>,
    pub align: Option<FrameAlign>,
}

/// The gaps of `value`, the argument `gaps`, each once, by their indices
/// among the recorder's.
fn gaps_in(call: &Call, value: Option<Value>) -> starlark::Result<Vec<usize>> {
    let Some(given) = value else {
        return Ok(Vec::new());
    };
    let Some(list) = ListRef::from_value(given) else {
        return Err(call.fail(format!("`gaps` is {}: {GAPS}", described(given))));
    };
    let mut gaps: Vec<usize> = Vec::new();
    for item in list.content() {
        let Some(gap) = GapValue::from_value(*item) else {
            return Err(call.fail(format!("`gaps` holds {}: {GAPS}", described(*item))));
        };
        if gaps.contains(&gap.index) {
            return Err(call.fail(format!(
                "`gaps` holds the gap between `{}` and `{}` twice",
                gap.a, gap.b
            )));
        }
        gaps.push(gap.index);
    }
    Ok(gaps)
}

/// The pairs of rows of `value`, the argument `images`, each two rows of
/// `row_indices` (among `recorder`'s rows, top to bottom in `list`), as
/// `DeclaredFrame.images` holds them: each pair a tuple `(a, b)` for
/// `mirror_y` (`across = false`) or `(a, b, kind)` with `kind` `"mirror_y"`
/// or `"half_turn"` (`across = true`), normalised with the upper row first.
/// Refused at the call: a bad shape or kind, a name that isn't a row of
/// `list`, a row that isn't of a capacitor, of capacitor units or of
/// resistors, a pair stated twice or a row paired with two rows, and a pair
/// of two different rows inside a subcell (`subcell`) unless it is in a
/// single-frame `place_rows` (`!in_frame`) after `top_to_bottom(...)`.
fn images_in(
    call: &Call,
    value: Option<Value>,
    recorder: &Recorder,
    row_indices: &[usize],
    list: &str,
    subcell: bool,
    in_frame: bool,
) -> starlark::Result<Vec<RowImage>> {
    let Some(given) = value else {
        return Ok(Vec::new());
    };
    let Some(items) = ListRef::from_value(given) else {
        return Err(call.fail(format!("`images` is {}: {IMAGES}", described(given))));
    };
    let mut found: Vec<RowImage> = Vec::new();
    for item in items.content() {
        let Some(tuple) = TupleRef::from_value(*item) else {
            return Err(call.fail(format!("`images` holds {}: {IMAGES}", described(*item))));
        };
        let (a_val, b_val, kind_val) = match tuple.content() {
            [a, b] => (*a, *b, None),
            [a, b, kind] => (*a, *b, Some(*kind)),
            _ => {
                return Err(call.fail(format!("`images` holds {}: {IMAGES}", described(*item))));
            }
        };
        let row = "a row of a capacitor, of capacitor units or of resistors";
        let a_name = row_among(call, "images", a_val, row, &recorder.rows)?;
        let b_name = row_among(call, "images", b_val, row, &recorder.rows)?;
        let across = match kind_val {
            None => false,
            Some(kind) => {
                let Some(word) = kind.unpack_str() else {
                    return Err(call.fail(format!("`images` holds {}: {IMAGES}", described(*item))));
                };
                match word {
                    "mirror_y" => false,
                    "half_turn" => true,
                    "mirror_x" => {
                        return Err(call.fail(
                            "`images` holds kind \"mirror_x\": `images` pairs rows top to bottom \
                             (\"mirror_y\" or \"half_turn\"); a row's own axis across x is \
                             written `|` in its pattern",
                        ));
                    }
                    other => {
                        return Err(call.fail(format!(
                            "`images` holds kind {other:?}: a pair's kind is \"mirror_y\" or \
                             \"half_turn\""
                        )));
                    }
                }
            }
        };
        let at = |name: &str| {
            row_indices
                .iter()
                .position(|&r| recorder.rows[r].name == name)
        };
        let Some(a_pos) = at(&a_name) else {
            return Err(call.fail(format!(
                "`images` names `{a_name}`, which is no row of {list}"
            )));
        };
        let Some(b_pos) = at(&b_name) else {
            return Err(call.fail(format!(
                "`images` names `{b_name}`, which is no row of {list}"
            )));
        };
        let is_capacitor =
            |row: &Native| matches!(row, Native::Capacitors(_) | Native::CapacitorUnits(_));
        let is_resistor = |row: &Native| matches!(row, Native::Resistors(_));
        for (name, pos) in [(&a_name, a_pos), (&b_name, b_pos)] {
            let row = &recorder.rows[row_indices[pos]].row;
            if !is_capacitor(row) && !is_resistor(row) {
                return Err(call.fail(format!(
                    "`images` names `{name}`, a {}, not a row of a capacitor, of capacitor units \
                     or of resistors: only rows of a capacitor, of capacitor units or of \
                     resistors are paired by `images`",
                    row_kind(row)
                )));
            }
        }
        let row_a = &recorder.rows[row_indices[a_pos]].row;
        let row_b = &recorder.rows[row_indices[b_pos]].row;
        if is_resistor(row_a) != is_resistor(row_b) {
            return Err(call.fail(format!(
                "`images` pairs `{a_name}` (a {}) with `{b_name}` (a {}): `images` pairs two rows \
                 of a capacitor or of capacitor units, or two rows of resistors",
                row_kind(row_a),
                row_kind(row_b)
            )));
        }
        let (upper, lower) = if a_pos <= b_pos {
            (a_pos, b_pos)
        } else {
            (b_pos, a_pos)
        };
        let upper_name = &recorder.rows[row_indices[upper]].name;
        let lower_name = &recorder.rows[row_indices[lower]].name;
        if let (Native::Resistors(ra), Native::Resistors(rb)) = (
            &recorder.rows[row_indices[upper]].row,
            &recorder.rows[row_indices[lower]].row,
        ) {
            if upper == lower {
                return Err(call.fail(format!(
                    "`images` pairs `{upper_name}` with itself, but a row of resistors' tap \
                     stands on one side ({}), so it can't be its own top-to-bottom image",
                    ra.tap.str().unwrap_or("down")
                )));
            }
            if ra.right.is_some() || rb.right.is_some() {
                let bad = if ra.right.is_some() {
                    upper_name
                } else {
                    lower_name
                };
                return Err(call.fail(format!(
                    "`images` pairs `{bad}`, a row of resistors with an axis (`|`), top to bottom: \
                     a row of resistors with an axis mirrors its resistors left to right, and \
                     each resistor is drawn once"
                )));
            }
            if ra.tap == rb.tap {
                let tap = ra.tap.str().unwrap_or("down");
                let (other, inward, outward) = if tap == "down" {
                    ("up", lower_name, upper_name)
                } else {
                    ("down", upper_name, lower_name)
                };
                return Err(call.fail(format!(
                    "`images` pairs `{upper_name}` and `{lower_name}`, whose taps both stand \
                     {tap}: write `tap = \"{other}\"` on `{inward}` (taps inward) or on \
                     `{outward}` (taps outward)"
                )));
            }
        }
        if subcell && upper != lower && (in_frame || across || recorder.top_to_bottom.is_none()) {
            let extra = if is_resistor(row_a) {
                "or use an axis (`|`) in a row of resistors"
            } else {
                "or use an axis (`|`) in a row of capacitor units"
            };
            let message = if in_frame {
                format!(
                    "`images` makes `{upper_name}` and `{lower_name}` each other's images in a \
                     subcell of frames side by side: a subcell with several frames has no single \
                     top-to-bottom axis; draw the two rows in a single-frame subcell with \
                     `top_to_bottom()` before `place_rows(...)`, in the block's own layout, {extra}"
                )
            } else if across {
                format!(
                    "`images` makes `{upper_name}` and `{lower_name}` each other's images under \
                     `half_turn` in a subcell: a `half_turn` turns the two rows across the \
                     vertical axis as well as top to bottom, not a horizontal reflection \
                     (`mirror_y`); pair them with `mirror_y` (the default 2-tuple) after calling \
                     `top_to_bottom(...)` before `place_rows(...)`, draw the two rows in the \
                     block's own layout, {extra}"
                )
            } else {
                format!(
                    "`images` makes `{upper_name}` and `{lower_name}` each other's images in a \
                     subcell without `top_to_bottom()`: pairing passive rows top to bottom in a \
                     subcell requires calling `top_to_bottom(...)` before `place_rows(...)` so \
                     its fill and recorded axis height mirror top to bottom; call \
                     `top_to_bottom()` before `place_rows(...)`, draw the two rows in the block's \
                     own layout, {extra}"
                )
            };
            return Err(call.fail(message));
        }
        if found.iter().any(|img| img.a == upper && img.b == lower) {
            return Err(call.fail(if upper == lower {
                format!("`images` names `{upper_name}` twice")
            } else {
                format!("`images` pairs `{upper_name}` and `{lower_name}` twice")
            }));
        }
        for (idx, name, other) in [
            (upper, upper_name, lower_name),
            (lower, lower_name, upper_name),
        ] {
            if let Some(prev) = found.iter().find(|img| img.a == idx || img.b == idx) {
                let prev_other = if prev.a == idx { prev.b } else { prev.a };
                let prev_name = &recorder.rows[row_indices[prev_other]].name;
                return Err(call.fail(format!(
                    "`images` pairs `{name}` with `{other}`, and paired it with `{prev_name}` \
                     already: each row stands in at most one pair of `images`"
                )));
            }
        }
        found.push(RowImage {
            a: upper,
            b: lower,
            across,
        });
    }
    Ok(found)
}

/// What `top_to_bottom` and `axis`, `given`, ask of a frame of the rows of
/// `row_indices` among `recorder`'s, which `images` pairs: None where
/// `top_to_bottom` isn't `True`; else its axis height's source
/// (`FrameAxis`): the rail of the frame that `axis` names, a correspondence
/// that it names, which is no row of the frame and which the checks after
/// the run hold to a `mirror_y` that the script made ([`check`]), or,
/// without `axis`, the frame's `images`. Refused at the call: a
/// `top_to_bottom` that is no bool, an `axis` that is no row and no str or is given
/// without `top_to_bottom = True`, a row of another frame or of the frame that
/// is no rail, a row's name as a str, and `top_to_bottom = True` with neither `axis` nor `images`,
/// as nothing would establish the height and none is guessed (the user's
/// decision 6 of proposals/done/frame_fill.md).
fn axis_in(
    call: &Call,
    given: (Option<Value>, Option<Value>),
    recorder: &Recorder,
    row_indices: &[usize],
    images: &[RowImage],
) -> starlark::Result<Option<FrameAxis>> {
    let (top_to_bottom, axis) = given;
    let mirrored = match top_to_bottom {
        None => false,
        Some(value) => value.unpack_bool().ok_or_else(|| {
            call.fail(format!(
                "`top_to_bottom` is {}: True asks for the frame's fill mirrored top to bottom \
                 about its axis height, False or leaving it out doesn't",
                described(value)
            ))
        })?,
    };
    let axis = match axis {
        None => None,
        Some(value) => Some(AxisNamed::of(
            call,
            value,
            "a rail of the frame, a `mirror_y` correspondence's name, or a row of cells whose \
             subcell is its own image top to bottom, whose height the frame's fill is mirrored \
             about",
        )?),
    };
    if !mirrored {
        return match axis {
            Some(axis) => Err(call.fail(format!(
                "`axis` names `{}`, but `top_to_bottom` isn't True: `axis` names the source of \
                 the axis height about which `top_to_bottom = True` mirrors the frame's fill",
                axis.name()
            ))),
            None => Ok(None),
        };
    }
    let Some(axis) = axis else {
        if images.is_empty() {
            return Err(call.fail(
                "`top_to_bottom = True` is given with neither `axis` nor `images`, so nothing \
                 establishes the height about which the frame's fill is mirrored: name a rail of \
                 the frame on its axis, or a `mirror_y` correspondence, as `axis`, or pair its \
                 rows of a capacitor or of resistors as `images`, whose midpoints give it",
            ));
        }
        return Ok(Some(FrameAxis::Images));
    };
    axis_row(&axis, row_indices.iter().map(|&r| &recorder.rows[r]))
        .map(Some)
        .map_err(|words| call.fail(words))
}

/// What `axis` names, a row by its value or a correspondence by its name.
#[derive(Clone, Debug)]
pub(crate) enum AxisNamed {
    Row(String),
    Correspondence(String),
}

impl AxisNamed {
    /// What `value`, the argument `axis`, names: `wanted` says what it takes.
    pub fn of(call: &Call, value: Value, wanted: &str) -> starlark::Result<AxisNamed> {
        if let Some(row) = RowValue::from_value(value) {
            return Ok(AxisNamed::Row(row.name.clone()));
        }
        match value.unpack_str() {
            Some(name) => Ok(AxisNamed::Correspondence(name.to_string())),
            None => Err(call.fail(format!("`axis` is {}: {wanted}", described(value)))),
        }
    }

    /// The name of the row or the correspondence.
    pub fn name(&self) -> &str {
        match self {
            AxisNamed::Row(name) | AxisNamed::Correspondence(name) => name,
        }
    }
}

/// What `axis`, a row among `rows`, a frame's, or a correspondence, takes
/// the frame's axis height from (`FrameAxis`): a rail's centre; a row of
/// cells that places one subcell alone, the height that the subcell's cell
/// records as its own image top to bottom, where the row places it; or a
/// correspondence's centre. Refused, in these words: a row that the frame
/// hasn't, or one of its rows by its name; any other row, a row of cells
/// that places none, or another cell beside it, and one that turns its
/// subcell a quarter, which lays the subcell's axis across.
pub(crate) fn axis_row<'r>(
    axis: &AxisNamed,
    mut rows: impl Iterator<Item = &'r crate::recorder::Declared>,
) -> Result<FrameAxis, String> {
    let row = rows.find(|row| row.name == axis.name());
    let axis = match (axis, row) {
        (AxisNamed::Correspondence(name), Some(_)) => {
            return Err(format!(
                "`axis` is the str {name:?}, a row's name: pass the row itself, the value that \
                 the call which names it gave, as a str names a `mirror_y` correspondence"
            ));
        }
        (AxisNamed::Row(name), None) => {
            return Err(format!(
                "`axis` is the row `{name}`, which is no row of the frame"
            ));
        }
        (axis, _) => axis.name(),
    };
    match row {
        None => Ok(FrameAxis::Correspondence(axis.to_string())),
        Some(row) if matches!(row.row, Native::Cell(CellRow::Taps(_))) => {
            Ok(FrameAxis::Rail(axis.to_string()))
        }
        Some(row) if matches!(row.row, Native::Instances(_)) => {
            let Native::Instances(cells) = &row.row else {
                unreachable!("a row of cells");
            };
            let says = "`axis` names a rail, a `mirror_y` correspondence, or a row of cells that \
                        places a subcell alone whose own layout is its own image top to bottom, \
                        whose axis height its cell records";
            if row.subcells.len() != 1 || cells.names().len() != 1 {
                return Err(format!(
                    "`axis` names `{axis}`, a row of cells that places {}: {says}",
                    if row.subcells.is_empty() {
                        "no subcell"
                    } else {
                        "other cells beside its subcell"
                    }
                ));
            }
            if let Some((_, turn)) = cells.turned.iter().find(|(_, t)| t.rem_euclid(180) == 90) {
                return Err(format!(
                    "`axis` names `{axis}`, whose subcell is turned by {turn}, which lays the \
                     subcell's own axis across, where no height can stand on it: turn it 180, \
                     or not at all, or establish the axis height otherwise"
                ));
            }
            Ok(FrameAxis::Cells(axis.to_string()))
        }
        Some(row) => Err(format!(
            "`axis` names `{axis}`, a {} of the frame, not a rail or a row of cells: the frame's \
             fill is mirrored about the centre of a rail, about a `mirror_y` correspondence's \
             centre, or about the axis of a subcell that is its own image top to bottom",
            row_kind(&row.row)
        )),
    }
}

/// The frame that holds the row of index `row` among `recorder`'s, if one
/// does.
fn frame_of(recorder: &Recorder, row: usize) -> Option<&FrameStated> {
    recorder.frames.iter().find(|f| f.rows.contains(&row))
}

/// The frame that holds the gap of index `gap` among `recorder`'s, if one
/// does.
fn frame_of_gap(recorder: &Recorder, gap: usize) -> Option<&FrameStated> {
    recorder.frames.iter().find(|f| f.gaps.contains(&gap))
}

/// What `place_rows` places of `items`, its list, `gaps` and `align`: rows,
/// one frame of no name, with the gaps between them and no alignment; or
/// frames, two or more, with the gaps between them and their alignment,
/// which frames side by side state. Refused: a list of neither, or of both,
/// a row or a frame twice, a row or a gap that a frame holds given beside
/// its frames, one frame, and an alignment of one frame or none of
/// several.
pub(crate) fn placing(
    call: &Call,
    items: &[Value],
    gaps: Option<Value>,
    align: Option<Value>,
    images: Option<Value>,
) -> starlark::Result<Placing> {
    let layout = Layout::of(call.host);
    let recorder = layout.recorder.borrow();
    // Frames where it holds any, else rows, which a list of neither is
    // refused as.
    let frames = items
        .iter()
        .any(|item| FrameValue::from_value(*item).is_some());
    for item in items {
        let row = RowValue::from_value(*item).is_some();
        match (frames, row, FrameValue::from_value(*item).is_some()) {
            (false, false, _) => {
                return Err(call.fail(format!("`rows` holds {}: {ROWS}", described(*item))));
            }
            (true, true, _) => {
                return Err(call.fail(format!(
                    "`rows` holds rows and frames: {PLACED}, as a frame's rows stand in it, \
                     beside the other frames"
                )));
            }
            (true, false, false) => {
                return Err(call.fail(format!("`rows` holds {}: {PLACED}", described(*item))));
            }
            _ => {}
        }
    }
    if !frames {
        let mut taken: Vec<usize> = Vec::new();
        for item in items {
            let Some(row) = RowValue::from_value(*item) else {
                continue;
            };
            if taken.contains(&row.index) {
                return Err(call.fail(format!("`rows` holds the row `{}` twice", row.name)));
            }
            if let Some(frame) = frame_of(&recorder, row.index) {
                return Err(call.fail(format!(
                    "`rows` holds the row `{}`, which the frame `{}` holds, at line {}: a frame's \
                     rows stand in its frame, which `place_rows` takes with the frames beside it",
                    row.name,
                    frame.name,
                    call.line(&frame.place)
                )));
            }
            taken.push(row.index);
        }
        if taken.is_empty() {
            return Err(call.fail(format!("`rows` holds no row: {ROWS}, one or more")));
        }
        let gaps = gaps_in(call, gaps)?;
        if align.is_some() {
            return Err(call.fail(
                "`align` is given for rows: frames side by side stand aligned, and one frame of \
                 rows has none to stand level with",
            ));
        }
        for &gap in &gaps {
            if let Some(frame) = frame_of_gap(&recorder, gap) {
                let stated = &recorder.gaps[gap];
                return Err(call.fail(format!(
                    "`gaps` holds the gap between `{}` and `{}`, which the frame `{}` holds, at \
                     line {}",
                    stated.a,
                    stated.b,
                    frame.name,
                    call.line(&frame.place)
                )));
            }
        }
        let images = images_in(
            call,
            images,
            &recorder,
            &taken,
            "`place_rows`' list",
            layout.subcell,
            false,
        )?;
        return Ok(Placing {
            frames: vec![Laid {
                name: String::new(),
                rows: taken,
                gaps,
                images,
                list: "`place_rows`' list".to_string(),
                gaps_words: "`place_rows`' `gaps`".to_string(),
                place: None,
            }],
            between: Vec::new(),
            align: None,
        });
    }
    if images.is_some() {
        return Err(call.fail(
            "`images` is given for frames: each frame's `images` pair rows of that frame; state \
             `images = ...` on each `frame(...)`",
        ));
    }
    let mut laid: Vec<Laid> = Vec::new();
    let mut taken: Vec<usize> = Vec::new();
    for item in items {
        let Some(frame) = FrameValue::from_value(*item) else {
            continue;
        };
        if taken.contains(&frame.index) {
            return Err(call.fail(format!("`rows` holds the frame `{}` twice", frame.name)));
        }
        taken.push(frame.index);
        let stated = &recorder.frames[frame.index];
        laid.push(Laid {
            name: stated.name.clone(),
            rows: stated.rows.clone(),
            gaps: stated.gaps.clone(),
            images: stated.images.clone(),
            list: format!("the frame `{}`'s list", stated.name),
            gaps_words: format!("the frame `{}`'s `gaps`", stated.name),
            place: Some(stated.place.clone()),
        });
    }
    if laid.len() == 1 {
        return Err(call.fail(format!(
            "`rows` holds one frame, `{}`: a layout of one frame is its rows, which \
             `place_rows` takes as a list, and frames stand two or more side by side",
            laid[0].name
        )));
    }
    let gaps = gaps_in(call, gaps)?;
    for &gap in &gaps {
        if let Some(frame) = frame_of_gap(&recorder, gap) {
            let stated = &recorder.gaps[gap];
            return Err(call.fail(format!(
                "`gaps` holds the gap between `{}` and `{}`, which the frame `{}` holds, at line \
                 {}: `place_rows`' `gaps` are the gaps between its frames",
                stated.a,
                stated.b,
                frame.name,
                call.line(&frame.place)
            )));
        }
    }
    let Some(align) = align else {
        return Err(call.fail(format!(
            "`place_rows` takes `align = ` of frames, which is left out: {ALIGN}, as frames side \
             by side stand level"
        )));
    };
    let align = match (
        align.unpack_str(),
        TupleRef::from_value(align),
        ListRef::from_value(align),
    ) {
        (Some(edge), _, _) => FrameAlign::Legacy(Given::Str(edge.to_string())),
        (_, Some(tuple), _) => align_items(call, &recorder, &laid, tuple.content(), align)?,
        (_, _, Some(list)) => align_items(call, &recorder, &laid, list.content(), align)?,
        _ => return Err(call.fail(format!("`align` is {}: {ALIGN}", described(align)))),
    };
    Ok(Placing {
        frames: laid,
        between: gaps,
        align: Some(align),
    })
}

/// Parses `align` tuple/list items for multi-frame `place_rows`: rows alone
/// are `Declarations.align`, while any entry holding a pre-placement line
/// expression (`landmark_of(...)`, `midline(rail)`) builds exact quarter-nm
/// `Declarations.align_links`.
fn align_items(
    call: &Call,
    recorder: &Recorder,
    frames: &[Laid],
    items: &[Value],
    align: Value,
) -> starlark::Result<FrameAlign> {
    if !(items.iter()).any(|item| LineValue::from_value(*item).is_some()) {
        let names: starlark::Result<Vec<Given>> = items
            .iter()
            .map(|item| {
                Ok(Given::Str(row_among(
                    call,
                    "align",
                    *item,
                    ALIGN,
                    &recorder.rows,
                )?))
            })
            .collect();
        return Ok(FrameAlign::Legacy(Given::Tuple(names?)));
    }
    if items.len() != frames.len() {
        return Err(call.fail(format!(
            "`align` has {} entries for {} frames: provide one horizontal alignment line per \
             frame, left to right",
            items.len(),
            frames.len()
        )));
    }
    let mut anchors: Vec<AlignAnchor> = Vec::with_capacity(frames.len());
    for (frame, item) in frames.iter().zip(items.iter()) {
        anchors.push(align_anchor_for(
            call, recorder, frames, frame, *item, align,
        )?);
    }
    let first = anchors[0].clone();
    let links = anchors
        .into_iter()
        .enumerate()
        .skip(1)
        .map(|(k, anchor)| AlignLink {
            frame: i32::try_from(k).unwrap_or(i32::MAX),
            reference: 0,
            anchor: MessageField::some(anchor),
            ref_anchor: MessageField::some(first.clone()),
            ..Default::default()
        })
        .collect();
    Ok(FrameAlign::Links(links))
}

fn frame_has_row(recorder: &Recorder, frame: &Laid, name: &str) -> bool {
    frame
        .rows
        .iter()
        .any(|&idx| recorder.rows[idx].name == name)
}

fn find_instance_in_frame(
    recorder: &Recorder,
    frame: &Laid,
    instance: &str,
    subcell: bool,
) -> Option<String> {
    for &idx in &frame.rows {
        let decl = &recorder.rows[idx];
        if subcell {
            if decl.subcells.iter().any(|s| s.name == instance) {
                return Some(decl.name.clone());
            }
        } else if let Native::Instances(cells) = &decl.row
            && !decl.subcells.iter().any(|s| s.name == instance)
            && cells.names().iter().any(|n| n == instance)
        {
            return Some(decl.name.clone());
        }
    }
    None
}

fn align_anchor_for(
    call: &Call,
    recorder: &Recorder,
    frames: &[Laid],
    frame: &Laid,
    item: Value,
    align: Value,
) -> starlark::Result<AlignAnchor> {
    if let Some(row) = RowValue::from_value(item) {
        if !frame.rows.contains(&row.index) {
            return Err(call.fail(format!(
                "`align` names row `{}` for frame `{}`, but `{}` is not in frame `{}`",
                row.name, frame.name, row.name, frame.name
            )));
        }
        return Ok(AlignAnchor {
            kind: EnumValue::from(align_anchor::Kind::ROW),
            row: row.name.clone(),
            ..Default::default()
        });
    }
    if let Some(lv) = LineValue::from_value(item) {
        match &lv.0 {
            ScriptLine::Landmark { name, .. } => {
                return Err(call.fail(format!(
                    "`align` cannot use local `landmark({name:?})` in `place_rows`: `landmarks` \
                     is only defined in the returned `interface(...)`; pass the available \
                     pre-placement line expression (such as `landmark_of(...)` or a rail) directly"
                )));
            }
            ScriptLine::Axis { correspondence, .. } => {
                return Err(call.fail(format!(
                    "`align` cannot use `axis({correspondence:?})` before `place_rows`: \
                     correspondences are created after placement; pass a pre-placement line \
                     expression (`landmark_of(...)`, a rail, or a row)"
                )));
            }
            ScriptLine::LandmarkOf { target, name, .. } => {
                let (inst, is_subcell) = match target {
                    ScriptLandmarkTarget::Instance(i) => (i, false),
                    ScriptLandmarkTarget::Subcell(i) => (i, true),
                };
                if let Some(row_name) = find_instance_in_frame(recorder, frame, inst, is_subcell) {
                    return Ok(AlignAnchor {
                        kind: EnumValue::from(align_anchor::Kind::LANDMARK),
                        row: row_name,
                        instance: inst.clone(),
                        landmark: name.clone(),
                        ..Default::default()
                    });
                }
                if let Some(other) = frames
                    .iter()
                    .find(|f| find_instance_in_frame(recorder, f, inst, is_subcell).is_some())
                {
                    return Err(call.fail(format!(
                        "`align` places `landmark_of({inst:?}, {name:?})` at frame `{}`, but \
                         `{inst}` belongs to frame `{}`",
                        frame.name, other.name
                    )));
                }
                if !is_subcell {
                    if frames
                        .iter()
                        .any(|f| find_instance_in_frame(recorder, f, inst, true).is_some())
                    {
                        return Err(call.fail(format!(
                            "`align` uses `landmark_of({inst:?}, {name:?})`, but `{inst}` is a \
                             private subcell, not a direct schematic instance: pass the \
                             `subcell(...)` handle, parameterless subcell function, or row handle \
                             instead of a string"
                        )));
                    }
                    let layout = Layout::of(call.host);
                    if let Some((sub_row, sub_name)) =
                        crate::interface::intervening_subcell_for_instance(
                            layout.inputs,
                            recorder,
                            inst,
                        )
                    {
                        let lm_hint =
                            crate::interface::subcell_landmarks_hint(layout.inputs, &sub_name)
                                .map(|lms| format!(" (available landmarks on `{sub_name}`: {lms})"))
                                .unwrap_or_default();
                        return Err(call.fail(format!(
                            "`align` cannot reach through private subcell `{sub_name}` placed in \
                             row `{sub_row}` to inner instance {inst:?}: use \
                             `landmark_of({sub_row}, \"<landmark>\")` or pass the subcell handle \
                             instead{lm_hint}"
                        )));
                    }
                }
                return Err(call.fail(format!(
                    "`align` names `landmark_of({inst:?}, {name:?})` for frame `{}`, but `{inst}` \
                     is not placed in frame `{}`",
                    frame.name, frame.name
                )));
            }
            ScriptLine::Midline { first, second, .. } => {
                let rail_anchor = |src: &ScriptMidlineSource| -> starlark::Result<AlignAnchor> {
                    match src {
                        ScriptMidlineSource::Rail { row } => {
                            if !frame_has_row(recorder, frame, row) {
                                return Err(call.fail(format!(
                                    "`align` names rail `{row}` for frame `{}`, but `{row}` is \
                                     not in frame `{}`",
                                    frame.name, frame.name
                                )));
                            }
                            Ok(AlignAnchor {
                                kind: EnumValue::from(align_anchor::Kind::ROW),
                                row: row.clone(),
                                ..Default::default()
                            })
                        }
                        ScriptMidlineSource::Segment { thing, .. } => Err(call.fail(format!(
                            "`align` cannot use segment `{}`: routed wires are not yet placed",
                            thing.name
                        ))),
                        ScriptMidlineSource::ChildSite { site } => Err(call.fail(format!(
                            "`align` cannot use placed site {site} before `place_rows`: publish \
                             a child landmark and pass `landmark_of({:?}, \"<landmark>\")`",
                            site.instance
                        ))),
                        ScriptMidlineSource::PinSet { set } => {
                            if !frame_has_row(recorder, frame, &set.row) {
                                return Err(call.fail(format!(
                                    "`align` names row `{}` for frame `{}`, but `{}` is not in \
                                     frame `{}`",
                                    set.row, frame.name, set.row, frame.name
                                )));
                            }
                            Ok(AlignAnchor {
                                kind: EnumValue::from(align_anchor::Kind::CONTACT_SET),
                                row: set.row.clone(),
                                contact_set: MessageField::some(rows::messages::pins_message(set)),
                                ..Default::default()
                            })
                        }
                    }
                };
                let a1 = rail_anchor(first)?;
                match second {
                    None => return Ok(a1),
                    Some(s2) => {
                        let a2 = rail_anchor(s2)?;
                        return Ok(AlignAnchor {
                            kind: EnumValue::from(align_anchor::Kind::MIDLINE_PAIR),
                            row: a1.row.clone(),
                            first: MessageField::some(a1),
                            second: MessageField::some(a2),
                            ..Default::default()
                        });
                    }
                }
            }
        }
    }
    Err(call.fail(format!(
        "`align` is {}: {ALIGN}, and holds {}",
        align.to_repr(),
        described(item)
    )))
}

/// The gaps between the neighbours of `names`, a frame's rows' or the
/// frames', that the gaps of `gaps` state among `recorder`'s, by their
/// indices, every other `auto`, at least 0 nm, where one states any, none
/// where none does; each with its source, the script's file and the line of
/// the word that states it, "" of one that none states, as Stick's front
/// end writes a diagram's gap statement's (`StatedGap.source`). Each refused
/// at its word where it names `what`, "row" or "frame", that `list` doesn't
/// hold, two that aren't neighbours there, or a gap stated twice.
pub(crate) fn stated_gaps(
    call: &Call,
    recorder: &Recorder,
    names: &[&str],
    gaps: &[usize],
    (what, list): (&str, &str),
) -> starlark::Result<Vec<(StatedGap, String)>> {
    let host = call.host;
    let file = Layout::of(call.host).inputs.file();
    let mut stated: Vec<(StatedGap, String)> = Vec::new();
    let mut first: std::collections::BTreeMap<usize, Place> = std::collections::BTreeMap::new();
    for &index in gaps {
        let gap = &recorder.gaps[index];
        let Some(value) = &gap.gap else {
            continue;
        };
        if gap.of != what {
            return Err(host.fail(
                &gap.place,
                format!(
                    "`{}` is between the {}s `{}` and `{}`, and stands among the gaps between \
                     {what}s",
                    gap.word, gap.of, gap.a, gap.b
                ),
            ));
        }
        let at = |name: &str| names.iter().position(|n| *n == name);
        let (x, y) = match (at(&gap.a), at(&gap.b)) {
            (Some(x), Some(y)) => (x, y),
            (None, _) | (_, None) => {
                let missing = if at(&gap.a).is_none() { &gap.a } else { &gap.b };
                return Err(host.fail(
                    &gap.place,
                    format!(
                        "`{}` names `{missing}`, which is no {what} of {list}",
                        gap.word
                    ),
                ));
            }
        };
        if x.abs_diff(y) != 1 {
            return Err(host.fail(
                &gap.place,
                format!(
                    "`{}` names `{}` and `{}`, which aren't neighbours in {list}",
                    gap.word, gap.a, gap.b
                ),
            ));
        }
        let upper = x.min(y);
        if let Some(earlier) = first.get(&upper) {
            return Err(host.fail(
                &gap.place,
                format!(
                    "the gap between `{}` and `{}` is stated twice, first at line {}",
                    names[upper],
                    names[upper + 1],
                    call.line(earlier)
                ),
            ));
        }
        first.insert(upper, gap.place.clone());
        if stated.is_empty() {
            stated = vec![(StatedGap::AtLeast(0), String::new()); names.len() - 1];
        }
        stated[upper] = (value.clone(), format!("{file}:{}", call.line(&gap.place)));
    }
    Ok(stated)
}

/// The frames' words.
#[starlark_module]
pub(crate) fn frame_words(builder: &mut GlobalsBuilder) {
    /// A frame of rows named `name`, `rows` from the top down, with the
    /// gaps between them that `gaps` states, the others `auto`, and the
    /// pairs of its capacitor rows that `images` states as each other's
    /// images top to bottom (`mirror_y` or `half_turn`), which `place_rows`
    /// places beside the frames that it takes with it, about an axis of its
    /// own (Python's `frame` of `Layout.place_frames`, a diagram's `frame`):
    /// it states nothing until `place_rows` takes it. `top_to_bottom = True`
    /// asks for its strip's fill mirrored top to bottom about its axis
    /// height, which `axis` names the source of, a rail of the frame or a
    /// `mirror_y` correspondence's name, or, without it, the frame's
    /// `images` give ([`axis_in`]).
    fn frame<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] rows: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "frame")?;
        before_placement(&call, "frame", "declares a frame of rows", "declare")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(
            &call,
            "frame",
            &keywords,
            &["gaps", "images", "top_to_bottom", "axis"],
        )?;
        let name = str_of(&call, "name", name, "a frame's name, a str")?.to_string();
        let Some(list) = ListRef::from_value(rows) else {
            return Err(call.fail(format!("`rows` is {}: {ROWS}", described(rows))));
        };
        let mut taken: Vec<usize> = Vec::new();
        for item in list.content() {
            let Some(row) = RowValue::from_value(*item) else {
                return Err(call.fail(format!("`rows` holds {}: {ROWS}", described(*item))));
            };
            if taken.contains(&row.index) {
                return Err(call.fail(format!("`rows` holds the row `{}` twice", row.name)));
            }
            taken.push(row.index);
        }
        let named = Given::Str(name.clone());
        declared::check_frame(&named, taken.len())
            .map_err(|wrong| refused(&call, &declared::frame_call(&named), wrong))?;
        let gaps = gaps_in(&call, keywords.given("gaps"))?;
        let layout = Layout::of(call.host);
        let index = {
            let mut recorder = layout.recorder.borrow_mut();
            if let Some(first) = recorder.frames.iter().find(|f| f.name == name) {
                return Err(call.fail(format!(
                    "the frame `{name}` is declared twice, first at line {}",
                    call.line(&first.place)
                )));
            }
            for &row in &taken {
                if let Some(other) = frame_of(&recorder, row) {
                    return Err(call.fail(format!(
                        "`rows` holds the row `{}`, which the frame `{}` holds already, at line \
                         {}: a row stands in one frame",
                        recorder.rows[row].name,
                        other.name,
                        call.line(&other.place)
                    )));
                }
            }
            for &gap in &gaps {
                if let Some(other) = frame_of_gap(&recorder, gap) {
                    let stated = &recorder.gaps[gap];
                    return Err(call.fail(format!(
                        "`gaps` holds the gap between `{}` and `{}`, which the frame `{}` holds \
                         already, at line {}",
                        stated.a,
                        stated.b,
                        other.name,
                        call.line(&other.place)
                    )));
                }
            }
            let images = images_in(
                &call,
                keywords.given("images"),
                &recorder,
                &taken,
                &format!("the frame `{name}`'s list"),
                layout.subcell,
                true,
            )?;
            let top_to_bottom = axis_in(
                &call,
                (keywords.given("top_to_bottom"), keywords.given("axis")),
                &recorder,
                &taken,
                &images,
            )?;
            // A frame takes its rows and its gaps, which `place_rows` places
            // where it takes the frame.
            for &row in &taken {
                recorder.rows[row].taken = true;
            }
            for &gap in &gaps {
                recorder.gaps[gap].taken = true;
            }
            recorder.frames.push(FrameStated {
                name: name.clone(),
                rows: taken,
                gaps,
                images,
                top_to_bottom,
                place: call.place.clone(),
                taken: false,
            });
            recorder.frames.len() - 1
        };
        Ok(eval.heap().alloc(FrameValue { name, index }))
    }
}

/// Why `whose` `axis` naming the row of cells `row_name` cannot rely on its
/// subcell's own top-to-bottom axis height: the placed subcell's drawn cell
/// recorded no `twice_axis_y` (or, where no drawn cell is loaded, its part
/// carries `top_to_bottom = false`), so refusing here at the host avoids a
/// late failure at strip draw time. None where the subcell records its own
/// axis height.
fn subcell_axis_problem(
    inputs: &Inputs,
    recorder: &Recorder,
    whose: &str,
    row_name: &str,
) -> Option<String> {
    let row = recorder
        .rows
        .iter()
        .find(|row| row.taken && row.name == row_name)?;
    let [called] = row.subcells.as_slice() else {
        return None;
    };
    let subcell = inputs.subcell(&called.name)?;
    let no_own_axis = || {
        format!(
            "{whose} `axis` names `{row_name}`, whose subcell `{}` declares no top-to-bottom axis \
             of its own: call `top_to_bottom(axis = ...)` (or `top_to_bottom()` with passive row \
             `images`) in `{}`, or establish the axis height otherwise",
            called.name, called.name
        )
    };
    if let Some(library) = subcell.cells.as_option()
        && let Some(geometry) = library.cells.iter().find_map(|c| match &c.body {
            Some(cell_rust_proto::ledare::cell::Body::Geometry(g)) if c.name == library.top => {
                Some(g)
            }
            _ => None,
        })
    {
        if geometry.twice_axis_y.is_some() {
            return None;
        }
        return Some(if !geometry.axis_unsettled.is_empty() {
            format!(
                "{whose} `axis` names `{row_name}`, whose subcell `{}`'s own drawing records no \
                 height: {}",
                called.name, geometry.axis_unsettled
            )
        } else {
            no_own_axis()
        });
    }
    if subcell.part.as_option().is_some_and(|p| !p.top_to_bottom) {
        return Some(no_own_axis());
    }
    None
}

/// Every failure of the checks after the run of what frames state, at its
/// place: a frame that no `place_rows` takes; `top_to_bottom()` of frames
/// side by side, as fill mirroring across the middle row is asked only of a
/// layout of one frame, and a frame among several asks it of its own strip
/// (`frame(..., top_to_bottom = True)`); a frame's `axis` that names no
/// `mirror_y` correspondence that the script made, nor a rail of the frame,
/// nor a row of cells whose subcell declares and records its own
/// top-to-bottom axis height; and `top_to_bottom(axis = ...)` of the block's
/// own layout of one frame (`inputs.part().is_none()`), whose fill is
/// mirrored about its drawn box's middle row, which reads no source: `axis`
/// states a subcell's height, which its cell records for a frame of its
/// placer that relies on it, as Stick refuses a `mirror_y`'s `axis` in the
/// block's own layout of one frame.
pub(crate) fn check(inputs: &Inputs, recorder: &Recorder) -> Vec<Diagnostic> {
    let own = inputs.part().is_none();
    let mut failures = Vec::new();
    for frame in recorder.frames.iter().filter(|f| !f.taken) {
        failures.push(Diagnostic::at(
            &frame.place,
            format!(
                "the frame `{}` is in no `place_rows([...])`: a frame states nothing until \
                 `place_rows` takes it with the frames beside it",
                frame.name
            ),
        ));
    }
    let several = recorder
        .placed
        .as_ref()
        .is_some_and(|placed| placed.declarations.frames.len() > 1);
    if let (true, Some(place)) = (several, &recorder.top_to_bottom) {
        failures.push(Diagnostic::at(
            place,
            "`top_to_bottom()` is stated of frames side by side: fill mirroring across the \
             middle row is asked of one frame of rows; a frame among several asks for its own \
             strip's fill mirrored top to bottom, `frame(..., top_to_bottom = True, axis = ...)`"
                .to_string(),
        ));
    }
    let graph = &recorder.routing.graph;
    // Why `whose` `axis` that names the correspondence `named` names no
    // `mirror_y`, None where it does.
    let unmirrored = |whose: &str, named: &str| -> Option<String> {
        let found = (graph.correspondences.iter()).find(|c| c.name == *named);
        match found {
            Some(c) if c.transform.as_known() == Some(Transform::MIRROR_Y) => None,
            Some(_) => Some(format!(
                "{whose} `axis` names the correspondence `{named}`, which isn't a `mirror_y`: a \
                 frame's fill is mirrored top to bottom about a `mirror_y`'s centre"
            )),
            None => Some(format!(
                "{whose} `axis` names `{named}`, which is neither a row of the frame nor a \
                 correspondence that pairs nodes: name a rail of the frame on its axis, or a \
                 `mirror_y` correspondence"
            )),
        }
    };
    for frame in recorder.frames.iter().filter(|f| f.taken) {
        let whose = format!("the frame `{}`'s", frame.name);
        let words = match &frame.top_to_bottom {
            Some(FrameAxis::Correspondence(named)) => unmirrored(&whose, named),
            Some(FrameAxis::Cells(row)) => subcell_axis_problem(inputs, recorder, &whose, row),
            _ => None,
        };
        if let Some(words) = words {
            failures.push(Diagnostic::at(&frame.place, words));
        }
    }
    // The block's own layout of one frame, whose fill reads no source.
    if let (false, true, Some(place), Some(named)) = (
        several,
        own,
        &recorder.top_to_bottom,
        &recorder.top_to_bottom_axis,
    ) {
        failures.push(Diagnostic::at(
            place,
            format!(
                "`top_to_bottom`'s `axis`, `{}`, gives no height here: the block's own \
                 layout of one frame mirrors its fill about its drawn box's middle row, which \
                 reads no source; `axis` states the height about which a subcell's own layout \
                 is its own image, which its cell records for a frame of its placer that relies \
                 on it: drop it here",
                named.name()
            ),
        ));
        return failures;
    }
    // A script of one frame's `top_to_bottom(axis = ...)`, held to what it
    // names as a frame's `axis` is.
    if let (Some(place), Some(found)) = (&recorder.top_to_bottom, recorder.own_axis()) {
        let words = match found {
            Err(words) => Some(words),
            Ok(FrameAxis::Correspondence(named)) => unmirrored("`top_to_bottom`'s", &named),
            Ok(FrameAxis::Cells(row)) => {
                subcell_axis_problem(inputs, recorder, "`top_to_bottom`'s", &row)
            }
            Ok(_) => None,
        };
        if let Some(words) = words {
            failures.push(Diagnostic::at(place, words));
        }
    }
    failures
}

#[cfg(test)]
#[path = "frames_tests.rs"]
mod tests;
