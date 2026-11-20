//! The host's words, as `#[starlark_module]` functions
//! (proposals/done/procedural_layouts.md, "The interpreter", "The words'
//! checks"). A word takes what it takes by position by position alone and
//! the rest by keyword alone, as its `**kwargs`, which every word takes,
//! one that takes no keyword too; and each argument as a `Value` whose
//! type it checks itself. So every refusal of an argument, an unknown
//! keyword's included, is in the host's words, and the crate words a
//! call's arity alone. A call, and the refusals that every host's words
//! share, are `procedural_host`'s, as are the words that every host gives,
//! `p` and `value_in`.
//!
//! Here, what a script reads beside its rows: `pdk`, `rules` and
//! `matched_nets`; the rows' words and `place_rows` are rows.rs', the
//! routing's routing.rs' and images.rs', and the statements' stating.rs'.

use procedural_host::{Call, described, no_keywords, str_of};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::dict::DictRef;
use starlark::values::structs::AllocStruct;
use starlark::values::{UnpackValue, Value};

use crate::host::Layout;
use crate::matched;
use crate::values::RulesValue;

/// `value`, the argument `argument`, as an int within 64 bits, or the
/// call's failure that says it is `wanted`.
pub(crate) fn int_of(
    call: &Call,
    argument: &str,
    value: Value,
    wanted: &str,
) -> starlark::Result<i64> {
    if value.get_type() != "int" {
        return Err(call.fail(format!("`{argument}` is {}: {wanted}", described(value))));
    }
    match i64::unpack_value(value) {
        Ok(Some(number)) => Ok(number),
        _ => Err(call.fail(format!(
            "`{argument}` is {}, beyond the 64 bits that the host holds",
            value.to_str()
        ))),
    }
}

/// What a script reads beside its rows.
#[starlark_module]
fn reading_words(builder: &mut GlobalsBuilder) {
    /// The PDK's name, `"gf180mcuD"`.
    fn pdk<'v>(
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "pdk", kwargs)?;
        let name = Layout::of(call.host).inputs.tech().name();
        Ok(eval.heap().alloc(name))
    }

    /// The PDK's rules as Ledare draws by them: `grid`, and the methods of
    /// the rows' Rust `Tech`.
    fn rules<'v>(
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "rules", kwargs)?;
        let tech = Layout::of(call.host).inputs.tech();
        Ok(eval.heap().alloc(RulesValue {
            pdk: tech.name().to_string(),
            grid: tech.grid(),
        }))
    }

    /// The schematic's pair of `net` and its image: a struct of `a`, the
    /// net, `b`, its image, and whether a mirror parasitics declaration
    /// selects their `capacitance` or their `resistance`.
    fn matched_nets<'v>(
        #[starlark(require = pos)] net: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "matched_nets", kwargs)?;
        let net = str_of(&call, "net", net, "a net's name, a str")?;
        let inputs = Layout::of(call.host).inputs;
        let found = matched::matched_nets(inputs.package(), inputs.module(), net)
            .map_err(|words| call.fail(words))?;
        let heap = eval.heap();
        Ok(heap.alloc(AllocStruct([
            ("a", heap.alloc(found.a)),
            ("b", heap.alloc(found.b)),
            ("capacitance", Value::new_bool(found.capacitance)),
            ("resistance", Value::new_bool(found.resistance)),
        ])))
    }
}

/// Every word of the host's own: what a script reads beside its rows, the
/// rows' words (rows.rs), the routing's (routing.rs, images.rs) and the
/// statements' (stating.rs).
pub(crate) fn host_words(builder: &mut GlobalsBuilder) {
    reading_words(builder);
    crate::rows::rows_words(builder);
    crate::routing::routing_words(builder);
    crate::images::image_words(builder);
    crate::stating::statement_words(builder);
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
