"""Checks that block code has no side effects.

Block code (schematic and layout generators, benches, specs) may compute anything, but may
not read or write files, run programs, read the environment or use unseeded
randomness. The framework relies on this to cache and parallelize generators
and simulations. This check runs as a test of every `ledare_block`; it looks at
imports, names and attributes, so it catches mistakes, not determined
circumvention. Unseeded numpy randomness is caught by Ruff (NPY002), which
also runs on block code. Module-level mutable state is not detected.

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
    # The blocks of the framework's tests: the known failures, which place
    # each other, the block that reads its requirements' message, the block
    # whose variants read its parameters' message, the resistor of Ledare's
    # estimates, which a parent places, and the transistor of a block's own
    # figure for its transients.
    "ic.ledare.estimates_test",
    "ic.ledare.known_failure_test",
    "ic.ledare.requirements_files_test",
    "ic.ledare.transient_figures_test",
    "ic.ledare.variant_test",
    "ic.ledare.analysis",
    "ic.ledare.pdk.pdk",
    "ic.ledare.circuit.circuit_pb2",
    "ic.ledare.layout.layout",
    "ic.ledare.parameters_pb2",
    # Quantities: `value_in`, by which block code reads a figure in the
    # unit that it names, and `Quantity`.
    "ic.ledare.quantity.quantity",
    "ic.ledare.schematic.parts",
    "ic.ledare.schematic.intents",
    "ic.ledare.schematic.schematic",
    "ic.ledare.sim.simulator",
    "ic.ledare.spec.bench",
    "ic.ledare.spec.conditions",
    "ic.ledare.spec.spec",
    "ic.ledare.units",
    "ic.ledare.units_pb2",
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
    (
        "ic.ledare.sim.simulator",
        "_Simulator",
    ): "immediate simulation; declare bench measurements",
    ("ic.ledare.pdk.pdk", "root"): "reading PDK files",
    ("ic.ledare.pdk.pdk", "models_root"): "reading PDK files",
    ("ic.ledare.pdk.pdk", "mismatch_root"): "reading PDK files",
    ("ic.ledare.pdk.pdk", "load"): "loading PDKs (the framework passes one in)",
}

# Names that must not be imported from any module, since allowed modules may
# themselves import them (e.g. `from ic.ledare.spec.spec import os`).
FORBIDDEN_IMPORTED_NAMES = {
    "_monte_carlo_conditions": "inline sampling; declare a MonteCarlo population",
    "_Simulator": "immediate simulation; declare bench measurements",
    "Path": "file I/O",
    "environ": "reading the environment",
    "os": "the operating system",
    "pathlib": "file I/O",
    "shutil": "file I/O",
    "socket": "network I/O",
    "subprocess": "running programs",
    "sys": "the interpreter's state",
    "tempfile": "file I/O",
}

# Attributes that reach the outside world through allowed modules, e.g.
# numpy's file functions or a framework module's own imports.
FORBIDDEN_ATTRIBUTES = {
    "simulator": "immediate simulation; declare bench measurements",
    "_simulator": "immediate simulation; declare bench measurements",
    "environ": "reading the environment",
    "fromfile": "file I/O",
    "genfromtxt": "file I/O",
    "getenv": "reading the environment",
    "loadtxt": "file I/O",
    "memmap": "file I/O",
    "os": "the operating system",
    "popen": "running programs",
    "savetxt": "file I/O",
    "savez": "file I/O",
    "subprocess": "running programs",
    "system": "running programs",
    "tofile": "file I/O",
    # Only the framework writes layouts to files, with gdstk's writers, in
    # ic.ledare.layout.gds, which block code may not import.
    "write_gds": "file I/O",
    "write_oas": "file I/O",
}


# Public packages whose internals stay private: a block imports the package.
PUBLIC_PACKAGES = ("ic.ledare.layout.routing", "ic.ledare.layout.routing.pictures")


def _allowed(module: str) -> bool:
    return module in PUBLIC_PACKAGES or any(
        module == name or module.startswith(name + ".") for name in ALLOWED_MODULES
    )


# Why block code may not import a block's parameters library,
# `<name>_parameters`, which an allowed package such as ic.blocks holds.
PARAMETERS_LIBRARY = (
    "a block's parameters library, which reads files; a parent names its "
    "children's targets (`children`), which fill in their fields"
)


def _parameters_library(module: str) -> bool:
    """Whether `module` is a block's parameters library, which
    `ledare_block` and `ledare_variant` write as `<name>_parameters`."""
    return module.startswith("ic.") and module.rpartition(".")[2].endswith(
        "_parameters"
    )


# Attributes forbidden on particular modules, by the module's full name.
FORBIDDEN_MODULE_ATTRIBUTES = {
    "numpy": {"load": "file I/O", "save": "file I/O"},
    "ic.ledare.pdk.pdk": {
        "load": "loading PDKs (the framework passes one in)",
        "root": "reading PDK files",
        "models_root": "reading PDK files",
        "mismatch_root": "reading PDK files",
    },
}


def _module_aliases(tree: ast.AST) -> dict[str, str]:
    """Local names bound to modules by imports, and the modules' full names."""
    aliases: dict[str, str] = {}
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            for alias in node.names:
                aliases[alias.asname or alias.name.split(".")[0]] = (
                    alias.name if alias.asname else alias.name.split(".")[0]
                )
        elif isinstance(node, ast.ImportFrom) and node.module:
            for alias in node.names:
                aliases[alias.asname or alias.name] = f"{node.module}.{alias.name}"
    return aliases


