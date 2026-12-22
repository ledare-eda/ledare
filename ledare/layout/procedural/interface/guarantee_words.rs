// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The words of what a block guarantees its parent beside its lines: `abut`,
//! `continuable`, `reaches` and `reaches_group`.

use procedural_host::{Call, Keywords, described, known_keywords, no_keywords, str_of};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use starlark::values::tuple::{TupleRef, UnpackTuple};

use super::access_words::unpack_access_leaves;
use super::declared::{DeclValue, TrackedDecl, TrackedDeclKind, UnionAccessValue};
use crate::host::Layout;
use crate::words::layout_call;

/// Unpacks `to = ...` on `reaches(...)` or `reaches_group(...)`: accepts a
/// single outline edge string or a non-empty list/tuple of distinct outline
/// edge strings along one axis (`"left"`/`"right"` or `"top"`/`"bottom"`).
fn unpack_to_edges<'v>(
    call: &Call<'_, '_>,
    word: &str,
    val: Value<'v>,
) -> starlark::Result<Vec<String>> {
    let items: Vec<Value<'v>> = if val.unpack_str().is_some() {
        vec![val]
    } else if let Some(list) = ListRef::from_value(val) {
        list.content().to_vec()
    } else if let Some(tuple) = TupleRef::from_value(val) {
        tuple.content().to_vec()
    } else {
        return Err(call.fail(format!(
            "`{word}` `to` is {}: expected an outline edge (\"left\", \"right\", \"top\", or \
             \"bottom\") or a list/tuple of edges",
            described(val)
        )));
    };
    if items.is_empty() {
        return Err(call.fail(format!(
            "`{word}` `to` must name at least one outline edge: \"left\", \"right\", \"top\", or \
             \"bottom\""
        )));
    }
    let mut edges = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let arg_name = if items.len() == 1 {
            "to".to_string()
        } else {
            format!("to[{idx}]")
        };
        let edge = str_of(
            call,
            &arg_name,
            *item,
            "an outline edge, \"left\", \"right\", \"top\", or \"bottom\"",
        )?;
        if !matches!(edge, "left" | "right" | "top" | "bottom") {
            return Err(call.fail(format!(
                "`{word}` `{arg_name}` is {edge:?}: expected \"left\", \"right\", \"top\", or \
                 \"bottom\""
            )));
        }
        if edges.iter().any(|e: &String| e == edge) {
            return Err(call.fail(format!("`{word}` `to` names edge {edge:?} more than once")));
        }
        edges.push(edge.to_string());
    }
    let has_h = edges.iter().any(|e| matches!(e.as_str(), "left" | "right"));
    let has_v = edges.iter().any(|e| matches!(e.as_str(), "top" | "bottom"));
    if has_h && has_v {
        let listed: Vec<String> = edges.iter().map(|e| format!("{e:?}")).collect();
        return Err(call.fail(format!(
            "`{word}` `to = [{}]` mixes horizontal and vertical outline edges: one site's \
             designated strip can only run normal to opposite sides along a single axis",
            listed.join(", ")
        )));
    }
    Ok(edges)
}

