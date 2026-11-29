// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The `starlark` crate evaluates a script as procedural schematics' host
//! will: statements at the top level, no `load`, no types, and a builtin
//! that records each call into the host's state.

use std::cell::RefCell;

use starlark::any::ProvidesStaticType;
use starlark::environment::{Globals, GlobalsBuilder, Module};
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::syntax::{AstModule, Dialect, DialectTypes};
use starlark::values::none::NoneType;

/// The host's state: each call of `part`, its name and size.
#[derive(Debug, Default, ProvidesStaticType)]
struct Calls(RefCell<Vec<(String, i32)>>);

#[starlark_module]
fn builtins(builder: &mut GlobalsBuilder) {
    fn part(name: &str, size: i32, eval: &mut Evaluator) -> starlark::Result<NoneType> {
        let calls = eval
            .extra
            .and_then(|extra| extra.downcast_ref::<Calls>())
            .expect("the host's state");
        calls.0.borrow_mut().push((name.to_owned(), size));
        Ok(NoneType)
    }
}

/// A script's dialect: statements at the top level, no `load`, no types.
fn dialect() -> Dialect {
    Dialect {
        enable_top_level_stmt: true,
        enable_load: false,
        enable_types: DialectTypes::Disable,
        ..Dialect::Standard
    }
}

/// Evaluates `script`, returning the calls of `part` that it made.
fn evaluate(script: &str) -> starlark::Result<Vec<(String, i32)>> {
    let ast = AstModule::parse("script.schi.star", script.to_owned(), &dialect())?;
    let globals: Globals = GlobalsBuilder::standard().with(builtins).build();
    let calls = Calls::default();
    Module::with_temp_heap(|module| {
        let mut eval = Evaluator::new(&module);
        eval.extra = Some(&calls);
        eval.eval_module(ast, &globals).map(|_| ())
    })?;
    Ok(calls.0.into_inner())
}

/// The line, from 1, that `error` stands at.
fn line(error: &starlark::Error) -> usize {
    error.span().expect("a place").resolve_span().begin.line + 1
}

#[test]
fn a_top_level_for_calls_the_builtin() {
    let script = "\
for i in range(3):
    part(\"m%d\" % i, size = 2 * i + 1)
";
    assert_eq!(
        evaluate(script).unwrap(),
        [
            ("m0".to_owned(), 1),
            ("m1".to_owned(), 3),
            ("m2".to_owned(), 5)
        ],
    );
}

#[test]
fn an_error_carries_its_line() {
    let script = "\
part(\"a\", size = 1)

part(\"b\", size = \"big\")
";
    let error = evaluate(script).unwrap_err();
    assert_eq!(line(&error), 3, "{error}");
}

#[test]
fn a_syntax_error_carries_its_line() {
    let error = evaluate("part(\"a\", size = 1)\npart(\n").unwrap_err();
    assert_eq!(line(&error), 3, "{error}");
}

#[test]
fn load_is_refused() {
    let error = evaluate("load(\"other.star\", \"x\")\n").unwrap_err();
    assert_eq!(line(&error), 1, "{error}");
}
