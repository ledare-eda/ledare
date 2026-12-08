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

Usage: purity [--measurement] [--package=<pkg>]... <file.py>...
"""

from __future__ import annotations

import ast
import sys
from collections.abc import Sequence
from pathlib import Path

# Modules both block code and measurement types may import, and their submodules.
_COMMON_ALLOWED_MODULES = (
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
    "ledare.circuit.circuit_pb2",
    # Quantities: `value_in`, by which code reads a figure in the unit that it
    # names, and `Quantity`.
    "ledare.quantity.quantity",
    # The public measurement API (`//ledare/spec/measurements`) and the library's
    # shared helpers (`gain`, `comparator`).
    "ledare.spec.measurements.analysis",
    "ledare.spec.measurements.figure",
    "ledare.spec.measurements.library.comparator",
    "ledare.spec.measurements.library.gain",
    "ledare.spec.measurements.measurement_type",
    "ledare.spec.measurements.roles_pb2",
    "itertools",
    "math",
    "numpy",
    "operator",
    "scipy",
    "statistics",
    "typing",
)

# Modules measurement types may import in `--measurement` mode: only the public
# measurement API, `//ledare/quantity`, `circuit_pb2`, Ledare's library helpers,
# pure stdlib, numpy/scipy, `blocks`, plus the type's
# own package when declared outside `ledare` (or its package's direct generated
# `*_pb2` schemas when declared under `ledare`).
MEASUREMENT_ALLOWED_MODULES = _COMMON_ALLOWED_MODULES + (
    "ledare.quantity.quantity_pb2",
)

# Modules block code (schematic generators, benches, specs) may import, and
# their submodules.
ALLOWED_MODULES = _COMMON_ALLOWED_MODULES + (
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
    "ledare.pdk.pdk",
    "ledare.parameters_pb2",
    "ledare.schematic.parts",
    "ledare.schematic.intents",
    "ledare.schematic.schematic",
    "ledare.spec.conditions",
    "ledare.units",
    "ledare.units_pb2",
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
    ("ledare.pdk.pdk", "root"): "reading PDK files",
    ("ledare.pdk.pdk", "models_root"): "reading PDK files",
    ("ledare.pdk.pdk", "mismatch_root"): "reading PDK files",
    ("ledare.pdk.pdk", "cell_devices_path"): "reading PDK files",
    ("ledare.pdk.pdk", "layer_properties_path"): "reading PDK files",
    ("ledare.pdk.pdk", "from_manifest"): "loading PDKs (the framework passes one in)",
    ("ledare.pdk.pdk", "manifest_of"): "reading PDK files",
    ("ledare.pdk.pdk", "resolve"): "reading PDK files",
    ("ledare.pdk.pdk", "load"): "loading PDKs (the framework passes one in)",
}

# The measurement API's reader of plots (ledare/spec/measurements/
# plots_extension.rs), which maps in place the files of the directories that
# its program's entry point alone vouches for: a type that named it could
# map any file.
_PLOTS = "the measurement API's reader of plots, which maps files"

# Names that must not be imported from any module, since allowed modules may
# themselves import them (e.g. `from ledare.spec.conditions import os`).
FORBIDDEN_IMPORTED_NAMES = {
    "_monte_carlo_conditions": "inline sampling; declare a Monte Carlo population in the spec, monte_carlo(...)",
    "_Simulator": "immediate simulation; declare bench measurements",
    # By any module that imports it, as measurement_type does.
    "_plots": _PLOTS,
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
    # Of a module that imports it, or of a value that holds it, as a Result.
    "_plots": _PLOTS,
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


def _split_package(package: str) -> tuple[str | None, str | None]:
    """Converts a Bazel package path passed to `--package` into
    `(outside_ledare_package, inside_ledare_generated_package)`.

    Packages outside `ledare/` may import their own modules and schemas;
    packages under `ledare/` may import only their own direct generated
    `*_pb2` schema modules, never Ledare framework Python."""
    cleaned = package.strip("/")
    if not cleaned:
        return None, None
    dotted = cleaned.replace("/", ".")
    if cleaned == "ledare" or cleaned.startswith("ledare/"):
        return None, dotted
    return dotted, None


def _path_module(path: str) -> str | None:
    """Converts a checked relative `.py` path into its dotted Python module
    name, excluding Ledare's non-test framework modules."""
    normalized = path.removeprefix("./")
    if not normalized.endswith(".py") or normalized.startswith(("/", "..")):
        return None
    module = normalized.removesuffix(".py").replace("/", ".")
    if module.endswith(".__init__"):
        module = module.removesuffix(".__init__")
    if module == "ledare" or (
        module.startswith("ledare.")
        and not module.startswith(
            ("ledare.tests.", "ledare.spec.measurements.testdata.")
        )
    ):
        return None
    return module


def _direct_generated_in(module: str, package: str) -> bool:
    """Whether `module` is a direct generated `*_pb2` module of `package`."""
    prefix = package + "."
    if not module.startswith(prefix):
        return False
    tail = module[len(prefix) :]
    return "." not in tail and tail.endswith("_pb2")