#[starlark_module]
pub(super) fn guarantee_words(builder: &mut GlobalsBuilder) {
    /// Cell edge abutment guarantee (`abut(edge, *more_edges)`).
    /// Also works as a legacy standalone call when `layout()` returns `None`.
    fn abut<'v>(
        #[starlark(args)] args: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "abut")?;
        no_keywords(&call, "abut", kwargs)?;
        if args.items.is_empty() {
            return Err(call
                .fail("`abut` names an edge or more, \"top\", \"bottom\", \"left\" or \"right\""));
        }
        let wanted = "\"top\", \"bottom\", \"left\" or \"right\", an edge of the cell";
        let mut edges = Vec::with_capacity(args.items.len());
        for (i, value) in args.items.iter().enumerate() {
            let argument = format!("edge {}", i + 1);
            let edge = str_of(&call, &argument, *value, wanted)?;
            if !["top", "bottom", "left", "right"].contains(&edge) {
                return Err(call.fail(format!("`{argument}` is {}: {wanted}", value.to_repr())));
            }
            edges.push(edge.to_string());
        }
        let layout = Layout::of(call.host);
        let id = {
            let mut recorder = layout.recorder.borrow_mut();
            let id = recorder.interface_decls.len();
            recorder.interface_decls.push(TrackedDecl {
                kind: TrackedDeclKind::Abut { edges },
                place: call.place,
                consumers: Vec::new(),
            });
            id
        };
        Ok(eval.heap().alloc(DeclValue { id, word: "abut" }))
    }

    /// Continuation offer (`continuable(port, *, site = None, along = None, to = None)`).
    fn continuable<'v>(
        #[starlark(require = pos)] port: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "continuable")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "continuable", &keywords, &["site", "along", "to"])?;
        let port_name = str_of(&call, "port", port, "a port name, a str")?.to_string();
        if port_name.is_empty() {
            return Err(call.fail("`continuable` port name must be non-empty"));
        }
        let site = match keywords.given("site") {
            None => None,
            Some(val) => {
                let key = str_of(&call, "site", val, "a non-empty site key identifier, a str")?;
                if key.is_empty() || !file_format::is_identifier(key) {
                    return Err(call.fail(format!(
                        "`continuable` `site` key {key:?} must be a non-empty identifier; omit \
                         `site` for a single unnamed site"
                    )));
                }
                Some(key.to_string())
            }
        };
        let to = match keywords.given("to") {
            None => None,
            Some(val) => {
                let edge = str_of(
                    &call,
                    "to",
                    val,
                    "an outline edge, \"left\", \"right\", \"top\", or \"bottom\"",
                )?;
                if !matches!(edge, "left" | "right" | "top" | "bottom") {
                    return Err(call.fail(format!(
                        "`continuable` `to` is {edge:?}: expected \"left\", \"right\", \"top\", \
                         or \"bottom\""
                    )));
                }
                Some(edge.to_string())
            }
        };
        let layout = Layout::of(call.host);
        let along = match keywords.given("along") {
            None => None,
            Some(val) => {
                if UnionAccessValue::from_value(val).is_some() {
                    return Err(call.fail(
                        "`continuable` `along` cannot be a `union(...)`: pass one straight run, \
                         straight piece, rail, or placed site",
                    ));
                }
                let recorder = layout.recorder.borrow();
                let mut leaves = Vec::new();
                unpack_access_leaves(&call, "along", val, &recorder, &mut leaves)?;
                if leaves.len() != 1 {
                    return Err(call.fail(format!(
                        "`continuable` `along` must select one straight conductor or placed site \
                         (got {})",
                        leaves.len()
                    )));
                }
                Some(leaves.remove(0))
            }
        };
        let id = {
            let mut recorder = layout.recorder.borrow_mut();
            let id = recorder.interface_decls.len();
            recorder.interface_decls.push(TrackedDecl {
                kind: TrackedDeclKind::Continuable {
                    port: port_name,
                    site,
                    along,
                    to,
                },
                place: call.place,
                consumers: Vec::new(),
            });
            id
        };
        Ok(eval.heap().alloc(DeclValue {
            id,
            word: "continuable",
        }))
    }

    /// Mating offer (`reaches(port, *, to, site = None, along = None)`).
    fn reaches<'v>(
        #[starlark(require = pos)] port: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "reaches")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "reaches", &keywords, &["to", "site", "along"])?;
        let port_name = str_of(&call, "port", port, "a port name, a str")?.to_string();
        if port_name.is_empty() {
            return Err(call.fail("`reaches` port name must be non-empty"));
        }
        let to_val = keywords
            .get("to")
            .ok_or_else(|| call.fail("`reaches` requires `to = ...`"))?;
        let to = unpack_to_edges(&call, "reaches", to_val)?;
        let site = match keywords.given("site") {
            None => None,
            Some(val) => {
                let key = str_of(&call, "site", val, "a non-empty site key identifier, a str")?;
                if key.is_empty() || !file_format::is_identifier(key) {
                    return Err(call.fail(format!(
                        "`reaches` `site` key {key:?} must be a non-empty identifier; omit `site` \
                         for a single unnamed site"
                    )));
                }
                Some(key.to_string())
            }
        };
        let layout = Layout::of(call.host);
        let along = match keywords.given("along") {
            None => None,
            Some(val) => {
                if UnionAccessValue::from_value(val).is_some() {
                    return Err(call.fail(
                        "`reaches` `along` cannot be a `union(...)`: pass one straight run, \
                         straight piece, rail, or placed site",
                    ));
                }
                let recorder = layout.recorder.borrow();
                let mut leaves = Vec::new();
                unpack_access_leaves(&call, "along", val, &recorder, &mut leaves)?;
                if leaves.len() != 1 {
                    return Err(call.fail(format!(
                        "`reaches` `along` must select one straight conductor or placed site \
                         (got {})",
                        leaves.len()
                    )));
                }
                Some(leaves.remove(0))
            }
        };
        let id = {
            let mut recorder = layout.recorder.borrow_mut();
            let id = recorder.interface_decls.len();
            recorder.interface_decls.push(TrackedDecl {
                kind: TrackedDeclKind::Reaches {
                    port: port_name,
                    to,
                    site,
                    along,
                },
                place: call.place,
                consumers: Vec::new(),
            });
            id
        };
        Ok(eval.heap().alloc(DeclValue {
            id,
            word: "reaches",
        }))
    }

    /// Group mating offer (`reaches_group(group, *, to)`).
    fn reaches_group<'v>(
        #[starlark(require = pos)] group: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "reaches_group")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "reaches_group", &keywords, &["to"])?;
        let group_name =
            str_of(&call, "group", group, "a local port group name, a str")?.to_string();
        if group_name.is_empty() {
            return Err(call.fail("`reaches_group` group name must be non-empty"));
        }
        let to_val = keywords
            .get("to")
            .ok_or_else(|| call.fail("`reaches_group` requires `to = ...`"))?;
        let to = unpack_to_edges(&call, "reaches_group", to_val)?;
        let layout = Layout::of(call.host);
        let id = {
            let mut recorder = layout.recorder.borrow_mut();
            let id = recorder.interface_decls.len();
            recorder.interface_decls.push(TrackedDecl {
                kind: TrackedDeclKind::ReachesGroup {
                    group: group_name,
                    to,
                },
                place: call.place,
                consumers: Vec::new(),
            });
            id
        };
        Ok(eval.heap().alloc(DeclValue {
            id,
            word: "reaches_group",
        }))
    }
}
