# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""model/'s crates depend on nothing that the proposal's order places below
it (proposals/done/layout_in_rust.md, "Its rules", 1): no target of the
directories after it, which is every other directory of the layout's
library in the order, nor the package root's `Layout` or extension
(`_core`), which link it.
Visibility checks who depends on model/, not what it depends on, so this
test holds that side, on the query of the crates' and their tests'
dependencies that the build gives it (`:dependencies`), and holds the query
to every crate that the package's BUILD file declares, wherever in it, as
the query's own list sees only the rules above it. It holds the BUILD file's
loads too, which no query of targets sees: a `.bzl` of a package below
model/ is one of its code's."""

from __future__ import annotations

import ast
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

# The directories that the proposal's order places after model/.
BELOW = (
    "ledare/layout/devices",
    "ledare/layout/draw",
    "ledare/toolbox/extraction",
    "ledare/layout/fill",
    "ledare/layout/finish",
    "ledare/layout/golden",
    "ledare/layout/procedural",
    "ledare/layout/routing",
    "ledare/layout/rows",
    "ledare/layout/statements",
    "ledare/layout/stick",
    "ledare/layout/subcells",
    "ledare/view",
)

# The package root's targets of the drawing's level, which draw/ takes: the
# Python `Layout`, and the extension, which links model/'s crates.
DRAWING = ("//ledare/layout:layout", "//ledare/layout:core_extension")

PACKAGE = "//ledare/layout/model"


# The main repository's prefixes, which a label may carry and which Bazel
# takes as `//`: `@//`, `@@//`, its canonical name, `_main`, and its
# apparent name, the module's name that MODULE.bazel declares, `ledare`.
MAIN = ("@@//", "@//", "@@_main//", "@_main//", "@@ledare//", "@ledare//")


def in_main(label: str) -> str | None:
    """`label` as `//...` where it is the main repository's, written with
    `@//`, `@@//` or one of the repository's names or without; None where
    it is another repository's."""
    for prefix in MAIN:
        if label.startswith(prefix):
            return "//" + label.removeprefix(prefix)
    if label.startswith("@"):
        return None
    return label


def below(labels: list[str]) -> list[str]:
    """The labels among `labels` that model/ must not depend on: of a
    package below it, or of the root's drawing."""
    found = []
    for given in labels:
        label = in_main(given)
        if label is None:
            continue
        package = label.removeprefix("//").split(":")[0]
        if any(package == p or package.startswith(p + "/") for p in BELOW) or any(
            label == d or label.startswith(d + "_") for d in DRAWING
        ):
            found.append(given)
    return found


def crates(build: str) -> list[str]:
    """The names of the `rust_binary`, `rust_library` and `rust_test` rules
    that the BUILD file `build` declares, in its order, read from its syntax,
    which is Python's."""
    return [
        keyword.value.value
        for node in ast.walk(ast.parse(build))
        if isinstance(node, ast.Call)
        and isinstance(node.func, ast.Name)
        and node.func.id in ("rust_binary", "rust_library", "rust_test")
        for keyword in node.keywords
        if keyword.arg == "name"
        and isinstance(keyword.value, ast.Constant)
        and isinstance(keyword.value.value, str)
    ]


def loads(build: str) -> list[str]:
    """The labels of the `.bzl` files that the BUILD file `build` loads, in
    its order, read from its syntax, which is Python's."""
    return [
        node.args[0].value
        for node in ast.walk(ast.parse(build))
        if isinstance(node, ast.Call)
        and isinstance(node.func, ast.Name)
        and node.func.id == "load"
        and node.args
        and isinstance(node.args[0], ast.Constant)
        and isinstance(node.args[0].value, str)
    ]


