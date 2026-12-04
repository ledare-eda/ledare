# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""rows/ and rows/taps/ depend on nothing that the proposal's order places
below rows/
(proposals/done/layout_in_rust.md, "Its rules", 1): no target of the directories
after it, nor the package root's `Layout` or extension (`_core`), which link
it. Visibility checks who depends on rows/, not what it depends on, so this
test holds that side, on the graph of the dependencies that the build gives
it (`:dependencies`):

- from its crates, binaries and C++ libraries (`--full`), every path;
- from its other rules, Python, protos and tests, every edge through the
  package's own targets to the first target beyond it, as their Python
  reaches the root's extension through every package before rows/ until it
  is ported;
- and the BUILD file's loads.

The edges that rows/ has today to what is below it, each `from -> to`
(`load -> label` for a load) that the BUILD file allows with its reason,
are the exceptions (`--allow`): a walk stops at one, and an allowance that
is no edge of today's fails too. The graph is of the rules that the BUILD
file declares above its call of `rows_dependencies` (dependencies.bzl,
`existing_rules`), so the test holds the file to ending with that call, and
every rule that it names to being in the graph.

    dependencies_test GRAPH BUILD --package=P [--declared=LABEL]...
        [--full=LABEL]... [--allow=FROM->TO]...
"""

from __future__ import annotations

import argparse
import ast
import re
import sys
import unittest
from collections.abc import Iterable
from pathlib import Path

from python.runfiles import runfiles

# The directories that the proposal's order places after rows/, and cuts/,
# which subcells/ took.
BELOW = (
    "ledare/layout/cuts",
    "ledare/layout/draw",
    "ledare/toolbox/extraction",
    "ledare/layout/fill",
    "ledare/layout/finish",
    "ledare/layout/golden",
    "ledare/layout/procedural",
    "ledare/layout/routing",
    "ledare/layout/stick",
    "ledare/layout/subcells",
    "ledare/view",
)

# The package root's targets of the drawing's level, which draw/ takes: the
# Python `Layout`, and the extension, which links rows/' crates.
DRAWING = ("//ledare/layout:layout", "//ledare/layout:core_extension")

# The macro whose call ends the BUILD file (dependencies.bzl).
GUARD = "rows_dependencies"

# The calls of a BUILD file that declare no rule of the package.
NOT_RULES = frozenset(
    {
        "exports_files",
        "glob",
        "license_check",
        "load",
        "package",
        "package_group",
        "select",
        GUARD,
    }
)


def is_below(label: str) -> bool:
    """Whether rows/ must not depend on `label`: of a package below it, or
    of the root's drawing."""
    if label.startswith("@"):
        return False
    package = label.removeprefix("//").split(":")[0]
    return any(package == p or package.startswith(p + "/") for p in BELOW) or any(
        label == d or label.startswith(d + "_") for d in DRAWING
    )


def edges(graph: str) -> dict[str, list[str]]:
    """Each node's dependencies, of the query's graph (`--output=graph`,
    unfactored)."""
    found: dict[str, list[str]] = {}
    for line in graph.splitlines():
        m = re.match(r'\s*"([^"]+)"\s*->\s*"([^"]+)"', line)
        if m:
            found.setdefault(m.group(1), []).append(m.group(2))
    return found


def below(
    graph: dict[str, list[str]],
    full: Iterable[str],
    allowed: set[str],
    package: str,
) -> list[str]:
    """The edges `from -> to` into what rows/ must not depend on: from the
    rules of `full`, on every path; from the package's other rules, through
    its own targets to the first beyond it; a walk stopping at an edge that
    `allowed` names."""
    found: set[str] = set()
    local = sorted(n for n in graph if n.startswith(package + ":"))
    stack = [(n, True) for n in full] + [(n, False) for n in local]
    seen: set[tuple[str, bool]] = set()
    while stack:
        node, whole = stack.pop()
        if (node, whole) in seen:
            continue
        seen.add((node, whole))
        for to in graph.get(node, []):
            edge = f"{node} -> {to}"
            if edge in allowed:
                continue
            if is_below(to):
                found.add(edge)
                continue
            if whole or to.startswith(package + ":"):
                stack.append((to, whole))
    return sorted(found)


def _calls(build: str, name: str) -> list[ast.Call]:
    return [
        node
        for node in ast.walk(ast.parse(build))
        if isinstance(node, ast.Call)
        and isinstance(node.func, ast.Name)
        and node.func.id == name
    ]


def named(build: str) -> list[str]:
    """The names of the rules that the BUILD file `build` declares, of every
    call with a name of its own, read from its syntax, which is Python's."""
    return [
        keyword.value.value
        for node in ast.walk(ast.parse(build))
        if isinstance(node, ast.Call)
        and isinstance(node.func, ast.Name)
        and node.func.id not in NOT_RULES
        for keyword in node.keywords
        if keyword.arg == "name"
        and isinstance(keyword.value, ast.Constant)
        and isinstance(keyword.value.value, str)
    ]


