# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests what a block's layout action writes, as generate.py's `write`
writes it, and the checks that read it rather than drawing the layout
again, on Ledare's shared chain, a parent drawn from its stick diagram, and
its stage, a leaf: what their builds' draw steps wrote
(the drawing program, layout/draw, which writes as `generate.write` does),
against the diagrams drawn here. The Drawing is the golden test's of the
layout drawn in process, and the cells and the circuit the layout's; the
golden test's entries read from those files are the ones that it would
draw; the matching test's report from the cells is the one from the drawn
cell, the chain's and, as the chain declares no matched group,
stick_block_test's `matched`'s, its group and its rules; and a parent places
the cells that its children's actions drew, which its diagram, drawn
without them, refuses."""

from __future__ import annotations

import unittest
from pathlib import Path

from google.protobuf.message import Message

from ledare import block as block_lib
from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout import (
    block_golden,
    cell_pb2,
    dummies,
    golden_pb2,
    reference_netlist,
    turned,
)
from ledare.layout.cell import Cell, from_library
from ledare.layout.child_cells import Drawer
from ledare.layout.drawers.diagram_drawer import DiagramLayout, DrawnLayout
from ledare.layout.errors import LayoutError
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.signoff.matching import matching_program, matching_report_pb2
from ledare.tests.chain_fixture import testing
from ledare.tests.chain_fixture.chain_fixture_pb2 import (
    ChainParameters,
    StageParameters,
)
from ledare.tests.stick_block_test import matched_built
from ledare.tests.stick_block_test.drawn_pb2 import DrawnParameters

MATCHED = block_lib.load("//ledare/tests/stick_block_test:matched")


def _library(path: Path) -> cell_pb2.Library:
    """The cells, a binary Library, at `path`."""
    return cell_pb2.Library.FromString(path.read_bytes())


def _drawn(block: str, pdk: str) -> testing.Built:
    """The files that `block`'s layout action wrote on `pdk`, which its
    golden test reads."""
    return testing.built(block, pdk)


class GenerateTest(unittest.TestCase):
    def _written(
        self, written: testing.Built, drawn: DrawnLayout, pdk: pdk_lib.Pdk
    ) -> golden_pb2.Drawing:
        """The Drawing `written`, which a layout action wrote with its cells
        and circuit, asserting that they are `drawn`'s: its Drawing, which
        the drawing program wrote of it in this process, byte for byte."""
        drawing = golden_pb2.Drawing.FromString(written.drawing.read_bytes())
        self.assertEqual(drawing, drawn.drawing)
        self.assertEqual(
            written.drawing.read_bytes(),
            drawn.drawing.SerializeToString(deterministic=True),
        )
        self.assertEqual(_library(written.cells), drawn.cell.library(pdk.name))
        self.assertEqual(
            circuit_pb2.Package.FromString(written.circuit.read_bytes()),
            drawn.schematic.package,
        )
        return drawing

    def test_what_the_checks_read_is_what_they_drew(self) -> None:
        """A layout action's Drawing is the golden test's of the layout
        drawn in process, and its cells and circuit the layout's, so that
        the checks that read them measure what they measured drawing it:
        of the shared chain, a parent drawn from its stick diagram, its draw
        step's, as its build ran it."""
        for pdk_name in testing.PDKS:
            pdk = pdk_testing.load(pdk_name)
            with self.subTest(pdk=pdk_name):
                built = testing.built("chain", pdk_name)
                drawing = self._written(
                    _drawn("chain", pdk_name), testing.draw(pdk), pdk
                )
                # The rows' description and the devices drawn, which only a
                # layout being drawn knows, of the stages it places.
                self.assertTrue(drawing.cells)
                self.assertTrue(built.gds.stat().st_size)

    def test_lvss_netlist_is_the_one_of_the_layout_drawn(self) -> None:
        """LVS's netlist, which an action of its own writes of the circuit
        as the draw step drew it (ledare/toolbox/lvs/reference_netlist.rs), is
        the reference netlist of the layout drawn in process
        (`reference_netlist.netlist`),
        byte for byte: of the shared chain, its stages' dummies among it."""
        for pdk_name in testing.PDKS:
            pdk = pdk_testing.load(pdk_name)
            with self.subTest(pdk=pdk_name):
                drawn = testing.draw(pdk)
                library = drawn.cell.library(pdk.name)
                self.assertEqual(
                    testing.built("chain", pdk_name).spice.read_text(),
                    reference_netlist.netlist(
                        drawn.schematic.package,
                        dummies.by_module(drawn.cell),
                        pdk.descriptor,
                        turned.by_module(library),
                    ),
                )

    def test_the_golden_entry_read_is_the_one_drawn(self) -> None:
        """A block's golden test reads its entries from its layout actions'
        Drawings (golden/block_golden.rs), and they are what the size
        variants' test would draw (block_golden.py's `entries`): the same
        Drawing, so the same hashes, and no fingers unrecognised. Of the
        chain's stage, a leaf drawn from its diagram, at the parameters that
        its target gives it, 1 um wide, the chain's second stage's."""
        read = [
            golden_pb2.Drawing.FromString(_drawn("stage", pdk).drawing.read_bytes())
            for pdk in testing.PDKS
        ]
        params: dict[str, Message] = {
            pdk: testing.parameters(pdk).second for pdk in testing.PDKS
        }
        unrecognised: list[str] = []
        entries = list(
            block_golden.entries(
                testing.stage_layout(),
                params,
                unrecognised,
                pdks={pdk: pdk_testing.load(pdk) for pdk in testing.PDKS},
            )
        )
        self.assertEqual([e.name for e in entries], list(testing.PDKS))
        self.assertEqual([e.drawing for e in entries], read)
        self.assertTrue(read[0].description)
        self.assertEqual(unrecognised, [])

    def test_the_matching_report_from_the_cells_read(self) -> None:
        """The matching test measures the cells that the layout action drew
        as it measures the cell drawn in process: a matched group's, of
        stick_block_test's `matched`, a pair drawn from its diagram whose
        two transistors are a minimal match, its build's, whose report
        holds the group and its rules; and the stages that the shared chain
        places, its build's, which it compares with the cells that their
        own tests check, the stages' built cells, and which declare no
        group."""
        matched = DiagramLayout.of(matched_built.LAYOUT, testing.runfile)
        for pdk_name in testing.PDKS:
            pdk = pdk_testing.load(pdk_name)
            with self.subTest(pdk=pdk_name, layout="matched"):
                p = MATCHED.parameters(pdk_name, DrawnParameters)
                other = DrawnParameters()
                other.CopyFrom(p)
                other.w.CopyFrom(units.um(3))
                read = self._report(
                    matched,
                    p,
                    pdk,
                    testing.runfile(matched_built.CELLS[pdk_name]),
                    matched.draw(p, pdk),
                    other,
                    [],
                )
                (group,) = read.groups
                self.assertEqual((group.name, group.level), ("M1/M2", "minimal"))
                self.assertEqual(
                    [r.rule for r in group.rules],
                    [
                        "unit devices",
                        "gate direction",
                        "distance",
                        "same well",
                        "same contact positions",
                    ],
                )
            with self.subTest(pdk=pdk_name, layout="chain"):
                p = testing.parameters(pdk_name)
                read = self._report(
                    testing.chain_layout(),
                    p,
                    pdk,
                    testing.built("chain", pdk_name).cells,
                    testing.draw(pdk),
                    ChainParameters(
                        first=p.first,
                        second=StageParameters(w=units.um(3), l=p.second.l),
                    ),
                    [
                        from_library(_library(testing.built(stage, pdk_name).cells))
                        for stage in ("stage", "stage_x2")
                    ],
                )
                self.assertEqual(list(read.groups), [])

    def _report(
        self,
        generator_: Drawer,
        params: Message,
        pdk: pdk_lib.Pdk,
        cells: Path,
        drawn: DrawnLayout,
        other: Message,
        tested: list[Cell],
    ) -> matching_report_pb2.MatchingReport:
        """The matching report of `cells`, which `generator_`'s action
        drew from `params`, asserting that it is the report of `drawn`, the
        same layout drawn here, and that the cells aren't of the module
        that `other`, other parameters, make."""
        cell = from_library(_library(cells))
        schematic = generator_.schematic(params, pdk)
        self.assertEqual(cell.fingerprint(), drawn.cell.fingerprint())
        self.assertIs(schematic, drawn.schematic)
        read = matching_program.report(cell, schematic.package, pdk, tested)
        self.assertEqual(
            read,
            matching_program.report(drawn.cell, drawn.schematic.package, pdk, tested),
        )
        # The cells of another module than the one that the layout lays
        # out from the parameters, `other`'s, are an error.
        with self.assertRaisesRegex(
            ValueError, r"the cells are of \w+, not of \S+'s top module, \w+"
        ):
            matching_program.report(
                cell, generator_.schematic(other, pdk).package, pdk, tested
            )
        return read

    def test_cells_read_are_the_cells_drawn(self) -> None:
        """The shared chain's cells that its build wrote, read, are the
        cells that its diagram draws here."""
        pdk = pdk_testing.load("sky130A")
        read = from_library(_library(testing.built("chain", pdk.name).cells))
        drawn = testing.draw(pdk).cell
        self.assertEqual(read.name, drawn.name)
        self.assertEqual(read.bbox, drawn.bbox)
        self.assertEqual(set(read.cells()), set(drawn.cells()))

    def test_a_parent_places_the_cells_that_it_is_given(self) -> None:
        """A parent's action places its children as the cells given to it,
        those that their own actions drew, byte for byte: the shared chain's
        draw step, its stages' cells as their builds wrote them, whose
        diagram, drawn here without them, is refused, naming their modules
        and what to pass."""
        pdk = pdk_testing.load("gf180mcuD")
        library = _library(testing.built("chain", pdk.name).cells)
        for child in ("stage", "stage_x2"):
            given = _library(testing.built(child, pdk.name).cells)
            (cell,) = [c for c in library.cells if c.name == given.top]
            self.assertEqual(cell, given.cells[0])
        with self.assertRaisesRegex(
            LayoutError,
            r"chain_\w+ places stage_\w+, stage_\w+, whose cells .* pass `children`",
        ):
            testing.chain_layout().draw(testing.parameters(pdk.name), pdk)


if __name__ == "__main__":
    unittest.main()