def check_source(source: str, filename: str) -> list[str]:
    """Returns the problems found in `source`."""
    problems: list[str] = []
    tree = ast.parse(source, filename)
    aliases = _module_aliases(tree)
    for node in ast.walk(tree):
        where = f"{filename}:{getattr(node, 'lineno', 0)}"
        if isinstance(node, ast.Import):
            for alias in node.names:
                if not _allowed(alias.name):
                    problems.append(f"{where}: block code may not import {alias.name}")
                elif _parameters_library(alias.name):
                    problems.append(
                        f"{where}: block code may not import {alias.name} "
                        f"({PARAMETERS_LIBRARY})"
                    )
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
                    elif _parameters_library(module) or _parameters_library(
                        f"{module}.{alias.name}"
                    ):
                        problems.append(
                            f"{where}: block code may not import {module}.{alias.name} "
                            f"({PARAMETERS_LIBRARY})"
                        )
            for alias in node.names:
                reason = FORBIDDEN_IMPORTS.get(
                    (module, alias.name)
                ) or FORBIDDEN_IMPORTED_NAMES.get(alias.name)
                if module == "ic.ledare.layout.routing" and alias.name == "Path":
                    reason = None  # A retained wire path, not pathlib.Path.
                if reason:
                    problems.append(
                        f"{where}: block code may not import {module}.{alias.name} "
                        f"({reason})"
                    )
        elif isinstance(node, ast.Name) and node.id in FORBIDDEN_NAMES:
            problems.append(
                f"{where}: block code may not use {node.id} ({FORBIDDEN_NAMES[node.id]})"
            )
        elif (
            isinstance(node, ast.Attribute)
            and isinstance(node.value, ast.Name)
            and node.attr
            in FORBIDDEN_MODULE_ATTRIBUTES.get(aliases.get(node.value.id, ""), {})
        ):
            reason = FORBIDDEN_MODULE_ATTRIBUTES[aliases[node.value.id]][node.attr]
            problems.append(
                f"{where}: block code may not use {node.value.id}.{node.attr} ({reason})"
            )
        elif isinstance(node, ast.Attribute) and node.attr in FORBIDDEN_ATTRIBUTES:
            problems.append(
                f"{where}: block code may not use .{node.attr} "
                f"({FORBIDDEN_ATTRIBUTES[node.attr]})"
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
