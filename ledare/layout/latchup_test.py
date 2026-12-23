# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests the junctions that a block states forward-biased as the drawing
program draws them: the guard ring that a stated device's row must stand in,
which `finish` refuses without, of stick diagrams and of hierarchies of them;
and the second ring that the rows' placement draws around that ring at the
PDK's width, and refuses where the deck allows no hole in an n-well. The
checks' own answers, the marker, the unringed rows, the second ring's
figures and the tap distance near a marked NMOS, are the crate `latchup`'s
tests' (finish/latchup_tests.rs)."""

from __future__ import annotations

import tempfile
import unittest
from collections.abc import Sequence
from pathlib import Path

from google.protobuf.message import Message

from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, placed_rows_testing
from ledare.layout.cell import Cell, from_library
from ledare.layout.errors import LayoutError
from ledare.layout.rows import testing
from ledare.layout.rows.declarations import CellRow, RowsError, ring, row, tap
from ledare.layout.rows.native import NativeRows
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.layout.stick.cases.rings import ring_nmos
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Block, Netlist

_STICK_EXPAND = own_path("ledare/layout/stick/expansion/stick_expand")
_DRAW = own_path("ledare/layout/draw/draw")
_DESCRIPTORS = own_path("ledare/layout/stick/cases/cases_descriptors.binpb")
_LATCHUP_UNRINGED = own_path("ledare/layout/testdata/latchup_unringed.stk")
_RINGS_NMOS_DOUBLE = own_path("ledare/layout/stick/cases/rings_nmos_double.stk")
_INVERTER = own_path("ledare/layout/testdata/inverter.stk")
_LATCHUP_CHILDREN = own_path("ledare/layout/testdata/latchup_children.stk")
_LATCHUP_BESIDE = own_path("ledare/layout/testdata/latchup_beside.stk")


def _draw_stick(
    block: Block,
    parameters: Message,
    pdk: pdk_lib.Pdk,
    diagram_rlocation: str,
    *,
    name: str,
    children: Sequence[Cell] = (),
) -> Cell:
    """Draws `block` on `pdk` with `diagram_rlocation` through
    `stick_declarations`, `place_rows`, `stick_expand`, and `draw`."""
    expand_bin = placed_rows_testing.runfile(_STICK_EXPAND)
    draw_bin = placed_rows_testing.runfile(_DRAW)
    descriptors = placed_rows_testing.runfile(_DESCRIPTORS)
    diagram = placed_rows_testing.runfile(diagram_rlocation)

    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        prep = placed_rows_testing.prepare_stick(
            work,
            block,
            pdk,
            label=f"//ledare/layout:{name.removesuffix('.stk')}",
            descriptors=descriptors,
            path=diagram,
            name=name,
            parameters=parameters,
            children=children,
        )
        expanded_path = work / "expanded.binpb"
        cells_path = work / "cells.binpb"
        placed_rows_testing.run(
            [
                str(expand_bin),
                f"--diagram={prep.diagram}",
                f"--descriptors={prep.descriptors}",
                f"--message={prep.message}",
                f"--pdks={prep.pdks_arg}",
                f"--pdk-descriptors={prep.pdk_descriptors}",
                prep.variant_flag,
                f"--rows={prep.rows}",
                f"--output={expanded_path}",
            ],
            f"stick_expand on {name}",
        )
        placed_rows_testing.run(
            [
                str(draw_bin),
                "draw",
                f"--block={prep.label}",
                f"--variant={prep.variant}",
                f"--pdk={pdk.name}",
                f"--diagram={prep.diagram}",
                f"--descriptors={prep.descriptors}",
                f"--pdks={prep.pdks_arg}",
                f"--pdk-descriptors={prep.pdk_descriptors}",
                f"--parameters-text={prep.parameters_text}",
                f"--parameters={prep.parameters}",
                f"--circuit-in={prep.circuit}",
                f"--images={prep.images}",
                f"--pdk-descriptor={prep.descriptor}",
                f"--declarations={prep.declared}",
                f"--statements={prep.statements}",
                f"--rows={prep.rows}",
                f"--expanded={expanded_path}",
                *prep.draw_child_flags,
                f"--gds={work / 'drawn.gds'}",
                f"--cells={cells_path}",
                f"--drawing={work / 'drawing.binpb'}",
                f"--drawn-circuit={work / 'drawn_circuit.binpb'}",
                f"--circuit={work / 'circuit.binpb'}",
            ],
            f"draw on {name}",
        )
        return from_library(cell_pb2.Library.FromString(cells_path.read_bytes()))


