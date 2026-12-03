# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The cases' rows as a drawer places them in its process
(diagram_drawer.py's `placed_rows`, the rows' extension, the same Rust as
the build's rows step), held to the build's rows step, place_rows, on the
same inputs (drawers/rows_parity.py), so that the drawer's path, which no
build action takes, can't drift from the build's: every frames case's,
frames side by side, on each PDK that it draws on, byte for byte; and the
dummies' `two` refused on each PDK at a tap distance that its row's far end
doesn't meet, in place_rows' words, a DiagramError at the stage "placement".
Each drawing is stopped once its rows are placed, before the expansion, as
what the two place is all that the test reads.

    rows_parity_test --place-rows=<rlocation of place_rows> <the cases' files>
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path
from typing import Any
from unittest import mock

from python.runfiles import runfiles

from ledare.layout.drawers import rows_parity
from ledare.layout.rows.taps.tap_distance_testing import at_tap_distance
from ledare.layout.stick import diagram
from ledare.layout.stick.cases import fixture_goldens
from ledare.pdk import testing as pdk_testing


class _Placed(Exception):
    """A drawing stopped once its rows are placed (`_rows_only`)."""


def _rows_only(*args: Any, **kwargs: Any) -> None:
    """The expansion, which a drawing runs once its rows are placed: here
    it stops the drawing."""
    raise _Placed


class _Files:
    # The build's rows step, which the drawer's is held to.
    place_rows: Path


class RowsParityTest(unittest.TestCase):
    def test_the_frames_rows_are_the_build_steps(self) -> None:
        cases = list(fixture_goldens.fixtures("frames"))
        self.assertGreater(len(cases), 1)
        for fixture in cases:
            for pdk in fixture.pdks:
                with (
                    self.subTest(case=fixture.name, pdk=pdk),
                    rows_parity.held(self, _Files.place_rows) as held,
                    mock.patch.object(diagram, "expand", _rows_only),
                    self.assertRaises(_Placed),
                ):
                    try:
                        fixture.layout().drawn(fixture.on(pdk), fixture.pdk(pdk))
                    finally:
                        self.assertEqual(held, ["<block>: placed"])

    def test_a_refusal_is_the_build_steps(self) -> None:
        (two, *_) = fixture_goldens.fixtures("dummies")
        for name in ("gf180mcuD", "sky130A"):
            near = at_tap_distance(pdk_testing.load(name), 500)
            with (
                self.subTest(pdk=name),
                rows_parity.held(self, _Files.place_rows) as held,
                self.assertRaisesRegex(
                    diagram.DiagramError,
                    rf"tap rows that reach it.*{name} allows 0.5 um",
                ) as refused,
            ):
                two.layout().drawn(two.parameters, near)
            self.assertEqual(held, ["<block>: refused"])
            self.assertEqual(
                (refused.exception.stage, refused.exception.subcell), ("placement", "")
            )


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--place-rows", required=True)
    args, rest = parser.parse_known_args(sys.argv[1:])
    _Files.place_rows = _runfile(args.place_rows)
    rest = fixture_goldens.configured(rest)
    unittest.main(argv=[sys.argv[0], *rest])
