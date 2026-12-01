# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Check that MODULE.bazel registers the shared Python version."""

from __future__ import annotations

import ast
import sys
from pathlib import Path


def registered_python_versions(source: str) -> set[str]:
    """Read literal toolchain registrations from rules_python extension usages."""
    module = ast.parse(source)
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
    versions: set[str] = set()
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
            for keyword in call.keywords:
                if (
                    keyword.arg == "python_version"
                    and isinstance(keyword.value, ast.Constant)
                    and isinstance(keyword.value.value, str)
                ):
                    versions.add(keyword.value.value)
    return versions


def main(module: Path, expected: str, report: Path) -> None:
    if expected not in registered_python_versions(module.read_text()):
        sys.exit(
            f"{module} must register Python {expected} with python.toolchain(), "
            "matching //ledare:language_versions.bzl."
        )
    report.touch()


if __name__ == "__main__":
    main(Path(sys.argv[1]), sys.argv[2], Path(sys.argv[3]))
