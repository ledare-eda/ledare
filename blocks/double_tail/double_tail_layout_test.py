# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The double tail's layout, drawn from its stick diagram (double_tail.stk),
on both PDKs: the cells that its layout actions drew have a pin of each
port; and its diagram drawn in the test's process, as a tool draws it at
parameters that no target declares: without the dummy switches, as a
variant that clears `dummy_switches` draws it; and the dummy switches at
ratios of their own. The procedural layout's tests, the block
double_tail_procedural's, are double_tail_procedural_layout_test.py's,
and the tests of Ledare that use the diagram are in framework_tests
(double_tail_stick_test.py).

    double_tail_layout_test --cells=<pdk>=<rlocation> ... --diagram=<rlocation>
        --diagram-descriptors=<rlocation> --stick-declarations=<rlocation>
        --stick-expand=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import unittest
from functools import cache
from pathlib import Path

from python.runfiles import runfiles

from blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ledare import block as block_lib
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, from_library
from ledare.layout.drawers import diagram_drawer
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing

DOUBLE_TAIL = block_lib.load("//blocks/double_tail:double_tail")
double_tail = DOUBLE_TAIL.generator

PDKS = DOUBLE_TAIL.processes
_BLOCK = "//blocks/double_tail:double_tail"


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """The test's files, from its arguments: each PDK's cells as the layout
    action wrote them, and what draws the diagram in the test's process."""

    cells: dict[str, Path] = {}
    layout: diagram_drawer.DiagramLayout


def params(name: str) -> DoubleTailParameters:
    return DOUBLE_TAIL.parameters(name, DoubleTailParameters)


@cache
def _cell(name: str) -> Cell:
    """The cell that the layout action drew on `name`."""
    library = cell_pb2.Library.FromString(_Files.cells[name].read_bytes())
    return from_library(library)


def width_nm(device: circuit_pb2.Mosfet) -> int:
    return device.finger_width_nm * device.fingers * max(device.multiplier, 1)


class DoubleTailLayoutTest(unittest.TestCase):
    def test_draws_a_pin_of_each_port(self) -> None:
        for pdk_name in PDKS:
            with self.subTest(pdk=pdk_name):
                self.assertEqual(
                    {p.net for p in _cell(pdk_name).pins},
                    {"inp", "inn", "outp", "outn", "clk", "clkb", "vdd", "vss"},
                )

    def test_draws_without_the_dummy_switches(self) -> None:
        # As a sweep's variant that clears `dummy_switches` draws it: the
        # diagram's plain construction, the pictures LATCH, INPUT and
        # FEEDBACK's, with a pin of each port, the clock's the m1 strap
        # that joins the input pair's and the precharge's clk gate straps
        # (`strap(..., pin = True)`), and only on m1, as the pictures' was,
        # at its single cuts, the outputs', and tail2's on
        # gf180mcuD. Its cells measured on 2026-11-20 (the pictures' were
        # 280.13 and 166.67 um^2), and on sky130A again on 2026-11-21, 3.1 %
        # smaller than its 146.72 um^2 then, since the lowering's lengths
        # are one level (docs/proposals/done/lowering_objective.md, step 7), as
        # the cell with the dummy switches is 2.8 % smaller; and on
        # gf180mcuD again on 2026-11-22, 3.0 % smaller than its 265.66 um^2
        # then, since the end pads' room holds the via stacks at its gate
        # accesses uncrossed (step 8); and on gf180mcuD again on 2026-12-08,
        # 0.95 % smaller than its 257.61 um^2 then, since a native access's
        # lane uses the terminal's own metal space rather than the graph's
        # widest (docs/proposals/done/frame_fill.md, step 14).
        areas = {"gf180mcuD": 255.16, "sky130A": 142.18}
        for pdk_name in PDKS:
            pdk = pdk_testing.load(pdk_name)
            with self.subTest(pdk=pdk_name):
                p = params(pdk_name)
                p.ClearField("dummy_switches")
                cell = _Files.layout.draw(p, pdk).cell
                self.assertEqual(
                    {pin.net for pin in cell.pins},
                    {"inp", "inn", "outp", "outn", "clk", "clkb", "vdd", "vss"},
                )
                self.assertEqual(
                    {pin.layer for pin in cell.pins if pin.net == "clk"}, {"m1"}
                )
                box = cell.bbox
                self.assertAlmostEqual(
                    box.width * box.height / 1e6, areas[pdk_name], places=2
                )

    def test_sizes_each_dummy_switch_at_its_own_ratio(self) -> None:
        # MD11 a quarter of M11, MD3 and MD4 half of M3 and M4. Of the
        # schematic: drawn, this MD11's clk column crosses M1's gates by
        # more than MP.10's 1 %, as some size variants' do
        # (//framework_tests/private:double_tail_size_variants_golden).
        pdk = pdk_testing.load("sky130A")
        p = params("sky130A")
        p.dummy_switches.tail2.denominator = 4
        schematic = double_tail(p, pdk)
        devices = {
            device.name: device.mosfet
            for module in schematic.package.modules
            for device in module.netlist.devices
            if device.HasField("mosfet")
        }
        self.assertEqual(4 * width_nm(devices["MD11"]), width_nm(devices["M11"]))
        for dummy, switch in (("MD3", "M3"), ("MD4", "M4")):
            self.assertEqual(2 * width_nm(devices[dummy]), width_nm(devices[switch]))


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--cells", action="append", default=[], help="pdk=rlocation")
    p.add_argument("--diagram", required=True)
    p.add_argument("--diagram-descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--draw", required=True)
    args, rest = p.parse_known_args(argv[1:])
    for item in args.cells:
        pdk, _, rlocation = item.partition("=")
        _Files.cells[pdk] = _runfile(rlocation)
    _Files.layout = diagram_drawer.DiagramLayout(
        double_tail,
        diagram.Diagram(
            _runfile(args.diagram),
            _runfile(args.diagram_descriptors),
            tuple(PDKS),
            _BLOCK,
        ),
        diagram.Programs(
            _runfile(args.stick_declarations),
            _runfile(args.stick_expand),
            _runfile(args.pdk_descriptors),
            _runfile(args.draw),
        ),
    )
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
