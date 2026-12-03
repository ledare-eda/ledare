# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The fixture's diagrams that the rows' placement refuses, drawn in the
test's process as a tool draws a diagram (diagram_drawer.py,
`DiagramLayout`), of the fixture's schematic, on both PDKs:

- unpaired.stk: the capacitors' rows below the transistors' under one
  `mirror_y` without `within`, whose bands pair M1's row with C2's, so that
  nothing pictures the pair: refused, naming the statement to write;
- beside.stk with C2's row on the other contacts side, which under the
  frame's `mirror_y` isn't C1's row's image as drawn: refused by the
  placement's mirror check, naming the layers on which they differ;

and, on gf180mcuD, two pictured rows of a capacitor whose bottom plates'
fill exclusions stand under their space, 20 um, which no `exclude_fill`
merges: beside.stk without its `exclude_fill`, across its tie, and
one_frame.stk without the gaps that it states there, across the
transistors' rows, each refused by `finish` with the fill exclusions'
words.

    refusals_test --diagram=<rlocation> --unpaired=<rlocation>
        --one-frame=<rlocation>
        --descriptors=<rlocation> --stick-declarations=<rlocation>
        --stick-expand=<rlocation> --pdk-descriptors=<rlocation>
        --draw=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import block as block_lib
from ledare.layout.drawers import diagram_drawer
from ledare.layout.errors import LayoutError
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdks
from ledare.tests.capacitor_pairs_test.pairs_pb2 import PairsParameters

_BLOCK = "//ledare/tests/capacitor_pairs_test:beside"
_PDKS = ("gf180mcuD", "sky130A")
PAIRS = block_lib.load(_BLOCK)


class _Files:
    """The test's files, from its arguments."""

    beside: Path
    unpaired: Path
    one_frame: Path
    descriptors: Path
    programs: diagram.Programs
    copies: Path


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _copy(text: str, name: str) -> Path:
    """`text` saved as a diagram named `name` in a directory of its own."""
    path = Path(tempfile.mkdtemp(dir=_Files.copies)) / name
    path.write_text(text)
    return path


def _refusal(path: Path, pdk: str) -> str:
    """The words with which the diagram at `path` is refused on `pdk`."""
    layout = diagram_drawer.DiagramLayout(
        PAIRS.generator,
        diagram.Diagram(path, _Files.descriptors, _PDKS, _BLOCK),
        _Files.programs,
    )
    try:
        layout.draw(PairsParameters(), pdks.load(pdk))
    except LayoutError as error:
        return str(error)
    raise AssertionError(f"{path.name} draws on {pdk}")


class RefusalsTest(unittest.TestCase):
    def test_an_order_that_doesnt_pair_the_rows_names_the_statement_to_write(
        self,
    ) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(_Files.unpaired, pdk)
                self.assertIn(
                    "capacitors('C1', name='c1', contacts='right'): the schematic "
                    "pairs C1 with C2, but nothing makes their rows each other's "
                    "images: a row of a capacitor has no axis, so its frame must make its "
                    "row the image of the row that draws C2 (in a stick diagram, a "
                    "mirror_y, or a half_turn without about, of the frame whose band "
                    "order pairs the two rows)",
                    words,
                )
                # The rows of transistors without an axis aren't refused.
                self.assertNotIn("M1 is in no row with an axis", words)

    def test_rows_of_two_contacts_sides_are_no_images_under_mirror_y(self) -> None:
        text = _Files.beside.read_text()
        lower = 'c2 := capacitors("C2", contacts = "right")'
        self.assertIn(lower, text)
        path = _copy(text.replace(lower, lower.replace("right", "left")), "beside.stk")
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(path, pdk)
                self.assertIn(
                    "capacitors('C1', name='c1', contacts='right') and "
                    "capacitors('C2', name='c2', contacts='left') are each other's "
                    "images under a symmetry statement of their frame, but not as "
                    "drawn",
                    words,
                )
                self.assertIn(
                    "under mirror_y the image of one turned t states the same "
                    "contacts side turned -t",
                    words,
                )

    def test_fill_exclusions_under_their_space_are_refused_on_gf180mcud(self) -> None:
        text = _Files.one_frame.read_text()
        spread = 'spread = {"gf180mcuD": 5000, "sky130A": 0}[pdk()]'
        self.assertIn(spread, text)
        near = _copy(text.replace(spread, spread.replace("5000", "0")), "one_frame.stk")
        beside = _Files.beside.read_text()
        statement = (
            '        exclude_fill(c1, c2, why = "the pair of capacitors, kept from the '
            'fill alike"),\n'
        )
        self.assertIn(statement, beside)
        unexcluded = _copy(beside.replace(statement, ""), "beside.stk")
        for path in (unexcluded, near):
            with self.subTest(diagram=path.name):
                words = _refusal(path, "gf180mcuD")
                self.assertIn(
                    "under ndmy's space, 20 um, which fill exclusions keep wherever "
                    "they don't merge",
                    words,
                )


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--diagram", required=True)
    p.add_argument("--unpaired", required=True)
    p.add_argument("--one-frame", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--draw", required=True)
    args, rest = p.parse_known_args(argv[1:])
    _Files.beside = _runfile(args.diagram)
    _Files.unpaired = _runfile(args.unpaired)
    _Files.one_frame = _runfile(args.one_frame)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
        _runfile(args.draw),
    )
    with tempfile.TemporaryDirectory() as copies:
        _Files.copies = Path(copies)
        ran = unittest.main(argv=[argv[0], *rest], exit=False)
    sys.exit(not ran.result.wasSuccessful())


if __name__ == "__main__":
    main(sys.argv)
