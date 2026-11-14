"""Tests that the lowering's library is apart from its caller
(proposals/lowering.md, step 9: "Its library imports none of layout.py,
techniques.py and the rows' placement"): in a process that depends on it
and its program (lower.py) alone, every module of them imports, and none of
layout.py, techniques.py, the rows' placement (every module of the rows but
rows:placed's), the routing's authoring or the lowering's caller's side
(routing/lowered.py) is loaded, nor could be, as the library carries none
of them."""

from __future__ import annotations

import importlib
import importlib.util
import pkgutil
import sys
import unittest
from pathlib import Path

from ic.ledare.layout.routing import lowering

# The caller's modules, which the library may not import.
CALLERS = (
    "ic.ledare.layout.layout",
    "ic.ledare.layout.techniques",
    "ic.ledare.layout.routing.authoring",
    "ic.ledare.layout.routing.lowered",
)

# The rows' modules that the library reads, rows:placed's and the message
# of the rows as placed (placed.proto's): every other module of the rows is
# their placement's, its extension in Rust (_placement) among them.
PLACED = frozenset(
    {
        "ic.ledare.layout.rows.facing",
        "ic.ledare.layout.rows.placed",
        "ic.ledare.layout.rows.placed_pb2",
    }
)
ROWS = "ic.ledare.layout.rows"


def _modules() -> list[str]:
    """Every module of the library and its program, by name, but this
    test's own and the bootstraps that rules_python writes beside a test or
    a program to run it (``_<name>_stage2_bootstrap``), the package's only
    other files here."""
    found = pkgutil.iter_modules(lowering.__path__, lowering.__name__ + ".")
    own = Path(__file__).stem
    return sorted(
        m.name
        for m in found
        if own not in m.name and not m.name.endswith("_stage2_bootstrap")
    )


class ImportsTest(unittest.TestCase):
    def test_every_module_imports_none_of_the_callers(self) -> None:
        names = _modules()
        self.assertIn(lowering.__name__ + ".passes", names)
        self.assertIn(lowering.__name__ + ".lower", names)
        for name in names:
            importlib.import_module(name)
        loaded = set(sys.modules)
        self.assertEqual(sorted(loaded.intersection(CALLERS)), [])
        rows = {n for n in loaded if n.startswith(ROWS + ".")}
        self.assertTrue(rows, "the library reads the rows' facing")
        self.assertEqual(sorted(rows - PLACED), [])

    def test_the_library_carries_none_of_them(self) -> None:
        for name in CALLERS:
            with self.subTest(module=name):
                self.assertIsNone(importlib.util.find_spec(name))
        rows = importlib.import_module(ROWS)
        carried = {m.name for m in pkgutil.iter_modules(rows.__path__, ROWS + ".")}
        self.assertEqual(carried, set(PLACED))


if __name__ == "__main__":
    unittest.main()
