"""Checks that block code has no side effects.

Block code (schematic generators, benches, specs) may compute anything, but may
not read or write files, run programs, read the environment or use unseeded
randomness. The framework relies on this to cache and parallelize generators
and simulations. This check runs as a test of every `ledare_block`; it looks at
imports and names, so it catches mistakes, not determined circumvention.

Usage: purity <file.py>...
"""

from __future__ import annotations

import ast
import sys
from collections.abc import Sequence
from pathlib import Path

# Modules block code may import, and their submodules.
ALLOWED_MODULES = (
    "__future__",
    "abc",
    "cmath",
    "collections",
    "dataclasses",
    "enum",
    "fractions",
    "functools",
    "google.protobuf.message",
    "ic.blocks",
    "ic.ledare.analysis",
    "ic.ledare.pdk.pdk",
    "ic.ledare.proto",
    "ic.ledare.schematic.parts",
    "ic.ledare.schematic.schematic",
    "ic.ledare.sim.simulator",
    "ic.ledare.spec.conditions",
    "ic.ledare.spec.spec",
    "ic.ledare.units",
    "itertools",
    "math",
    "numpy",
    "operator",
    "scipy",
    "statistics",
    "typing",
)

# Names that give access to the outside world.
FORBIDDEN_NAMES = {
    "__import__": "dynamic imports",
    "breakpoint": "debugging hooks",
    "compile": "dynamic code",
    "eval": "dynamic code",
    "exec": "dynamic code",
    "input": "reading input",
    "open": "file I/O",
}

# Names that must not be imported from allowed modules.
FORBIDDEN_IMPORTS = {
    ("ic.ledare.pdk.pdk", "root"): "reading PDK files",
    ("ic.ledare.pdk.pdk", "load"): "loading PDKs (the framework passes one in)",
}


def _allowed(module: str) -> bool:
    return any(
        module == name or module.startswith(name + ".") for name in ALLOWED_MODULES
    )


def check_source(source: str, filename: str) -> list[str]:
    """Returns the problems found in `source`."""
    problems: list[str] = []
    tree = ast.parse(source, filename)
    for node in ast.walk(tree):
        where = f"{filename}:{getattr(node, 'lineno', 0)}"
        if isinstance(node, ast.Import):
            for alias in node.names:
                if not _allowed(alias.name):
                    problems.append(f"{where}: block code may not import {alias.name}")
        elif isinstance(node, ast.ImportFrom):
            module = node.module or ""
            if node.level:
                problems.append(f"{where}: use absolute imports in block code")
            else:
                # `from ic.ledare import analysis` imports the module
                # ic.ledare.analysis; `from math import pi` imports from math.
                for alias in node.names:
                    if not (_allowed(module) or _allowed(f"{module}.{alias.name}")):
                        problems.append(
                            f"{where}: block code may not import {module}.{alias.name}"
                        )
            for alias in node.names:
                reason = FORBIDDEN_IMPORTS.get((module, alias.name))
                if reason:
                    problems.append(
                        f"{where}: block code may not import {module}.{alias.name} "
                        f"({reason})"
                    )
        elif isinstance(node, ast.Name) and node.id in FORBIDDEN_NAMES:
            problems.append(
                f"{where}: block code may not use {node.id} ({FORBIDDEN_NAMES[node.id]})"
            )
        elif isinstance(node, ast.Global):
            problems.append(f"{where}: block code may not modify global state")
    return problems


def main(paths: Sequence[str]) -> int:
    problems: list[str] = []
    for path in paths:
        if path.endswith(".py"):
            problems.extend(check_source(Path(path).read_text(), path))
    for problem in problems:
        print(problem)
    if problems:
        print(
            "\nBlock code must not have side effects; see ic/ledare/docs/concepts.md."
        )
        return 1
    print(f"Checked {len(paths)} files: no side effects found.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
