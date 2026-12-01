# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Check MODULE.bazel Python toolchain registrations and template dep pins."""

from __future__ import annotations

import argparse
import ast
import sys
from collections.abc import Sequence
from pathlib import Path


def _python_extension_names(module: ast.Module) -> set[str]:
    extensions: set[str] = set()
    for statement in module.body:
        if not isinstance(statement, ast.Assign):
            continue
        call = statement.value
        if (
            isinstance(call, ast.Call)
            and isinstance(call.func, ast.Name)
            and call.func.id == "use_extension"
            and len(call.args) >= 2
            and isinstance(call.args[0], ast.Constant)
            and call.args[0].value == "@rules_python//python/extensions:python.bzl"
            and isinstance(call.args[1], ast.Constant)
            and call.args[1].value == "python"
        ):
            extensions.update(
                target.id
                for target in statement.targets
                if isinstance(target, ast.Name)
            )
    return extensions


def _python_toolchain_registrations(source: str) -> list[tuple[str, bool]]:
    module = ast.parse(source)
    extensions = _python_extension_names(module)
    registrations: list[tuple[str, bool]] = []
    for statement in module.body:
        if not isinstance(statement, ast.Expr):
            continue
        call = statement.value
        if (
            isinstance(call, ast.Call)
            and isinstance(call.func, ast.Attribute)
            and isinstance(call.func.value, ast.Name)
            and call.func.value.id in extensions
            and call.func.attr == "toolchain"
        ):
            version: str | None = None
            is_default = False
            for keyword in call.keywords:
                if (
                    keyword.arg == "python_version"
                    and isinstance(keyword.value, ast.Constant)
                    and isinstance(keyword.value.value, str)
                ):
                    version = keyword.value.value
                elif (
                    keyword.arg == "is_default"
                    and isinstance(keyword.value, ast.Constant)
                    and isinstance(keyword.value.value, bool)
                ):
                    is_default = keyword.value.value
            if version is not None:
                registrations.append((version, is_default))
    return registrations


def registered_python_versions(source: str) -> set[str]:
    """Read literal toolchain registrations from rules_python extension usages."""
    return {version for version, _ in _python_toolchain_registrations(source)}


def default_python_versions(source: str) -> set[str]:
    """Read literal default toolchain registrations (`is_default = True`)."""
    return {
        version
        for version, is_default in _python_toolchain_registrations(source)
        if is_default
    }


def bazel_dep_versions(source: str) -> dict[str, str]:
    """Read literal `bazel_dep(name = ..., version = ...)` pins."""
    module = ast.parse(source)
    versions: dict[str, str] = {}
    for statement in module.body:
        if not isinstance(statement, ast.Expr):
            continue
        call = statement.value
        if (
            isinstance(call, ast.Call)
            and isinstance(call.func, ast.Name)
            and call.func.id == "bazel_dep"
        ):
            name: str | None = None
            version: str | None = None
            for keyword in call.keywords:
                if (
                    keyword.arg == "name"
                    and isinstance(keyword.value, ast.Constant)
                    and isinstance(keyword.value.value, str)
                ):
                    name = keyword.value.value
                elif (
                    keyword.arg == "version"
                    and isinstance(keyword.value, ast.Constant)
                    and isinstance(keyword.value.value, str)
                ):
                    version = keyword.value.value
            if name is not None and version is not None:
                versions[name] = version
    return versions


def main(
    module: Path,
    expected: str,
    report: Path,
    *,
    require_default: bool = False,
    match_module: Path | None = None,
    match_deps: Sequence[str] = (),
) -> None:
    source = module.read_text()
    if expected not in registered_python_versions(source):
        sys.exit(
            f"{module} must register Python {expected} with python.toolchain(), "
            "matching //ledare:language_versions.bzl."
        )
    if require_default and expected not in default_python_versions(source):
        sys.exit(
            f"{module} must register Python {expected} with "
            "python.toolchain(is_default = True, ...), matching "
            "//ledare:language_versions.bzl."
        )
    if match_deps:
        if match_module is None:
            sys.exit("--match-dep requires --match-module")
        expected_deps = bazel_dep_versions(match_module.read_text())
        actual_deps = bazel_dep_versions(source)
        for dep in match_deps:
            if dep not in expected_deps:
                sys.exit(f"{match_module} does not pin bazel_dep {dep!r}")
            if actual_deps.get(dep) != expected_deps[dep]:
                sys.exit(
                    f"{module} must pin bazel_dep {dep!r} to {expected_deps[dep]!r} "
                    f"(matching {match_module}); got {actual_deps.get(dep)!r}"
                )
    report.touch()


def _parse_args(argv: Sequence[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser()
    parser.add_argument("module", type=Path)
    parser.add_argument("expected")
    parser.add_argument("report", type=Path)
    parser.add_argument("--require-default", action="store_true")
    parser.add_argument("--match-module", type=Path)
    parser.add_argument("--match-dep", action="append", default=[])
    return parser.parse_args(argv)


if __name__ == "__main__":
    args = _parse_args(sys.argv[1:])
    main(
        args.module,
        args.expected,
        args.report,
        require_default=args.require_default,
        match_module=args.match_module,
        match_deps=args.match_dep,
    )
