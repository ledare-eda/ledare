# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks that block code has no side effects.

Block code (schematic generators, benches, specs, and measurement types'
modules) may compute anything, but may not read or write
files, run programs, read the environment or use unseeded randomness; a
measurement type's module may only call the framework's entry point of its
program, `program.serve`, in its `if __name__ == "__main__":`. The
framework relies on this to cache and parallelize generators and
simulations. This check runs as a test of every `ledare_block` and every
`ledare_measurement`; it looks at imports, names and attributes, so it
catches mistakes, not determined circumvention. Unseeded numpy randomness is caught by Ruff (NPY002), which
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
    "blocks",
    # The blocks of the framework's tests: the shared chain of two
    # stages, the passives that parents place, the known failures, which place
    # each other, the block that reads its requirements' message, the block
    # whose variants read its parameters' message, the resistor of Ledare's
    # estimates, which a parent places, the transistor of a block's own
    # figure for its transients, the blocks drawn from their stick diagram
    # and from their procedural layout, which parents place, the blocks
    # whose schematics are scripts and those whose schematics are drawn
    # schematics' files, whose specs read their parameters' messages, the
    # filter of passives that its rows turn, the block cut into subcells,
    # whose schematic reads its parameters' message, and the rows of
    # capacitor units, whose schematics read their parameters' message.
    "ledare.tests.capacitor_units_test",
    "ledare.tests.chain_fixture",
    "ledare.tests.passives_fixture",
    "ledare.tests.estimates_test",
    "ledare.tests.known_failure_test",
    "ledare.tests.requirements_files_test",
    "ledare.tests.schi_block_test",
    "ledare.tests.script_block_test",
    "ledare.tests.script_layout_test",
    "ledare.tests.stick_block_test",
    "ledare.tests.subcell_test",
    "ledare.tests.transient_figures_test",
    "ledare.tests.turned_passives_test",
    "ledare.tests.variant_test",
    "ledare.spec.measurements.analysis",
    "ledare.pdk.pdk",
    "ledare.circuit.circuit_pb2",
    "ledare.parameters_pb2",
    # Quantities: `value_in`, by which block code reads a figure in the
    # unit that it names, and `Quantity`.
    "ledare.quantity.quantity",
    "ledare.schematic.parts",
    "ledare.schematic.intents",
    "ledare.schematic.schematic",
    "ledare.sim.simulator",
    "ledare.spec.conditions",
    # A measurement type's interface, and its roles' messages; the figure
    # that it shows of a call's result, which its `show` builds; and what the
    # types that read a gain from an AC analysis share, and the comparators'
    # types their clocked fixture, stimulus and readings, which a block's
    # type may call too.
    "ledare.spec.measurements.library.comparator",
    "ledare.spec.measurements.figure",
    "ledare.spec.measurements.library.gain",
    "ledare.spec.measurements.measurement_type",
    "ledare.spec.measurements.roles_pb2",
    "ledare.units",
    "ledare.units_pb2",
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
        "ledare.sim.simulator",
        "_Simulator",
    ): "immediate simulation; declare bench measurements",
    ("ledare.pdk.pdk", "root"): "reading PDK files",
    ("ledare.pdk.pdk", "models_root"): "reading PDK files",
    ("ledare.pdk.pdk", "mismatch_root"): "reading PDK files",
    ("ledare.pdk.pdk", "load"): "loading PDKs (the framework passes one in)",
}

# Names that must not be imported from any module, since allowed modules may
# themselves import them (e.g. `from ledare.spec.conditions import os`).
FORBIDDEN_IMPORTED_NAMES = {
    "_monte_carlo_conditions": "inline sampling; declare a Monte Carlo population in the spec, monte_carlo(...)",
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
    # ledare.layout.gds, which block code may not import.
    "write_gds": "file I/O",
    "write_oas": "file I/O",
}


# The package of Ledare's measurement types, whose schemas' modules
# (`<type>_pb2`) a type's module imports.
MEASUREMENTS = "ledare.spec.measurements"

# The framework's entry point of a measurement type's program, which reads
# its requests' file and writes its responses': a type's module calls it
# last, `if __name__ == "__main__": program.serve(TheType())`, and uses it
# nowhere else (ledare/spec/measurements/measurement.bzl).
ENTRY_MODULE = MEASUREMENTS + ".program"
ENTRY_POINT = "serve"


def _allowed(module: str) -> bool:
    if module.startswith(MEASUREMENTS + ".") and module.endswith("_pb2"):
        return True
    return any(
        module == name or module.startswith(name + ".") for name in ALLOWED_MODULES
    )


