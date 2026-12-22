// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The words of lines: `axis`, `midline`, `landmark` and `landmark_of`, which
//! give a line expression, and `line_at` and `statement`, which put one at a
//! coordinate.

use physical_interface_rust_proto::ledare::Axis as ProtoAxis;
use procedural_host::{Call, Keywords, described, known_keywords, no_keywords, str_of};
use rows::declarations::{CellRow, Pins};
use rows::native::Native;
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::dict::DictRef;
use starlark::values::tuple::UnpackTuple;

use super::declared::{
    DeclValue, LineValue, RunAccessValue, ScriptLandmarkTarget, ScriptLine, ScriptLineCoord,
    ScriptMidlineSource, TrackedDecl, TrackedDeclKind,
};
use super::placed::PlacedSiteValue;
use crate::handles::SegmentValue;
use crate::host::Layout;
use crate::recorder::Recorder;
use crate::values::{PinSetValue, RowValue, SubcellValue};
use crate::words::{int_of, layout_call};

fn unpack_midline_source(
    call: &Call,
    argument: &str,
    value: Value<'_>,
    recorder: &Recorder,
) -> starlark::Result<ScriptMidlineSource> {
    if LineValue::from_value(value).is_some() {
        return Err(call.fail(format!(
            "`{argument}` is a line expression: nested `midline(...)` is not allowed"
        )));
    }
    if let Some(r) = RunAccessValue::from_value(value) {
        return Ok(ScriptMidlineSource::Segment {
            thing: r.thing.clone(),
            expand_whole_run: true,
        });
    }
    if let Some(seg) = SegmentValue::from_value(value) {
        return Ok(ScriptMidlineSource::Segment {
            thing: seg.0.clone(),
            expand_whole_run: false,
        });
    }
    if let Some(row) = RowValue::from_value(value) {
        let Some(decl) = recorder.rows.get(row.index) else {
            return Err(call.fail(format!(
                "`{argument}` references unknown row `{}`",
                row.name
            )));
        };
        if !matches!(decl.row, Native::Cell(CellRow::Taps(_))) {
            return Err(call.fail(format!(
                "`{argument}` is row `{}` ({}), not a `rail(...)`: `midline` accepts segments, \
                 rails, or directed placed sites",
                row.name,
                crate::cells::row_kind(&decl.row)
            )));
        }
        return Ok(ScriptMidlineSource::Rail {
            row: row.name.clone(),
        });
    }
    if let Some(site) = PlacedSiteValue::from_value(value) {
        let has_valid_designated = site
            .site_designated_rect
            .as_ref()
            .is_some_and(|r| r.x0 < r.x1 && r.y0 < r.y1);
        if site.site_orientation == ProtoAxis::AXIS_UNSPECIFIED
            || (!has_valid_designated && !site.is_rectangle)
        {
            return Err(call.fail(format!(
                "`midline` cannot derive a centreline from undirected or bent site {site}: \
                 publish a named landmark on the child block and reference it with \
                 `landmark_of({:?}, \"<landmark>\")`",
                site.instance
            )));
        }
        return Ok(ScriptMidlineSource::ChildSite {
            site: Box::new(site.clone()),
        });
    }
    if let Some(pin_set) = PinSetValue::from_value(value) {
        return Ok(ScriptMidlineSource::PinSet {
            set: Pins {
                row: pin_set.row.clone(),
                half: pin_set.half,
                net: pin_set.net.clone(),
                filter: pin_set.filter.clone(),
            },
        });
    }
    Err(call.fail(format!(
        "`{argument}` is {}: `midline` takes a segment, `run(piece)`, a `rail(...)`, or a \
         directed placed site",
        described(value)
    )))
}