def ends_with_the_guard(build: str) -> bool:
    """Whether the BUILD file's last top-level statement is the call of
    `rows_dependencies`, after every rule."""
    body = ast.parse(build).body
    if not body:
        return False
    last = body[-1]
    return (
        isinstance(last, ast.Expr)
        and isinstance(last.value, ast.Call)
        and isinstance(last.value.func, ast.Name)
        and last.value.func.id == GUARD
    )


def loads(build: str) -> list[str]:
    """The labels of the .bzl files that the BUILD file `build` loads."""
    return [
        node.args[0].value
        for node in _calls(build, "load")
        if node.args
        and isinstance(node.args[0], ast.Constant)
        and isinstance(node.args[0].value, str)
    ]


def _read(rlocation: str) -> str:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(rlocation)
    assert path is not None
    return Path(path).read_text()


def _arguments(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser()
    parser.add_argument("graph")
    parser.add_argument("build")
    parser.add_argument("--package", required=True)
    parser.add_argument("--declared", action="append", default=[])
    parser.add_argument("--full", action="append", default=[])
    parser.add_argument("--allow", action="append", default=[])
    return parser.parse_args(argv)


class DependenciesTest(unittest.TestCase):
    def setUp(self) -> None:
        self.given = _arguments(sys.argv[1:])
        self.graph = edges(_read(self.given.graph))
        self.build = _read(self.given.build)
        self.allowed = {a.replace("->", " -> ") for a in self.given.allow}

    def test_the_package_depends_on_nothing_below_rows(self) -> None:
        self.assertEqual(
            below(self.graph, self.given.full, self.allowed, self.given.package), []
        )

    def test_the_package_loads_nothing_below_rows(self) -> None:
        self.assertEqual(
            [
                f"load -> {label}"
                for label in loads(self.build)
                if is_below(label) and f"load -> {label}" not in self.allowed
            ],
            [],
        )

    def test_the_build_file_ends_with_the_guard(self) -> None:
        self.assertTrue(ends_with_the_guard(self.build))

    def test_the_graph_holds_every_rule_of_the_package(self) -> None:
        declared = set(self.given.declared)
        names = named(self.build)
        self.assertTrue(names, "the package declares rules")
        self.assertEqual(
            [n for n in names if f"{self.given.package}:{n}" not in declared], []
        )
        self.assertEqual(sorted(declared - set(self.graph)), [])

    def test_every_allowance_is_an_edge_of_today(self) -> None:
        found = {f"{a} -> {b}" for a, bs in self.graph.items() for b in bs}
        found |= {f"load -> {label}" for label in loads(self.build)}
        self.assertEqual(sorted(self.allowed - found), [])


# rows/, of which the reading tests make up graphs.
PACKAGE = "//ledare/layout/rows"


class ReadingTest(unittest.TestCase):
    """The functions' own cases."""

    def test_a_path_below_rows_is_found_and_an_allowance_stops_it(self) -> None:
        rows, stick = f"{PACKAGE}:a_rust", "//ledare/layout/stick/frontend:x"
        graph = {
            rows: ["//ledare/layout/model:geometry_rust", f"{PACKAGE}:b_rust"],
            f"{PACKAGE}:b_rust": ["//ledare/layout/model:m"],
            "//ledare/layout/model:m": [stick],
            f"{PACKAGE}:t": ["//ledare/layout:layout", "//ledare/layout/devices:d"],
            "//ledare/layout/devices:d": ["//ledare/layout:core_extension"],
        }
        self.assertEqual(
            below(graph, [rows], set(), PACKAGE),
            [
                f"//ledare/layout/model:m -> {stick}",
                f"{PACKAGE}:t -> //ledare/layout:layout",
            ],
        )
        self.assertEqual(
            below(graph, [rows], {f"{PACKAGE}:t -> //ledare/layout:layout"}, PACKAGE),
            [f"//ledare/layout/model:m -> {stick}"],
        )

    def test_the_graph_and_the_loads_are_read(self) -> None:
        self.assertEqual(
            edges('digraph g {\n  "//a:b"\n  "//a:b" -> "//c:d"\n}\n'),
            {"//a:b": ["//c:d"]},
        )
        build = (
            'load("//ledare/layout/stick/frontend:stick.bzl", "x")\n'
            'package(default_visibility = [":users"])\n'
            'package_group(name = "users", packages = [])\n'
            'rust_library(name = "a_rust", srcs = ["a.rs"])\n'
            'py_library(name = "b", srcs = ["b.py"])\n'
            "rows_dependencies()\n"
        )
        self.assertEqual(named(build), ["a_rust", "b"])
        self.assertEqual(loads(build), ["//ledare/layout/stick/frontend:stick.bzl"])
        self.assertTrue(ends_with_the_guard(build))
        late = build + 'py_library(name = NAME, deps = ["//ledare/layout:layout"])\n'
        self.assertFalse(ends_with_the_guard(late))


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
