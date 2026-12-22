# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A symmetric pair of MIM capacitors drawn in part by a tile beside other
units of it that don't picture it about the block's axis, each refused
(docs/proposals/done/parallel_passives.md, step 3b), drawn in the test's process
by the build's programs (`ScriptLayout`) from refusals.stk.star's cases on
gf180mcuD:

- a second tile of as many units of each member in a row without an axis,
  refused naming the second tile;
- a second tile whose mirrored row gives each member itself as its image,
  refused naming the second tile;
- the block's own rows of the pair, pictured top to bottom by `images`
  beside the tile, refused naming the row and the tile;
- the block's own row of the pair without an axis beside the tile, refused
  naming the row;
- a second pair in a second tile, and the block's own mirrored row that
  pictures each member of one pair as a member of the other, refused naming
  the row, whatever the tiles picture.

    refusals_test --host=<rlocation> --draw=<rlocation> --descriptors=<rlocation>
        --script=<rlocation> --parameters=<rlocation>
"""

from __future__ import annotations

import argparse
import re
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout.drawers import diagram_drawer, script_drawer
from ledare.layout.procedural import script_layout
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural.testing import schematic_script
from ledare.tests.paired_tiles_test.paired_pb2 import PairedParameters

_BLOCK = "//ledare/tests/paired_tiles_test:paired"


class _Files:
    """The test's files, from its arguments."""

    host: Path
    draw: Path
    descriptors: Path
    script: Path
    parameters: Path


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


_PAIR = """
ports([inout("top"), inout("bn"), inout("bp"), ground("vss", no_connect = True)])
unit = dict(l = p().unit_length, w = p().unit_width)
capacitor("C1", "mim", a = net("top"), b = net("bn"), multiplier = {m}, **unit)
capacitor("C2", "mim", a = net("top"), b = net("bp"), multiplier = {m}, **unit)
intents([symmetric(part("C1"), part("C2")), parasitic_symmetry()])
"""


@schematic_script(parameters=PairedParameters)
def two(p: PairedParameters, pdk: Pdk) -> str:
    """C1 and C2, two units each, a symmetric pair."""
    return _PAIR.replace("{m}", "2")


@schematic_script(parameters=PairedParameters)
def three(p: PairedParameters, pdk: Pdk) -> str:
    """C1 and C2, three units each, a symmetric pair."""
    return _PAIR.replace("{m}", "3")


@schematic_script(parameters=PairedParameters)
def two_pairs(p: PairedParameters, pdk: Pdk) -> str:
    """C1 and C2, and C3 and C4, two units each, two symmetric pairs."""
    return """
    ports([
        inout("top"),
        inout("bn"),
        inout("bp"),
        inout("cn"),
        inout("cp"),
        ground("vss", no_connect = True),
    ])
    unit = dict(l = p().unit_length, w = p().unit_width)
    capacitor("C1", "mim", a = net("top"), b = net("bn"), multiplier = 2, **unit)
    capacitor("C2", "mim", a = net("top"), b = net("bp"), multiplier = 2, **unit)
    capacitor("C3", "mim", a = net("top"), b = net("cn"), multiplier = 2, **unit)
    capacitor("C4", "mim", a = net("top"), b = net("cp"), multiplier = 2, **unit)
    intents([symmetric(part("C1"), part("C2")), symmetric(part("C3"), part("C4"))])
    """


def _drawn(case: str) -> diagram_drawer.DrawnLayout:
    """refusals.stk.star's case `case` drawn on gf180mcuD, of the schematic
    whose multipliers the case's units sum to."""
    text = re.sub(
        r"^CASE = .*$",
        f'CASE = "{case}"',
        _Files.script.read_text(),
        count=1,
        flags=re.M,
    )
    script = Path(tempfile.mkdtemp()) / "refusals.stk.star"
    script.write_text(text)
    layout = script_drawer.ScriptLayout(
        {"selfish": three, "crossed": two_pairs}.get(case, two),
        diagram.Diagram(
            script, _Files.descriptors, ("gf180mcuD",), _BLOCK, script=True
        ),
        _Files.host,
        1,
        draw_program=_Files.draw,
    )
    parameters = PairedParameters.FromString(_Files.parameters.read_bytes())
    return layout.draw(parameters, pdk_testing.load("gf180mcuD"))


class RefusalsTest(unittest.TestCase):
    def _refused(self, case: str, *words: str) -> None:
        with self.assertRaises(script_layout.ScriptError) as raised:
            _drawn(case)
        said = " ".join(str(raised.exception).split())
        for some in words:
            self.assertIn(some, said)
        # The pair stands in tiles, refused for what a tile or a row
        # pictures, not as split between two drawings.
        self.assertNotIn("is split between", said)

    def test_a_second_tile_without_an_axis_is_refused(self) -> None:
        self._refused(
            "flat",
            'the subcell `flat` draws the pair "C1" and "C2", which the subcell '
            "`tile(0)` draws, but has no axis",
        )

    def test_a_second_tile_that_images_each_member_as_itself_is_refused(
        self,
    ) -> None:
        self._refused(
            "selfish",
            "the rows of the subcell `selfish`: ",
            "capacitor_units('C1 C2 | C2 C1', name='r', legs='down'): C1 is on the "
            "axis, but the schematic pairs it with C2",
        )

    def test_rows_pictured_top_to_bottom_beside_a_tile_are_refused(self) -> None:
        self._refused(
            "imaged",
            "capacitor_units('C1', name='c1', legs='up'): `images` pictures C1 top "
            "to bottom, about an axis across its frame, but the subcell tile(0) "
            "pictures the pair C1 and C2 about its axis",
            "capacitor_units('C2', name='c2', legs='down'): `images` pictures C2 top "
            "to bottom",
        )

    def test_a_row_without_an_axis_beside_a_tile_is_refused(self) -> None:
        self._refused(
            "unmirrored",
            "capacitor_units('C1 C2', name='own', legs='down'): C1 is in a row "
            "without an axis, but the subcell tile(0) pictures the pair C1 and C2 "
            "about its axis",
        )

    def test_a_row_that_crosses_two_pairs_beside_their_tiles_is_refused(
        self,
    ) -> None:
        self._refused(
            "crossed",
            "capacitor_units('C1 C3 | C2 C4', name='own', legs='down'): C1 is "
            "mirrored to C4, but the schematic pairs it with C2",
            "C3 is mirrored to C2, but the schematic pairs it with C4",
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    for flag in ("host", "draw", "descriptors", "script", "parameters"):
        parser.add_argument(f"--{flag}", required=True)
    parsed, rest = parser.parse_known_args(sys.argv[1:])
    _Files.host = _runfile(parsed.host)
    _Files.draw = _runfile(parsed.draw)
    _Files.descriptors = _runfile(parsed.descriptors)
    _Files.script = _runfile(parsed.script)
    _Files.parameters = _runfile(parsed.parameters)
    unittest.main(argv=[sys.argv[0], *rest])
