# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A lowering directory depends on nothing that its order places after it
(directories.bzl; proposals/done/layout_in_rust.md, "Its rules", 1): its crates,
binaries and C++ libraries, all their dependencies, and its tests, what
they name through the directory's own targets, to the first target beyond
it, depend on no lowering directory after it, nothing of
the lowering's package (`--forbid-exact`), nor the layout's drawing or a
directory that the proposal's order places after `routing/`, but for the
labels that `--allow` names: the lowering's formats, each schema's targets
and generated bindings, and the fixtures that the directory's tests read.
Visibility checks who depends on a directory, not what it depends on, so
this test holds that side, on the query that the build gives it
(`:dependencies`). It holds the query to every rule of the queried kinds
that the BUILD file declares, wherever in it, and the BUILD file to ending
with `lowering_directory()`, so that no rule escapes the query's list,
which sees only the rules above the call.

    dependencies_test QUERY BUILD --package=P [--forbid=D]...
        [--forbid-exact=D]... [--drawing=L]... [--allow=L]... [--kind=K]...
"""

from __future__ import annotations

import argparse
import ast
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles


def _arguments(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser()
    parser.add_argument("query")
    parser.add_argument("build")
    parser.add_argument("--package", required=True)
    parser.add_argument("--forbid", action="append", default=[])
    parser.add_argument("--forbid-exact", action="append", default=[])
    parser.add_argument("--drawing", action="append", default=[])
    parser.add_argument("--allow", action="append", default=[])
    parser.add_argument("--kind", action="append", default=[])
    return parser.parse_args(argv)


def forbidden(
    labels: list[str],
    below: list[str],
    exact: list[str],
    drawing: list[str],
    allowed: list[str],
) -> list[str]:
    """The labels among `labels` that the directory must not depend on: of
    a package of `below` or under one, of a package of `exact`, or of the
    root's drawing `drawing`, but for those that `allowed` names."""
    found = []
    for label in labels:
        if label.startswith("@") or label in allowed:
            continue
        package = label.removeprefix("//").partition(":")[0]
        if (
            any(package == p or package.startswith(p + "/") for p in below)
            or package in exact
            or any(label == d or label.startswith(d + "_") for d in drawing)
        ):
            found.append(label)
    return found


def _calls(build: str) -> list[ast.Call]:
    return [
        node
        for node in ast.walk(ast.parse(build))
        if isinstance(node, ast.Call) and isinstance(node.func, ast.Name)
    ]


def declared(build: str, kinds: list[str]) -> list[str]:
    """The names of the rules of `kinds` that the BUILD file `build`
    declares, in its order, read from its syntax, which is Python's."""
    return [
        keyword.value.value
        for node in _calls(build)
        if isinstance(node.func, ast.Name) and node.func.id in kinds
        for keyword in node.keywords
        if keyword.arg == "name"
        and isinstance(keyword.value, ast.Constant)
        and isinstance(keyword.value.value, str)
    ]


def ends_with_the_check(build: str) -> bool:
    """Whether the BUILD file's last top-level statement is the call of
    `lowering_directory`, after every rule."""
    body = ast.parse(build).body
    if not body:
        return False
    last = body[-1]
    return (
        isinstance(last, ast.Expr)
        and isinstance(last.value, ast.Call)
        and isinstance(last.value.func, ast.Name)
        and last.value.func.id == "lowering_directory"
    )


def _read(rlocation: str) -> str:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(rlocation)
    assert path is not None
    return Path(path).read_text()


ARGUMENTS = _arguments(sys.argv[1:]) if __name__ == "__main__" else None


class DependenciesTest(unittest.TestCase):
    def setUp(self) -> None:
        assert ARGUMENTS is not None
        self.given = ARGUMENTS
        self.queried = _read(ARGUMENTS.query).split()
        self.build = _read(ARGUMENTS.build)

    def test_the_directory_depends_on_nothing_after_it(self) -> None:
        self.assertEqual(
            forbidden(
                self.queried,
                self.given.forbid,
                self.given.forbid_exact,
                self.given.drawing,
                self.given.allow,
            ),
            [],
        )

    def test_the_build_file_ends_with_the_check(self) -> None:
        self.assertTrue(ends_with_the_check(self.build))

    def test_the_query_holds_every_rule_of_the_package(self) -> None:
        labels = set(self.queried)
        names = declared(self.build, self.given.kind)
        self.assertTrue(names, "the package declares rules of the kinds")
        self.assertEqual(
            [n for n in names if f"{self.given.package}:{n}" not in labels], []
        )


class ReadingTest(unittest.TestCase):
    """The functions' own cases, of any directory."""

    def test_a_dependency_after_the_directory_is_found(self) -> None:
        lowering = "//ledare/layout/routing/lowering"
        self.assertEqual(
            forbidden(
                [
                    "//ledare/layout/model:geometry_rust",
                    f"{lowering}:lowering_rust_proto",
                    f"{lowering}:lowering_py_pb2",
                    f"{lowering}:proto_diagnostics_review_rust",
                    f"{lowering}:drawing_binpb",
                    f"{lowering}:lower_binary",
                    f"{lowering}/values:exact_rust",
                    f"{lowering}/passes:proofs_rust",
                    f"{lowering}/passesx:x",
                    "//ledare/layout/finish:pinning_rust",
                    "//ledare/layout:core_extension_pyo3_shared",
                    "@@rules_rust+//util:x",
                ],
                ["ledare/layout/routing/lowering/passes", "ledare/layout/finish"],
                ["ledare/layout/routing/lowering"],
                ["//ledare/layout:core_extension"],
                [f"{lowering}:lowering_rust_proto", f"{lowering}:lowering_py_pb2"],
            ),
            [
                f"{lowering}:proto_diagnostics_review_rust",
                f"{lowering}:drawing_binpb",
                f"{lowering}:lower_binary",
                f"{lowering}/passes:proofs_rust",
                "//ledare/layout/finish:pinning_rust",
                "//ledare/layout:core_extension_pyo3_shared",
            ],
        )

    def test_a_rule_declared_after_the_check_is_found(self) -> None:
        names = 'NAMES = ["late_rust"]\n'
        before = 'rust_library(name = "a_rust", srcs = ["a.rs"])\n'
        after = 'rust_library(name = NAMES[0], srcs = ["b.rs"])\n'
        self.assertTrue(ends_with_the_check(before + "lowering_directory()\n"))
        self.assertFalse(
            ends_with_the_check(names + before + "lowering_directory()\n" + after)
        )
        self.assertEqual(
            declared(
                before + 'cc_library(name = "c", srcs = ["c.cc"])\n',
                ["rust_library", "cc_library"],
            ),
            ["a_rust", "c"],
        )


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
