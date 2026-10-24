"""Checks that routing pictures and authored routing import, of the rows
package, only the rows' placement (`:placement`, with the plan's proto,
`plan_pb2`), never a module of the rows engine (`:rows`, its `__init__`
included), so that its routing can be deleted without touching them.

Bazel keeps `:placement`, `techniques`, `pinning` and `abutment` so, as
they depend on `:placement` alone: ty checks each target in Bazel's
sandbox, with only its dependencies' sources, so a module of theirs that
imported one of `:rows` would fail to type check. The pictures and the
routing package depend on `Layout` (`//ic/ledare/layout`) as well, which
draws with the rows engine until its routing is deleted, so the build
can't tell; this test reads the sources of their libraries and binaries
instead, relative imports resolved from each module's package.

    boundary_test --placement <rlocation>... --rows <rlocation>...
                  --checked <rlocation>...
"""

from __future__ import annotations

import argparse
import ast
import sys
import unittest
from collections.abc import Collection, Mapping, Sequence

from python.runfiles import runfiles

# The runfiles paths of `:placement`'s, `:rows`' and the checked sources.
PLACEMENT: Sequence[str] = ()
ROWS: Sequence[str] = ()
CHECKED: Sequence[str] = ()


def module(path: str) -> str:
    """The module of the runfiles path `path`: "_main/ic/a/b.py" is ic.a.b,
    and "_main/ic/a/__init__.py" ic.a."""
    parts = path.removeprefix("_main/").removesuffix(".py").split("/")
    if parts[-1] == "__init__":
        parts.pop()
    return ".".join(parts)


def package(path: str) -> str:
    """The package that the module at `path` is in, which its relative
    imports start from: the module itself if it is a package's
    `__init__.py`."""
    name = module(path)
    return name if path.endswith("/__init__.py") else name.rpartition(".")[0]


def imports(
    source: str, within: str, modules: Collection[str]
) -> list[tuple[int, str]]:
    """The modules that `source`, a module of the package `within`, imports,
    each with its line. Of `from a import b`, that is a.b if it is one of
    `modules`, a module that `a` holds, else `a`, which a relative import
    names from `within`: one dot for `within`, two for the package above,
    and so on."""
    found: list[tuple[int, str]] = []
    for node in ast.walk(ast.parse(source)):
        if isinstance(node, ast.Import):
            found += [(node.lineno, alias.name) for alias in node.names]
        elif isinstance(node, ast.ImportFrom):
            base = node.module or ""
            if node.level:
                parts = within.split(".")
                parts = parts[: len(parts) - node.level + 1]
                base = ".".join(parts + ([node.module] if node.module else []))
            for alias in node.names:
                name = f"{base}.{alias.name}"
                found.append((node.lineno, name if name in modules else base))
    return sorted(found)


def crossings(
    sources: Mapping[str, str], placement: Collection[str], rows: Collection[str]
) -> list[str]:
    """Each import of one of the `rows` modules in `sources`, each source
    by its runfiles path, as "path:line: module"."""
    known = {*placement, *rows}
    return [
        f"{path}:{line}: {name}"
        for path, source in sorted(sources.items())
        for line, name in imports(source, package(path), known)
        if name in rows
    ]


class BoundaryTest(unittest.TestCase):
    def test_the_pictures_and_routing_import_only_the_rows_placement(self) -> None:
        files = runfiles.Create()
        assert files is not None
        sources: dict[str, str] = {}
        for path in CHECKED:
            located = files.Rlocation(path)
            assert located is not None, path
            with open(located, encoding="utf-8") as source:
                sources[path] = source.read()
        self.assertIn(
            "_main/ic/ledare/layout/routing/pictures/edit.py", sorted(sources)
        )
        placement = {module(p) for p in PLACEMENT}
        self.assertIn("ic.ledare.layout.rows.native", placement)
        self.assertIn("ic.ledare.layout.rows.plan_pb2", placement)
        self.assertEqual(
            crossings(sources, placement, {module(p) for p in ROWS}),
            [],
            "these import the rows engine; import only //ic/ledare/layout/rows:placement",
        )

    def test_finds_the_imports_of_the_rows_engine(self) -> None:
        placement = {
            "ic.ledare.layout.rows.native",
            "ic.ledare.layout.rows.plan",
            "ic.ledare.layout.rows.plan_pb2",
        }
        rows = {"ic.ledare.layout.rows", "ic.ledare.layout.rows.routing"}
        source = "\n".join(
            (
                "from ic.ledare.layout.rows.native import NativeRows",
                "from ic.ledare.layout.rows import plan, plan_pb2",
                "from ic.ledare.layout.rows import routing",
                "from ic.ledare.layout.rows.routing import End",
                "import ic.ledare.layout.rows.routing",
                "from ic.ledare.layout import rows",
                "from ic.ledare.layout.rows import Plan",
                "from ..rows.native import NativeRows",
                "from ..rows import routing",
                "from .. import rows",
                "from . import rows",
            )
        )
        self.assertEqual(
            crossings({"_main/ic/ledare/layout/x/a.py": source}, placement, rows),
            [
                f"_main/ic/ledare/layout/x/a.py:{line}: {name}"
                for line, name in (
                    (3, "ic.ledare.layout.rows.routing"),
                    (4, "ic.ledare.layout.rows.routing"),
                    (5, "ic.ledare.layout.rows.routing"),
                    (6, "ic.ledare.layout.rows"),
                    (7, "ic.ledare.layout.rows"),
                    (9, "ic.ledare.layout.rows.routing"),
                    (10, "ic.ledare.layout.rows"),
                )
            ],
        )

    def test_a_package_is_where_its_modules_relative_imports_start(self) -> None:
        self.assertEqual(package("_main/ic/a/b.py"), "ic.a")
        self.assertEqual(package("_main/ic/a/__init__.py"), "ic.a")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--placement", nargs="+", required=True)
    parser.add_argument("--rows", nargs="+", required=True)
    parser.add_argument("--checked", nargs="+", required=True)
    args, rest = parser.parse_known_args()
    PLACEMENT, ROWS, CHECKED = args.placement, args.rows, args.checked
    unittest.main(argv=[sys.argv[0], *rest])
