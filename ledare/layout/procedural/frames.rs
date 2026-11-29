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

use procedural_host::{Call, Diagnostic, Keywords, Place, described, known_keywords, str_of};
use rows::declarations as declared;
use rows::native::StatedGap;
use rows::text::Value as Given;
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use starlark::values::tuple::TupleRef;

use crate::host::Layout;
use crate::recorder::{FrameStated, Recorder};
use crate::rows::{before_placement, refused};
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
const ALIGN: &str = "\"top\", \"bottom\", or a tuple of rows' names, one of each frame, left to \
                     right, whose rails the frames stand level at";

/// One frame as `place_rows` places it: its name, "" of the rows' one
/// frame; its rows and the gaps between them, by their indices among the
/// recorder's; the words that a refusal of a gap or a meet of its names
/// its list and its gaps by; and the call of its `frame`, None of the
/// rows' one frame.
#[derive(Clone, Debug)]
pub(crate) struct Laid {
    pub name: String,
    pub rows: Vec<usize>,
    pub gaps: Vec<usize>,
    pub list: String,
    pub gaps_words: String,
    pub place: Option<Place>,
}

/// What `place_rows` places: its frames, left to right, its list's rows as
/// one frame of no name where it is given rows; the gaps between the
/// frames, by their indices among the recorder's; and the frames'
/// alignment, None for one frame.
#[derive(Clone, Debug)]
pub(crate) struct Placing {
    pub frames: Vec<Laid>,
    pub between: Vec<usize>,
    pub align: Option<Given>,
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
) -> starlark::Result<Placing> {
    let recorder = Layout::of(call.host).recorder.borrow();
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
        return Ok(Placing {
            frames: vec![Laid {
                name: String::new(),
                rows: taken,
                gaps,
                list: "`place_rows`' list".to_string(),
                gaps_words: "`place_rows`' `gaps`".to_string(),
                place: None,
            }],
            between: Vec::new(),
            align: None,
        });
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
        (Some(edge), _, _) => Given::Str(edge.to_string()),
        (_, Some(tuple), _) => names_of(call, tuple.content(), align)?,
        (_, _, Some(list)) => names_of(call, list.content(), align)?,
        _ => return Err(call.fail(format!("`align` is {}: {ALIGN}", described(align)))),
    };
    Ok(Placing {
        frames: laid,
        between: gaps,
        align: Some(align),
    })
}

/// The rows' names of `items`, `align`'s, as the alignment's tuple.
fn names_of(call: &Call, items: &[Value], align: Value) -> starlark::Result<Given> {
    let mut names = Vec::new();
    for item in items {
        let Some(name) = item.unpack_str() else {
            return Err(call.fail(format!(
                "`align` is {}: {ALIGN}, and holds {}",
                align.to_repr(),
                described(*item)
            )));
        };
        names.push(Given::Str(name.to_string()));
    }
    Ok(Given::Tuple(names))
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
    /// gaps between them that `gaps` states, the others `auto`, which
    /// `place_rows` places beside the frames that it takes with it, about
    /// an axis of its own (Python's `frame` of `Layout.place_frames`, a
    /// diagram's `frame`): it states nothing until `place_rows` takes it.
    fn frame<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] rows: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "frame")?;
        before_placement(&call, "frame", "declares a frame of rows", "declare")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "frame", &keywords, &["gaps"])?;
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
                place: call.place.clone(),
                taken: false,
            });
            recorder.frames.len() - 1
        };
        Ok(eval.heap().alloc(FrameValue { name, index }))
    }
}

/// Every failure of the checks after the run of what frames state, at its
/// place: a frame that no `place_rows` takes, and `top_to_bottom` of
/// frames side by side, whose drawing as a whole is no image of itself, as
/// Stick's expansion marks it only of a layout of one frame.
pub(crate) fn check(recorder: &Recorder) -> Vec<Diagnostic> {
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
            "`top_to_bottom` is stated of frames side by side: the drawing is its own image top \
             to bottom as a whole only of one frame of rows, as a diagram's `mirror_y` marks it \
             of one frame alone"
                .to_string(),
        ));
    }
    failures
}

#[cfg(test)]
#[path = "frames_tests.rs"]
mod tests;
