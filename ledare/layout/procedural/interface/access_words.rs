// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The words that say where a port is met: `pin`, `run` and `union`, and how
//! every word that takes an access expression reads one.

use procedural_host::{Call, Keywords, described, known_keywords, no_keywords, str_of};
use reference_kinds::{Kind as Reference, pin_of_name};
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
use crate::cells::part_and_pin;
use crate::handles::{SegmentValue, TerminalValue, thing_of};
use crate::host::Layout;
use crate::recorder::Recorder;
use crate::references::name_of;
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
             placed pin handle, a route point, or `union(...)`",
            thing.word(),
            thing.name
        )));
    }
    Err(call.fail(format!(
        "`{argument}` is {}: expected a segment, `run(piece)`, a `rail(...)`, a placed pin \
         handle, a route point, or `union(...)`",
        described(value)
    )))
}

#[starlark_module]
pub(super) fn access_words(builder: &mut GlobalsBuilder) {
    /// A pin of a placed port, `pin(port("X1.vdd"), key = "top")`, for the
    /// `only` and `without` of `contacts(...)` and `contact_set(...)`: `key` is
    /// the name that the child's author gave it, left out where the port has
    /// one unnamed pin. A name alone is refused with the connections that it may
    /// be of.
    fn pin<'v>(
        #[starlark(require = pos)] port: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "pin")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "pin", &keywords, &["key"])?;
        if let Some(name) = port.unpack_str() {
            return Err(call.fail(pin_of_name(name)));
        }
        let name = name_of(&call, "`pin`'s `port`", port, Reference::PartPort)?;
        let (device, terminal) = part_and_pin(&name);
        let site = match keywords.given("key") {
            None => None,
            Some(value) => {
                let key = str_of(&call, "key", value, "a non-empty pin identifier, a str")?;
                if key.is_empty() || !file_format::is_identifier(key) {
                    return Err(
                        call.fail(format!("`pin` key {key:?} must be a non-empty identifier"))
                    );
                }
                Some(key.to_string())
            }
        };
        Ok(eval.heap().alloc(SiteRefValue {
            device,
            terminal,
            site,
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

    /// Combine two or more access expressions into one pin access region.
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