class FinishTest(unittest.TestCase):
    maxDiff = None

    def test_finish_refuses_a_stated_device_without_a_ring(self) -> None:
        """The rings' NMOS, its drain stated forward-biased, drawn from its
        ring's diagram with its tap rows unjoined: `finish` refuses it."""
        params = CaseParameters(marked=True)
        expected = {
            "gf180mcuD": (
                "draw on latchup_unringed.stk exited 1: The layout of "
                "//ledare/layout:latchup_unringed on gf180mcuD can't be drawn "
                "from its stick diagram, latchup_unringed.stk (step draw): "
                "nothing that reads the layout can be built until it can.\n"
                "marked_nmos_489d837b81b7:\n"
                "  M1 is stated forward-biased (ForwardBiased), and its row "
                "'row' stands in no guard ring, which a forward-biased diffusion "
                "needs for latch-up protection (GF180MCU design manual, the I/O "
                "latch-up rules (IO.1 to IO.4)): state ring(...) around it\n\n"
                "Rows:\n"
                "Native rows (top to bottom):\n"
                'tap("vss", name="ringtop"): active y = 3.735 to 4.095 um\n'
                'row("M1", sd="down", name="row"): active y = 1.315 to 2.315 '
                "um; furthest point (-0.972344, 2.04547) um, tap distance "
                "1.767 um, limit 20 um, held by tap rows bottom and ringtop\n"
                'tap("vss", name="bottom"): active y = 0 to 0.36 um\n'
                "gaps (nm): (940, 725), stated as (auto, auto)"
            ),
            "sky130A": (
                "draw on latchup_unringed.stk exited 1: The layout of "
                "//ledare/layout:latchup_unringed on sky130A can't be drawn "
                "from its stick diagram, latchup_unringed.stk (step draw): "
                "nothing that reads the layout can be built until it can.\n"
                "marked_nmos_4ea6190c4f79:\n"
                "  M1 is stated forward-biased (ForwardBiased), and its row "
                "'row' stands in no guard ring, which a forward-biased "
                "diffusion needs for latch-up protection: "
                "state ring(...) around it\n\n"
                "Rows:\n"
                "Native rows (top to bottom):\n"
                'tap("vss", name="ringtop"): active y = 2.83 to 3 um\n'
                'row("M1", sd="down", name="row"): active y = 0.78 to 1.78 '
                "um; furthest point (-0.537656, 1.49875) um, tap distance "
                "1.338 um, limit 6 um, held by tap rows bottom and ringtop\n"
                'tap("vss", name="bottom"): active y = 0 to 0.17 um\n'
                "gaps (nm): (180, 405), stated as (auto, auto)"
            ),
        }
        for name, message in expected.items():
            with self.subTest(name):
                pdk = pdk_testing.load(name)
                with self.assertRaises(LayoutError) as raised:
                    _draw_stick(
                        ring_nmos(params, pdk),
                        params,
                        pdk,
                        _LATCHUP_UNRINGED,
                        name="latchup_unringed.stk",
                    )
                self.assertEqual(str(raised.exception).strip(), message)


def _beside(pdk: pdk_lib.Pdk) -> dict[str, circuit_pb2.Mosfet]:
    """M1, an NMOS of two fingers 1 um wide, whose junctions the tests
    state, and MP, a PMOS of one finger 2 um wide, from b to vdd."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "M1",
        core.nmos(w=2000, l=core.min_length_nm, fingers=2),
        d="a",
        g="g",
        s="vss",
        b="vss",
    )
    netlist.add(
        "MP", core.pmos(w=2000, l=core.min_length_nm), d="b", g="g", s="vdd", b="vdd"
    )
    return testing.devices(netlist)


def _double(*above: CellRow) -> tuple[CellRow, ...]:
    """`above` over M1's ring in a second ring, of n-well taps on vdd."""
    return (
        *above,
        *ring(
            tap("vdd", name="otop"),
            *ring(
                tap("vss", name="ringtop"),
                row("M1", name="row", sd="down"),
                tap("vss", name="bottom"),
                name="guard",
            ),
            tap("vdd", name="obot"),
            name="second",
        ),
    )


