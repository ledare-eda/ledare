# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Script-level refusals for top-to-bottom `images` on rows of capacitor units
(capacitor pairs step 2), drawn in the test's process on both PDKs:

- two rows of units stated as images with the same `legs`, refused by the
  mirror check;
- two rows of units `"C1 C2"` over `"C1 C2"` under `"mirror_y"` and `"C1 C2"`
  over `"C2 C1"` under `"half_turn"`, refused by the pairs check;
- the two rows' gaps to the tie each held by an `alike` call of its own to a
  gap pinned at 0.3 um elsewhere, so that every gap between the two rows of
  units is fixed under the plates' space, refused at the second call, which
  names the bound.

    imaged_refusals_test --host=<rlocation> --draw=<rlocation>
        --descriptors=<rlocation> --script=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import block, units
from ledare.layout.drawers import script_drawer
from ledare.layout.errors import LayoutError
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing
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


def _refusal(params: UnitsParameters, pdk: str, script: Path | None = None) -> str:
    layout = script_drawer.ScriptLayout(
        PAIR_IMAGED,
        diagram.Diagram(
            script or _Files.script, _Files.descriptors, (pdk,), _BLOCK, script=True
        ),
        _Files.host,
        draw_program=_Files.draw,
    )
    try:
        layout.draw(params, pdk_testing.load(pdk))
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


# The script's rows and its `alike` with three rails above, two gaps between
# them pinned at 0.3 um, and each gap to the tie held alike with one of them
# by a call of its own.
_PLACED = """    place_rows([upper, tie, lower], images = images)

    alike(
        [(upper, tie), (tie, lower)],
        why = "the image rows stand at equal distances from the substrate tie",
    )
"""
_PINNED_APART = """    pin_top = rail("pin_top", net("vss"))
    pin_mid = rail("pin_mid", net("vss"))
    pin_bot = rail("pin_bot", net("vss"))
    place_rows(
        [pin_top, pin_mid, pin_bot, upper, tie, lower],
        gaps = [exact_gap(pin_top, pin_mid, 300), exact_gap(pin_mid, pin_bot, 300), least_gap(pin_bot, upper, 10000)],
        images = images,
    )
    alike([(upper, tie), (pin_top, pin_mid)], why = "pin the upper gap")
    alike([(tie, lower), (pin_mid, pin_bot)], why = "pin the lower gap")
"""


class BoundFixedApartTest(unittest.TestCase):
    def test_a_bound_fixed_by_two_alike_calls_apart_is_refused_naming_it(self) -> None:
        # Each call holds one gap to the tie at 0.3 um, a pinned gap's width;
        # neither alone fixes both, together they do, and the plates' space
        # between the rows of units, a passive row's bound beyond its
        # neighbour, can't then hold: the host refuses the second call,
        # naming the bound, where the lowering would refuse their sum.
        text = _Files.script.read_text()
        self.assertIn(_PLACED, text)
        params = UnitsParameters(
            unit_width=units.um(5),
            unit_length=units.um(5),
            upper="C1",
            lower="C2",
            upper_legs="up",
            lower_legs="down",
            images="mirror_y",
        )
        with tempfile.TemporaryDirectory() as directory:
            script = Path(directory) / _Files.script.name
            script.write_text(text.replace(_PLACED, _PINNED_APART))
            for pdk in _PDKS:
                with self.subTest(pdk=pdk):
                    words = _refusal(params, pdk, script)
                    self.assertIn(
                        "the layout holds every gap between `upper` and `lower` at a width",
                        words,
                    )
                    self.assertIn("row upper at least", words)
                    self.assertIn("the rules that a passive row keeps beyond", words)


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