#[starlark_module]
pub(super) fn line_words(builder: &mut GlobalsBuilder) {
    /// Checked mirror symmetry axis by correspondence name (`axis("pre_axis")`).
    fn axis<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "axis")?;
        no_keywords(&call, "axis", kwargs)?;
        let corr = str_of(
            &call,
            "name",
            name,
            "the name of a checked mirror correspondence, a str",
        )?;
        if corr.is_empty() {
            return Err(call.fail("`axis` requires a non-empty mirror correspondence name"));
        }
        Ok(eval.heap().alloc(LineValue(ScriptLine::Axis {
            correspondence: corr.to_string(),
            place: call.place,
        })))
    }

    /// Centreline of one straight conductor/site or midpoint of two parallel ones.
    fn midline<'v>(
        #[starlark(require = pos)] first: Value<'v>,
        #[starlark(args)] more: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "midline")?;
        no_keywords(&call, "midline", kwargs)?;
        let layout = Layout::of(call.host);
        let recorder = layout.recorder.borrow();
        let s1 = unpack_midline_source(&call, "first", first, &recorder)?;
        let s2 = match more.items.as_slice() {
            [] => None,
            [second] => Some(unpack_midline_source(&call, "second", *second, &recorder)?),
            _ => {
                return Err(call.fail("`midline` takes one or two positional arguments"));
            }
        };
        Ok(eval.heap().alloc(LineValue(ScriptLine::Midline {
            first: Box::new(s1),
            second: s2.map(Box::new),
            place: call.place,
        })))
    }

    /// Reference to a local landmark declared in the returned `interface(landmarks = {...})`.
    fn landmark<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "landmark")?;
        no_keywords(&call, "landmark", kwargs)?;
        let lm = str_of(&call, "name", name, "a local landmark name, a str")?;
        if lm.is_empty() || !file_format::is_identifier(lm) {
            return Err(call.fail(format!(
                "`landmark` name {lm:?} must be a non-empty identifier"
            )));
        }
        Ok(eval.heap().alloc(LineValue(ScriptLine::Landmark {
            name: lm.to_string(),
            place: call.place,
        })))
    }

    /// Reference to a placed child block's or private subcell's published
    /// landmark (`landmark_of("XC", "signal")`, `landmark_of(sub, "mid")`,
    /// `landmark_of(sub_row, "mid")`).
    fn landmark_of<'v>(
        #[starlark(require = pos)] target: Value<'v>,
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "landmark_of")?;
        no_keywords(&call, "landmark_of", kwargs)?;
        let resolved_target = if let Some(inst) = target.unpack_str() {
            if inst.is_empty() {
                return Err(call.fail("`landmark_of` instance name must be non-empty"));
            }
            ScriptLandmarkTarget::Instance(inst.to_string())
        } else if let Some(sub) = SubcellValue::from_value(target) {
            ScriptLandmarkTarget::Subcell(sub.0.name.clone())
        } else if let Some(row) = RowValue::from_value(target) {
            let layout = Layout::of(call.host);
            let recorder = layout.recorder.borrow();
            let Some(decl) = recorder.rows.get(row.index) else {
                return Err(call.fail(format!(
                    "`landmark_of` references unknown row `{}`",
                    row.name
                )));
            };
            if let Native::Instances(cells) = &decl.row {
                let names = cells.names();
                match names.as_slice() {
                    [only] => {
                        if decl.subcells.iter().any(|s| s.name == *only) {
                            ScriptLandmarkTarget::Subcell(only.clone())
                        } else {
                            ScriptLandmarkTarget::Instance(only.clone())
                        }
                    }
                    _ => {
                        return Err(call.fail(format!(
                            "`landmark_of` row `{}` holds {} cells: pass the specific instance \
                             name string or subcell handle instead",
                            row.name,
                            names.len()
                        )));
                    }
                }
            } else {
                return Err(call.fail(format!(
                    "`landmark_of` row `{}` ({}) does not place a single block instance or \
                     private subcell",
                    row.name,
                    crate::cells::row_kind(&decl.row)
                )));
            }
        } else {
            let wanted = "a direct schematic instance name (str), a `subcell(...)` call, a \
                          parameterless subcell function, or a row handle";
            let sub_name =
                crate::cells::subcell_handle_name(&call, "target", target, wanted, eval)?;
            ScriptLandmarkTarget::Subcell(sub_name)
        };
        let lm = str_of(&call, "name", name, "a child landmark name, a str")?;
        if lm.is_empty() || !file_format::is_identifier(lm) {
            return Err(call.fail(format!(
                "`landmark_of` landmark name {lm:?} must be a non-empty identifier"
            )));
        }
        Ok(eval.heap().alloc(LineValue(ScriptLine::LandmarkOf {
            target: resolved_target,
            name: lm.to_string(),
            place: call.place,
        })))
    }

    /// Line position assertion/constraint (`line_at(line, *, x = ... | y = ...)`).
    fn line_at<'v>(
        #[starlark(require = pos)] line: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "line_at")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "line_at", &keywords, &["x", "y"])?;
        let Some(lv) = LineValue::from_value(line) else {
            let hint = if line.unpack_str().is_some() {
                " (a bare string is not a line; use `landmark(...)`, `axis(...)`, `midline(...)`, \
                 or `landmark_of(...)`)"
            } else {
                ""
            };
            return Err(call.fail(format!(
                "`line_at` line argument is {}: expected a line expression{hint}",
                described(line)
            )));
        };
        let has_x = keywords.get("x").is_some();
        let has_y = keywords.get("y").is_some();
        if has_x == has_y {
            return Err(call.fail(
                "`line_at` requires exactly one of `x = ...` or `y = ...` (even if its value is \
                 None)",
            ));
        }
        let (coord, raw) = if let Some(v) = keywords.get("x") {
            (ScriptLineCoord::X, v)
        } else {
            (ScriptLineCoord::Y, keywords.get("y").expect("checked"))
        };
        let value = if raw.is_none() {
            None
        } else {
            Some(int_of(
                &call,
                coord.word(),
                raw,
                "a coordinate in nm, an int",
            )?)
        };
        let layout = Layout::of(call.host);
        let id = {
            let mut recorder = layout.recorder.borrow_mut();
            let id = recorder.interface_decls.len();
            recorder.interface_decls.push(TrackedDecl {
                kind: TrackedDeclKind::LineAt {
                    line: Box::new(lv.0.clone()),
                    coord,
                    value,
                },
                place: call.place,
                consumers: Vec::new(),
            });
            id
        };
        Ok(eval.heap().alloc(DeclValue {
            id,
            word: "line_at",
        }))
    }

    /// Record a local `line_at(...)` position statement (accepts ONLY `line_at`).
    fn statement<'v>(
        #[starlark(require = pos)] position: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "statement")?;
        no_keywords(&call, "statement", kwargs)?;
        let Some(decl) = DeclValue::from_value(position) else {
            return Err(call.fail(format!(
                "`statement` accepts only a `line_at(...)` declaration, not {}",
                described(position)
            )));
        };
        if decl.word != "line_at" {
            return Err(call.fail(format!(
                "`statement` accepts only `line_at(...)`, not `{}()`: place `{}()` inside the \
                 returned `interface(...)`",
                decl.word, decl.word
            )));
        }
        let layout = Layout::of(call.host);
        {
            let mut recorder = layout.recorder.borrow_mut();
            recorder.interface_decls[decl.id]
                .consumers
                .push(call.place.clone());
            recorder.local_line_statements.push((decl.id, call.place));
        }
        Ok(Value::new_none())
    }
}
