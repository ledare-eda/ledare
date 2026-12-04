# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""subcells/'s crates depend on nothing that the proposal's order places
below it (proposals/done/layout_in_rust.md, "Its rules", 1): no target of the
directories after it in the order, nor the package root's `Layout` or
extension (`_core`), which link it.
Visibility checks who depends on subcells/, not what it depends on, so this
test holds that side, on the query of the crates' dependencies that the
build gives it (`:dependencies`), and holds the query to every crate that
the package's BUILD file declares, wherever in it, as the query's own list
sees only the rules above it."""

from __future__ import annotations

import ast
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

# The directories that the proposal's order places after subcells/.
BELOW = (
    "ledare/layout/draw",
    "ledare/toolbox/extraction",
    "ledare/layout/fill",
    "ledare/layout/finish",
    "ledare/layout/golden",
    "ledare/layout/procedural",
    "ledare/layout/routing",
    "ledare/layout/stick",
    "ledare/layout/view",
)

# The package root's targets of the drawing's level, which draw/ takes: the
# Python `Layout`, and the extension, which links subcells/'s crates.
DRAWING = ("//ledare/layout:layout", "//ledare/layout:core_extension")

PACKAGE = "//ledare/layout/subcells"


def below(labels: list[str]) -> list[str]:
    """The labels among `labels` that subcells/ must not depend on: of a
    package below it, or of the root's drawing."""
    found = []
    for label in labels:
        if label.startswith("@"):
            continue
        package = label.removeprefix("//").split(":")[0]
        if any(package == p or package.startswith(p + "/") for p in BELOW) or any(
            label == d or label.startswith(d + "_") for d in DRAWING
        ):
            found.append(label)
    return found


def crates(build: str) -> list[str]:
    """The names of the `rust_library` rules that the BUILD file `build`
    declares, in its order, read from its syntax, which is Python's."""
    return [
        keyword.value.value
        for node in ast.walk(ast.parse(build))
        if isinstance(node, ast.Call)
        and isinstance(node.func, ast.Name)
        and node.func.id == "rust_library"
        for keyword in node.keywords
        if keyword.arg == "name"
        and isinstance(keyword.value, ast.Constant)
        and isinstance(keyword.value.value, str)
    ]


def _read(rlocation: str) -> str:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(rlocation)
    assert path is not None
    return Path(path).read_text()


def _queried() -> list[str]:
    """The labels of the query: the crates and everything they depend on."""
    return _read(sys.argv[1] if len(sys.argv) > 1 else _QUERY).split()


class DependenciesTest(unittest.TestCase):
    def test_subcells_depends_on_nothing_below_it(self) -> None:
        self.assertEqual(below(_queried()), [])

    def test_the_query_holds_every_crate_of_the_package(self) -> None:
        labels = set(_queried())
        declared = crates(_read(sys.argv[2] if len(sys.argv) > 2 else _BUILD))
        self.assertIn("flatten_rust", declared)
        self.assertEqual(
            [name for name in declared if f"{PACKAGE}:{name}" not in labels], []
        )

    def test_a_dependency_below_subcells_is_found(self) -> None:
        self.assertEqual(
            below(
                [
                    "//ledare/layout/model:geometry_rust",
                    "//ledare/layout/rows:placed_rust",
                    "//ledare/layout/model:cell_library_rust",
                    "//ledare/layout/finish:pinning_rust",
                    "//ledare/layout/stick/frontend:x",
                    "//ledare/layout:core_extension_pyo3_shared",
                    "//ledare/layout:layout",
                    "//ledare/layout/finishx:x",
                    "@@rules_rust+//util:x",
                ]
            ),
            [
                "//ledare/layout/finish:pinning_rust",
                "//ledare/layout/stick/frontend:x",
                "//ledare/layout:core_extension_pyo3_shared",
                "//ledare/layout:layout",
            ],
        )

    def test_a_crate_declared_after_the_query_is_found(self) -> None:
        build = (
            'rust_library(name = "a_rust", srcs = ["a.rs"])\n'
            '_CRATES = [r["name"] for r in existing_rules().values()]\n'
            'genquery(name = "dependencies", expression = "deps(x)")\n'
            'rust_test(name = "a_rust_test", crate = ":a_rust")\n'
            "rust_library(\n"
            '    name = "b_rust",\n'
            '    srcs = ["b.rs"],\n'
            ")\n"
        )
        self.assertEqual(crates(build), ["a_rust", "b_rust"])


# The query's and BUILD file's rlocations, where the test is run without its
# arguments.
_QUERY = "_main/ledare/layout/subcells/dependencies"
_BUILD = "_main/ledare/layout/subcells/BUILD.bazel"

if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
