// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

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
//! Here, what a script reads beside its rows: `pdk`, `rules`, `matched_nets`,
//! the words of references, which its top level may call too; the rows'
//! words and `place_rows` are rows.rs', `frame` frames.rs', the rows of cells'
//! cells.rs', the routing's routing.rs', images.rs' and correspondences.rs',
//! the holds' holds.rs', and the statements' stating.rs', each of which runs in
//! `layout()` alone: `host_words` gives them as the program's words, refused at
//! the top level before their arguments bind (`procedural_host::program_words`),
//! and each call starts from `layout_call`, which refuses it there too.

use procedural_host::{Call, described, no_keywords, program_words};
use reference_kinds::Kind;
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::dict::DictRef;
use starlark::values::structs::AllocStruct;
use starlark::values::{UnpackValue, Value};

use crate::host::{Layout, PROGRAM};
use crate::matched;
use crate::references::{name_of, net_value};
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

/// Why `word`, a word that declares, states or routes, is refused at the
/// script's top level, which holds its functions and values, which the
/// reading words alone read (`p`, `value_in`, `pdk`, `rules`, `matched_nets`,
/// the words of references): it runs in `layout()`, the script's program.
fn top_level_refusal(word: &str) -> String {
    format!(
        "`{word}` is called at the script's top level: a word that declares, states or routes \
         runs in `{PROGRAM}()`, the script's program, which the host calls; the top level holds \
         functions and values, which only `p()`, `value_in`, `pdk()`, `rules()`, `matched_nets` \
         and the words of references, as `net`, read"
    )
}

/// The call that `eval` is making of `word`, a word that declares, states
/// or routes, which runs in `layout()`, the script's program: refused at
/// the script's top level (`top_level_refusal`). `host_words` refuses its
/// words there before their arguments bind, so this refuses a word there
/// that it gives otherwise.
pub(crate) fn layout_call<'h, 'e>(
    eval: &Evaluator<'_, 'h, 'e>,
    word: &str,
) -> starlark::Result<Call<'h, 'e>> {
    let call = Call::new(eval);
    if call.host.at_top_level() {
        return Err(call.fail(top_level_refusal(word)));
    }
    Ok(call)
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
        let net = name_of(&call, "`matched_nets`'s `net`", net, Kind::Net)?;
        let inputs = Layout::of(call.host).inputs;
        let found = matched::matched_nets(inputs.package(), inputs.module(), &net)
            .map_err(|words| call.fail(words))?;
        let heap = eval.heap();
        Ok(heap.alloc(AllocStruct([
            ("a", net_value(&found.a, heap)),
            ("b", net_value(&found.b, heap)),
            ("capacitance", Value::new_bool(found.capacitance)),
            ("resistance", Value::new_bool(found.resistance)),
        ])))
    }
}

/// Every word of the host's own: what a script reads beside its rows; and
/// as the program's words, refused at the top level before their arguments
/// bind (`program_words`), the rows' words (rows.rs, frames.rs), the rows
/// of cells' (cells.rs), the routing's (routing.rs, images.rs,
/// correspondences.rs), the holds' (holds.rs) and the statements'
/// (stating.rs).
pub(crate) fn host_words(builder: &mut GlobalsBuilder) {
    reading_words(builder);
    crate::references::reference_words(builder);
    for words in [
        crate::rows::rows_words,
        crate::frames::frame_words,
        crate::cells::cells_words,
        crate::routing::routing_words,
        crate::images::image_words,
        crate::correspondences::correspondence_words,
        crate::holds::hold_words,
        crate::stating::statement_words,
        crate::interface::interface_words,
    ] {
        program_words(builder, words, top_level_refusal);
    }
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
