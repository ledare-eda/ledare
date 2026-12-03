# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Script-level refusals for top-to-bottom `images` on rows of capacitor units
(capacitor pairs step 2), drawn in the test's process on both PDKs:

- two rows of units stated as images with the same `legs`, refused by the
  mirror check;
- two rows of units `"C1 C2"` over `"C1 C2"` under `"mirror_y"` and `"C1 C2"`
  over `"C2 C1"` under `"half_turn"`, refused by the pairs check.

    imaged_refusals_test --host=<rlocation> --draw=<rlocation>
        --descriptors=<rlocation> --script=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import block, units
from ledare.layout.drawers import script_drawer
from ledare.layout.errors import LayoutError
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdk_lib
from ledare.tests.capacitor_units_test.units_pb2 import UnitsParameters

_BLOCK = "//ledare/tests/capacitor_units_test:pair_imaged_single"
_PDKS = ("gf180mcuD", "sky130A")
PAIR_IMAGED = block.load(_BLOCK).generator


class _Files:
    """The test's files, from its arguments."""

    host: Path
    draw: Path
    descriptors: Path
    script: Path


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _refusal(params: UnitsParameters, pdk: str) -> str:
    layout = script_drawer.ScriptLayout(
        PAIR_IMAGED,
        diagram.Diagram(_Files.script, _Files.descriptors, (pdk,), _BLOCK, script=True),
        _Files.host,
        draw_program=_Files.draw,
    )
    try:
        layout.draw(params, pdk_lib.load(pdk))
    except LayoutError as error:
        return str(error)
    raise AssertionError(f"expected refusal on {pdk} for {params}")


class ImagedRefusalsTest(unittest.TestCase):
    def test_imaged_rows_with_same_legs_are_refused(self) -> None:
        params = UnitsParameters(
            unit_width=units.um(5),
            unit_length=units.um(5),
            upper="C1 C2",
            lower="C2 C1",
            upper_legs="down",
            lower_legs="down",
            images="mirror_y",
        )
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(params, pdk)
                self.assertIn("legs leave on opposite sides", words)

    def test_imaged_rows_wrong_kind_for_places_are_refused(self) -> None:
        for upper, lower, kind in (
            ("C1 C2", "C1 C2", "mirror_y"),
            ("C1 C2", "C2 C1", "half_turn"),
        ):
            params = UnitsParameters(
                unit_width=units.um(5),
                unit_length=units.um(5),
                upper=upper,
                lower=lower,
                upper_legs="up",
                lower_legs="down",
                images=kind,
            )
            for pdk in _PDKS:
                with self.subTest(upper=upper, lower=lower, kind=kind, pdk=pdk):
                    words = _refusal(params, pdk)
                    self.assertIn(
                        "C1 is on the axis, but the schematic pairs it with C2", words
                    )


def main(argv: list[str]) -> None:
    parser = argparse.ArgumentParser()
    for flag in ("--host", "--draw", "--descriptors", "--script"):
        parser.add_argument(flag, required=True)
    args, rest = parser.parse_known_args(argv[1:])
    _Files.host = _runfile(args.host)
    _Files.draw = _runfile(args.draw)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.script = _runfile(args.script)
    ran = unittest.main(argv=[argv[0], *rest], exit=False)
    sys.exit(not ran.result.wasSuccessful())


if __name__ == "__main__":
    main(sys.argv)
