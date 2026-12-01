# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Compare literal C/C++ toolchain sections in Ledare and its project template."""

from __future__ import annotations

import ast
import sys
from pathlib import Path

_BEGIN = "# BEGIN pinned C/C++ toolchain"
_END = "# END pinned C/C++ toolchain"


def configuration(source: str) -> str:
    """Read a marked section, allowing comments but requiring literal arguments."""
    lines = source.splitlines()
    if lines.count(_BEGIN) != 1 or lines.count(_END) != 1:
        raise ValueError(f"expected exactly one {_BEGIN!r} and {_END!r}")
    start, end = lines.index(_BEGIN), lines.index(_END)
    if end <= start + 1:
        raise ValueError("missing C/C++ toolchain configuration")
    tree = ast.parse("\n".join(lines[start + 1 : end]))
    if not tree.body:
        raise ValueError("empty C/C++ toolchain configuration")
    for statement in tree.body:
        if not isinstance(statement, (ast.Assign, ast.Expr)) or not isinstance(
            statement.value, ast.Call
        ):
            raise ValueError("toolchain section must contain assignments and calls")
        call = statement.value
        for index, argument in enumerate(call.args):
            # use_repo takes the extension proxy, followed by literal repo names.
            if (
                isinstance(call.func, ast.Name)
                and call.func.id == "use_repo"
                and index == 0
                and isinstance(argument, ast.Name)
                and argument.id == "llvm"
            ):
                continue
            ast.literal_eval(argument)
        for keyword in call.keywords:
            if keyword.arg is None:
                raise ValueError("toolchain section must not unpack keyword arguments")
            ast.literal_eval(keyword.value)
    return ast.dump(tree, include_attributes=False)


def main(module: Path, template: Path, report: Path) -> None:
    configurations = []
    for path in (module, template):
        try:
            configurations.append(configuration(path.read_text()))
        except (ValueError, SyntaxError) as error:
            sys.exit(f"{path}: cannot check C/C++ toolchain: {error}")
    if configurations[0] != configurations[1]:
        sys.exit(
            f"{template}: pinned C/C++ toolchain must match {module}. "
            f"Copy the section between {_BEGIN!r} and {_END!r} from {module}."
        )
    report.touch()


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3]))