class SecondRingTest(unittest.TestCase):
    """On gf180mcuD, whose descriptor gives the second ring's figures."""

    def setUp(self) -> None:
        self.tech = testing.tech("gf180mcuD")
        self.devices = _beside(self.tech.pdk)

    def _placed(self, *rows: CellRow) -> NativeRows:
        return testing.place(self.tech, rows, self.devices)

    def test_the_rows_draw_it_at_the_pdk_s_width(self) -> None:
        """The second ring's taps and columns at 2 um, the PDK's width,
        around the guard ring. That its contacts and its space hold the
        figures is latchup_tests.rs's (`second_drawn`)."""
        placed = self._placed(*_double())
        second = next(r for r in placed.rings if r.name == "second")
        self.assertEqual(second.around, "guard")
        self.assertEqual({c.width for c in second.columns}, {2000})
        rows = {r.declaration.name: r for r in placed.rows}
        self.assertEqual({rows[n].active.height for n in second.taps}, {2000})

    def test_an_annulus_is_refused_where_the_deck_allows_no_hole(self) -> None:
        """sky130A's deck allows no hole in an n-well but over a deep
        n-well (nwell.6): the n-well's ring around the substrate's is
        refused, naming it; the substrate's around a well's is drawn."""
        tech = testing.tech("sky130A")
        devices = _beside(tech.pdk)
        with self.assertRaises(RowsError) as raised:
            testing.place(tech, _double(), devices)
        self.assertIn("(nwell.6)", str(raised.exception))
        placed = testing.place(
            tech,
            ring(
                tap("vss", name="otop"),
                *ring(
                    tap("vdd", name="ringtop"),
                    row("MP", name="row", sd="down"),
                    tap("vdd", name="bottom"),
                    name="guard",
                ),
                tap("vss", name="obot"),
                name="second",
            ),
            devices,
        )
        self.assertEqual(
            [(r.name, r.kind, r.around) for r in placed.rings],
            [("guard", "ntap", ""), ("second", "ptap", "guard")],
        )


