// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: Apache-2.0

//! Inspect real BUILD files for the top-level metadata default and query call.

use std::env;
use std::fs;
use std::process::ExitCode;

use starlark::syntax::ast::{ArgumentP, AstExpr, AstLiteral, Expr, Stmt};
use starlark::syntax::{AstModule, Dialect};

fn literal(expr: &AstExpr) -> Option<&str> {
    match &expr.node {
        Expr::Literal(AstLiteral::String(value)) => Some(&value.node),
        _ => None,
    }
}

fn check_build(path: &str, source: String, expected: &str) -> Result<(), String> {
    let ast = AstModule::parse(path, source, &Dialect::Standard).map_err(|err| err.to_string())?;
    let top_level = match &ast.statement().node {
        Stmt::Statements(statements) => statements.as_slice(),
        _ => std::slice::from_ref(ast.statement()),
    };
    let mut license_check = None;
    let mut calls = 0;
    let mut default_matches = expected == "-";
    for statement in top_level {
        match &statement.node {
            Stmt::Load(load) if load.module.node == "//LICENSES:lint.bzl" => {
                license_check = load
                    .args
                    .iter()
                    .find(|arg| arg.their.node == "license_check")
                    .map(|arg| arg.local.node.ident.as_str());
            }
            Stmt::Expression(expr) => {
                let Expr::Call(callee, args) = &expr.node else {
                    continue;
                };
                let Expr::Identifier(ident) = &callee.node else {
                    continue;
                };
                if license_check == Some(ident.ident.as_str())
                    && matches!(args.args.as_slice(), [arg] if matches!(
                        &arg.node,
                        ArgumentP::Named(name, value)
                            if name.node == "name" && literal(value) == Some("license_query")
                    ))
                {
                    calls += 1;
                }
                if ident.ident == "package" && expected != "-" {
                    default_matches = args.args.iter().any(|arg| {
                        matches!(
                            &arg.node,
                            ArgumentP::Named(name, value) if name.node == "default_package_metadata"
                                && matches!(
                                    &value.node,
                                    Expr::List(values)
                                        if matches!(values.as_slice(), [value] if literal(value) == Some(expected))
                                )
                        )
                    });
                }
            }
            _ => {}
        }
    }
    if calls != 1 {
        return Err("expected one top-level license_check(name = \"license_query\") call".into());
    }
    if !default_matches {
        return Err(format!(
            "expected package(default_package_metadata = [\"{expected}\"])"
        ));
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    let mut failed = false;
    for pair in args.chunks_exact(2) {
        let (path, expected) = (&pair[0], &pair[1]);
        let result = fs::read_to_string(path)
            .map_err(|err| err.to_string())
            .and_then(|source| check_build(path, source, expected));
        if let Err(err) = result {
            eprintln!("{path}: {err}");
            failed = true;
        }
    }
    if failed || args.len() % 2 != 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::check_build;

    #[test]
    fn requires_real_top_level_call_of_the_loaded_macro() {
        let load = "load(\"//LICENSES:lint.bzl\", check = \"license_check\")\n";
        for source in [
            "# check(name = \"license_query\")",
            "exports_files([\"check(name = 'license_query')\"])",
            "value = check",
            "check(name = \"different_name\")",
        ] {
            assert!(check_build("BUILD.bazel", format!("{load}{source}"), "-").is_err());
        }
        assert!(
            check_build(
                "BUILD.bazel",
                format!("{load}exports_files([\"source\"])\ncheck(name = \"license_query\")"),
                "-",
            )
            .is_ok(),
        );
    }

    #[test]
    fn requires_the_explicit_package_default_even_in_an_empty_package() {
        let source = concat!(
            "load(\"//LICENSES:lint.bzl\", \"license_check\")\n",
            "package(default_package_metadata = [\"//LICENSES:apache_2_0\"])\n",
            "license_check(name = \"license_query\")\n",
        );
        assert!(check_build("BUILD", source.into(), "//LICENSES:apache_2_0").is_ok());
        assert!(check_build("BUILD", source.into(), "//LICENSES:gpl_3_0_only").is_err());
    }
}
