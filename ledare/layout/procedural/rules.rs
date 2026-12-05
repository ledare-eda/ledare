// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The PDK's rules as a script reads them, `rules()`
//! (proposals/done/procedural_layouts.md, "What a script reads"): `grid`, the
//! grid in nm, and the methods of the rows' Rust `tech::Tech` of their
//! names, which Python's `Tech` calls, each a method of the rules' value
//! (`MethodsBuilder`): `width`, `area`, `space`, `drawn_space`,
//! `enclosure`, `cut_between`, `snap_up` and `snap_down`. `drawn_space`
//! reads the rows' figures that the statements stated so far keep at the
//! least, as Python's `Tech.least_rows` holds them. A layer or a rule that
//! the PDK lacks fails at the call in `Tech`'s words.

use std::sync::{Arc, OnceLock};

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use procedural_host::{Call, MessageValue, no_keywords, read_parameters, str_of};
use starlark::environment::MethodsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::dict::DictRef;
use starlark::values::structs::AllocStruct;
use tech::{LeastRows, Tech};

use crate::host::Layout;
use crate::values::RulesValue;
use crate::words::int_of;

/// pdk.proto's descriptors, by which `cut_between` reads the descriptor's
/// `Cut` as `p()` reads a message: compiled in, as the host is given no
/// descriptor set of the PDK's protos.
static PDK_DESCRIPTORS: &[u8] = include_bytes!(env!("PDK_DESCRIPTORS"));

/// The PDK's rules of the run that `call` makes.
fn tech<'a>(call: &'a Call) -> &'a Tech {
    Layout::of(call.host).inputs.tech()
}

/// A layer's name, the argument `argument`.
fn layer<'v>(call: &Call, argument: &str, value: Value<'v>) -> starlark::Result<&'v str> {
    str_of(call, argument, value, "a layer's name, a str")
}

/// A length in nm, the argument `argument`, an int within 64 bits.
fn nm_of(call: &Call, argument: &str, value: Value) -> starlark::Result<i64> {
    int_of(call, argument, value, "a length, an int of nm")
}

/// The figure that the rules give, or the call's failure in their words.
fn figure<T>(call: &Call, found: Result<T, tech::Error>) -> starlark::Result<T> {
    found.map_err(|error| call.fail(error.to_string()))
}

/// The keyword `other` of a call of `word`, the only one that it takes: a
/// layer's name, or None for `layer`'s own.
fn other<'v>(call: &Call, word: &str, kwargs: DictRef<'v>) -> starlark::Result<Option<&'v str>> {
    let keywords = procedural_host::Keywords::new(kwargs);
    procedural_host::known_keywords(call, word, &keywords, &["other"])?;
    match keywords.given("other") {
        None => Ok(None),
        Some(value) => Ok(Some(str_of(
            call,
            "other",
            value,
            "a layer's name, a str, or None for the layer's own",
        )?)),
    }
}

/// The rows' figures that the statements stated so far keep at the PDK's
/// least, as `Tech.least_rows` holds them.
fn least_rows(call: &Call) -> LeastRows {
    let recorder = Layout::of(call.host).recorder.borrow();
    let least = rows_inputs::least_rows(recorder.stated());
    LeastRows::of(least.iter().map(String::as_str))
}

/// The descriptor's `Cut` at `index` as `p()` reads a message: its fields
/// by name; or why it can't be, a fault of Ledare's.
fn cut_reading(tech: &Tech, index: usize) -> Result<MessageValue, String> {
    static POOL: OnceLock<Result<Arc<DescriptorPool>, String>> = OnceLock::new();
    let pool = POOL
        .get_or_init(|| {
            DescriptorPool::decode_with_options(PDK_DESCRIPTORS, &build_decode::options())
                .map(Arc::new)
                .map_err(|e| format!("pdk.proto's descriptors don't read: {e}"))
        })
        .clone()?;
    let mut cut = DynamicMessage::new_by_name(pool, "ledare.Cut")
        .ok_or_else(|| "pdk.proto's descriptors hold no ledare.Cut".to_string())?;
    let bytes = tech.pdk().layout.cuts[index].encode_to_vec();
    cut.merge_with_options(&bytes, &build_decode::options())
        .map_err(|e| format!("the descriptor's cut doesn't read: {e}"))?;
    Ok(MessageValue(Arc::new(read_parameters(&cut)?)))
}

