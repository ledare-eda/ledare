# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The frame fill fixture's diagrams that the drawing refuses, as it writes
a layout of several frames' strips, drawn in the test's process as a tool
draws a diagram (diagram_drawer.py, `DiagramLayout`), of their schematics'
fixtures' blocks, on both PDKs:

- no_source.stk: a frame whose `mirror_y` pairs no node, makes no rail its
  own image and holds no rows of a capacitor, so that nothing establishes
  its axis height: refused, saying what to draw;
- sources_disagree.stk: a frame whose `mirror_y` pairs its rows' gates and
  their sources' pins on a tie that is its own image, its rows of two
  heights, so that its correspondence's centre would stand off the tie's:
  the lowering refuses the reflection as contradictory first, as it refuses
  any frame whose sources would disagree while its statement pairs nodes
  (the drawing's own refusal of disagreeing sources is held by
  ledare/layout/draw/strips_tests.rs).

    refusals_test --no-source=<rlocation> --disagree=<rlocation>
        --loads-descriptors=<rlocation> --heights-descriptors=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation> --draw=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import block as block_lib
from ledare.layout.drawers import diagram_drawer
from ledare.layout.errors import LayoutError
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing
from ledare.tests.frame_fill_test.frame_fill_pb2 import FrameFillParameters

_PDKS = ("gf180mcuD", "sky130A")
_LOADS = "//ledare/tests/frame_fill_test:rail_axis"
_HEIGHTS = "//ledare/tests/frame_fill_test:heights"
_CAPS = "//ledare/tests/frame_fill_test:capacitors_beside"
_CELLS = "//ledare/tests/frame_fill_test:cells_axis"
_COMP = "//ledare/tests/frame_fill_test:different_net_rails"


class _Files:
    """The test's files, from its arguments."""

    no_source: Path
    disagree: Path
    parity: Path
    pair_only: Path
    unsettled_subcell: Path
    off_axis_rail: Path
    loads_descriptors: Path
    heights_descriptors: Path
    caps_descriptors: Path
    cells_descriptors: Path
    comp_descriptors: Path
    programs: diagram.Programs


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _refusal(path: Path, block: str, descriptors: Path, pdk: str) -> str:
    """The words with which the diagram at `path`, of `block`'s schematic,
    is refused on `pdk`."""
    layout = diagram_drawer.DiagramLayout(
        block_lib.load(block).generator,
        diagram.Diagram(path, descriptors, _PDKS, block),
        _Files.programs,
    )
    try:
        layout.draw(FrameFillParameters(), pdk_testing.load(pdk))
    except LayoutError as error:
        return str(error)
    raise AssertionError(f"{path.name} draws on {pdk}")


class RefusalsTest(unittest.TestCase):
    def test_a_frame_whose_mirror_y_has_no_source_is_refused(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(
                    _Files.no_source, _LOADS, _Files.loads_descriptors, pdk
                )
                self.assertIn(
                    "tap.mirror_y() asks for the frame `tap`'s fill mirrored top "
                    "to bottom, but nothing establishes the height about which: it "
                    "pairs no node, makes no rail its own image, and makes no two "
                    "passive rows each other's images; pair something under it, or "
                    "draw a rail or a pair of capacitor or resistor rows on its axis",
                    words,
                )

    def test_sources_that_would_disagree_are_refused_by_the_lowering_first(
        self,
    ) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(
                    _Files.disagree, _HEIGHTS, _Files.heights_descriptors, pdk
                )
                self.assertIn("contradictory geometry constraints", words)
                self.assertIn(
                    'top_a.mirror_y(nets = {"inp1": "inp2", "outn1": "outn2"}): '
                    "mirror_y",
                    words,
                )

    def test_align_axes_refuses_grid_parity_mismatch(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(_Files.parity, _CELLS, _Files.cells_descriptors, pdk)
                self.assertIn("can't stand level on the", words)
                self.assertIn("grid parity", words)

    def test_align_axes_refuses_passive_row_pair_only_frame(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(_Files.pair_only, _CAPS, _Files.caps_descriptors, pdk)
                self.assertIn("only by a pair of passive rows", words)
                self.assertIn("subcell", words)

    def test_align_axes_refuses_subcell_without_recorded_axis(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(
                    _Files.unsettled_subcell,
                    _CELLS,
                    _Files.cells_descriptors,
                    pdk,
                )
                self.assertIn("records no horizontal axis", words)

    def test_align_axes_refuses_off_axis_rail_in_mirrored_frame(self) -> None:
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                words = _refusal(
                    _Files.off_axis_rail,
                    _COMP,
                    _Files.comp_descriptors,
                    pdk,
                )
                self.assertIn(
                    "not on frame `right`'s horizontal `mirror_y` axis", words
                )
                self.assertIn("name frame `right` itself", words)


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--no-source", required=True)
    p.add_argument("--disagree", required=True)
    p.add_argument("--parity", required=True)
    p.add_argument("--pair-only", required=True)
    p.add_argument("--unsettled-subcell", required=True)
    p.add_argument("--off-axis-rail", required=True)
    p.add_argument("--loads-descriptors", required=True)
    p.add_argument("--heights-descriptors", required=True)
    p.add_argument("--caps-descriptors", required=True)
    p.add_argument("--cells-descriptors", required=True)
    p.add_argument("--comp-descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--draw", required=True)
    args, rest = p.parse_known_args(argv[1:])
    _Files.no_source = _runfile(args.no_source)
    _Files.disagree = _runfile(args.disagree)
    _Files.parity = _runfile(args.parity)
    _Files.pair_only = _runfile(args.pair_only)
    _Files.unsettled_subcell = _runfile(args.unsettled_subcell)
    _Files.off_axis_rail = _runfile(args.off_axis_rail)
    _Files.loads_descriptors = _runfile(args.loads_descriptors)
    _Files.heights_descriptors = _runfile(args.heights_descriptors)
    _Files.caps_descriptors = _runfile(args.caps_descriptors)
    _Files.cells_descriptors = _runfile(args.cells_descriptors)
    _Files.comp_descriptors = _runfile(args.comp_descriptors)
    _Files.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
        _runfile(args.draw),
    )
    ran = unittest.main(argv=[argv[0], *rest], exit=False)
    sys.exit(not ran.result.wasSuccessful())


if __name__ == "__main__":
    main(sys.argv)
