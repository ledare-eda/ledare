# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests drawn cell pins from procedural scripts through `script_layout` and
`draw`: that supply straps and exported columns reach the cell edges as
authored."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format

from ledare import parameters_pb2, units, units_pb2
from ledare.layout import cell_pb2, layout_test_pb2, placed_rows_testing
from ledare.layout.cell import Cell, from_library
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Block

_PDKS = ("gf180mcuD", "sky130A")
_SCRIPT_LAYOUT = own_path("ledare/layout/procedural/script_layout")
_DRAW = own_path("ledare/layout/draw/draw")
_LAYOUT_TEST_DESCRIPTORS = own_path("ledare/layout/layout_test_descriptors.binpb")
_TESTDATA = own_path("ledare/layout/testdata")
_SINGLE_CUTS_WHY = (
    "the supply's landing and the output's access on the PMOS "
    "stand too near for the lowering to prove two cuts' pads "
    "apart on both: with vdd's one cut, y's vias hold two"
)


@schematic_script(parameters=units_pb2.Length)
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """An inverter for procedural pin-reach tests."""
    w = units.length_nm(p)
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
        pmos("MP", "core", d = net("y"), g = net("a"), s = net("vdd"), b = net("vdd"), w = {2 * w}, l = {length})
        nmos("MN", "core", d = net("y"), g = net("a"), s = net("vss"), b = net("vss"), w = {w}, l = {length})
    """


def _script_parameters(pdk_name: str) -> layout_test_pb2.Stated:
    if pdk_name == "gf180mcuD":
        return layout_test_pb2.Stated(
            w=units.um(1),
            single_cuts=[parameters_pb2.SingleCuts(nets=["vdd"], why=_SINGLE_CUTS_WHY)],
        )
    return layout_test_pb2.Stated(w=units.um(1))


def _draw_script(block: Block, pdk: pdk_lib.Pdk, script_name: str) -> tuple[Cell, str]:
    """Draws `block` on `pdk` using procedural script `script_name`, returning
    the finished `Cell` and the expanded text description written by
    `script_layout`."""
    script_bin = placed_rows_testing.runfile(_SCRIPT_LAYOUT)
    draw_bin = placed_rows_testing.runfile(_DRAW)
    descriptors = placed_rows_testing.runfile(_LAYOUT_TEST_DESCRIPTORS)
    script_path = placed_rows_testing.runfile(f"{_TESTDATA}/{script_name}")
    params = _script_parameters(pdk.name)
    variant = script_name.removesuffix(".stk.star")

    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        params_path = work / "parameters.binpb"
        params_path.write_bytes(params.SerializeToString(deterministic=True))
        params_text = work / "parameters.txtpb"
        descriptor = params.DESCRIPTOR
        assert descriptor is not None
        params_text.write_text(
            f"# proto-message: {descriptor.full_name}\n"
            f"{text_format.MessageToString(params)}"
        )
        circuit_path = work / "circuit.binpb"
        circuit_path.write_bytes(block.package.SerializeToString(deterministic=True))
        descriptor_path = work / "descriptor.binpb"
        descriptor_path.write_bytes(
            pdk.descriptor.SerializeToString(deterministic=True)
        )
        declarations_path = work / "declarations.binpb"
        statements_path = work / "rows_statements.binpb"
        rows_path = work / "rows.binpb"
        expanded_path = work / "expanded.binpb"
        text_path = work / "text.txt"
        cells_path = work / "cells.binpb"

        placed_rows_testing.run(
            [
                str(script_bin),
                f"--script={script_path}",
                f"--name={script_name}",
                f"--descriptors={descriptors}",
                f"--parameters-text={params_text}",
                f"--parameters={params_path}",
                f"--circuit={circuit_path}",
                f"--pdk-descriptor={descriptor_path}",
                f"--declarations={declarations_path}",
                f"--rows-statements={statements_path}",
                f"--rows={rows_path}",
                f"--expanded={expanded_path}",
                f"--text={text_path}",
            ],
            f"script_layout on {script_name}",
        )
        placed_rows_testing.run(
            [
                str(draw_bin),
                "draw",
                f"--block=//ledare/layout:{variant}",
                f"--variant={variant}",
                f"--pdk={pdk.name}",
                f"--script={script_path}",
                f"--descriptors={descriptors}",
                "--pdks=gf180mcuD,sky130A",
                f"--parameters-text={params_text}",
                f"--parameters={params_path}",
                f"--circuit-in={circuit_path}",
                f"--pdk-descriptor={descriptor_path}",
                f"--declarations={declarations_path}",
                f"--statements={statements_path}",
                f"--rows={rows_path}",
                f"--expanded={expanded_path}",
                f"--gds={work / 'drawn.gds'}",
                f"--cells={cells_path}",
                f"--drawing={work / 'drawing.binpb'}",
                f"--drawn-circuit={work / 'drawn_circuit.binpb'}",
                f"--circuit={work / 'circuit_drawn.binpb'}",
                f"--drawn={work / 'drawn.binpb'}",
                f"--lowered-rows={work / 'lowered_rows.binpb'}",
            ],
            f"draw on {script_name}",
        )
        cell = from_library(cell_pb2.Library.FromString(cells_path.read_bytes()))
        return cell, text_path.read_text()


class EdgesTest(unittest.TestCase):
    """Drawn pins reach the cell edges authored by the layout."""

    def test_pins_of_a_drawn_cell(self) -> None:
        """The inverter's supplies' straps, over the cell's height, reach
        both edges, and its signals' pins the top edge from the gates and
        the drains, and not the bottom."""
        for name in _PDKS:
            with self.subTest(name):
                pdk = pdk_testing.load(name)
                cell, _ = _draw_script(
                    inverter(units.um(1), pdk), pdk, "pinning_inverter.stk.star"
                )
                box = cell.bbox

                def reaching(net: str, edge: str) -> bool:
                    """Whether some pin of `net` reaches the cell's `edge`."""
                    rects = [pin.rect for pin in cell.pins if pin.net == net]
                    if edge == "top":
                        return any(r.y1 >= box.y1 for r in rects)
                    return any(r.y0 <= box.y0 for r in rects)

                for net in ("a", "y", "vdd", "vss"):
                    self.assertTrue(reaching(net, "top"), net)
                for net in ("vdd", "vss"):
                    self.assertTrue(reaching(net, "bottom"), net)
                (a,) = [pin.rect for pin in cell.pins if pin.net == "a"]
                self.assertGreater(a.y0, box.y0)

    def test_a_stages_output_is_its_whole_column(self) -> None:
        """The stage's output's pin, which its graph exports as the whole
        of its column, from the NMOS's drain, below the gates, through the
        PMOS's drain to the top edge, so that it reaches below its input's,
        which rises from the bottom edge to the gates."""
        for name in _PDKS:
            with self.subTest(name):
                pdk = pdk_testing.load(name)
                cell, expanded_text = _draw_script(
                    inverter(units.um(1), pdk), pdk, "pinning_stage.stk.star"
                )
                self.assertIn(
                    "  y at wire.Y.top-pmos+1, its whole straight run\n",
                    expanded_text,
                )
                box = cell.bbox
                (a,) = [pin.rect for pin in cell.pins if pin.net == "a"]
                (y,) = [pin.rect for pin in cell.pins if pin.net == "y"]
                self.assertEqual((a.y0, y.y1), (box.y0, box.y1))
                self.assertLess(y.y0, a.y1)


if __name__ == "__main__":
    unittest.main()
