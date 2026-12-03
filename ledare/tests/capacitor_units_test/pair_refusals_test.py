# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Script-level refusals for mirrored rows of capacitor units and `images`
(capacitor pairs step 2), drawn in the test's process on both PDKs:

- halves of different lengths (`"C1 C1 | C2"`);
- empty place opposite a capacitor (`"C1 - | C2 C2"`);
- a capacitor whose units mirror onto two capacitors (`"C1 C1 | C2 C3"`);
- a pair turned a quarter on one side (`turned = {"C1": 90}` on `"C1 | C2"`);
- a unit whose leg can't stand on the axis's grid (5005 by 5000 nm);
- a self-imaged capacitor whose plates swap (`"CS | CS"` on `bn` and `bp`);
- two rows of units stated as images with the same `legs`, refused by the
  mirror check;
- two rows of units `"C1 C2"` over `"C1 C2"` under `"mirror_y"` and `"C1 C2"`
  over `"C2 C1"` under `"half_turn"`, refused by the pairs check.

    pair_refusals_test --host=<rlocation> --draw=<rlocation>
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
from ledare.pdk import pdk as pdk_lib
from ledare.tests.capacitor_units_test.units_pb2 import UnitsParameters

_BLOCK = "//ledare/tests/capacitor_units_test:pair_single"
_PDKS = ("gf180mcuD", "sky130A")
PAIR_SINGLE = block.load(_BLOCK).generator


class _Files:
    """The test's files, from its arguments."""

    host: Path
    draw: Path
    descriptors: Path
    script: Path
    copies: Path


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _copy(text: str, name: str) -> Path:
    path = Path(tempfile.mkdtemp(dir=_Files.copies)) / name
    path.write_text(text)
    return path


def _refusal(params: UnitsParameters, pdk: str, script: Path | None = None) -> str:
    layout = script_drawer.ScriptLayout(
        PAIR_SINGLE,
        diagram.Diagram(
            script or _Files.script, _Files.descriptors, (pdk,), _BLOCK, script=True
        ),
        _Files.host,
        draw_program=_Files.draw,
    )
    try:
        layout.draw(params, pdk_lib.load(pdk))
    except LayoutError as error:
        return str(error)
    raise AssertionError(f"expected refusal on {pdk} for {params}")


class PairRefusalsTest(unittest.TestCase):
    def test_halves_of_different_lengths_are_refused(self) -> None:
        params = UnitsParameters(
            unit_width=units.um(5),
            unit_length=units.um(5),
            upper="C1 C1 | C2",
        )
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(params, pdk)
                self.assertIn(
                    "it has 2 places left of the axis and 1 right of it", words
                )

    def test_empty_place_opposite_a_unit_is_refused(self) -> None:
        params = UnitsParameters(
            unit_width=units.um(5),
            unit_length=units.um(5),
            upper="C1 - | C2 C2",
        )
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(params, pdk)
                self.assertIn("stands opposite an empty place", words)

    def test_capacitor_mirroring_onto_two_capacitors_is_refused(self) -> None:
        params = UnitsParameters(
            unit_width=units.um(5),
            unit_length=units.um(5),
            upper="C1 C1 | C2 C3",
            lower="C3 | C2",
            upper_legs="up",
            lower_legs="down",
        )
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(params, pdk)
                self.assertIn("C1 is mirrored to C2 here and to C3 here too", words)

    def test_pair_turned_a_quarter_on_one_side_is_refused(self) -> None:
        text = _Files.script.read_text()
        target = 'upper = capacitor_units("upper", p().upper, legs = upper_legs)'
        self.assertIn(target, text)
        script = _copy(
            text.replace(
                target,
                'upper = capacitor_units("upper", p().upper, legs = upper_legs, turned = {"C1": 90})',
            ),
            "turned_one.stk.star",
        )
        params = UnitsParameters(
            unit_width=units.um(5),
            unit_length=units.um(5),
            upper="C1 | C2",
        )
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(params, pdk, script=script)
                self.assertIn("turns C1 a quarter, but not C2, its mirror image", words)

    def test_unit_whose_leg_misses_the_grid_is_refused(self) -> None:
        params = UnitsParameters(
            unit_width=units.nm(5005),
            unit_length=units.um(5),
            upper="C1 | C2",
        )
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(params, pdk)
                self.assertIn("its units' drawn width across the row is", words)
                self.assertIn("isn't a multiple of two of", words)
                self.assertIn("leg can't stand centred on the grid", words)

    def test_self_imaged_capacitor_with_swapped_plates_is_refused(self) -> None:
        params = UnitsParameters(
            unit_width=units.um(5),
            unit_length=units.um(5),
            upper="C1 | C2",
            lower="CS | CS",
            upper_legs="up",
            lower_legs="down",
        )
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(params, pdk)
                self.assertIn(
                    "CS is its own image, but its top plate, a, is on bn, whose mirror image is bp",
                    words,
                )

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
    with tempfile.TemporaryDirectory() as copies:
        _Files.copies = Path(copies)
        ran = unittest.main(argv=[argv[0], *rest], exit=False)
    sys.exit(not ran.result.wasSuccessful())


if __name__ == "__main__":
    main(sys.argv)
