// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The words that declare an interface and its ports: `port`, `forward`,
//! `forward_group`, `connect` and `interface`.

use std::collections::BTreeSet;

use circuit_references::Leaf;
use procedural_host::{Call, Keywords, described, known_keywords, no_keywords, str_of, strs};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use starlark::values::tuple::UnpackTuple;

use super::access_words::unpack_access_leaves;
use super::declared::{
    DeclValue, InterfaceValue, LineValue, RecordedInterface, ScriptConnectKind, ScriptLine,
    TrackedDecl, TrackedDeclKind,
};
use crate::host::Layout;
use crate::words::layout_call;

fn validate_identifier_key(
    call: &Call,
    dict_name: &str,
    key: Value<'_>,
) -> starlark::Result<String> {
    let Some(s) = key.unpack_str() else {
        return Err(call.fail(format!(
            "`{dict_name}` key is {}: expected a non-empty identifier str",
            described(key)
        )));
    };
    if s.is_empty() || !file_format::is_identifier(s) {
        return Err(call.fail(format!(
            "`{dict_name}` key {s:?} is not a valid non-empty identifier"
        )));
    }
    Ok(s.to_string())
}

#[starlark_module]
pub(super) fn port_words(builder: &mut GlobalsBuilder) {
    /// Declare one public port (`port(name, access)` or
    /// `port(name, *, sites = {...}, optional_sites = [...])`).
    fn port<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(args)] args: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "port")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "port", &keywords, &["sites", "optional_sites"])?;
        let port_name = str_of(&call, "name", name, "a port name, a str")?.to_string();
        let layout = Layout::of(call.host);
        let sites_kw = keywords.given("sites");
        let opt_kw = keywords.given("optional_sites");

        let (named_sites, sites, optional_sites) = match (args.items.as_slice(), sites_kw) {
            ([access], None) => {
                if opt_kw.is_some() {
                    return Err(
                        call.fail("`optional_sites` requires `sites = {...}` on `port(...)`")
                    );
                }
                let recorder = layout.recorder.borrow();
                let mut leaves = Vec::new();
                unpack_access_leaves(&call, "access", *access, &recorder, &mut leaves)?;
                (
                    false,
                    vec![(String::new(), leaves, call.place.clone())],
                    Vec::new(),
                )
            }
            ([], Some(sites_val)) => {
                let Some(dict) = DictRef::from_value(sites_val) else {
                    return Err(call.fail(format!(
                        "`sites` is {}: expected a non-empty dict of site name to access",
                        described(sites_val)
                    )));
                };
                if dict.is_empty() {
                    return Err(call.fail("`sites` must be a non-empty dict"));
                }
                let recorder = layout.recorder.borrow();
                let mut seen: BTreeSet<String> = BTreeSet::new();
                let mut parsed = Vec::with_capacity(dict.len());
                for (k, v) in dict.iter() {
                    let key = validate_identifier_key(&call, "sites", k)?;
                    if !seen.insert(key.clone()) {
                        return Err(
                            call.fail(format!("`sites` defines duplicate site key {key:?}"))
                        );
                    }
                    let mut leaves = Vec::new();
                    unpack_access_leaves(
                        &call,
                        &format!("sites[{key:?}]"),
                        v,
                        &recorder,
                        &mut leaves,
                    )?;
                    parsed.push((key, leaves, call.place.clone()));
                }
                let opt = match opt_kw {
                    None => Vec::new(),
                    Some(opt_val) => {
                        let list = strs(
                            &call,
                            "optional_sites",
                            opt_val,
                            "a list of site names, each a str",
                        )?;
                        let mut seen_opt = BTreeSet::new();
                        for s in &list {
                            if !seen_opt.insert(s.as_str()) {
                                return Err(call
                                    .fail(format!("`optional_sites` lists {s:?} more than once")));
                            }
                        }
                        list
                    }
                };
                (true, parsed, opt)
            }
            ([_], Some(_)) => {
                return Err(call.fail(
                    "`port` takes either a positional `access` or keyword `sites = {...}`, not both",
                ));
            }
            ([], None) => {
                return Err(call
                    .fail("`port` takes either a positional `access` or keyword `sites = {...}`"));
            }
            _ => {
                return Err(call
                    .fail("`port` takes at most two positional arguments: `port(name, access)`"));
            }
        };

        let id = {
            let mut recorder = layout.recorder.borrow_mut();
            let id = recorder.interface_decls.len();
            recorder.interface_decls.push(TrackedDecl {
                kind: TrackedDeclKind::Port {
                    name: port_name,
                    named_sites,
                    sites,
                    optional_sites,
                },
                place: call.place,
                consumers: Vec::new(),
            });
            id
        };
        Ok(eval.heap().alloc(DeclValue { id, word: "port" }))
    }

    /// Whole-pin forward (`forward("X.pin")`) of a direct schematic child's
    /// checked pin across this block or private subcell boundary.
    fn forward<'v>(
        #[starlark(require = pos)] pin: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "forward")?;
        no_keywords(&call, "forward", kwargs)?;
        let pin_str = str_of(&call, "pin", pin, "a child pin \"instance.port\", a str")?;
        let Leaf::Pin(parsed) = Leaf::parse(pin_str).map_err(|_| {
            call.fail(format!(
                "`forward` pin {pin_str:?} is not \"instance.port\", such as \"XD.vss\""
            ))
        })?
        else {
            return Err(call.fail(format!(
                "`forward` pin {pin_str:?} is not \"instance.port\", such as \"XD.vss\""
            )));
        };
        let layout = Layout::of(call.host);
        let id = {
            let mut recorder = layout.recorder.borrow_mut();
            let id = recorder.interface_decls.len();
            recorder.interface_decls.push(TrackedDecl {
                kind: TrackedDeclKind::Forward {
                    instance: parsed.part.to_string(),
                    child_port: parsed.pin.to_string(),
                },
                place: call.place,
                consumers: Vec::new(),
            });
            id
        };
        Ok(eval.heap().alloc(DeclValue {
            id,
            word: "forward",
        }))
    }

    /// Whole-pin group forward (`forward_group("X", "group", without = [...])`)
    /// expanding in canonical schematic port-group order.
    fn forward_group<'v>(
        #[starlark(require = pos)] instance: Value<'v>,
        #[starlark(require = pos)] group: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "forward_group")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "forward_group", &keywords, &["without"])?;
        let instance = str_of(
            &call,
            "instance",
            instance,
            "a direct schematic instance name, a str",
        )?
        .to_string();
        if instance.is_empty() {
            return Err(call.fail("`forward_group` instance name must be non-empty"));
        }
        let group = str_of(&call, "group", group, "a child port group name, a str")?.to_string();
        if group.is_empty() {
            return Err(call.fail("`forward_group` group name must be non-empty"));
        }
        let without = match keywords.given("without") {
            None => Vec::new(),
            Some(v) => {
                let list = strs(
                    &call,
                    "without",
                    v,
                    "a list of child port names, each a str",
                )?;
                let mut seen = BTreeSet::new();
                for name in &list {
                    if name.is_empty() {
                        return Err(
                            call.fail("`forward_group` `without` port names must be non-empty")
                        );
                    }
                    if !seen.insert(name.as_str()) {
                        return Err(call.fail(format!(
                            "`forward_group` `without` lists port {name:?} more than once"
                        )));
                    }
                }
                list
            }
        };
        let layout = Layout::of(call.host);
        let id = {
            let mut recorder = layout.recorder.borrow_mut();
            let id = recorder.interface_decls.len();
            recorder.interface_decls.push(TrackedDecl {
                kind: TrackedDeclKind::ForwardGroup {
                    instance,
                    group,
                    without,
                },
                place: call.place,
                consumers: Vec::new(),
            });
            id
        };
        Ok(eval.heap().alloc(DeclValue {
            id,
            word: "forward_group",
        }))
    }

    /// Parent connection requirement (`connect(port, *, all_of | any_of | all_sites = True)`).
    fn connect<'v>(
        #[starlark(require = pos)] port: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "connect")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(
            &call,
            "connect",
            &keywords,
            &["all_of", "any_of", "all_sites"],
        )?;
        let port_name = str_of(&call, "port", port, "a port name, a str")?.to_string();
        let all_of = keywords.given("all_of");
        let any_of = keywords.given("any_of");
        let all_sites = keywords.given("all_sites");
        let count = usize::from(all_of.is_some())
            + usize::from(any_of.is_some())
            + usize::from(all_sites.is_some());
        if count != 1 {
            return Err(call.fail(
                "`connect` requires exactly one of `all_of`, `any_of`, or `all_sites = True`",
            ));
        }
        let parse_sites = |kw: &str, v: Value<'_>| -> starlark::Result<Vec<String>> {
            let list = strs(&call, kw, v, "a non-empty list of site names, each a str")?;
            if list.is_empty() {
                return Err(call.fail(format!("`connect(..., {kw} = [...])` must not be empty")));
            }
            let mut seen = BTreeSet::new();
            for k in &list {
                if !seen.insert(k.as_str()) {
                    return Err(call.fail(format!(
                        "`connect(..., {kw} = [...])` lists site {k:?} more than once"
                    )));
                }
            }
            Ok(list)
        };
        let kind = if let Some(v) = all_of {
            ScriptConnectKind::AllOf(parse_sites("all_of", v)?)
        } else if let Some(v) = any_of {
            ScriptConnectKind::AnyOf(parse_sites("any_of", v)?)
        } else {
            let v = all_sites.expect("count == 1");
            if v.unpack_bool() != Some(true) {
                return Err(call.fail("`all_sites` must be `True`"));
            }
            ScriptConnectKind::AllSites
        };
        let layout = Layout::of(call.host);
        let id = {
            let mut recorder = layout.recorder.borrow_mut();
            let id = recorder.interface_decls.len();
            recorder.interface_decls.push(TrackedDecl {
                kind: TrackedDeclKind::Connect {
                    port: port_name,
                    kind,
                },
                place: call.place,
                consumers: Vec::new(),
            });
            id
        };
        Ok(eval.heap().alloc(DeclValue {
            id,
            word: "connect",
        }))
    }

    /// Construct the block's physical interface to be returned from `layout()`.
    fn interface<'v>(
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "interface")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(
            &call,
            "interface",
            &keywords,
            &["ports", "landmarks", "guarantees", "requires_from_parent"],
        )?;
        let ports_val = keywords
            .get("ports")
            .ok_or_else(|| call.fail("`interface` requires `ports = [...]`"))?;
        let Some(ports_list) = ListRef::from_value(ports_val) else {
            return Err(call.fail(format!(
                "`ports` is {}: expected a list of `port(...)`, `forward(...)`, or \
                 `forward_group(...)` declarations",
                described(ports_val)
            )));
        };
        let mut ports = Vec::with_capacity(ports_list.len());
        for item in ports_list.content() {
            let Some(decl) = DeclValue::from_value(*item) else {
                return Err(call.fail(format!(
                    "`ports` contains {}: expected `port(...)`, `forward(...)`, or \
                     `forward_group(...)` declarations",
                    described(*item)
                )));
            };
            if !matches!(decl.word, "port" | "forward" | "forward_group") {
                return Err(call.fail(format!(
                    "`ports` contains `{}()`: expected `port(...)`, `forward(...)`, or \
                     `forward_group(...)` declarations",
                    decl.word
                )));
            }
            ports.push(decl.id);
        }

        let mut landmarks = Vec::new();
        if let Some(lm_val) = keywords.given("landmarks") {
            let Some(dict) = DictRef::from_value(lm_val) else {
                return Err(call.fail(format!(
                    "`landmarks` is {}: expected a dict of landmark name to line expression",
                    described(lm_val)
                )));
            };
            let mut seen = BTreeSet::new();
            for (k, v) in dict.iter() {
                let key = validate_identifier_key(&call, "landmarks", k)?;
                if !seen.insert(key.clone()) {
                    return Err(call.fail(format!("`landmarks` defines duplicate key {key:?}")));
                }
                let Some(lv) = LineValue::from_value(v) else {
                    let hint = if v.unpack_str().is_some() {
                        " (a bare string is not a line; use `axis(...)`, `midline(...)`, \
                         `landmark(...)`, or `landmark_of(...)`)"
                    } else {
                        ""
                    };
                    return Err(call.fail(format!(
                        "`landmarks[{key:?}]` is {}: expected a line expression{hint}",
                        described(v)
                    )));
                };
                landmarks.push((key, lv.0.clone(), call.place.clone()));
            }
        }

        let layout = Layout::of(call.host);
        let mut guarantees = Vec::new();
        if let Some(g_val) = keywords.given("guarantees") {
            let Some(list) = ListRef::from_value(g_val) else {
                return Err(call.fail(format!(
                    "`guarantees` is {}: expected a list of `abut(...)`, `line_at(...)`, \
                     `continuable(...)`, `reaches(...)`, or `reaches_group(...)` declarations",
                    described(g_val)
                )));
            };
            let recorder = layout.recorder.borrow();
            for item in list.content() {
                let Some(decl) = DeclValue::from_value(*item) else {
                    return Err(call.fail(format!(
                        "`guarantees` contains {}: expected `abut(...)`, `line_at(...)`, \
                         `continuable(...)`, `reaches(...)`, or `reaches_group(...)`",
                        described(*item)
                    )));
                };
                if !matches!(
                    decl.word,
                    "abut" | "line_at" | "continuable" | "reaches" | "reaches_group"
                ) {
                    return Err(call.fail(format!(
                        "`guarantees` contains `{}()`: expected `abut(...)`, `line_at(...)`, \
                         `continuable(...)`, `reaches(...)`, or `reaches_group(...)`",
                        decl.word
                    )));
                }
                if let TrackedDeclKind::LineAt { line, .. } =
                    &recorder.interface_decls[decl.id].kind
                    && !matches!(line.as_ref(), ScriptLine::Landmark { .. })
                {
                    return Err(call.fail(
                        "`line_at` inside `guarantees` must reference a local `landmark(\"...\")`: \
                         publish the line in `landmarks = {\"<name>\": ...}` first and pass \
                         `landmark(\"<name>\")` to `line_at`",
                    ));
                }
                guarantees.push(decl.id);
            }
        }

        let mut requires_from_parent = Vec::new();
        if let Some(r_val) = keywords.given("requires_from_parent") {
            let Some(list) = ListRef::from_value(r_val) else {
                return Err(call.fail(format!(
                    "`requires_from_parent` is {}: expected a list of `connect(...)` declarations",
                    described(r_val)
                )));
            };
            for item in list.content() {
                let Some(decl) = DeclValue::from_value(*item) else {
                    return Err(call.fail(format!(
                        "`requires_from_parent` contains {}: expected `connect(...)` declarations",
                        described(*item)
                    )));
                };
                if decl.word != "connect" {
                    return Err(call.fail(format!(
                        "`requires_from_parent` contains `{}()`: expected `connect(...)` \
                         declarations",
                        decl.word
                    )));
                }
                requires_from_parent.push(decl.id);
            }
        }

        let id = {
            let mut recorder = layout.recorder.borrow_mut();
            for &decl_id in ports.iter().chain(&guarantees).chain(&requires_from_parent) {
                recorder.interface_decls[decl_id]
                    .consumers
                    .push(call.place.clone());
            }
            let id = recorder.interfaces.len();
            recorder.interfaces.push(RecordedInterface {
                ports,
                landmarks,
                guarantees,
                requires_from_parent,
                place: call.place,
            });
            id
        };
        Ok(eval.heap().alloc(InterfaceValue { id }))
    }
}