def _allowed(
    module: str,
    *,
    measurement: bool = False,
    allowed_packages: Sequence[str] = (),
    allowed_generated_packages: Sequence[str] = (),
    allowed_modules: Sequence[str] = (),
) -> bool:
    if _direct_generated_in(module, MEASUREMENTS) or _direct_generated_in(
        module, MEASUREMENTS + ".library"
    ):
        return True
    if any(_direct_generated_in(module, pkg) for pkg in allowed_generated_packages):
        return True
    if module in allowed_modules:
        return True
    base = MEASUREMENT_ALLOWED_MODULES if measurement else ALLOWED_MODULES
    return any(
        module == name or module.startswith(name + ".")
        for name in (*base, *allowed_packages)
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


# The loader of a block's description and its generator file, which block
# code may not import, and why (ledare/block.py).
LOADER = "ledare.block"
LOADER_REASON = (
    "the loader of a block's description, which reads files; a parent names "
    "its children's targets (`children`), which fill in their fields"
)


def _loader(module: str) -> bool:
    """Whether `module` is the loader of a block's description, or of it."""
    return module == LOADER or module.startswith(LOADER + ".")


# Attributes forbidden on particular modules, by the module's full name.
FORBIDDEN_MODULE_ATTRIBUTES = {
    "numpy": {"load": "file I/O", "save": "file I/O"},
    "ledare.pdk.pdk": {
        "load": "loading PDKs (the framework passes one in)",
        "from_manifest": "loading PDKs (the framework passes one in)",
        "manifest_of": "reading PDK files",
        "resolve": "reading PDK files",
        "cell_devices_path": "reading PDK files",
        "layer_properties_path": "reading PDK files",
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


def check_source(
    source: str,
    filename: str,
    *,
    measurement: bool = False,
    allowed_packages: Sequence[str] = (),
    allowed_generated_packages: Sequence[str] = (),
    allowed_modules: Sequence[str] = (),
) -> list[str]:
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
                elif _loader(alias.name):
                    problems.append(
                        f"{where}: block code may not import {alias.name} "
                        f"({LOADER_REASON})"
                    )
                elif not _allowed(
                    alias.name,
                    measurement=measurement,
                    allowed_packages=allowed_packages,
                    allowed_generated_packages=allowed_generated_packages,
                    allowed_modules=allowed_modules,
                ):
                    problems.append(f"{where}: block code may not import {alias.name}")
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
                    if _loader(module) or _loader(f"{module}.{alias.name}"):
                        problems.append(
                            f"{where}: block code may not import "
                            f"{module}.{alias.name} ({LOADER_REASON})"
                        )
                        continue
                    if not (
                        _allowed(
                            module,
                            measurement=measurement,
                            allowed_packages=allowed_packages,
                            allowed_generated_packages=allowed_generated_packages,
                            allowed_modules=allowed_modules,
                        )
                        or _allowed(
                            f"{module}.{alias.name}",
                            measurement=measurement,
                            allowed_packages=allowed_packages,
                            allowed_generated_packages=allowed_generated_packages,
                            allowed_modules=allowed_modules,
                        )
                    ):
                        problems.append(
                            f"{where}: block code may not import {module}.{alias.name}"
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
        elif (
            isinstance(node, ast.Name)
            and isinstance(node.ctx, ast.Load)
            and node.id in FORBIDDEN_NAMES
        ):
            problems.append(
                f"{where}: block code may not use {node.id} ({FORBIDDEN_NAMES[node.id]})"
            )
        elif (
            isinstance(node, ast.AugAssign)
            and isinstance(node.target, ast.Name)
            and node.target.id in FORBIDDEN_NAMES
        ):
            problems.append(
                f"{where}: block code may not use {node.target.id} "
                f"({FORBIDDEN_NAMES[node.target.id]})"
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


def main(argv: Sequence[str]) -> int:
    measurement = False
    allowed_packages: list[str] = []
    allowed_generated_packages: list[str] = []
    paths: list[str] = []
    for arg in argv:
        if arg == "--measurement":
            measurement = True
        elif arg.startswith("--package="):
            outside, inside_generated = _split_package(arg.removeprefix("--package="))
            if outside is not None:
                allowed_packages.append(outside)
            if inside_generated is not None:
                allowed_generated_packages.append(inside_generated)
        elif arg.startswith("-"):
            print(f"purity: unknown option {arg}")
            return 2
        else:
            paths.append(arg)
    allowed_modules: list[str] = []
    if measurement:
        for path in paths:
            mod = _path_module(path)
            if mod is not None:
                allowed_modules.append(mod)
    problems: list[str] = []
    for path in paths:
        if path.endswith(".py"):
            problems.extend(
                check_source(
                    Path(path).read_text(),
                    path,
                    measurement=measurement,
                    allowed_packages=allowed_packages,
                    allowed_generated_packages=allowed_generated_packages,
                    allowed_modules=allowed_modules,
                )
            )
    for problem in problems:
        print(problem)
    if problems:
        print("\nBlock code must not have side effects; see docs/concepts.md.")
        return 1
    print(f"Checked {len(paths)} files: no side effects found.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
