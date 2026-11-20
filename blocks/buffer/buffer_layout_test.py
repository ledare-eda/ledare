"""The buffer's stages join at its middle node, where the first's output
pin overlaps the second's input pin, which spans its column, over the range
of second stages that decisions/blocks.md ("Inverter") states: from the
narrowest that the inverter draws up to 7.8 times the first's widths on
gf180mcuD and 4.4 times on sky130A, where the second stage has a well tap
between its rows, as inverter_x3 has there. Past them, at 7.85 and 4.45
times, the rows' reach rule refuses the second stage, at gf180mcuD's 20 um
and sky130A's 6 um: the pins meet whatever the stages' heights. The buffer
joins the stages by two cuts at each via where every wire has room for
them, and by one where any hasn't. A second stage at the first's own widths
with the well tap is the first's module with another layout, which one
cell's hierarchy can't hold. The stages are drawn from the inverter's
stick diagram in the test's process, as a sweep draws them.

    buffer_layout_test --diagram=<rlocation> --descriptors=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from blocks.buffer import buffer_parameters
from blocks.buffer.buffer_layout import buffer_layout
from blocks.buffer.buffer_pb2 import BufferParameters
from blocks.inverter.inverter import inverter
from ledare.layout import child_cells
from ledare.layout.layout import LayoutError
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdk_lib

_INVERTER = "//blocks/inverter:inverter"
_PDKS = ("gf180mcuD", "sky130A")

# The narrowest second stage that the inverter draws, as a multiple of the
# first's widths (sky130A's least NMOS width; on gf180mcuD, the narrowest
# whose diagram lowers), and the widest that its rows draw.
_RANGE = {"gf180mcuD": (0.6, 7.8), "sky130A": (0.35, 4.4)}

# The narrowest second stage beyond the range, on the grid of 0.05 that it
# is stated on, and why the buffer refuses it: on both PDKs its rows' reach
# rule, a point of its diffusion beyond the latch-up distance of its taps.
_BEYOND = {
    "gf180mcuD": (7.85, "from the contacts of the nearest tap rows that reach it"),
    "sky130A": (4.45, "from the contacts of the nearest tap rows that reach it"),
}


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """What draws the inverter from its diagram in the test's process, from
    the test's arguments."""

    inverter: diagram.DiagramLayout


def _params(pdk: str, k: float) -> BufferParameters:
    """The buffer's parameters, with the second stage k times as wide as
    the first, on a 10 nm grid, and otherwise its own: with a well tap
    between its rows on sky130A."""
    p = buffer_parameters.parameters(pdk)
    p.second.wn.um = round(p.first.wn.um * k, 2)
    p.second.wp.um = round(p.first.wp.um * k, 2)
    return p


def _draw(pdk: str, k: float) -> None:
    """Draws the buffer at `_params(pdk, k)`, as a test of its layout
    generator at sizes that no target declares: its stages' cells drawn
    first, in this process, from the inverter's diagram, as a sweep draws
    them."""
    child_cells.draw(
        buffer_layout, _params(pdk, k), pdk_lib.load(pdk), [_Files.inverter]
    )


class JoinTest(unittest.TestCase):
    def test_the_stages_join_over_the_stated_range(self) -> None:
        # Drawing finishes the cell, which checks that the middle node
        # joins both stages.
        for pdk, ends in _RANGE.items():
            for k in ends:
                with self.subTest(pdk=pdk, k=k):
                    _draw(pdk, k)

    def test_not_beyond_it(self) -> None:
        for pdk, (k, refused) in _BEYOND.items():
            with (
                self.subTest(pdk=pdk),
                self.assertRaisesRegex(LayoutError, refused),
            ):
                _draw(pdk, k)

    def test_the_joins_run_over_the_stages_on_the_layers_they_leave_open(
        self,
    ) -> None:
        # Each stage's cell, drawn from the inverter's diagram, leaves m3 and
        # m4 open (`leave_open`), and the buffer's own wires, `connect`'s,
        # run over both stages there: its shapes on m3 and m4 stand over
        # each stage's box. On a layer that a stage fills, beyond the ring
        # at its edge, its `finish` refuses any.
        for pdk in _RANGE:
            with self.subTest(pdk=pdk):
                layout = child_cells.draw(
                    buffer_layout,
                    buffer_parameters.parameters(pdk),
                    pdk_lib.load(pdk),
                    [_Files.inverter],
                )
                cell = layout.cell
                self.assertEqual(len(cell.instances), 2)
                for instance in cell.instances:
                    self.assertEqual(instance.cell.opened(), {"m3", "m4"})
                    over = {
                        s.layer for s in cell.shapes if s.rect.overlaps(instance.bbox)
                    }
                    self.assertLessEqual({"m3", "m4"}, over)

    def test_not_at_the_first_stages_widths_with_a_well_tap(self) -> None:
        # Cells are named after their schematic's module, and the well tap
        # doesn't change the circuit: a second stage at the first's widths
        # with one is the first's module drawn otherwise.
        with self.assertRaisesRegex(LayoutError, "two different cells are named"):
            _draw("sky130A", 1.0)


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--diagram", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    args, rest = p.parse_known_args(argv[1:])
    _Files.inverter = diagram.DiagramLayout(
        inverter,
        diagram.Diagram(
            _runfile(args.diagram),
            _runfile(args.descriptors),
            _PDKS,
            _INVERTER,
        ),
        diagram.Programs(
            _runfile(args.stick_declarations),
            _runfile(args.stick_expand),
            _runfile(args.pdk_descriptors),
        ),
    )
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