def _main_guarded(tree: ast.AST) -> set[ast.AST]:
    """The nodes inside a module's `if __name__ == "__main__":`."""
    found: set[ast.AST] = set()
    for node in getattr(tree, "body", []):
        if (
            isinstance(node, ast.If)
            and isinstance(node.test, ast.Compare)
            and isinstance(node.test.left, ast.Name)
            and node.test.left.id == "__name__"
            and len(node.test.ops) == 1
            and isinstance(node.test.ops[0], ast.Eq)
            and len(node.test.comparators) == 1
            and isinstance(node.test.comparators[0], ast.Constant)
            and node.test.comparators[0].value == "__main__"
        ):
            for statement in node.body:
                found.update(ast.walk(statement))
    return found


def _entry_names(tree: ast.AST) -> dict[str, bool]:
    """The local names that a module binds to the entry point's module or
    to the entry point itself, each whether it is the module."""
    found: dict[str, bool] = {}
    for node in ast.walk(tree):
        if isinstance(node, ast.ImportFrom) and not node.level:
            for alias in node.names:
                if f"{node.module}.{alias.name}" == ENTRY_MODULE:
                    found[alias.asname or alias.name] = True
                elif node.module == ENTRY_MODULE and alias.name == ENTRY_POINT:
                    found[alias.asname or alias.name] = False
    return found


def _entry_problems(tree: ast.AST, filename: str) -> list[str]:
    """Where a module uses the entry point otherwise than by calling it in
    its `if __name__ == "__main__":`, or uses its module for anything
    else."""
    names = _entry_names(tree)
    if not names:
        return []
    guarded = _main_guarded(tree)
    parents = {
        child: parent
        for parent in ast.walk(tree)
        for child in ast.iter_child_nodes(parent)
    }
    problems: list[str] = []
    for node in ast.walk(tree):
        if not (isinstance(node, ast.Name) and node.id in names):
            continue
        called = node
        if names[node.id]:
            attribute = parents.get(node)
            if not (
                isinstance(attribute, ast.Attribute) and attribute.attr == ENTRY_POINT
            ):
                problems.append(
                    f"{filename}:{node.lineno}: block code may use {ENTRY_MODULE} "
                    f"only to call {ENTRY_POINT}"
                )
                continue
            called = attribute
        call = parents.get(called)
        if not (isinstance(call, ast.Call) and call.func is called and node in guarded):
            problems.append(
                f"{filename}:{node.lineno}: block code may call {ENTRY_POINT} only in "
                'its `if __name__ == "__main__":`, which a measurement type\'s program '
                "runs"
            )
    return problems


# Why block code may not import a block's parameters library,
# `<name>_parameters`, which an allowed package such as blocks holds.
PARAMETERS_LIBRARY = (
    "a block's parameters library, which reads files; a parent names its "
    "children's targets (`children`), which fill in their fields"
)


def _parameters_library(module: str) -> bool:
    """Whether `module` is a block's parameters library, which
    `ledare_block` and `ledare_variant` write as `<name>_parameters`."""
    return module.startswith(("blocks.", "ledare.")) and module.endswith("_parameters")


# Attributes forbidden on particular modules, by the module's full name.
FORBIDDEN_MODULE_ATTRIBUTES = {
    "numpy": {"load": "file I/O", "save": "file I/O"},
    "ledare.pdk.pdk": {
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
                if alias.name == ENTRY_MODULE:
                    problems.append(
                        f"{where}: import {ENTRY_MODULE}'s {ENTRY_POINT} by name, "
                        f"`from {MEASUREMENTS} import program`"
                    )
                elif not _allowed(alias.name):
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
                # `from ledare.spec.measurements import analysis` imports the
                # module ledare.spec.measurements.analysis; `from math import
                # pi` imports from math.
                for alias in node.names:
                    if f"{module}.{alias.name}" == ENTRY_MODULE or (
                        module == ENTRY_MODULE and alias.name == ENTRY_POINT
                    ):
                        continue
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
    return problems + _entry_problems(tree, filename)


def main(paths: Sequence[str]) -> int:
    problems: list[str] = []
    for path in paths:
        if path.endswith(".py"):
            problems.extend(check_source(Path(path).read_text(), path))
    for problem in problems:
        print(problem)
    if problems:
        print("\nBlock code must not have side effects; see docs/concepts.md.")
        return 1
    print(f"Checked {len(paths)} files: no side effects found.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