@schematic_script(parameters=units_pb2.Length)
def marked(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """The rings' NMOS, doubly ringed: an NMOS of two fingers 1 um
    wide, its drain on vdd stated forward-biased."""
    del p
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([supply("vdd"), inout("g"), ground("vss")])
        nmos("M1", "core", d = net("vdd"), g = net("g"), s = net("vss"), b = net("vss"), w = 2000, l = {length}, fingers = 2)
        intents([forward_biased(term("M1.d"), why = "a test's")])
    """


def _marked_cell(pdk: pdk_lib.Pdk) -> Cell:
    """`marked` in its two rings, drawn through the Rust stick pipeline
    (ledare/layout/stick/cases/rings_nmos_double.stk)."""
    params = units.um(1)
    return _draw_stick(
        marked(params, pdk),
        params,
        pdk,
        _RINGS_NMOS_DOUBLE,
        name="rings_nmos_double.stk",
    )


@schematic_script(parameters=units_pb2.Length)
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """An inverter, its PMOS of one finger 1.46 um wide, its tap row above it
    alone: as the inverter's diagram draws it, the PMOS's furthest point
    stands 2.471 um from its tap, as inverter_case's PMOS of 2 um did, past
    IO.1 (b)'s 2 um by as much."""
    del p
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
        pmos("MP", "core", d = net("y"), g = net("a"), s = net("vdd"), b = net("vdd"), w = 1460, l = {length})
        nmos("MN", "core", d = net("y"), g = net("a"), s = net("vss"), b = net("vss"), w = 1000, l = {length})
    """


def _inverter_cell(pdk: pdk_lib.Pdk) -> Cell:
    """`inverter` routed by testdata/inverter.stk through the Rust stick
    pipeline."""
    params = units.um(1)
    return _draw_stick(
        inverter(params, pdk), params, pdk, _INVERTER, name="inverter.stk"
    )


# The marked NMOS and the inverter, each a child.
children = schematic_script(
    "children",
    """
    ports([supply("vdd"), inout("g"), ground("vss"), inp("a"), out("y")])
    instance("X1", child("marked"), vdd = net("vdd"), g = net("g"), vss = net("vss"))
    instance("X2", child("inv"), a = net("a"), y = net("y"), vdd = net("vdd"), vss = net("vss"))
    """,
    parameters=units_pb2.Length,
    children={"marked": marked, "inv": inverter},
    module=__name__,
)


@schematic_script(parameters=units_pb2.Length, children={"inv": inverter})
def beside(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """The marked NMOS the parent's own, the inverter its child."""
    del p
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([supply("vdd"), inout("g"), ground("vss"), inp("a"), out("y")])
        nmos("M1", "core", d = net("vdd"), g = net("g"), s = net("vss"), b = net("vss"), w = 2000, l = {length}, fingers = 2)
        instance("X2", child("inv"), a = net("a"), y = net("y"), vdd = net("vdd"), vss = net("vss"))
        intents([forward_biased(term("M1.d"), why = "a test's")])
    """


class HierarchyTest(unittest.TestCase):
    """The tap distance near a marked diffusion on the assembled cell, on
    gf180mcuD: the inverter's PMOS, tapped above alone, beside a marked
    NMOS, a child's or the parent's own, falls short of IO.1 (b)'s 2 um,
    which neither child finds alone."""

    maxDiff = None

    def test_each_child_passes_alone(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
        self.assertTrue(_marked_cell(pdk).frozen)
        self.assertTrue(_inverter_cell(pdk).frozen)

    def test_a_marked_child_beside_another_child(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
        params = units.um(1)
        with self.assertRaises(LayoutError) as raised:
            _draw_stick(
                children(params, pdk),
                params,
                pdk,
                _LATCHUP_CHILDREN,
                name="latchup_children.stk",
                children=(_marked_cell(pdk), _inverter_cell(pdk)),
            )
        self.assertEqual(
            str(raised.exception).strip(),
            "draw on latchup_children.stk exited 1: The layout of "
            "//ledare/layout:latchup_children on gf180mcuD can't be drawn "
            "from its stick diagram, latchup_children.stk (step draw): "
            "nothing that reads the layout can be built until it can.\n"
            "children_0ae5e19f8011:\n"
            "  the diffusion on vdd, y from (3.98, 4.505) to (5.14, 5.965) "
            "um, within 15 um of a marked NMOS's diffusion, is 2.40153 um at "
            "its furthest point from the contacts of its n-well's nearest "
            "tap, where GF180MCU design manual, the I/O latch-up rules "
            "(IO.1 to IO.4) ask at most 2 um: draw its row between two tap "
            "rows of its n-well's taps, a tap on each side of its fingers, "
            "or its fingers narrower\n\n"
            "Rows:\n"
            "Native rows (top to bottom):\n"
            "instances('X1 X2', name='children'): active y = 0 to 8.865 um\n"
            "minimum gaps (nm): ()",
        )

    def test_a_parent_s_marked_row_beside_a_child(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
        params = units.um(1)
        with self.assertRaises(LayoutError) as raised:
            _draw_stick(
                beside(params, pdk),
                params,
                pdk,
                _LATCHUP_BESIDE,
                name="latchup_beside.stk",
                children=(_inverter_cell(pdk),),
            )
        self.assertEqual(
            str(raised.exception).strip(),
            "draw on latchup_beside.stk exited 1: The layout of "
            "//ledare/layout:latchup_beside on gf180mcuD can't be drawn from "
            "its stick diagram, latchup_beside.stk (step draw): nothing that "
            "reads the layout can be built until it can.\n"
            "beside_d3d5e35f1ea3:\n"
            "  the diffusion on vdd, y from (-0.58, 4.505) to (0.58, 5.965) "
            "um, within 15 um of a marked NMOS's diffusion, is 2.40153 um at "
            "its furthest point from the contacts of its n-well's nearest "
            "tap, where GF180MCU design manual, the I/O latch-up rules "
            "(IO.1 to IO.4) ask at most 2 um: draw its row between two tap "
            "rows of its n-well's taps, a tap on each side of its fingers, "
            "or its fingers narrower\n\n"
            "Rows:\n"
            "Native rows (top to bottom):\n"
            'tap("vdd", name="otop", ring="otop", around="ringtop"): active '
            "y = 15.37 to 17.37 um\n"
            'tap("vss", name="ringtop", ring="ringtop"): active y = 14.69 to '
            "15.05 um\n"
            'row("M1", sd="down", name="m1"): active y = 12.365 to 13.365 '
            "um; furthest point (-0.704375, 13.0994) um, tap distance 1.670 "
            "um, limit 20 um, held by tap rows bottom and ringtop\n"
            'tap("vss", name="bottom", ring="ringtop"): active y = 11.145 to '
            "11.505 um\n"
            'tap("vdd", name="obot", ring="otop", around="ringtop"): active '
            "y = 8.825 to 10.825 um\n"
            "instances('X2', name='child'): active y = 0 to 7.345 um\n"
            "gaps (nm): (310, 845, 630, 310, 1480), stated as (auto, auto, "
            "auto, auto, auto)",
        )


if __name__ == "__main__":
    unittest.main()