def ends_with_the_query(build: str) -> bool:
    """Whether nothing follows the BUILD file's query of its crates (its
    `_CRATES`) but the query and the test, so that no rule declared below
    the list that `existing_rules` makes, whatever its name, escapes it."""
    body = ast.parse(build).body
    listed = [
        k
        for k, node in enumerate(body)
        if isinstance(node, ast.Assign)
        and any(isinstance(t, ast.Name) and t.id == "_CRATES" for t in node.targets)
    ]
    if not listed:
        return False
    return all(
        isinstance(node, ast.Expr)
        and isinstance(node.value, ast.Call)
        and isinstance(node.value.func, ast.Name)
        and node.value.func.id in ("genquery", "py_test")
        for node in body[listed[0] + 1 :]
    )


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
    def test_model_depends_on_nothing_below_it(self) -> None:
        self.assertEqual(below(_queried()), [])

    def test_model_loads_nothing_below_it(self) -> None:
        build = _read(sys.argv[2] if len(sys.argv) > 2 else _BUILD)
        self.assertIn("//tools/proto:descriptor_set.bzl", loads(build))
        self.assertEqual(below(loads(build)), [])

    def test_a_load_below_model_is_found(self) -> None:
        build = (
            'load("@rules_rust//rust:defs.bzl", "rust_library")\n'
            'load("//ledare/layout/stick/frontend:stick.bzl", "descriptor_set")\n'
            'load("//tools/proto:descriptor_set.bzl", "descriptor_set")\n'
        )
        self.assertEqual(
            below(loads(build)), ["//ledare/layout/stick/frontend:stick.bzl"]
        )

    def test_the_build_file_ends_with_the_query(self) -> None:
        self.assertTrue(
            ends_with_the_query(_read(sys.argv[2] if len(sys.argv) > 2 else _BUILD))
        )

    def test_the_query_holds_every_crate_of_the_package(self) -> None:
        labels = set(_queried())
        declared = crates(_read(sys.argv[2] if len(sys.argv) > 2 else _BUILD))
        self.assertIn("cell_library_rust", declared)
        self.assertEqual(
            [name for name in declared if f"{PACKAGE}:{name}" not in labels], []
        )

    def test_a_dependency_below_model_is_found(self) -> None:
        self.assertEqual(
            below(
                [
                    "//ledare/layout/model:geometry_rust",
                    "//ledare/layout/rows:placed_rust",
                    "//ledare/layout/finish:pinning_rust",
                    "//ledare/layout/model:cell_library_rust",
                    "//ledare/layout:core_extension_pyo3_shared",
                    "//ledare/layout:layout",
                    "//ledare/layout/rowsx:x",
                    "@@rules_rust+//util:x",
                ]
            ),
            [
                "//ledare/layout/rows:placed_rust",
                "//ledare/layout/finish:pinning_rust",
                "//ledare/layout:core_extension_pyo3_shared",
                "//ledare/layout:layout",
            ],
        )

    def test_a_rule_declared_after_the_query_is_found(self) -> None:
        build = (
            'rust_library(name = "a_rust", srcs = ["a.rs"])\n'
            '_CRATES = [r["name"] for r in existing_rules().values()]\n'
            'genquery(name = "dependencies", expression = "deps(x)")\n'
            'py_test(name = "dependencies_test", srcs = ["t.py"])\n'
        )
        self.assertTrue(ends_with_the_query(build))
        self.assertFalse(
            ends_with_the_query(build + 'rust_library(name = NAME, srcs = ["b.rs"])\n')
        )
        self.assertFalse(ends_with_the_query('rust_library(name = "a_rust")\n'))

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
        self.assertEqual(crates(build), ["a_rust", "a_rust_test", "b_rust"])

    def test_the_main_repositorys_labels_are_read(self) -> None:
        self.assertEqual(in_main("@//a:b"), "//a:b")
        self.assertEqual(in_main("@@//a:b"), "//a:b")
        self.assertEqual(in_main("@_main//a:b"), "//a:b")
        self.assertEqual(in_main("@@_main//a:b"), "//a:b")
        self.assertEqual(in_main("@ledare//a:b"), "//a:b")
        self.assertEqual(in_main("@@ledare//a:b"), "//a:b")
        self.assertIsNone(in_main("@ledarex//a:b"))
        self.assertEqual(in_main("//a:b"), "//a:b")
        self.assertIsNone(in_main("@rules_rust//rust:defs.bzl"))
        self.assertIsNone(in_main("@@rules_rust+//util:x"))
        self.assertEqual(
            below(
                [
                    "@//ledare/layout/draw:draw_state_rust",
                    "@@//ledare/layout/draw:draw",
                    "@_main//ledare/view:x",
                    "@rules_rust//ledare/layout/draw:x",
                ]
            ),
            [
                "@//ledare/layout/draw:draw_state_rust",
                "@@//ledare/layout/draw:draw",
                "@_main//ledare/view:x",
            ],
        )
        self.assertEqual(
            below(loads('load("@//ledare/layout/draw:x.bzl", "x")\n')),
            ["@//ledare/layout/draw:x.bzl"],
        )
        self.assertEqual(
            below(loads('load("@ledare//ledare/view:bundle.bzl", "x")\n')),
            ["@ledare//ledare/view:bundle.bzl"],
        )


# The query's and BUILD file's rlocations, where the test is run without its
# arguments.
_QUERY = "_main/ledare/layout/model/dependencies"
_BUILD = "_main/ledare/layout/model/BUILD.bazel"

if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
