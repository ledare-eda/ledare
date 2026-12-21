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
//! `port_group` and `instance`, which its top level may call too; the rows'
//! words and `place_rows` are rows.rs', `frame` frames.rs', the rows of cells'
//! cells.rs', the routing's routing.rs', images.rs' and correspondences.rs',
//! the holds' holds.rs', and the statements' stating.rs', each of which runs in
//! `layout()` alone: `host_words` gives them as the program's words, refused at
//! the top level before their arguments bind (`procedural_host::program_words`),
//! and each call starts from `layout_call`, which refuses it there too.

use circuit_rust_proto::ledare::{Port, port};
use procedural_host::{Call, described, no_keywords, program_words, str_of};
use starlark::environment::{GlobalsBuilder, MethodsBuilder};
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::dict::DictRef;
use starlark::values::list::AllocList;
use starlark::values::structs::AllocStruct;
use starlark::values::{Heap, UnpackValue, Value};

use crate::host::{Layout, PROGRAM};
use crate::matched;
use crate::values::{InstanceValue, RulesValue};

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
/// `port_group` and `instance`): it runs in `layout()`, the script's program.
fn top_level_refusal(word: &str) -> String {
    format!(
        "`{word}` is called at the script's top level: a word that declares, states or routes \
         runs in `{PROGRAM}()`, the script's program, which the host calls; the top level holds \
         functions and values, which only `p()`, `value_in`, `pdk()`, `rules()`, `matched_nets`, \
         `port_group` and `instance` read"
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

    /// The module's ordered port group `name`, in declaration order.
    fn port_group<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "port_group", kwargs)?;
        let name = str_of(&call, "name", name, "a port group's name, a str")?;
        let module = Layout::of(call.host).inputs.module();
        let members = circuit::port_groups::lookup(&module.ports, name)
            .map_err(|missing| call.fail(format!("{} has {missing}", module.name)))?;
        let heap = eval.heap();
        let items: Vec<Value<'v>> = members.iter().map(|p| port_record(p, heap)).collect();
        Ok(heap.alloc(AllocList(items)))
    }

    /// A direct schematic instance of the block, exposing `.name` and
    /// `.port_group(group)` without requiring row placement.
    fn instance<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "instance", kwargs)?;
        let name = str_of(&call, "name", name, "an instance's name, a str")?;
        let module = Layout::of(call.host).inputs.module();
        circuit::port_groups::has_instance(module, name)
            .map_err(|missing| call.fail(missing.to_string()))?;
        Ok(eval.heap().alloc(InstanceValue {
            name: name.to_string(),
        }))
    }
}

/// A port's direction as a layout script reads it.
fn port_direction(port: &Port) -> Option<&'static str> {
    match port.direction.as_known()? {
        port::Direction::INPUT => Some("input"),
        port::Direction::OUTPUT => Some("output"),
        port::Direction::INOUT => Some("inout"),
        port::Direction::DIRECTION_UNSPECIFIED => None,
    }
}

/// A port's role as a layout script reads it.
fn port_role(port: &Port) -> Option<&'static str> {
    match port.role.as_known()? {
        port::Role::SIGNAL => Some("signal"),
        port::Role::SUPPLY => Some("supply"),
        port::Role::GROUND => Some("ground"),
        port::Role::BIAS => Some("bias"),
        port::Role::CLOCK => Some("clock"),
        port::Role::ROLE_UNSPECIFIED => None,
    }
}

/// A port's declared edge as a layout script reads it (in declaration coordinates).
fn port_edge(port: &Port) -> Option<&'static str> {
    match port.edge.as_known()? {
        port::Edge::TOP => Some("top"),
        port::Edge::BOTTOM => Some("bottom"),
        port::Edge::LEFT => Some("left"),
        port::Edge::RIGHT => Some("right"),
        port::Edge::EDGE_UNSPECIFIED => None,
    }
}

/// One optional string allocated on `heap` (`str` or `None`).
fn opt_str<'v>(value: Option<&str>, heap: Heap<'v>) -> Value<'v> {
    match value {
        Some(text) => heap.alloc(text),
        None => Value::new_none(),
    }
}

/// One port record returned by `port_group(name)`.
fn port_record<'v>(port: &Port, heap: Heap<'v>) -> Value<'v> {
    heap.alloc(AllocStruct([
        ("name", heap.alloc(port.name.as_str())),
        ("direction", opt_str(port_direction(port), heap)),
        ("role", opt_str(port_role(port), heap)),
        ("edge", opt_str(port_edge(port), heap)),
        (
            "complement",
            opt_str(
                Some(port.complement.as_str()).filter(|s| !s.is_empty()),
                heap,
            ),
        ),
        (
            "group",
            opt_str(Some(port.group.as_str()).filter(|s| !s.is_empty()), heap),
        ),
    ]))
}

/// One port record returned by `instance(name).port_group(group)`.
fn instance_port_record<'v>(
    member: &circuit::port_groups::InstancePortMember<'_>,
    heap: Heap<'v>,
) -> Value<'v> {
    heap.alloc(AllocStruct([
        ("name", heap.alloc(member.port.name.as_str())),
        ("net", opt_str(member.net, heap)),
        ("pin", heap.alloc(member.pin.as_str())),
        ("direction", opt_str(port_direction(member.port), heap)),
        ("role", opt_str(port_role(member.port), heap)),
        ("edge", opt_str(port_edge(member.port), heap)),
        (
            "complement",
            opt_str(
                Some(member.port.complement.as_str()).filter(|s| !s.is_empty()),
                heap,
            ),
        ),
        (
            "group",
            opt_str(
                Some(member.port.group.as_str()).filter(|s| !s.is_empty()),
                heap,
            ),
        ),
    ]))
}

/// The methods of a direct schematic instance handle, `instance(name)`.
#[starlark_module]
fn instance_methods(builder: &mut MethodsBuilder) {
    /// The direct instance's name in the block's schematic.
    #[starlark(attribute)]
    fn name(this: &InstanceValue) -> starlark::Result<String> {
        Ok(this.name.clone())
    }

    /// The child module's ordered port group `name`, resolved against this
    /// instance's connections in the parent schematic.
    fn port_group<'v>(
        #[starlark(this)] this: &InstanceValue,
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "port_group", kwargs)?;
        let name = str_of(&call, "name", name, "a port group's name, a str")?;
        let inputs = Layout::of(call.host).inputs;
        let members = circuit::port_groups::instance_port_group(
            inputs.package(),
            inputs.module(),
            &this.name,
            name,
        )
        .map_err(|error| call.fail(error.to_string()))?;
        let heap = eval.heap();
        let items: Vec<Value<'v>> = members
            .iter()
            .map(|member| instance_port_record(member, heap))
            .collect();
        Ok(heap.alloc(AllocList(items)))
    }
}

starlark::methods_static!(pub(crate) INSTANCE_METHODS = instance_methods);

/// Every word of the host's own: what a script reads beside its rows; and
/// as the program's words, refused at the top level before their arguments
/// bind (`program_words`), the rows' words (rows.rs, frames.rs), the rows
/// of cells' (cells.rs), the routing's (routing.rs, images.rs,
/// correspondences.rs), the holds' (holds.rs) and the statements'
/// (stating.rs).
pub(crate) fn host_words(builder: &mut GlobalsBuilder) {
    reading_words(builder);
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