/// The methods of the PDK's rules, `rules()`.
#[starlark_module]
fn rules_methods(builder: &mut MethodsBuilder) {
    /// The manufacturing grid, in nm.
    #[starlark(attribute)]
    fn grid(this: &RulesValue) -> starlark::Result<i64> {
        Ok(this.grid)
    }

    /// The least width of `layer`'s shapes, in nm.
    fn width<'v>(
        #[starlark(this)] _this: &RulesValue,
        #[starlark(require = pos)] layer: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<i64> {
        let call = Call::new(eval);
        no_keywords(&call, "width", kwargs)?;
        let layer = self::layer(&call, "layer", layer)?;
        figure(&call, tech(&call).width(layer))
    }

    /// The least area of `layer`'s shapes, in nm², 0 where the PDK gives
    /// none.
    fn area<'v>(
        #[starlark(this)] _this: &RulesValue,
        #[starlark(require = pos)] layer: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<i64> {
        let call = Call::new(eval);
        no_keywords(&call, "area", kwargs)?;
        let layer = self::layer(&call, "layer", layer)?;
        figure(&call, tech(&call).area(layer))
    }

    /// The PDK's least space between shapes of `layer`, or between
    /// `layer`'s and `other`'s, in nm.
    fn space<'v>(
        #[starlark(this)] _this: &RulesValue,
        #[starlark(require = pos)] layer: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<i64> {
        let call = Call::new(eval);
        let other = other(&call, "space", kwargs)?;
        let layer = self::layer(&call, "layer", layer)?;
        figure(&call, tech(&call).space(layer, other))
    }

    /// The space at which Ledare places shapes of `layer`, or of `layer`
    /// and `other`, in nm: the PDK's relaxed figure where it gives one and
    /// the statements keep none at the least, else the least.
    fn drawn_space<'v>(
        #[starlark(this)] _this: &RulesValue,
        #[starlark(require = pos)] layer: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<i64> {
        let call = Call::new(eval);
        let other = other(&call, "drawn_space", kwargs)?;
        let layer = self::layer(&call, "layer", layer)?;
        let least = least_rows(&call);
        figure(&call, tech(&call).drawn_space(layer, other, least))
    }

    /// How far `layer` encloses `other`: a struct of `sides`, on every
    /// side, and `ends`, on two opposite sides, in nm.
    fn enclosure<'v>(
        #[starlark(this)] _this: &RulesValue,
        #[starlark(require = pos)] layer: Value<'v>,
        #[starlark(require = pos)] other: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "enclosure", kwargs)?;
        let layer = self::layer(&call, "layer", layer)?;
        let other = self::layer(&call, "other", other)?;
        let found = figure(&call, tech(&call).enclosure(layer, other))?;
        let heap = eval.heap();
        Ok(heap.alloc(AllocStruct([
            ("sides", heap.alloc(found.sides)),
            ("ends", heap.alloc(found.ends)),
        ])))
    }

    /// The cut that joins conductor `below` to `above`: the descriptor's
    /// `Cut`, read as `p()` reads a message, its `name`, `size_nm`,
    /// `space_nm` and the rest of its fields.
    fn cut_between<'v>(
        #[starlark(this)] _this: &RulesValue,
        #[starlark(require = pos)] below: Value<'v>,
        #[starlark(require = pos)] above: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "cut_between", kwargs)?;
        let below = self::layer(&call, "below", below)?;
        let above = self::layer(&call, "above", above)?;
        let tech = tech(&call);
        let index = figure(&call, tech.cut_between(below, above))?;
        let cut = cut_reading(tech, index).map_err(|words| call.fail(words))?;
        Ok(eval.heap().alloc(cut))
    }

    /// `nm` rounded up to the grid.
    fn snap_up<'v>(
        #[starlark(this)] _this: &RulesValue,
        #[starlark(require = pos)] nm: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<i64> {
        let call = Call::new(eval);
        no_keywords(&call, "snap_up", kwargs)?;
        let nm = nm_of(&call, "nm", nm)?;
        figure(&call, tech(&call).snap_up(nm))
    }

    /// `nm` rounded down to the grid.
    fn snap_down<'v>(
        #[starlark(this)] _this: &RulesValue,
        #[starlark(require = pos)] nm: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<i64> {
        let call = Call::new(eval);
        no_keywords(&call, "snap_down", kwargs)?;
        let nm = nm_of(&call, "nm", nm)?;
        figure(&call, tech(&call).snap_down(nm))
    }
}

starlark::methods_static!(pub(crate) RULES_METHODS = rules_methods);
