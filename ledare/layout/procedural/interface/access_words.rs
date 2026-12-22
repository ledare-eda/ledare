// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The words that say where a port is met: `site`, `run` and `union`, and how
//! every word that takes an access expression reads one.

use circuit_references::Leaf;
use procedural_host::{Call, described, no_keywords, str_of};
use rows::declarations::{CellRow, Pins};
use rows::native::Native;
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::dict::DictRef;
use starlark::values::tuple::UnpackTuple;

use super::declared::{RunAccessValue, ScriptAccessLeaf, UnionAccessValue};
use super::placed::{PlacedSiteValue, SiteRefValue};
use crate::handles::{SegmentValue, TerminalValue, thing_of};
use crate::host::Layout;
use crate::recorder::Recorder;
use crate::values::{PinSetValue, RowValue};
use crate::words::layout_call;

pub(super) fn unpack_access_leaves(
    call: &Call,
    argument: &str,
    value: Value<'_>,
    recorder: &Recorder,
    out: &mut Vec<ScriptAccessLeaf>,
) -> starlark::Result<()> {
    if let Some(u) = UnionAccessValue::from_value(value) {
        out.extend(u.leaves.iter().cloned());
        return Ok(());
    }
    if let Some(r) = RunAccessValue::from_value(value) {
        out.push(ScriptAccessLeaf::Segment {
            thing: r.thing.clone(),
            expand_whole_run: true,
            place: r.place.clone(),
        });
        return Ok(());
    }
    if let Some(seg) = SegmentValue::from_value(value) {
        out.push(ScriptAccessLeaf::Segment {
            thing: seg.0.clone(),
            expand_whole_run: false,
            place: call.place.clone(),
        });
        return Ok(());
    }
    if let Some(site) = PlacedSiteValue::from_value(value) {
        out.push(ScriptAccessLeaf::ChildSite {
            site: Box::new(site.clone()),
            place: call.place.clone(),
        });
        return Ok(());
    }
    if let Some(pin_set) = PinSetValue::from_value(value) {
        out.push(ScriptAccessLeaf::PinSet {
            set: Pins {
                row: pin_set.row.clone(),
                half: pin_set.half,
                net: pin_set.net.clone(),
                filter: pin_set.filter.clone(),
            },
            place: call.place.clone(),
        });
        return Ok(());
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
                "`{argument}` is row `{}` ({}), not a `rail(...)`: only tap rails can be used \
                 directly as access expressions",
                row.name,
                crate::cells::row_kind(&decl.row)
            )));
        }
        out.push(ScriptAccessLeaf::Rail {
            row: row.name.clone(),
            place: call.place.clone(),
        });
        return Ok(());
    }
    if let Some(term) = TerminalValue::from_value(value) {
        out.push(ScriptAccessLeaf::PinNode {
            thing: term.0.clone(),
            place: call.place.clone(),
        });
        return Ok(());
    }
    if let Some(thing) = thing_of(value) {
        return Err(call.fail(format!(
            "`{argument}` is the {} `{}`: expected a segment, `run(piece)`, a `rail(...)`, a \
             placed site handle, a terminal, or `union(...)`",
            thing.word(),
            thing.name
        )));
    }
    Err(call.fail(format!(
        "`{argument}` is {}: expected a segment, `run(piece)`, a `rail(...)`, a placed site \
         handle, a terminal, or `union(...)`",
        described(value)
    )))
}

#[starlark_module]
pub(super) fn access_words(builder: &mut GlobalsBuilder) {
    /// Named site reference `site("X1.vdd", "top")` for `only`/`without`
    /// pin filters on `contacts(...)` and `contact_set(...)`.
    fn site<'v>(
        #[starlark(require = pos)] pin: Value<'v>,
        #[starlark(args)] args: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "site")?;
        no_keywords(&call, "site", kwargs)?;
        let pin_str = str_of(&call, "pin", pin, "a pin name \"instance.port\", a str")?;
        let Leaf::Pin(parsed) = Leaf::parse(pin_str).map_err(|_| {
            call.fail(format!(
                "`site` pin {pin_str:?} is not \"instance.port\", such as \"X1.vdd\""
            ))
        })?
        else {
            return Err(call.fail(format!(
                "`site` pin {pin_str:?} is not \"instance.port\", such as \"X1.vdd\""
            )));
        };
        let key = match args.items.as_slice() {
            [] => None,
            [k] => {
                let s = str_of(&call, "key", *k, "a non-empty site identifier, a str")?;
                if s.is_empty() || !file_format::is_identifier(s) {
                    return Err(
                        call.fail(format!("`site` key {s:?} must be a non-empty identifier"))
                    );
                }
                Some(s.to_string())
            }
            _ => {
                return Err(call.fail(
                    "`site` takes one or two positional arguments: `site(pin)` or `site(pin, key)`",
                ));
            }
        };
        Ok(eval.heap().alloc(SiteRefValue {
            device: parsed.part.to_string(),
            terminal: parsed.pin.to_string(),
            site: key,
        }))
    }

    /// Whole straight run containing segment `piece`.
    fn run<'v>(
        #[starlark(require = pos)] piece: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "run")?;
        no_keywords(&call, "run", kwargs)?;
        let Some(seg) = SegmentValue::from_value(piece) else {
            return Err(call.fail(format!(
                "`run` takes a segment handle, not {}",
                described(piece)
            )));
        };
        Ok(eval.heap().alloc(RunAccessValue {
            thing: seg.0.clone(),
            place: call.place,
        }))
    }

    /// Combine two or more access expressions into one site access region.
    fn union<'v>(
        #[starlark(require = pos)] first: Value<'v>,
        #[starlark(require = pos)] second: Value<'v>,
        #[starlark(args)] more: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "union")?;
        no_keywords(&call, "union", kwargs)?;
        let layout = Layout::of(call.host);
        let recorder = layout.recorder.borrow();
        let mut leaves = Vec::new();
        unpack_access_leaves(&call, "first", first, &recorder, &mut leaves)?;
        unpack_access_leaves(&call, "second", second, &recorder, &mut leaves)?;
        for (idx, val) in more.items.iter().enumerate() {
            let arg = format!("argument {}", idx + 3);
            unpack_access_leaves(&call, &arg, *val, &recorder, &mut leaves)?;
        }
        Ok(eval.heap().alloc(UnionAccessValue { leaves }))
    }
}
