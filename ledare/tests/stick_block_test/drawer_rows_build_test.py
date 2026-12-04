# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The rows that the block's drawer places in a test's process
(diagram_drawer.py's `placed_rows`, the rows' extension), drawn through the
block's own reference at each variant's parameters, are the build's own:
byte for byte the rows that its build's rows step, place_rows, wrote
(`drawn_<pdk>_stick`'s `drawn_<pdk>_stick_rows.binpb`), on both PDKs.
drawers/rows_parity.py holds the drawer's rows step to place_rows on the
drawer's own inputs; this holds it end to end, the inputs that the drawer
writes among it. Each drawing is stopped once its rows are placed, before
the expansion.

    drawer_rows_build_test <rlocation of drawn_drawn_golden's arguments>
        --pdk=<pdk> <rlocations of drawn_<pdk>_stick> ...
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path
from typing import Any
from unittest import mock

from python.runfiles import runfiles

from ledare import parameters
from ledare.layout import references
from ledare.layout.drawers import diagram_drawer, rows_parity
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing

_ARGUMENTS: list[str] = []


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Placed(Exception):
    """A drawing stopped once its rows are placed."""


def _stopped(*args: Any, **kwargs: Any) -> None:
    """The expansion, which a drawing runs once its rows are placed: here
    it stops the drawing."""
    raise _Placed


def _located(rlocation: str) -> Path | None:
    """The file or directory at `rlocation` in the runfiles, None where it
    has no entry there."""
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    return Path(located) if located is not None and Path(located).exists() else None


class DrawerRowsBuildTest(unittest.TestCase):
    def test_the_drawers_rows_are_the_builds(self) -> None:
        lines = _runfile(_ARGUMENTS[0]).read_text().splitlines()
        (reference,) = [a.removeprefix("--layout=") for a in lines if "--layout=" in a]
        layout = references.resolve(reference, _runfile)
        assert isinstance(layout, diagram_drawer.DiagramLayout), layout
        given_files: dict[str, list[str]] = {}
        for argument in _ARGUMENTS[1:]:
            if argument.startswith("--pdk="):
                given_files[argument.removeprefix("--pdk=")] = []
            else:
                list(given_files.values())[-1].append(argument)
        self.assertEqual(sorted(given_files), ["gf180mcuD", "sky130A"])
        for pdk_name, rlocations in given_files.items():
            with self.subTest(pdk=pdk_name):
                (given,) = [
                    a.removeprefix(f"--parameters-file={pdk_name}=")
                    for a in lines
                    if a.startswith(f"--parameters-file={pdk_name}=")
                ]
                params = parameters.read_file(
                    _runfile(given), layout.schematic.parameters_type, given
                )

                def draw() -> None:
                    with (
                        mock.patch.object(diagram, "expand", _stopped),
                        self.assertRaises(_Placed),
                    ):
                        layout.drawn(params, pdk_testing.load(pdk_name))

                # Each that Bazel put in the runfiles: no entry of an empty
                # level's directory, as of a block without subcells.
                built = [p for p in map(_located, rlocations) if p is not None]
                self.assertEqual(
                    rows_parity.held_to_build(self, draw, built), ["<block>"]
                )


if __name__ == "__main__":
    _ARGUMENTS.extend(sys.argv[1:])
    unittest.main(argv=sys.argv[:1])
